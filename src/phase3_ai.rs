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
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zime_core::{
    pinyin::quanpin_initial_syllable_ids, stable_hash_bytes, ByteBuffer, Candidate, CandidateKind,
    ChannelKind, ContextHint, ContextIndex, DecodeResources, InputToken, NeuralDecodeCtx, NlmState,
    SegmentDetail, UserLexiconView, ZimeEngine, ZimeNeuralLM, ZimeTokenizer,
};

/// Background latest-only neural rerank + beam search request submitted on keystrokes (<0.01ms).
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
    /// Top full-span candidates already decoded by 3-gram `decode_lattice_full` (for fast
    /// prefix-shared neural rescoring & hybrid fusion without losing digits/symbols/EN/words).
    pub coarse_candidates: Vec<Candidate>,
    pub now_ts: u64,
}

/// Completed non-blocking neural suggestion delivered to `ZimeRuntime`.
#[derive(Debug, Clone)]
pub struct NlmAsyncResult {
    pub gen_id: u64,
    pub raw_keys: String,
    pub candidate: Candidate,
    pub latency_ms: u64,
    /// True when this suggestion is a 1-key initial Chinese word/phrase autocomplete
    /// (rather than a multi-key rerank/correction of coarse candidates).
    pub is_completion: bool,
    /// True when the suggestion cleared the UI confidence threshold and should be displayed as
    /// `Tab ✦`; false when suppressed by the threshold (silent shadow result for hard-example logging).
    pub should_show: bool,
    /// Score margin `best_fused - coarse_top1_fused` for multi-key reranking (if available).
    pub margin: Option<f64>,
}

/// Default relative path of the Phase 3 14M INT8 `.znlm` model in `zime-packs` (GitHub Release asset).
pub const DEFAULT_NLM_MODEL_REL: &str = "models/zime_nlm_14m_int8.znlm";
/// Relative path of the Phase 3 14M Q4_0 `.znlm` model in `zime-packs` (GitHub Release asset).
pub const DEFAULT_NLM_MODEL_14M_Q4_REL: &str = "models/zime_nlm_14m_q4.znlm";
/// Relative path of the Phase 3 28M INT8 `.znlm` model in `zime-packs` (GitHub Release asset).
pub const DEFAULT_NLM_MODEL_28M_REL: &str = "models/zime_nlm_28m_int8.znlm";
/// Relative path of the Phase 3 28M Q4_0 `.znlm` model in `zime-packs` (GitHub Release asset).
pub const DEFAULT_NLM_MODEL_28M_Q4_REL: &str = "models/zime_nlm_28m_q4.znlm";
/// Default relative path of the Phase 3 16K tokenizer vocabulary in `zime-packs` (GitHub raw file).
pub const DEFAULT_NLM_VOCAB_REL: &str = "vocab/zime_vocab_16k.json";

/// Normalize model variant string to one of `"14m_int8"`, `"14m_q4"`, `"28m_int8"`, `"28m_q4"`.
/// Backward-compatible with legacy `"14m"` -> `"14m_int8"` and `"28m"` -> `"28m_int8"`.
pub fn normalize_model_variant(variant: &str) -> &'static str {
    let low = variant.trim().to_ascii_lowercase();
    let is_28m = low.contains("28m");
    let is_q4 = low.contains("q4");
    match (is_28m, is_q4) {
        (true, true) => "28m_q4",
        (true, false) => "28m_int8",
        (false, true) => "14m_q4",
        (false, false) => "14m_int8",
    }
}

