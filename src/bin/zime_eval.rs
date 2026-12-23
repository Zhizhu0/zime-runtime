//! End-to-End ZIME Phase 3 Benchmark (`zime_eval`).
//!
//! Mirrors the real live `phase3_ai.rs` pipeline:
//! - Real `ZimeEngine` (word+char 3-gram, base dicts, spatial touch layout)
//! - Per-case simulated `UserProfile` + `UserLexiconView` (`user_dict` recall & polluted anti-hijack)
//! - True **Neural Lattice Beam Search** (`engine.decode_neural_beam_only`, NOT limited to 3-gram Top-8!)
//! - Live hybrid fusion (`3-gram Top-12 + Neural Beam + NLM prefix-shared logprob`)

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use zime_runtime::zime_core::dict_pack::{DictPackEntryConfig, DictPackIndex, DictPackManager};
use zime_runtime::zime_core::user_model::{UserLexiconView, UserProfile};
use zime_runtime::zime_core::{
    simulate_keystrokes, ByteBuffer, Candidate, ContextHint, DecodeResources, DecoderHistory,
    EngineConfig, InputMode, InputToken, NeuralDecodeCtx, NoiseConfig, SegmentDetail, SplitMix64,
    ZimeEngine, ZimeNeuralLM, ZimeTokenizer,
};
use zime_runtime::user_store::UserProfileManager;
use zime_runtime::{load_engine_config_file, AssetLoader};

#[derive(Debug, Deserialize)]
struct UserDictItem {
    word: String,
    #[serde(default = "default_count")]
    count: u32,
}

#[derive(Debug, Deserialize)]
struct HistoryStep {
    #[serde(default)]
    keys: Option<String>,
    #[serde(default)]
    mode: Option<InputMode>,
    #[serde(default)]
    left: String,
    text: String,
}

fn default_count() -> u32 {
    6
}

#[derive(Debug, Deserialize)]
struct RawCase {
    id: String,
    category: String,
    #[serde(default)]
    sub_category: String,
    #[serde(default)]
    mode: Option<InputMode>,
    #[serde(default)]
    keys: Option<String>,
    #[serde(default)]
    coords: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    user_dict: Option<Vec<UserDictItem>>,
    #[serde(default)]
    history_steps: Option<Vec<HistoryStep>>,
    #[serde(default)]
    page: String,
    #[serde(default)]
    left: String,
    #[serde(default)]
    right: String,
    target: String,
}

struct PreparedCase {
    id: String,
    category: String,
    sub_category: String,
    page: String,
    left: String,
    right: String,
    target: String,
    tokens: Vec<InputToken>,
    user_view: Option<UserLexiconView>,
    coarse_cands: Vec<Candidate>,
    base_hit: bool,
    top8_hit: bool,
}

fn build_engine(
    packs_root: &Path,
    config_override: Option<&Path>,
    with_packs: bool,
    enable_fuzzy: bool,
) -> (std::sync::Arc<ZimeEngine>, DictPackManager, bool) {
    let cfg_path = config_override
        .map(PathBuf::from)
        .unwrap_or_else(|| packs_root.join("configs").join("default_config.json"));
    let mut cfg: EngineConfig = load_engine_config_file(&cfg_path).expect("load engine config");
    let remap = |orig: &str, dirs: &[&str]| -> String {
        let p = Path::new(orig);
        if p.is_file() {
            return orig.to_string();
        }
        if let Some(fname) = p.file_name() {
            for d in dirs {
                let c = packs_root.join(d).join(fname);
                if c.is_file() {
                    return c.to_string_lossy().into_owned();
                }
            }
        }
        orig.to_string()
    };
    cfg.zh_dicts = cfg
        .zh_dicts
        .iter()
        .map(|s| remap(s, &["dicts/base", "data"]))
        .collect();
    cfg.en_dicts = cfg
        .en_dicts
        .iter()
        .map(|s| remap(s, &["dicts/base", "data"]))
        .collect();
    if let Some(ref mut lm) = cfg.lm_bin {
        *lm = remap(lm, &["ngram", "data"]);
    }
    if let Some(ref mut clm) = cfg.char_lm_bin {
        *clm = remap(clm, &["ngram", "data"]);
    }
    if let Some(ref mut cp) = cfg.corpus_path {
        *cp = remap(cp, &["ngram", "data"]);
    }
    if enable_fuzzy {
        cfg.typo.fuzzy_enabled = true;
    }
    if with_packs {
        cfg.dict_packs.enabled = true;
        let default_domain_packs = [
            "basic_common_phrases.dict.yaml",
            "cs_ai_dev.dict.yaml",
            "zh_en_mixed.dict.yaml",
            "internet_digital_acg.dict.yaml",
            "science_engineering.dict.yaml",
        ];
        for fname in default_domain_packs {
            let p = packs_root.join("dicts").join("domains").join(fname);
            if p.is_file() {
                cfg.dict_packs.packs.push(DictPackEntryConfig {
                    id: fname.trim_end_matches(".dict.yaml").to_string(),
                    path: p.to_string_lossy().into_owned(),
                    enabled: true,
                    boost: cfg.dict_packs.default_boost,
                });
            }
        }
    }
    let has_packs = cfg.dict_packs.enabled && !cfg.dict_packs.packs.is_empty();
    let loaded = AssetLoader::load_all(cfg, packs_root).expect("load ZimeEngine");
    (loaded.engine, loaded.dict_packs, has_packs)
}

