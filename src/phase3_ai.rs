//! Phase 3 pure-Rust embedded 14M Incremental Neural Lattice LM (`ZimeNeuralLM`) runtime manager.
//!
//! Zero external processes, zero network/HTTP, zero extra Cargo dependencies:
//! - Loads `zime_nlm_14m_int8.znlm` (~13.3 MB) in ~6 ms directly into memory (`ByteBuffer`).
//! - Caches the `<PAGE>` + `<L>` recurrent state (`NlmState`, ~680 KB) keyed by content hash
//!   so repeated keystrokes pay 0 ms for context prefill.
//! - Synchronously rescores the Top-6 full-sentence lattice candidates in ~12-25 ms using
//!   AVX2+FMA prefix-tree shared scoring (`ZimeNeuralLM::score_sequences_shared_prefix`).

use crate::config::Phase3AiSettings;
use crate::logger::log_line;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zime_core::{
    stable_hash_bytes, ByteBuffer, Candidate, ContextHint, ContextIndex, DecodeResources,
    InputToken, NeuralDecodeCtx, NlmState, UserLexiconView, ZimeEngine, ZimeNeuralLM,
    ZimeTokenizer,
};

/// Background latest-only neural beam search request submitted on keystrokes (<0.01ms).
pub struct NlmAsyncJob {
    pub gen_id: u64,
    pub raw_keys: String,
    pub tokens: Vec<InputToken>,
    pub engine: Arc<ZimeEngine>,
    pub ctx_snap: Arc<ContextIndex>,
    pub user_view: Arc<UserLexiconView>,
    pub page: String,
    pub left: String,
    pub right: String,
    pub coarse_top1: String,
    pub now_ts: u64,
}

/// Completed non-blocking neural suggestion delivered to `ZimeRuntime`.
#[derive(Debug, Clone)]
pub struct NlmAsyncResult {
    pub gen_id: u64,
    pub raw_keys: String,
    pub candidate: Candidate,
    pub latency_ms: u64,
}

/// Default relative path of the Phase 3 `.znlm` model in `zime-packs` (GitHub Release asset).
pub const DEFAULT_NLM_MODEL_REL: &str = "models/zime_nlm_14m_int8.znlm";
/// Default relative path of the Phase 3 16K tokenizer vocabulary in `zime-packs` (GitHub raw file).
pub const DEFAULT_NLM_VOCAB_REL: &str = "vocab/zime_vocab_16k.json";

/// Live status snapshot exposed to Settings UI (`/api/ai` and `/api/config`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Phase3AiStatus {
    pub enabled: bool,
    pub ready: bool,
    pub running: bool,
    pub model_downloaded: bool,
    pub vocab_downloaded: bool,
    pub resolved_model: String,
    pub resolved_vocab: String,
    pub model_size_mb: f64,
    pub last_latency_ms: u64,
    pub requests_total: u64,
    pub requests_ok: u64,
    pub last_error: String,
}

struct LoadedNlm {
    model: ZimeNeuralLM,
    tokenizer: ZimeTokenizer,
    model_path: PathBuf,
    vocab_path: PathBuf,
}

struct ContextCache {
    hash: u64,
    state: NlmState,
    base_h: Vec<f32>,
}

struct InnerState {
    app_root: PathBuf,
    packs_root: PathBuf,
    settings: Phase3AiSettings,
    loaded: Option<LoadedNlm>,
    ctx_cache: Option<ContextCache>,
    status: Phase3AiStatus,
}

/// Thread-safe Phase 3 Neural Lattice LM engine owned by `ZimeRuntime`.
/// Supports both synchronous decode (`with_neural_ctx` for Settings live test) and
/// zero-block latest-only async beam search (`submit_async` for live typing).
pub struct Phase3NlmEngine {
    inner: Mutex<InnerState>,
    mailbox: Mutex<Option<NlmAsyncJob>>,
    cv: Condvar,
    latest_gen: AtomicU64,
    callback: Mutex<Option<Arc<dyn Fn(NlmAsyncResult) + Send + Sync>>>,
}