/// Return the default relative `.znlm` asset path for the requested model variant.
pub fn nlm_model_rel_for_variant(variant: &str) -> &'static str {
    match normalize_model_variant(variant) {
        "28m_q4" => DEFAULT_NLM_MODEL_28M_Q4_REL,
        "28m_int8" => DEFAULT_NLM_MODEL_28M_REL,
        "14m_q4" => DEFAULT_NLM_MODEL_14M_Q4_REL,
        _ => DEFAULT_NLM_MODEL_REL,
    }
}
/// Maximum `<PAGE>` tail characters fed into the Phase 3 Neural LM context cache.
pub const NLM_PAGE_MAX_CHARS: usize = 64;
/// Maximum `<L>` tail characters fed into the Phase 3 Neural LM context cache
/// (covers ~50 recently committed characters across chat sentences).
pub const NLM_LEFT_MAX_CHARS: usize = 50;

/// Live status snapshot exposed to Settings UI (`/api/ai` and `/api/config`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Phase3AiStatus {
    pub enabled: bool,
    pub model_variant: String,
    pub ready: bool,
    pub running: bool,
    pub model_downloaded: bool,
    pub vocab_downloaded: bool,
    pub resolved_model: String,
    pub resolved_vocab: String,
    pub model_size_mb: f64,
    pub last_latency_ms: u64,
    /// Rolling average latency (ms) over the most recent 5 inference runs.
    pub avg_latency_ms: u64,
    /// Up to 5 most recent inference latencies (ms), oldest to newest.
    pub recent_latencies_ms: Vec<u64>,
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
    recent_latencies: VecDeque<u64>,
    status: Phase3AiStatus,
}

const RECENT_LATENCY_WINDOW: usize = 5;

fn record_inference_latency(
    st: &mut InnerState,
    status_cache: &Mutex<Phase3AiStatus>,
    elapsed_ms: u64,
) {
    st.status.requests_total += 1;
    st.status.requests_ok += 1;
    st.status.last_latency_ms = elapsed_ms;
    st.recent_latencies.push_back(elapsed_ms);
    while st.recent_latencies.len() > RECENT_LATENCY_WINDOW {
        st.recent_latencies.pop_front();
    }
    let n = st.recent_latencies.len() as u64;
    let sum: u64 = st.recent_latencies.iter().copied().sum();
    st.status.avg_latency_ms = if n > 0 { (sum + n / 2) / n } else { 0 };
    st.status.recent_latencies_ms = st.recent_latencies.iter().copied().collect();
    if let Ok(mut snap) = status_cache.lock() {
        *snap = st.status.clone();
    }
    crate::events::publish(crate::events::BusEvent::LiveStatsUpdated);
}

/// Thread-safe Phase 3 Neural Lattice LM engine owned by `ZimeRuntime`.
/// Supports both synchronous decode (`with_neural_ctx` for Settings live test) and
/// zero-block latest-only async beam search (`submit_async` for live typing).
pub struct Phase3NlmEngine {
    inner: Mutex<InnerState>,
    /// Dedicated micro-lock for read-only UI/SSE status snapshots so reading status
    /// NEVER contends with 50-250ms background NLM inference holding `inner`.
    status_cache: Mutex<Phase3AiStatus>,
    mailbox: Mutex<Option<NlmAsyncJob>>,
    cv: Condvar,
    latest_gen: AtomicU64,
    ready_flag: AtomicBool,
    callback: Mutex<Option<Arc<dyn Fn(NlmAsyncResult) + Send + Sync>>>,
}