fn prepare_cases(
    engine: &ZimeEngine,
    dict_packs: Option<&DictPackIndex>,
    raw_path: &Path,
    coarse_k: usize,
) -> Vec<PreparedCase> {
    let raw = fs::read_to_string(raw_path).expect("read raw jsonl");
    let mut rng = SplitMix64::new(20261216);
    let no_noise = NoiseConfig {
        sample_noise_prob: 0.0,
        char_noise_rate: 0.0,
        max_events_per_sample: 0,
    };
    let now_ts: u64 = 1_797_300_000;
    let mut out = Vec::new();

    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let rec: RawCase = serde_json::from_str(line).expect("parse RawCase");
        let resolved_keys = if let Some(k) = rec.keys.clone() {
            k
        } else {
            let mode = rec.mode.unwrap_or(InputMode::Shuangpin);
            simulate_keystrokes(engine, &rec.target, mode, &no_noise, &mut rng)
                .map(|s| s.clean_keys)
                .unwrap_or_default()
        };
        let tokens: Vec<InputToken> = if let Some(ref coords) = rec.coords {
            coords
                .iter()
                .map(|&[x, y]| InputToken::TouchPoint {
                    x,
                    y,
                    sigma: None,
                    timestamp_ms: None,
                })
                .collect()
        } else {
            InputToken::from_text(&resolved_keys)
        };

        let user_view = if let Some(ref steps) = rec.history_steps {
            let mut mgr = UserProfileManager::load(
                None,
                engine.config().user_model.half_life_hours,
                engine.lexicon(),
            );
            let mut step_ts = now_ts.saturating_sub(steps.len() as u64 * 10 + 10);
            for step in steps {
                step_ts += 10;
                let step_keys = if let Some(ref k) = step.keys {
                    k.clone()
                } else {
                    let mode = step.mode.or(rec.mode).unwrap_or(InputMode::Quanpin);
                    simulate_keystrokes(engine, &step.text, mode, &no_noise, &mut rng)
                        .map(|s| s.clean_keys)
                        .unwrap_or_default()
                };
                let step_tokens = InputToken::from_text(&step_keys);
                let step_hint = ContextHint {
                    left_context: step.left.clone(),
                    ..ContextHint::default()
                };
                let uv = mgr.view_arc();
                let res_step = DecodeResources {
                    user: Some(&uv),
                    context: None,
                    dict_packs,
                    emoji: None,
                    neural: None,
                    now_ts: step_ts,
                };
                let cands = engine.decode_tokens_with_context(&step_tokens, 64, &step_hint, &res_step);
                let segs: Vec<SegmentDetail> = if let Some(matched) =
                    cands.into_iter().find(|c| c.text == step.text)
                {
                    matched.segments
                } else {
                    let single_hist = DecoderHistory::default();
                    let sc = engine.decode_single_chars_with_history(
                        &step_tokens,
                        &step_hint,
                        &single_hist,
                        256,
                        &res_step,
                    );
                    if let Some(matched) = sc.into_iter().find(|c| c.text == step.text) {
                        matched.segments
                    } else {
                        vec![SegmentDetail {
                            raw: step_keys.clone(),
                            raw_parts: vec![step_keys.clone()],
                            text: step.text.clone(),
                            display_text: None,
                            channel: zime_runtime::zime_core::ChannelKind::Quanpin,
                            syl_ids: engine
                                .lexicon()
                                .phrase_to_syllable_paths(&step.text, 1)
                                .into_iter()
                                .next()
                                .unwrap_or_default(),
                            lm_score: 0.0,
                            char_lm_score: 0.0,
                            user_score: 0.0,
                            ctx_score: 0.0,
                            pack_score: 0.0,
                            typo_score: 0.0,
                            is_typo: false,
                            is_abbr: false,
                            lex_score: 0.0,
                            channel_score: 0.0,
                            switch_score: 0.0,
                        }]
                    }
                };
                let left_opt = if step.left.is_empty() {
                    None
                } else {
                    Some(step.left.as_str())
                };
                mgr.record_commit_segments_at_with_emoji(
                    engine, &segs, left_opt, false, None, step_ts,
                );
            }
            Some((*mgr.view_arc()).clone())
        } else {
            rec.user_dict.as_ref().map(|items| {
                let mut profile = UserProfile::default();
                for item in items {
                    let w = item.word.as_str();
                    let delta = item.count as f64;
                    profile.add_or_boost_zh_word(w, "", delta, now_ts);
                    profile.reinforce_unigram(w, delta, now_ts);
                    if !resolved_keys.is_empty() {
                        profile.record_code_pref(&resolved_keys, w, delta, now_ts);
                    }
                }
                UserLexiconView::build(profile, engine.lexicon())
            })
        };

        let hint = ContextHint {
            left_context: rec.left.clone(),
            right_context: rec.right.clone(),
            page_hotwords: Vec::new(),
            page_text: rec.page.clone(),
        };
        let res_3g = DecodeResources {
            user: user_view.as_ref(),
            context: None,
            dict_packs,
            emoji: None,
            neural: None,
            now_ts,
        };
        let coarse_cands = engine.decode_tokens_with_context(&tokens, coarse_k, &hint, &res_3g);
        let base_hit = coarse_cands
            .first()
            .map(|c| c.text == rec.target)
            .unwrap_or(false);
        let top8_hit = coarse_cands
            .iter()
            .take(8)
            .any(|c| c.text == rec.target);

        out.push(PreparedCase {
            id: rec.id,
            category: rec.category,
            sub_category: rec.sub_category,
            page: rec.page,
            left: rec.left,
            right: rec.right,
            target: rec.target,
            tokens,
            user_view,
            coarse_cands,
            base_hit,
            top8_hit,
        });
    }
    out
}