impl Phase3NlmEngine {
    pub fn new(app_root: PathBuf, packs_root: PathBuf, settings: Phase3AiSettings) -> Arc<Self> {
        let mut status = Phase3AiStatus::default();
        status.enabled = settings.enabled;
        let model_opt = resolve_znlm_path(&settings, &packs_root, &app_root);
        let vocab_opt = resolve_vocab_path(&packs_root, &app_root);
        status.model_downloaded = model_opt.is_some();
        status.vocab_downloaded = vocab_opt.is_some();
        status.resolved_model = model_opt
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        status.resolved_vocab = vocab_opt
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        let eng = Arc::new(Self {
            inner: Mutex::new(InnerState {
                app_root,
                packs_root,
                settings: settings.clone(),
                loaded: None,
                ctx_cache: None,
                status,
            }),
            mailbox: Mutex::new(None),
            cv: Condvar::new(),
            latest_gen: AtomicU64::new(0),
            callback: Mutex::new(None),
        });
        if settings.enabled {
            eng.reconfigure(settings);
        }
        let worker_ref = Arc::clone(&eng);
        let _ = std::thread::Builder::new()
            .name("zime-nlm-worker".into())
            .spawn(move || worker_ref.worker_loop());
        eng
    }

    pub fn set_callback(&self, cb: Arc<dyn Fn(NlmAsyncResult) + Send + Sync>) {
        if let Ok(mut g) = self.callback.lock() {
            *g = Some(cb);
        }
    }

    /// Submit a non-blocking latest-only neural beam search job (<0.01ms on typing thread).
    /// Any previously queued stale job is immediately overwritten.
    pub fn submit_async(&self, job: NlmAsyncJob) {
        self.latest_gen.store(job.gen_id, Ordering::SeqCst);
        if let Ok(mut mb) = self.mailbox.lock() {
            *mb = Some(job);
            self.cv.notify_one();
        }
    }