impl Phase3NlmEngine {
    pub fn new(app_root: PathBuf, packs_root: PathBuf, settings: Phase3AiSettings) -> Arc<Self> {
        let mut status = Phase3AiStatus::default();
        status.enabled = settings.enabled;
        status.model_variant = normalize_model_variant(&settings.model_variant).to_string();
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

        let status_init = status.clone();
        let eng = Arc::new(Self {
            inner: Mutex::new(InnerState {
                app_root,
                packs_root,
                settings: settings.clone(),
                loaded: None,
                ctx_cache: None,
                recent_latencies: VecDeque::with_capacity(RECENT_LATENCY_WINDOW),
                status,
            }),
            status_cache: Mutex::new(status_init),
            mailbox: Mutex::new(None),
            cv: Condvar::new(),
            latest_gen: AtomicU64::new(0),
            ready_flag: AtomicBool::new(false),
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
            if job.tokens.len() == 1 {
                let completed = self.with_neural_ctx(&job.page, &job.left, true, |neural| {
                    let nctx = neural?;
                    predict_single_key_completion(nctx, &job)
                });
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                if self.latest_gen.load(Ordering::SeqCst) != job.gen_id {
                    continue;
                }
                if let Some((cand, avg_lp, cont_lp)) = completed {
                    log_line(
                        "AI-COMPLETE",
                        &format!(
                            "key='{}' {}ms -> '{}' (avg_lp={:.2}, cont_lp={:.2})",
                            job.raw_keys, elapsed_ms, cand.text, avg_lp, cont_lp
                        ),
                    );
                    let cb = self.callback.lock().ok().and_then(|g| g.clone());
                    if let Some(cb) = cb {
                        cb(NlmAsyncResult {
                            gen_id: job.gen_id,
                            raw_keys: job.raw_keys,
                            candidate: cand,
                            latency_ms: elapsed_ms,
                            is_completion: true,
                            should_show: true,
                            margin: None,
                        });
                    }
                }
                continue;
            }
            let hint = ContextHint {
                left_context: job.left.clone(),
                right_context: job.right.clone(),
                page_hotwords: Vec::new(),
                page_text: String::new(),
            };
            let is_short = job.tokens.len() < 4;
            let top1_is_abbr = job
                .coarse_candidates
                .first()
                .map(|c| c.segments.iter().any(|s| s.is_abbr))
                .unwrap_or(false);
            let (cands, coarse_top1_fused) = self.with_neural_ctx(
                &job.page,
                &job.left,
                job.tokens.len() >= 2,
                |neural| {
                    let Some(nctx) = neural else {
                        return (Vec::new(), f64::NEG_INFINITY);
                    };
                    let mut pool: Vec<(Candidate, Option<f64>)> = Vec::with_capacity(16);
                    let mut seen: std::collections::HashSet<String> =
                        std::collections::HashSet::with_capacity(16);
                    let max_coarse = if is_short { 8 } else { 12 };
                    for c in job.coarse_candidates.iter().take(max_coarse) {
                        if !c.text.is_empty() && seen.insert(c.text.clone()) {
                            pool.push((c.clone(), Some(c.score)));
                        }
                    }
                    // When the displayed candidate bar pruned redundant long-sentence full
                    // candidates (n >= 6), expand Top-8 3-gram full candidates on this background
                    // thread (~1ms) so NLM rescoring never loses recall.
                    if !is_short && pool.len() < 6 {
                        let res_3g = DecodeResources {
                            user: Some(job.user_view.as_ref()),
                            context: Some(job.ctx_snap.as_ref()),
                            dict_packs: None,
                            emoji: None,
                            neural: None,
                            now_ts: job.now_ts,
                        };
                        let extra_3g =
                            job.engine
                                .decode_tokens_with_context(&job.tokens, 8, &hint, &res_3g);
                        for ec in extra_3g {
                            if pool.len() >= 10 {
                                break;
                            }
                            if !ec.text.is_empty() && seen.insert(ec.text.clone()) {
                                pool.push((ec.clone(), Some(ec.score)));
                            }
                        }
                    }
                    // For 2-5 char phrases (4..=10 keys), complement 3-gram Top-12 with
                    // span-bucketed neural lattice beam candidates to rescue OOV/cross-word paths.
                    // For longer sentences (>10 keys), pure prefix-shared rescoring of 3-gram
                    // Top-12 avoids 250ms+ beam expansion while keeping high accuracy (~20-35ms).
                    if !is_short && job.tokens.len() <= 10 {
                        let res = DecodeResources {
                            user: Some(job.user_view.as_ref()),
                            context: Some(job.ctx_snap.as_ref()),
                            dict_packs: None,
                            emoji: None,
                            neural: Some(nctx),
                            now_ts: job.now_ts,
                        };
                        let beam_cands =
                            job.engine.decode_neural_beam_only(&job.tokens, &hint, &res);
                        let mut added_beam = 0usize;
                        for bc in beam_cands {
                            if added_beam >= 3 {
                                break;
                            }
                            if !bc.text.is_empty() && seen.insert(bc.text.clone()) {
                                pool.push((bc, None));
                                added_beam += 1;
                            }
                        }
                    }
                    if pool.is_empty() || self.latest_gen.load(Ordering::SeqCst) != job.gen_id {
                        return (Vec::new(), f64::NEG_INFINITY);
                    }
                    let best_coarse = job
                        .coarse_candidates
                        .first()
                        .map(|c| c.score)
                        .unwrap_or(0.0);
                    let seqs: Vec<Vec<u32>> = pool
                        .iter()
                        .map(|(c, _)| nctx.tokenizer.encode(&c.text, false))
                        .collect();
                    let nlm_lps = nctx.model.score_sequences_shared_prefix(
                        nctx.base_state,
                        nctx.base_h,
                        &seqs,
                    );
                    let w_coarse: f32 = if is_short { 0.60 } else { 0.35 };
                    let mut scored: Vec<Candidate> = Vec::with_capacity(pool.len());
                    let mut top1_fused = f64::NEG_INFINITY;
                    for ((mut cand, coarse_opt), lp) in pool.into_iter().zip(nlm_lps.into_iter()) {
                        let fused = match coarse_opt {
                            Some(cs) => {
                                let delta = (cs - best_coarse).clamp(-20.0, 0.0) as f32;
                                (lp + w_coarse * delta) as f64
                            }
                            None => (lp - 2.4) as f64,
                        };
                        if cand.text == job.coarse_top1 && fused > top1_fused {
                            top1_fused = fused;
                        }
                        cand.score = fused;
                        scored.push(cand);
                    }
                    scored.sort_by(|a, b| {
                        b.score
                            .partial_cmp(&a.score)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    (scored, top1_fused)
                },
            );
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            if self.latest_gen.load(Ordering::SeqCst) != job.gen_id {
                continue;
            }
            if cands.is_empty() {
                continue;
            }
            self.log_beam_result(&job.raw_keys, &job.page, &cands, job.tokens.len());
            if let Some(best) = cands.into_iter().next() {
                let min_margin = if is_short {
                    if top1_is_abbr {
                        2.8
                    } else {
                        2.2
                    }
                } else {
                    0.75
                };
                let margin_opt = if coarse_top1_fused.is_finite() {
                    Some(best.score - coarse_top1_fused)
                } else {
                    None
                };
                let beats_margin = margin_opt.map(|m| m >= min_margin).unwrap_or(true);
                if !best.text.is_empty() && best.text != job.coarse_top1 {
                    let cb = self.callback.lock().ok().and_then(|g| g.clone());
                    if let Some(cb) = cb {
                        cb(NlmAsyncResult {
                            gen_id: job.gen_id,
                            raw_keys: job.raw_keys,
                            candidate: best,
                            latency_ms: elapsed_ms,
                            is_completion: false,
                            should_show: beats_margin,
                            margin: margin_opt,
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
        st.status.model_variant = normalize_model_variant(&settings.model_variant).to_string();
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

        if force_reload {
            st.recent_latencies.clear();
            st.status.last_latency_ms = 0;
            st.status.avg_latency_ms = 0;
            st.status.recent_latencies_ms.clear();
        }
        if !settings.enabled {
            st.loaded = None;
            st.ctx_cache = None;
            st.status.ready = false;
            st.status.running = false;
            st.status.last_error.clear();
            self.ready_flag.store(false, Ordering::Release);
            if let Ok(mut snap) = self.status_cache.lock() {
                *snap = st.status.clone();
            }
            return;
        }

        let (Some(mp), Some(vp)) = (model_opt, vocab_opt) else {
            st.loaded = None;
            st.ctx_cache = None;
            st.status.ready = false;
            st.status.running = false;
            self.ready_flag.store(false, Ordering::Release);
            st.status.last_error = if st.status.resolved_model.is_empty() {
                "未下载本地 .znlm 神经语言模型，请点击「从 GitHub 下载模型」".into()
            } else {
                "未下载 zime_vocab_16k.json 词表，请点击「从 GitHub 下载模型」".into()
            };
            if let Ok(mut snap) = self.status_cache.lock() {
                *snap = st.status.clone();
            }
            return;
        };

        // Skip reload if already loaded with the exact same paths (unless forced after cloud update)
        if !force_reload {
            if let Some(cur) = &st.loaded {
                if cur.model_path == mp && cur.vocab_path == vp {
                    st.status.ready = true;
                    st.status.running = true;
                    st.status.last_error.clear();
                    self.ready_flag.store(true, Ordering::Release);
                    if let Ok(mut snap) = self.status_cache.lock() {
                        *snap = st.status.clone();
                    }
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
                self.ready_flag.store(true, Ordering::Release);
            }
            Err(e) => {
                log_line("AI", &format!("Failed to load ZimeNeuralLM: {}", e));
                st.loaded = None;
                st.ctx_cache = None;
                st.status.ready = false;
                st.status.running = false;
                st.status.last_error = e;
                self.ready_flag.store(false, Ordering::Release);
            }
        }
        if let Ok(mut snap) = self.status_cache.lock() {
            *snap = st.status.clone();
        }
    }

    /// Lock-free readiness check so the foreground typing thread NEVER blocks on background
    /// NLM inference (`inner` mutex).
    #[inline]
    pub fn is_ready(&self) -> bool {
        self.ready_flag.load(Ordering::Acquire)
    }

    /// Microsecond non-blocking status snapshot (reads dedicated `status_cache`, never blocks on NLM inference).
    pub fn status_snapshot(&self) -> Phase3AiStatus {
        self.status_cache
            .lock()
            .map(|s| s.clone())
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
        // Compact <PAGE> (latest 64 chars) + <L> (latest 50 chars) for fast prefix-cached state
        let page_chars: Vec<char> = page.chars().collect();
        let page_short: String = if page_chars.len() > NLM_PAGE_MAX_CHARS {
            page_chars[page_chars.len() - NLM_PAGE_MAX_CHARS..]
                .iter()
                .collect()
        } else {
            page.to_string()
        };
        let left_chars: Vec<char> = left.chars().collect();
        let left_short: String = if left_chars.len() > NLM_LEFT_MAX_CHARS {
            left_chars[left_chars.len() - NLM_LEFT_MAX_CHARS..]
                .iter()
                .collect()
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
        record_inference_latency(&mut st, &self.status_cache, elapsed_ms);
        out
    }

    /// Log the neural hybrid rerank + beam search result for observability in `zime.log`.
    pub fn log_beam_result(&self, raw_keys: &str, page: &str, cands: &[Candidate], rem_len: usize) {
        if raw_keys.chars().count() < 2 || !self.is_ready() {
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
        // Compact <PAGE> (latest 64 chars) + <L> (latest 50 chars) for fast prefix-cached state
        let page_chars: Vec<char> = page.chars().collect();
        let page_short: String = if page_chars.len() > NLM_PAGE_MAX_CHARS {
            page_chars[page_chars.len() - NLM_PAGE_MAX_CHARS..]
                .iter()
                .collect()
        } else {
            page.to_string()
        };
        let left_chars: Vec<char> = left.chars().collect();
        let left_short: String = if left_chars.len() > NLM_LEFT_MAX_CHARS {
            left_chars[left_chars.len() - NLM_LEFT_MAX_CHARS..]
                .iter()
                .collect()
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
        record_inference_latency(&mut st, &self.status_cache, elapsed_ms);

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

fn top_k_zh_chars(
    log_probs: &[f32],
    tokenizer: &ZimeTokenizer,
    k: usize,
    min_lp: f32,
) -> Vec<(u32, String, f32)> {
    let (zh_start, zh_end) = tokenizer.zh_char_id_range();
    let start = zh_start as usize;
    let end = (zh_end as usize).min(log_probs.len());
    let mut best: Vec<(u32, f32)> = Vec::with_capacity(k + 1);
    for idx in start..end {
        let lp = log_probs[idx];
        if lp < min_lp {
            continue;
        }
        if best.len() < k || lp > best.last().map(|x| x.1).unwrap_or(f32::NEG_INFINITY) {
            best.push((idx as u32, lp));
            best.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            if best.len() > k {
                best.truncate(k);
            }
        }
    }
    best.into_iter()
        .filter_map(|(tid, lp)| {
            let s = tokenizer.token_str(tid)?;
            if s.chars().count() == 1 {
                Some((tid, s.to_string(), lp))
            } else {
                None
            }
        })
        .collect()
}

/// 1-key initial Chinese word/phrase autocomplete powered by the cached `<PAGE> + <L>` NLM state.
///
/// Only runs when context (`<L>` or `<PAGE>`) is non-empty and the user typed a single lowercase
/// ASCII letter. Every multi-char suggestion is verified against `Lexicon` so it never hallucinates
/// broken fragments, and gated by strict per-char & continuation confidence thresholds.
fn predict_single_key_completion(
    nctx: NeuralDecodeCtx<'_>,
    job: &NlmAsyncJob,
) -> Option<(Candidate, f32, f32)> {
    if job.left.trim().is_empty() && job.page.trim().is_empty() {
        return None;
    }
    let mut chars = job.raw_keys.chars();
    let key = chars.next()?;
    if chars.next().is_some() || !key.is_ascii_lowercase() {
        return None;
    }

    let cfg = job.engine.config();
    let use_sp = cfg.channels.shuangpin.enabled && job.engine.sp_decoder().is_active();
    let legal_syls: &[u16] = if use_sp {
        job.engine.sp_decoder().initial_key_syllable_ids(key)
    } else if cfg.channels.quanpin.enabled || cfg.channels.jianpin.enabled {
        quanpin_initial_syllable_ids(key)
    } else {
        return None;
    };
    if legal_syls.is_empty() {
        return None;
    }

    let lex = job.engine.lexicon();
    let trie = lex.primary_trie();
    let lp0 = nctx.model.all_log_probs(nctx.base_h);

    // Step 1: pick Top-4 highest-probability legal first characters matching `key` (~0.2 ms)
    let mut seen_tid: std::collections::HashSet<u32> = std::collections::HashSet::with_capacity(64);
    let mut first_chars: Vec<(u32, String, f32)> = Vec::with_capacity(32);
    for &syl_id in legal_syls {
        let Some(node1) = trie.child_of(0, syl_id) else {
            continue;
        };
        let n = trie.word_count(node1);
        for i in 0..n {
            let w = trie.word_at(node1, i).word;
            if w.chars().count() != 1 {
                continue;
            }
            let Some(tid) = nctx.tokenizer.token_id(w) else {
                continue;
            };
            if !seen_tid.insert(tid) {
                continue;
            }
            let lp = lp0.get(tid as usize).copied().unwrap_or(f32::NEG_INFINITY);
            if lp >= -4.2 {
                first_chars.push((tid, w.to_string(), lp));
            }
        }
    }
    if first_chars.is_empty() {
        return None;
    }
    first_chars.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    first_chars.truncate(4);

    // Step 2: lexicon-verified 2..4 char continuation from Top-4 first chars (~6-10 ms)
    struct CompletionCand {
        text: String,
        score: f32,
        avg_lp: f32,
        cont_lp: f32,
    }
    let mut best: Option<CompletionCand> = None;
    let mut consider = |text: String, total_lp: f32, len: usize, cont_lp: f32| {
        let avg_lp = total_lp / (len as f32);
        let len_bonus = if len >= 3 && cont_lp >= -1.2 { 0.15 } else { 0.0 };
        let rank_score = avg_lp + len_bonus;
        let replace = best
            .as_ref()
            .map(|b| rank_score > b.score)
            .unwrap_or(true);
        if replace {
            best = Some(CompletionCand {
                text,
                score: rank_score,
                avg_lp,
                cont_lp,
            });
        }
    };

    for (tid1, c1, lp_c1) in first_chars {
        let mut st1 = nctx.base_state.clone();
        let h1 = nctx.model.step_hidden(tid1, &mut st1);
        let lp1 = nctx.model.all_log_probs(&h1);
        let second_chars = top_k_zh_chars(&lp1, nctx.tokenizer, 6, -3.2);

        for (idx2, (tid2, c2, lp_c2)) in second_chars.into_iter().enumerate() {
            let w2 = format!("{}{}", c1, c2);
            if lex.contains_zh_word(&w2) {
                consider(w2.clone(), lp_c1 + lp_c2, 2, lp_c2);
            }
            // Explore 3..4 char continuations only for the top-2 most probable 2-char prefixes
            if idx2 < 2 && lp_c2 >= -2.4 {
                let mut st2 = st1.clone();
                let h2 = nctx.model.step_hidden(tid2, &mut st2);
                let lp2 = nctx.model.all_log_probs(&h2);
                let third_chars = top_k_zh_chars(&lp2, nctx.tokenizer, 3, -2.5);
                for (idx3, (tid3, c3, lp_c3)) in third_chars.into_iter().enumerate() {
                    let w3 = format!("{}{}", w2, c3);
                    if lex.contains_zh_word(&w3) {
                        consider(w3.clone(), lp_c1 + lp_c2 + lp_c3, 3, (lp_c2 + lp_c3) * 0.5);
                    }
                    if idx3 == 0 && lp_c3 >= -1.8 {
                        let mut st3 = st2.clone();
                        let h3 = nctx.model.step_hidden(tid3, &mut st3);
                        let lp3 = nctx.model.all_log_probs(&h3);
                        for (_, c4, lp_c4) in top_k_zh_chars(&lp3, nctx.tokenizer, 2, -1.5) {
                            let w4 = format!("{}{}", w3, c4);
                            if lex.contains_zh_word(&w4) {
                                consider(
                                    w4,
                                    lp_c1 + lp_c2 + lp_c3 + lp_c4,
                                    4,
                                    (lp_c2 + lp_c3 + lp_c4) / 3.0,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    let winner = best?;
    // High-confidence gate: require strong per-char probability AND strong continuation probability
    if winner.avg_lp < -2.1 || winner.cont_lp < -1.6 || winner.text == job.coarse_top1 {
        return None;
    }

    let channel = if use_sp {
        ChannelKind::Shuangpin
    } else {
        ChannelKind::Quanpin
    };
    let cand = Candidate {
        text: winner.text.clone(),
        display_text: None,
        score: winner.avg_lp as f64,
        eos_lm_score: 0.0,
        consumed_len: 1,
        kind: CandidateKind::Full,
        segments: vec![SegmentDetail {
            raw: job.raw_keys.clone(),
            raw_parts: vec![job.raw_keys.clone()],
            text: winner.text,
            display_text: None,
            channel,
            syl_ids: Vec::new(),
            lm_score: winner.avg_lp as f64,
            char_lm_score: winner.avg_lp as f64,
            user_score: 0.0,
            ctx_score: 0.0,
            pack_score: 0.0,
            typo_score: 0.0,
            is_typo: false,
            is_abbr: true,
            lex_score: 0.0,
            channel_score: 0.0,
            switch_score: 0.0,
        }],
    };
    Some((cand, winner.avg_lp, winner.cont_lp))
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

/// Auto-discover local `.znlm` model matching the selected `model_variant` (`"14m"` or `"28m"`),
/// prioritizing `packs_root/models/` downloaded from GitHub.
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
    let variant = normalize_model_variant(&settings.model_variant);
    let preferred_names: &[&str] = match variant {
        "28m_q4" => &["zime_nlm_28m_q4.znlm", "zime_nlm_28m_v4_1_q4.znlm"],
        "28m_int8" => &[
            "zime_nlm_28m_int8.znlm",
            "zime_nlm_28m_v4_1_int8.znlm",
            "zime_nlm_28m_int8_v3_full.znlm",
        ],
        "14m_q4" => &["zime_nlm_14m_q4.znlm", "zime_nlm_14m_v4_1_q4.znlm"],
        _ => &["zime_nlm_14m_int8.znlm", "zime_nlm_14m_v4_1_int8.znlm"],
    };
    for name in preferred_names {
        for p in [
            packs_root.join("models").join(name),
            app_root.join("models").join(name),
            app_root.join(name),
        ] {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // Strict variant + quantization directory scan so selecting e.g. 28m_q4 never silently loads 28m_int8 or 14m
    let want_28m = variant.starts_with("28m");
    let want_q4 = variant.ends_with("q4");
    for dir in [packs_root.join("models"), app_root.join("models")] {
        if let Ok(rd) = fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("znlm") && p.is_file() {
                    let fname = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let is_28m = fname.contains("28m");
                    let is_q4 = fname.contains("q4");
                    if is_28m == want_28m && is_q4 == want_q4 {
                        return Some(p);
                    }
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

/// Structured opt-in local hard-example record persisted to `data/hard_examples.jsonl`.
#[derive(Debug, Clone, Copy)]
pub struct HardExampleRecord<'a> {
    pub page: &'a str,
    pub left: &'a str,
    pub right: &'a str,
    pub keys: &'a str,
    pub compressed_candidates: &'a str,
    pub top1: &'a str,
    pub ai_suggestion: &'a str,
    pub target: &'a str,
    pub selected_rank: usize,
    pub from_partial_selection: bool,
    /// Commit origin: `"normal"` (candidate bar selection) or `"ai_tab"` (Tab accepted AI suggestion).
    pub commit_source: &'a str,
    /// True when the user explicitly accepted the AI suggestion over an incorrect top-1 candidate.
    pub ai_accepted: bool,
    /// True when `ai_suggestion` cleared the confidence threshold and was displayed as `Tab ✦`;
    /// false when it was suppressed by the threshold (shadow mismatch / missed rescue).
    pub ai_shown: bool,
    /// Fused score margin `best_fused - coarse_top1_fused` when available.
    pub ai_margin: Option<f64>,
    /// Original aborted raw keys when `commit_source` is a retype/stitched/typo-retype record.
    pub aborted_keys: Option<&'a str>,
}

pub fn append_hard_example_jsonl(app_root: &Path, entry: &HardExampleRecord<'_>) {
    let dir = app_root.join("data");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("hard_examples.jsonl");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut rec = serde_json::json!({
        "ts": ts,
        "page": anonymize_text(entry.page),
        "left": anonymize_text(entry.left),
        "right": anonymize_text(entry.right),
        "keys": entry.keys,
        "compressed_candidates": entry.compressed_candidates,
        "top1": entry.top1,
        "ai_suggestion": entry.ai_suggestion,
        "target": entry.target,
        "selected_rank": entry.selected_rank,
        "from_partial_selection": entry.from_partial_selection,
        "commit_source": entry.commit_source,
        "ai_accepted": entry.ai_accepted,
        "ai_shown": entry.ai_shown,
        "ai_margin": entry.ai_margin,
    });
    if let Some(aborted) = entry.aborted_keys {
        rec["aborted_keys"] = serde_json::Value::String(aborted.to_string());
    }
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