#[derive(Debug, Clone, Copy)]
struct EvalOpts {
    beam_width: usize,
    max_beam_len: usize,
    max_beam_cands: usize,
    beam_penalty: f32,
    max_coarse: usize,
    w_coarse_short: f32,
    w_coarse_long: f32,
    with_packs: bool,
    enable_fuzzy: bool,
}

impl Default for EvalOpts {
    fn default() -> Self {
        Self {
            beam_width: 4,
            max_beam_len: 14,
            max_beam_cands: 4,
            beam_penalty: 2.4,
            max_coarse: 12,
            w_coarse_short: 0.60,
            w_coarse_long: 0.35,
            with_packs: false,
            enable_fuzzy: false,
        }
    }
}

fn eval_model(
    name: &str,
    model_path: &Path,
    engine: &ZimeEngine,
    dict_packs: Option<&DictPackIndex>,
    tok: &ZimeTokenizer,
    cases: &[PreparedCase],
    opts: EvalOpts,
) {
    let bytes = fs::read(model_path).expect("read .znlm");
    let nlm = ZimeNeuralLM::from_bytes(ByteBuffer::from_vec(bytes)).expect("parse .znlm");
    let now_ts: u64 = 1_797_300_000;

    let mut total = 0usize;
    let mut base_hits = 0usize;
    let mut top8_hits = 0usize;
    let mut e2e_hits = 0usize;
    let mut pure_nlm_hits = 0usize;
    let mut beam_rescues = 0usize;
    let mut total_ms = 0.0f64;

    // cat -> (n, base, top8, e2e, beam_rescues)
    let mut by_cat: BTreeMap<String, (usize, usize, usize, usize, usize)> = BTreeMap::new();
    let mut ud_anti = (0usize, 0usize, 0usize); // (n, base, e2e)
    let mut ud_rec = (0usize, 0usize, 0usize);
    let mut rescued_examples: Vec<String> = Vec::new();

    for c in cases {
        total += 1;
        let e = by_cat.entry(c.category.clone()).or_insert((0, 0, 0, 0, 0));
        e.0 += 1;
        if c.base_hit {
            base_hits += 1;
            e.1 += 1;
        }
        if c.top8_hit {
            top8_hits += 1;
            e.2 += 1;
        }

        // Context prefill (<PAGE> tail 64 chars + <L> tail 50 chars, exact match with phase3_ai.rs)
        let page_chars: Vec<char> = c.page.chars().collect();
        let page_short: String = if page_chars.len() > 64 {
            page_chars[page_chars.len() - 64..].iter().collect()
        } else {
            c.page.clone()
        };
        let left_chars: Vec<char> = c.left.chars().collect();
        let left_short: String = if left_chars.len() > 50 {
            left_chars[left_chars.len() - 50..].iter().collect()
        } else {
            c.left.clone()
        };

        let mut ctx_ids = vec![1u32];
        if !page_short.is_empty() {
            ctx_ids.extend(tok.encode(&format!("<PAGE>{}</PAGE>", page_short), true));
        }
        ctx_ids.extend(tok.encode(&format!("<L>{}", left_short), true));
        let mut st = nlm.new_state();
        let base_h = nlm.feed_tokens(&ctx_ids, &mut st).unwrap();

        let t0 = Instant::now();
        let mut pool: Vec<(Candidate, Option<f64>)> = Vec::with_capacity(16);
        let mut seen: HashSet<String> = HashSet::with_capacity(16);
        let is_short = c.tokens.len() < 4;
        let max_coarse = if is_short { opts.max_coarse.min(8) } else { opts.max_coarse };
        for cc in c.coarse_cands.iter().take(max_coarse) {
            if !cc.text.is_empty() && seen.insert(cc.text.clone()) {
                pool.push((cc.clone(), Some(cc.score)));
            }
        }

        // True Neural Lattice Beam Search (runs on full lattice — NOT limited to 3-gram Top-8!)
        if opts.beam_width > 0 && c.tokens.len() >= 2 && c.tokens.len() <= opts.max_beam_len {
            let nctx = NeuralDecodeCtx {
                model: &nlm,
                tokenizer: tok,
                base_state: &st,
                base_h: &base_h,
                beam_width: opts.beam_width,
            };
            let hint = ContextHint {
                left_context: c.left.clone(),
                right_context: c.right.clone(),
                page_hotwords: Vec::new(),
                page_text: c.page.clone(),
            };
            let res_beam = DecodeResources {
                user: c.user_view.as_ref(),
                context: None,
                dict_packs,
                emoji: None,
                neural: Some(nctx),
                now_ts,
            };
            let beam_cands = engine.decode_neural_beam_only(&c.tokens, &hint, &res_beam);
            let mut added = 0usize;
            for bc in beam_cands {
                if added >= opts.max_beam_cands {
                    break;
                }
                if !bc.text.is_empty() && seen.insert(bc.text.clone()) {
                    pool.push((bc, None));
                    added += 1;
                }
            }
        }

        let seqs: Vec<Vec<u32>> = pool
            .iter()
            .map(|(cand, _)| tok.encode(&cand.text, false))
            .collect();
        let nlm_lps = nlm.score_sequences_shared_prefix(&st, &base_h, &seqs);
        total_ms += t0.elapsed().as_secs_f64() * 1000.0;

        if !pool.is_empty() {
            let best_pure = nlm_lps
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .map(|(i, _)| i)
                .unwrap_or(0);
            if pool[best_pure].0.text == c.target {
                pure_nlm_hits += 1;
            }

            let best_coarse = c.coarse_cands.first().map(|x| x.score).unwrap_or(0.0);
            let w_coarse: f32 = if is_short { opts.w_coarse_short } else { opts.w_coarse_long };
            let mut best_idx = 0usize;
            let mut best_score = f64::NEG_INFINITY;
            for (i, ((_, coarse_opt), &lp)) in pool.iter().zip(nlm_lps.iter()).enumerate() {
                let fused = match coarse_opt {
                    Some(cs) => {
                        let delta = (cs - best_coarse).clamp(-20.0, 0.0) as f32;
                        (lp + w_coarse * delta) as f64
                    }
                    None => (lp - opts.beam_penalty) as f64,
                };
                if fused > best_score {
                    best_score = fused;
                    best_idx = i;
                }
            }
            let win = pool[best_idx].0.text == c.target;
            if win {
                e2e_hits += 1;
                e.3 += 1;
                if !c.top8_hit {
                    beam_rescues += 1;
                    e.4 += 1;
                    if rescued_examples.len() < 8 {
                        rescued_examples.push(format!("{}({})", c.id, c.target));
                    }
                }
            }
            if c.sub_category == "user_dict_antihijack" {
                ud_anti.0 += 1;
                if c.base_hit { ud_anti.1 += 1; }
                if win { ud_anti.2 += 1; }
            } else if c.sub_category == "user_dict_recall" {
                ud_rec.0 += 1;
                if c.base_hit { ud_rec.1 += 1; }
                if win { ud_rec.2 += 1; }
            }
        }
    }

    println!("=============================================================================");
    println!(
        "{:22} | {:5.2} MB | avg {:5.1} ms | Base {:3}/{} ({:4.1}%) | Top8 {:3}/{} ({:4.1}%)",
        name,
        nlm.size_bytes() as f64 / (1024.0 * 1024.0),
        total_ms / total as f64,
        base_hits, total, 100.0 * base_hits as f64 / total as f64,
        top8_hits, total, 100.0 * top8_hits as f64 / total as f64,
    );
    println!(
        "  E2E (Beam+Rerank): {:3}/{} ({:4.1}%) [+{:.1}% vs Base] | PureNLM: {:3}/{} ({:4.1}%) | BeamRescues(>Top8): {}",
        e2e_hits, total, 100.0 * e2e_hits as f64 / total as f64,
        100.0 * (e2e_hits as f64 - base_hits as f64) / total as f64,
        pure_nlm_hits, total, 100.0 * pure_nlm_hits as f64 / total as f64,
        beam_rescues,
    );
    if !rescued_examples.is_empty() {
        println!("  Beam Rescued (>Top8): {}", rescued_examples.join(", "));
    }
    println!(
        "  UserDict Split      : Anti-Hijack base={:2}/{:2} -> e2e={:2}/{:2} | Recall base={:2}/{:2} -> e2e={:2}/{:2}",
        ud_anti.1, ud_anti.0, ud_anti.2, ud_anti.0, ud_rec.1, ud_rec.0, ud_rec.2, ud_rec.0
    );
    for (cat, (n, b, t8, e2e, br)) in &by_cat {
        println!(
            "    {:28}: base={:2}/{:2} | top8={:2}/{:2} | e2e={:2}/{:2} (beam_rescue={})",
            cat, b, n, t8, n, e2e, n, br
        );
    }
}