    /// Cancel any pending or in-flight neural suggestion so stale results are dropped.
    pub fn cancel_pending(&self) {
        self.latest_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut mb) = self.mailbox.lock() {
            *mb = None;
        }
    }

    fn worker_loop(self: Arc<Self>) {
        loop {
            let job = {
                let Ok(mut mb) = self.mailbox.lock() else {
                    return;
                };
                while mb.is_none() {
                    mb = match self.cv.wait(mb) {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                }
                mb.take()
            };
            let Some(job) = job else {
                continue;
            };
            if self.latest_gen.load(Ordering::SeqCst) != job.gen_id {
                continue;
            }
            let t0 = Instant::now();
            let hint = ContextHint {
                left_context: job.left.clone(),
                right_context: job.right.clone(),
                page_hotwords: Vec::new(),
                page_text: String::new(),
            };
            let cands = self.with_neural_ctx(&job.page, &job.left, job.tokens.len() >= 4, |neural| {
                if neural.is_none() {
                    return Vec::new();
                }
                let res = DecodeResources {
                    user: Some(job.user_view.as_ref()),
                    context: Some(job.ctx_snap.as_ref()),
                    dict_packs: None,
                    emoji: None,
                    neural,
                    now_ts: job.now_ts,
                };
                job.engine.decode_neural_beam_only(&job.tokens, &hint, &res)
            });
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            if self.latest_gen.load(Ordering::SeqCst) != job.gen_id {
                continue;
            }
            if cands.is_empty() {
                continue;
            }
            self.log_beam_result(&job.raw_keys, &job.page, &cands, job.tokens.len());
            if let Some(best) = cands.into_iter().next() {
                if !best.text.is_empty() && best.text != job.coarse_top1 {
                    let cb = self.callback.lock().ok().and_then(|g| g.clone());
                    if let Some(cb) = cb {
                        cb(NlmAsyncResult {
                            gen_id: job.gen_id,
                            raw_keys: job.raw_keys,
                            candidate: best,
                            latency_ms: elapsed_ms,
                        });
                    }
                }
            }
        }
    }

    pub fn reconfigure(&self, settings: Phase3AiSettings) {
        self.reconfigure_internal(settings, false);
    }

    pub fn force_reload(&self) {
        let cur = self.inner.lock().ok().map(|st| st.settings.clone());
        if let Some(settings) = cur {
            self.reconfigure_internal(settings, true);
        }
    }

    fn reconfigure_internal(&self, settings: Phase3AiSettings, force_reload: bool) {
        let Ok(mut st) = self.inner.lock() else {
            return;
        };
        st.settings = settings.clone();
        st.status.enabled = settings.enabled;
        let model_opt = resolve_znlm_path(&settings, &st.packs_root, &st.app_root);
        let vocab_opt = resolve_vocab_path(&st.packs_root, &st.app_root);
        st.status.model_downloaded = model_opt.is_some();
        st.status.vocab_downloaded = vocab_opt.is_some();
        st.status.resolved_model = model_opt
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        st.status.resolved_vocab = vocab_opt
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        if !settings.enabled {
            st.loaded = None;
            st.ctx_cache = None;
            st.status.ready = false;
            st.status.running = false;
            st.status.last_error.clear();
            return;
        }

        let (Some(mp), Some(vp)) = (model_opt, vocab_opt) else {
            st.loaded = None;
            st.ctx_cache = None;
            st.status.ready = false;
            st.status.running = false;
            st.status.last_error = if st.status.resolved_model.is_empty() {
                "未下载本地 .znlm 神经语言模型，请点击「从 GitHub 下载模型」".into()
            } else {
                "未下载 zime_vocab_16k.json 词表，请点击「从 GitHub 下载模型」".into()
            };
            return;
        };

        // Skip reload if already loaded with the exact same paths (unless forced after cloud update)
        if !force_reload {
            if let Some(cur) = &st.loaded {
                if cur.model_path == mp && cur.vocab_path == vp {
                    st.status.ready = true;
                    st.status.running = true;
                    st.status.last_error.clear();
                    return;
                }
            }
        }

        let t0 = Instant::now();
        match load_nlm_pair(&mp, &vp) {
            Ok(loaded) => {
                let mb = loaded.model.size_bytes() as f64 / (1024.0 * 1024.0);
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                log_line(
                    "AI",
                    &format!(
                        "Loaded embedded ZimeNeuralLM ({:.2} MB) in {:.1}ms: {}",
                        mb,
                        ms,
                        mp.display()
                    ),
                );
                st.status.model_size_mb = (mb * 100.0).round() / 100.0;
                st.status.ready = true;
                st.status.running = true;
                st.status.last_error.clear();
                st.loaded = Some(loaded);
                st.ctx_cache = None;
            }
            Err(e) => {
                log_line("AI", &format!("Failed to load ZimeNeuralLM: {}", e));
                st.loaded = None;
                st.ctx_cache = None;
                st.status.ready = false;
                st.status.running = false;
                st.status.last_error = e;
            }
        }
    }

    pub fn is_ready(&self) -> bool {
        self.inner
            .lock()
            .map(|st| st.settings.enabled && st.loaded.is_some())
            .unwrap_or(false)
    }

    pub fn status_snapshot(&self) -> Phase3AiStatus {
        self.inner
            .lock()
            .map(|st| {
                let mut s = st.status.clone();
                let model_opt = resolve_znlm_path(&st.settings, &st.packs_root, &st.app_root);
                let vocab_opt = resolve_vocab_path(&st.packs_root, &st.app_root);
                s.model_downloaded = model_opt.is_some();
                s.vocab_downloaded = vocab_opt.is_some();
                if let Some(p) = model_opt {
                    s.resolved_model = p.to_string_lossy().into_owned();
                } else {
                    s.resolved_model.clear();
                }
                if let Some(p) = vocab_opt {
                    s.resolved_vocab = p.to_string_lossy().into_owned();
                } else {
                    s.resolved_vocab.clear();
                }
                s
            })
            .unwrap_or_default()
    }

    /// Execute a `zime-core` decode closure with an active `NeuralDecodeCtx` borrowing the
    /// loaded `.znlm` model, tokenizer, and cached `<PAGE>` + `<L>` recurrent state.
    pub fn with_neural_ctx<F, R>(&self, page: &str, left: &str, min_len_ok: bool, f: F) -> R
    where
        F: FnOnce(Option<NeuralDecodeCtx<'_>>) -> R,
    {
        if !min_len_ok {
            return f(None);
        }
        let Ok(mut st) = self.inner.lock() else {
            return f(None);
        };
        if !st.settings.enabled || st.loaded.is_none() {
            return f(None);
        }

        let t0 = Instant::now();
        // Compact <PAGE> (latest 64 chars) + <L> (latest 32 chars) for fast prefix-cached state
        let page_chars: Vec<char> = page.chars().collect();
        let page_short: String = if page_chars.len() > 64 {
            page_chars[page_chars.len() - 64..].iter().collect()
        } else {
            page.to_string()
        };
        let left_chars: Vec<char> = left.chars().collect();
        let left_short: String = if left_chars.len() > 32 {
            left_chars[left_chars.len() - 32..].iter().collect()
        } else {
            left.to_string()
        };

        let ctx_key = format!("{}|{}", page_short, left_short);
        let ctx_hash = stable_hash_bytes(ctx_key.as_bytes());
        let need_rebuild = st
            .ctx_cache
            .as_ref()
            .map(|c| c.hash != ctx_hash)
            .unwrap_or(true);
        if need_rebuild {
            if let Some(loaded) = st.loaded.as_ref() {
                let mut ctx_ids = vec![1u32]; // <BOS>
                if !page_short.is_empty() {
                    ctx_ids.extend(
                        loaded
                            .tokenizer
                            .encode(&format!("<PAGE>{}</PAGE>", page_short), true),
                    );
                }
                ctx_ids.extend(
                    loaded
                        .tokenizer
                        .encode(&format!("<L>{}", left_short), true),
                );
                let mut nlm_state = loaded.model.new_state();
                if let Some(base_h) = loaded.model.feed_tokens(&ctx_ids, &mut nlm_state) {
                    st.ctx_cache = Some(ContextCache {
                        hash: ctx_hash,
                        state: nlm_state,
                        base_h,
                    });
                }
            }
        }

        let out = if let (Some(loaded), Some(cache)) = (st.loaded.as_ref(), st.ctx_cache.as_ref()) {
            let nctx = NeuralDecodeCtx {
                model: &loaded.model,
                tokenizer: &loaded.tokenizer,
                base_state: &cache.state,
                base_h: &cache.base_h,
                beam_width: 3,
            };
            f(Some(nctx))
        } else {
            return f(None);
        };

        let elapsed_ms = t0.elapsed().as_millis() as u64;
        st.status.requests_total += 1;
        st.status.requests_ok += 1;
        st.status.last_latency_ms = elapsed_ms;
        out
    }

    /// Log the neural lattice beam search result for observability in `zime.log`.
    pub fn log_beam_result(&self, raw_keys: &str, page: &str, cands: &[Candidate], rem_len: usize) {
        if raw_keys.chars().count() < 4 || !self.is_ready() {
            return;
        }
        let latency = self
            .inner
            .lock()
            .map(|st| st.status.last_latency_ms)
            .unwrap_or(0);
        let top4: Vec<String> = cands
            .iter()
            .filter(|c| c.consumed_len == rem_len)
            .take(4)
            .map(|c| format!("{}({:.2})", c.text, c.score))
            .collect();
        if top4.is_empty() {
            return;
        }
        let page_chars: Vec<char> = page.chars().collect();
        let page_tail: String = if page_chars.len() > 28 {
            page_chars[page_chars.len() - 28..].iter().collect()
        } else {
            page.to_string()
        };
        log_line(
            "AI-BEAM",
            &format!(
                "keys='{}' {}ms [{}] page='{}'",
                raw_keys,
                latency,
                top4.join(", "),
                page_tail.replace('\n', " ")
            ),
        );
    }

    /// Synchronously rescore a small slice of full-sentence candidates (typically Top-6)
    /// from `zime-core`'s lattice, blending NLM log-prob with coarse rank prior.
    /// Returns the reordered indices into `candidates` (e.g. `[2, 0, 1, 3, 4, 5]`).
    pub fn rerank_full_candidates(
        &self,
        raw_keys: &str,
        page: &str,
        left: &str,
        candidates: &[String],
    ) -> Option<Vec<usize>> {
        if candidates.len() < 2 {
            return None;
        }
        let Ok(mut st) = self.inner.lock() else {
            return None;
        };
        if !st.settings.enabled {
            return None;
        }
        let loaded = st.loaded.as_ref()?;

        let t0 = Instant::now();
        // Compact <PAGE> (latest 64 chars) + <L> (latest 32 chars) for fast prefix-cached state
        let page_chars: Vec<char> = page.chars().collect();
        let page_short: String = if page_chars.len() > 64 {
            page_chars[page_chars.len() - 64..].iter().collect()
        } else {
            page.to_string()
        };
        let left_chars: Vec<char> = left.chars().collect();
        let left_short: String = if left_chars.len() > 32 {
            left_chars[left_chars.len() - 32..].iter().collect()
        } else {
            left.to_string()
        };

        let ctx_key = format!("{}|{}", page_short, left_short);
        let ctx_hash = stable_hash_bytes(ctx_key.as_bytes());

        let need_rebuild = st
            .ctx_cache
            .as_ref()
            .map(|c| c.hash != ctx_hash)
            .unwrap_or(true);
        if need_rebuild {
            let mut ctx_ids = vec![1u32]; // <BOS>
            if !page_short.is_empty() {
                ctx_ids.extend(
                    loaded
                        .tokenizer
                        .encode(&format!("<PAGE>{}</PAGE>", page_short), true),
                );
            }
            ctx_ids.extend(
                loaded
                    .tokenizer
                    .encode(&format!("<L>{}", left_short), true),
            );
            let mut nlm_state = loaded.model.new_state();
            if let Some(base_h) = loaded.model.feed_tokens(&ctx_ids, &mut nlm_state) {
                st.ctx_cache = Some(ContextCache {
                    hash: ctx_hash,
                    state: nlm_state,
                    base_h,
                });
            }
        }

        let loaded = st.loaded.as_ref()?;
        let cache = st.ctx_cache.as_ref()?;

        let seqs: Vec<Vec<u32>> = candidates
            .iter()
            .map(|c| loaded.tokenizer.encode(c, false))
            .collect();
        let nlm_scores =
            loaded
                .model
                .score_sequences_shared_prefix(&cache.state, &cache.base_h, &seqs);

        let elapsed_ms = t0.elapsed().as_millis() as u64;
        st.status.requests_total += 1;
        st.status.requests_ok += 1;
        st.status.last_latency_ms = elapsed_ms;

        // Blend NLM log-prob with coarse rank prior (rank_pen = 1.0, optimal on 120-case golden eval)
        let mut order: Vec<(usize, f32, f32)> = nlm_scores
            .iter()
            .enumerate()
            .map(|(rank, &lp)| {
                let blended = lp - 1.0 * ((rank as f32) + 1.0).ln();
                (rank, lp, blended)
            })
            .collect();
        order.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

        let orig_top1 = candidates.first().map(|s| s.as_str()).unwrap_or("");
        let new_top1 = order
            .first()
            .and_then(|(i, _, _)| candidates.get(*i))
            .map(|s| s.as_str())
            .unwrap_or("");
        let detail: Vec<String> = order
            .iter()
            .take(4)
            .map(|(orig_i, lp, bl)| {
                format!(
                    "#{} {}({:.2}/{:.2})",
                    orig_i + 1,
                    candidates[*orig_i],
                    lp,
                    bl
                )
            })
            .collect();
        let page_preview: String = page_short.chars().take(24).collect();
        log_line(
            "AI-RERANK",
            &format!(
                "keys='{}' {}ms {}->{} [{}] page='{}'",
                raw_keys,
                elapsed_ms,
                orig_top1,
                new_top1,
                detail.join(", "),
                page_preview.replace('\n', " ")
            ),
        );

        Some(order.into_iter().map(|(i, _, _)| i).collect())
    }
}

fn load_nlm_pair(model_path: &Path, vocab_path: &Path) -> Result<LoadedNlm, String> {
    let bytes = fs::read(model_path)
        .map_err(|e| format!("读取模型 {} 失败: {}", model_path.display(), e))?;
    let model = ZimeNeuralLM::from_bytes(ByteBuffer::from_vec(bytes))?;
    let vocab_json = fs::read_to_string(vocab_path)
        .map_err(|e| format!("读取词表 {} 失败: {}", vocab_path.display(), e))?;
    let tokenizer = ZimeTokenizer::from_json_str(&vocab_json)?;
    Ok(LoadedNlm {
        model,
        tokenizer,
        model_path: model_path.to_path_buf(),
        vocab_path: vocab_path.to_path_buf(),
    })
}

/// Auto-discover local `zime_nlm_14m_int8.znlm` (prioritizing `packs_root/models/` downloaded from GitHub).
pub fn resolve_znlm_path(
    settings: &Phase3AiSettings,
    packs_root: &Path,
    app_root: &Path,
) -> Option<PathBuf> {
    let explicit = settings.model_path.trim();
    if !explicit.is_empty() {
        let p = PathBuf::from(explicit);
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("znlm") {
            return Some(p);
        }
    }
    let candidates = [
        packs_root.join("models").join("zime_nlm_14m_int8.znlm"),
        app_root.join("models").join("zime_nlm_14m_int8.znlm"),
        app_root.join("zime_nlm_14m_int8.znlm"),
    ];
    for p in candidates {
        if p.is_file() {
            return Some(p);
        }
    }
    for dir in [packs_root.join("models"), app_root.join("models")] {
        if let Ok(rd) = fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("znlm") && p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Auto-discover `zime_vocab_16k.json` (prioritizing `packs_root/vocab/` downloaded from GitHub).
pub fn resolve_vocab_path(packs_root: &Path, app_root: &Path) -> Option<PathBuf> {
    let candidates = [
        packs_root.join("vocab").join("zime_vocab_16k.json"),
        app_root.join("vocab").join("zime_vocab_16k.json"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Scrub sensitive personal tokens (phone numbers, 6+ digit numbers/IDs, emails, URLs)
/// before appending a local opt-in hard example.
pub fn anonymize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if chars[i..].starts_with(&['h', 't', 't', 'p', ':', '/', '/'])
            || chars[i..].starts_with(&['h', 't', 't', 'p', 's', ':', '/', '/'])
        {
            out.push_str("[URL]");
            while i < n
                && chars[i].is_ascii_graphic()
                && !matches!(chars[i], ',' | ';' | ')' | ']' | '}')
            {
                i += 1;
            }
            continue;
        }
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < n && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i - start >= 6 {
                out.push_str("[NUM]");
            } else {
                for &c in &chars[start..i] {
                    out.push(c);
                }
            }
            continue;
        }
        if chars[i] == '@' && !out.is_empty() {
            while out
                .chars()
                .last()
                .map(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
                .unwrap_or(false)
            {
                out.pop();
            }
            out.push_str("[EMAIL]");
            i += 1;
            while i < n
                && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '.' | '-' | '_'))
            {
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn append_hard_example_jsonl(
    app_root: &Path,
    page: &str,
    left: &str,
    right: &str,
    keys: &str,
    compressed_candidates: &str,
    top1: &str,
    ai_suggestion: &str,
    target: &str,
    selected_rank: usize,
    from_partial_selection: bool,
) {
    let dir = app_root.join("data");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("hard_examples.jsonl");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let rec = serde_json::json!({
        "ts": ts,
        "page": anonymize_text(page),
        "left": anonymize_text(left),
        "right": anonymize_text(right),
        "keys": keys,
        "compressed_candidates": compressed_candidates,
        "top1": top1,
        "ai_suggestion": ai_suggestion,
        "target": target,
        "selected_rank": selected_rank,
        "from_partial_selection": from_partial_selection,
    });
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", rec);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymize_masks_phones_emails_urls() {
        let s = "联系我13812345678或foo.bar@example.com，链接https://test.io/a，房间号402";
        let clean = anonymize_text(s);
        assert!(!clean.contains("13812345678"));
        assert!(!clean.contains("foo.bar@example.com"));
        assert!(!clean.contains("https://test.io/a"));
        assert!(clean.contains("402"));
        assert!(clean.contains("[NUM]"));
        assert!(clean.contains("[EMAIL]"));
        assert!(clean.contains("[URL]"));
    }

    #[test]
    #[ignore]
    fn probe_duance_case() {
        let model_path = PathBuf::from(r"C:\aigc\zime\models\zime_nlm_14m_int8.znlm");
        let vocab_path = PathBuf::from(r"C:\aigc\zime\zime-packs\vocab\zime_vocab_16k.json");
        let loaded = load_nlm_pair(&model_path, &vocab_path).expect("load model");
        let cands = vec![
            "段测小模型".to_string(),
            "端测小模型".to_string(),
            "端侧小模型".to_string(),
        ];
        for (label, page, left) in [
            ("无上下文", "", ""),
            ("有页面上下文(端侧)", "端侧神经语言模型（Phase 3 · 13 MB 纯 Rust 同步引擎）", ""),
            ("有上文(我们正在测试)", "", "我们正在测试"),
        ] {
            let mut ctx_ids = vec![1u32];
            if !page.is_empty() {
                ctx_ids.extend(loaded.tokenizer.encode(&format!("<PAGE>{}</PAGE>", page), true));
            }
            ctx_ids.extend(loaded.tokenizer.encode(&format!("<L>{}", left), true));
            let mut st = loaded.model.new_state();
            let base_h = loaded.model.feed_tokens(&ctx_ids, &mut st).unwrap();
            let seqs: Vec<Vec<u32>> = cands
                .iter()
                .map(|c| loaded.tokenizer.encode(c, false))
                .collect();
            let scores = loaded.model.score_sequences_shared_prefix(&st, &base_h, &seqs);
            println!("=== {} ===", label);
            for (i, ((c, seq), &lp)) in cands.iter().zip(seqs.iter()).zip(scores.iter()).enumerate() {
                let blended = lp - 1.0 * ((i as f32) + 1.0).ln();
                println!("  #{} {} | tokens={:?} (len={}) | raw_nlm={:.3} | blended={:.3}", i + 1, c, seq, seq.len(), lp, blended);
            }
        }
    }
}