fn main() {
    let mut opts = EvalOpts::default();
    let mut input_override: Option<PathBuf> = None;
    let mut config_override: Option<PathBuf> = None;
    let mut pos_args: Vec<String> = Vec::new();
    for a in env::args().skip(1) {
        if let Some(v) = a.strip_prefix("--beam-width=") {
            opts.beam_width = v.parse().expect("invalid --beam-width");
        } else if let Some(v) = a.strip_prefix("--max-beam-len=") {
            opts.max_beam_len = v.parse().expect("invalid --max-beam-len");
        } else if let Some(v) = a.strip_prefix("--max-beam-cands=") {
            opts.max_beam_cands = v.parse().expect("invalid --max-beam-cands");
        } else if let Some(v) = a.strip_prefix("--beam-penalty=") {
            opts.beam_penalty = v.parse().expect("invalid --beam-penalty");
        } else if let Some(v) = a.strip_prefix("--max-coarse=") {
            opts.max_coarse = v.parse().expect("invalid --max-coarse");
        } else if let Some(v) = a.strip_prefix("--w-coarse-short=") {
            opts.w_coarse_short = v.parse().expect("invalid --w-coarse-short");
        } else if let Some(v) = a.strip_prefix("--w-coarse-long=") {
            opts.w_coarse_long = v.parse().expect("invalid --w-coarse-long");
        } else if let Some(v) = a.strip_prefix("--input=") {
            input_override = Some(PathBuf::from(v));
        } else if let Some(v) = a.strip_prefix("--config=") {
            config_override = Some(PathBuf::from(v));
        } else if a == "--with-packs" {
            opts.with_packs = true;
        } else if a == "--fuzzy" {
            opts.enable_fuzzy = true;
        } else {
            pos_args.push(a);
        }
    }
    let packs_root = PathBuf::from(
        pos_args
            .first()
            .map(String::as_str)
            .unwrap_or(r"C:\aigc\zime\zime-packs"),
    );
    let raw_path = input_override.unwrap_or_else(|| packs_root.join("eval").join("phase3_golden_raw.jsonl"));
    let vocab_path = packs_root.join("vocab").join("zime_vocab_16k.json");

    let (engine, dict_packs_mgr, has_packs) = build_engine(
        &packs_root,
        config_override.as_deref(),
        opts.with_packs,
        opts.enable_fuzzy,
    );
    let active_packs = if has_packs {
        Some(dict_packs_mgr.index())
    } else {
        None
    };
    let tok = ZimeTokenizer::from_json_str(&fs::read_to_string(&vocab_path).unwrap()).unwrap();
    let cases = prepare_cases(&engine, active_packs, &raw_path, opts.max_coarse.max(12));
    println!(
        "Prepared {} end-to-end cases (packs={}, fuzzy={}, bw={}, max_len={}, pen={:.2}, max_bc={}, max_c={}, wc={:.2}/{:.2})",
        cases.len(),
        opts.with_packs,
        opts.enable_fuzzy,
        opts.beam_width,
        opts.max_beam_len,
        opts.beam_penalty,
        opts.max_beam_cands,
        opts.max_coarse,
        opts.w_coarse_short,
        opts.w_coarse_long,
    );

    let default_models: Vec<(String, PathBuf)> = vec![
        ("14M v3 全量 INT8".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_14m_int8_v3_full.znlm")),
        ("28M v3 全量 INT8".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_28m_int8_v3_full.znlm")),
        ("14M v4 Hybrid INT8".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_14m_v4_int8.znlm")),
        ("14M v4 Hybrid Q4".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_14m_v4_q4.znlm")),
        ("28M v4 Hybrid INT8".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_28m_v4_int8.znlm")),
        ("28M v4 Hybrid Q4".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_28m_v4_q4.znlm")),
        ("14M v4.1 Hybrid INT8".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_14m_v4_1_int8.znlm")),
        ("14M v4.1 Hybrid Q4".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_14m_v4_1_q4.znlm")),
        ("28M v4.1 Hybrid INT8".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_28m_v4_1_int8.znlm")),
        ("28M v4.1 Hybrid Q4".into(), PathBuf::from(r"C:\aigc\zime\models\zime_nlm_28m_v4_1_q4.znlm")),
    ];
    let models: Vec<(String, PathBuf)> = if pos_args.len() > 1 {
        pos_args[1..]
            .iter()
            .map(|p| {
                let pb = PathBuf::from(p);
                let label = pb
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(p)
                    .to_string();
                (label, pb)
            })
            .collect()
    } else {
        default_models
    };
    for (name, path) in &models {
        eval_model(name, path, &engine, active_packs, &tok, &cases, opts);
    }
}
