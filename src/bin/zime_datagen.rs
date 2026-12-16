//! Offline Phase 3 batch dataset generator (`zime_datagen`).
//!
//! Loads real `zime-packs` dictionaries, N-gram LMs, and `zime_vocab_16k.json` via `AssetLoader`,
//! then runs `zime_core::phase3::generate_training_sample` across multiple CPU threads (lock-free
//! via `Arc<ZimeEngine>`) to emit `<PAGE>/<L>/<R>/<K>/<C>/<O>` JSONL training/distillation samples.

use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use zime_runtime::zime_core::{
    generate_sample_with_keys, generate_sample_with_tokens, generate_training_sample,
    DatagenConfig, DecodeResources, EngineConfig, InputMode, InputToken, NoiseConfig, SplitMix64,
    TrainingSample, ZimeTokenizer,
};
use zime_runtime::{load_engine_config_file, AssetLoader};

#[derive(Debug, Deserialize)]
struct InputRecord {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    sub_category: Option<String>,
    #[serde(default)]
    literal_target: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    mode: Option<InputMode>,
    #[serde(default)]
    keys: Option<String>,
    #[serde(default)]
    clean_keys: Option<String>,
    /// Optional 2D normalized `[x, y]` spatial touch coordinates on QWERTY layout.
    #[serde(default)]
    coords: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    has_noise: Option<bool>,
    #[serde(default)]
    page: String,
    #[serde(default)]
    left: String,
    #[serde(default)]
    right: String,
    target: String,
}

#[derive(Debug, Serialize)]
struct OutputRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sub_category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    literal_target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(flatten)]
    sample: TrainingSample,
}

struct CliArgs {
    packs_root: PathBuf,
    config_path: Option<PathBuf>,
    vocab_path: Option<PathBuf>,
    input_path: PathBuf,
    output_path: PathBuf,
    mode: InputMode,
    top_k: usize,
    noise_prob: f64,
    char_noise_rate: f64,
    only_hard: bool,
    include_vdyn_ids: bool,
    include_raw_candidates: bool,
    max_samples: Option<usize>,
    threads: usize,
    seed: u64,
}

fn print_usage() {
    eprintln!(
        "Usage: zime_datagen --packs-root <DIR> --input <FILE> --output <FILE> [OPTIONS]\n\
         \n\
         Options:\n\
           --packs-root <DIR>         Path to zime-packs root (contains configs/, dicts/, vocab/)\n\
           --config <FILE>            Override EngineConfig JSON path\n\
           --vocab <FILE>             Override zime_vocab_16k.json path\n\
           --input <FILE>             Input corpus (.jsonl with page/left/right/target, or plain .txt)\n\
           --output <FILE>            Output JSONL path\n\
           --mode <MODE>              mixed (default) | shuangpin | quanpin | jianpin\n\
           --top-k <N>                Top-K coarse candidates to keep (default: 50)\n\
           --noise-prob <F>           Probability a sample gets typo noise (default: 0.35)\n\
           --char-noise-rate <F>      Per-keystroke noise rate when active (default: 0.08)\n\
           --only-hard                Keep only hard examples where zime-core Top-1 misses target\n\
           --include-vdyn-ids         Write full dynamic vocab token ID list into each JSONL line\n\
           --no-raw-candidates        Omit expanded candidates array (keep compressed_candidates)\n\
           --max-samples <N>          Stop after N input records\n\
           --threads <N>              Worker threads (default: available parallelism)\n\
           --seed <U64>               Deterministic PRNG seed (default: 20261208)\n"
    );
}

fn parse_args() -> Result<CliArgs, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        std::process::exit(0);
    }

    let mut packs_root: Option<PathBuf> = None;
    let mut config_path: Option<PathBuf> = None;
    let mut vocab_path: Option<PathBuf> = None;
    let mut input_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut mode = InputMode::Mixed;
    let mut top_k = 50usize;
    let mut noise_prob = 0.35f64;
    let mut char_noise_rate = 0.08f64;
    let mut only_hard = false;
    let mut include_vdyn_ids = false;
    let mut include_raw_candidates = true;
    let mut max_samples: Option<usize> = None;
    let mut threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let mut seed = 20261208u64;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next_val = |idx: &mut usize, name: &str| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("missing value for {}", name))
        };
        match flag {
            "--packs-root" => packs_root = Some(PathBuf::from(next_val(&mut i, flag)?)),
            "--config" => config_path = Some(PathBuf::from(next_val(&mut i, flag)?)),
            "--vocab" => vocab_path = Some(PathBuf::from(next_val(&mut i, flag)?)),
            "--input" => input_path = Some(PathBuf::from(next_val(&mut i, flag)?)),
            "--output" => output_path = Some(PathBuf::from(next_val(&mut i, flag)?)),
            "--mode" => {
                let m = next_val(&mut i, flag)?;
                mode = match m.as_str() {
                    "mixed" => InputMode::Mixed,
                    "shuangpin" => InputMode::Shuangpin,
                    "quanpin" => InputMode::Quanpin,
                    "jianpin" => InputMode::Jianpin,
                    other => return Err(format!("unknown --mode '{}'", other)),
                };
            }
            "--top-k" => {
                top_k = next_val(&mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --top-k".to_string())?;
            }
            "--noise-prob" => {
                noise_prob = next_val(&mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --noise-prob".to_string())?;
            }
            "--char-noise-rate" => {
                char_noise_rate = next_val(&mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --char-noise-rate".to_string())?;
            }
            "--only-hard" => only_hard = true,
            "--include-vdyn-ids" => include_vdyn_ids = true,
            "--no-raw-candidates" => include_raw_candidates = false,
            "--max-samples" => {
                max_samples = Some(
                    next_val(&mut i, flag)?
                        .parse()
                        .map_err(|_| "invalid --max-samples".to_string())?,
                );
            }
            "--threads" => {
                threads = next_val(&mut i, flag)?
                    .parse::<usize>()
                    .map_err(|_| "invalid --threads".to_string())?
                    .max(1);
            }
            "--seed" => {
                seed = next_val(&mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --seed".to_string())?;
            }
            other => return Err(format!("unknown argument '{}'", other)),
        }
        i += 1;
    }

    Ok(CliArgs {
        packs_root: packs_root.ok_or("--packs-root is required")?,
        config_path,
        vocab_path,
        input_path: input_path.ok_or("--input is required")?,
        output_path: output_path.ok_or("--output is required")?,
        mode,
        top_k,
        noise_prob,
        char_noise_rate,
        only_hard,
        include_vdyn_ids,
        include_raw_candidates,
        max_samples,
        threads,
        seed,
    })
}

fn load_input_records(path: &Path, max_samples: Option<usize>) -> Result<Vec<InputRecord>, String> {
    let file = File::open(path)
        .map_err(|e| format!("failed to open input {}: {}", path.display(), e))?;
    let reader = BufReader::new(file);
    let mut records = Vec::new();
    let is_jsonl = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("jsonl"))
        .unwrap_or(false);

    for line in reader.lines() {
        let line = line.map_err(|e| format!("read error: {}", e))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_jsonl || trimmed.starts_with('{') {
            if let Ok(rec) = serde_json::from_str::<InputRecord>(trimmed) {
                if !rec.target.trim().is_empty() {
                    records.push(rec);
                }
            }
        } else {
            // Plain text paragraph: extract clause/phrase targets with surrounding left/right & full paragraph as <PAGE>
            extract_plain_text_records(trimmed, &mut records, max_samples);
        }
        if let Some(limit) = max_samples {
            if records.len() >= limit {
                records.truncate(limit);
                break;
            }
        }
    }
    Ok(records)
}

fn is_sentence_delim(c: char) -> bool {
    matches!(c, '。' | '！' | '？' | '；' | '.' | '!' | '?' | ';' | '\n')
}

/// Build `<PAGE>` background context by removing the sentence containing `[span_start..span_end)`
/// so `<PAGE>` never leaks the target phrase being typed verbatim.
fn build_unleaked_page(chars: &[char], span_start: usize, span_end: usize) -> String {
    let n = chars.len();
    let mut s_start = span_start;
    while s_start > 0 && !is_sentence_delim(chars[s_start - 1]) {
        s_start -= 1;
    }
    let mut s_end = span_end;
    while s_end < n && !is_sentence_delim(chars[s_end]) {
        s_end += 1;
    }
    if s_end < n && is_sentence_delim(chars[s_end]) {
        s_end += 1;
    }
    let before: String = chars[..s_start].iter().collect();
    let after: String = chars[s_end..].iter().collect();
    match (before.trim().is_empty(), after.trim().is_empty()) {
        (true, true) => String::new(),
        (false, true) => before.trim().to_string(),
        (true, false) => after.trim().to_string(),
        (false, false) => format!("{} {}", before.trim(), after.trim()),
    }
}

fn is_clause_delim(c: char) -> bool {
    matches!(
        c,
        '。' | '！' | '？' | '；' | '，' | '、' | ',' | '.' | '!' | '?' | ';' | '\n'
    )
}

fn extract_plain_text_records(
    paragraph: &str,
    out: &mut Vec<InputRecord>,
    max_samples: Option<usize>,
) {
    let chars: Vec<char> = paragraph.chars().collect();
    let n = chars.len();
    if n < 2 {
        return;
    }

    // Split paragraph into clauses and pick realistic 2..=12 char spans as typing targets
    let mut start = 0usize;
    for i in 0..=n {
        if i == n || is_clause_delim(chars[i]) {
            let clause_len = i.saturating_sub(start);
            if (2..=12).contains(&clause_len) {
                let left_start = start.saturating_sub(32);
                let right_end = (i + 32).min(n);
                let target: String = chars[start..i].iter().collect();
                let target_trimmed = target.trim();
                if target_trimmed.chars().count() >= 2 {
                    out.push(InputRecord {
                        id: None,
                        category: None,
                        sub_category: None,
                        literal_target: None,
                        notes: None,
                        mode: None,
                        keys: None,
                        clean_keys: None,
                        coords: None,
                        has_noise: None,
                        page: build_unleaked_page(&chars, start, i),
                        left: chars[left_start..start].iter().collect(),
                        right: chars[i..right_end].iter().collect(),
                        target: target_trimmed.to_string(),
                    });
                    if let Some(limit) = max_samples {
                        if out.len() >= limit {
                            return;
                        }
                    }
                }
            } else if clause_len > 12 {
                // Take up to two 4..=8 char windows inside a long clause
                for &win_start in &[start, start + clause_len / 2] {
                    let win_end = (win_start + 6).min(i);
                    if win_end - win_start >= 2 {
                        let left_start = win_start.saturating_sub(32);
                        let right_end = (win_end + 32).min(n);
                        let target: String = chars[win_start..win_end].iter().collect();
                        let target_trimmed = target.trim();
                        if target_trimmed.chars().count() >= 2 {
                            out.push(InputRecord {
                                id: None,
                                category: None,
                                sub_category: None,
                                literal_target: None,
                                notes: None,
                                mode: None,
                                keys: None,
                                clean_keys: None,
                                coords: None,
                                has_noise: None,
                                page: build_unleaked_page(&chars, win_start, win_end),
                                left: chars[left_start..win_start].iter().collect(),
                                right: chars[win_end..right_end].iter().collect(),
                                target: target_trimmed.to_string(),
                            });
                            if let Some(limit) = max_samples {
                                if out.len() >= limit {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
            start = i + 1;
        }
    }
}

#[derive(Default)]
struct RunStats {
    attempted: usize,
    generated: usize,
    written: usize,
    top1_hits: usize,
    top5_hits: usize,
    topk_hits: usize,
    noisy_count: usize,
    vdyn_total_sum: usize,
    vdyn_covered: usize,
    raw_cands_bytes: usize,
    comp_cands_bytes: usize,
}

/// Resolve `data/...` default paths seamlessly against either a flat runtime directory (`data/`)
/// or a `zime-packs` source checkout (`dicts/base/`, `ngram/`, `mappings/emoji/`).
fn adapt_config_paths_for_root(cfg: &mut EngineConfig, root: &Path) {
    let remap_one = |raw: &str, fallback_dirs: &[&str]| -> String {
        let direct = AssetLoader::resolve_path(root, raw);
        if direct.exists() {
            return raw.to_string();
        }
        if let Some(fname) = Path::new(raw).file_name().and_then(|s| s.to_str()) {
            for dir in fallback_dirs {
                let cand = root.join(dir).join(fname);
                if cand.exists() {
                    return format!("{}/{}", dir, fname);
                }
            }
        }
        raw.to_string()
    };

    for p in &mut cfg.zh_dicts {
        *p = remap_one(p, &["dicts/base", "data"]);
    }
    for p in &mut cfg.en_dicts {
        *p = remap_one(p, &["dicts/base", "data"]);
    }
    // Also attach en_wanxiang.tsv when running directly on zime-packs checkout for rich English coverage
    if root.join("dicts/base/en_wanxiang.tsv").exists()
        && !cfg.en_dicts.iter().any(|p| p.contains("en_wanxiang"))
    {
        cfg.en_dicts.push("dicts/base/en_wanxiang.tsv".to_string());
    }
    if let Some(ref mut lm) = cfg.lm_bin {
        *lm = remap_one(lm, &["ngram", "data"]);
    }
    if let Some(ref mut clm) = cfg.char_lm_bin {
        *clm = remap_one(clm, &["ngram", "data"]);
    }
    if let Some(ref mut cp) = cfg.corpus_path {
        *cp = remap_one(cp, &["ngram", "data"]);
    }
    for p in &mut cfg.emoji.dict_paths {
        *p = remap_one(p, &["mappings/emoji", "data"]);
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let t0 = Instant::now();

    let cfg_path = args
        .config_path
        .clone()
        .unwrap_or_else(|| args.packs_root.join("configs").join("default_config.json"));
    let mut engine_cfg: EngineConfig = load_engine_config_file(&cfg_path)?;
    adapt_config_paths_for_root(&mut engine_cfg, &args.packs_root);
    // Ensure beam size is at least top_k so Top-50 coarse candidates are preserved
    if engine_cfg.decoder.beam_size < args.top_k {
        engine_cfg.decoder.beam_size = args.top_k;
    }

    eprintln!(
        "[zime_datagen] Loading zime-packs assets from {} ...",
        args.packs_root.display()
    );
    let loaded = AssetLoader::load_all(engine_cfg, &args.packs_root)?;
    let (zh_w, en_w, jp_w) = loaded.engine.lexicon_stats();
    eprintln!(
        "[zime_datagen] Engine loaded in {:.2}s (zh={}, en={}, jianpin={})",
        t0.elapsed().as_secs_f64(),
        zh_w,
        en_w,
        jp_w
    );

    let vocab_path = args
        .vocab_path
        .clone()
        .unwrap_or_else(|| args.packs_root.join("vocab").join("zime_vocab_16k.json"));
    let tokenizer: Option<Arc<ZimeTokenizer>> = if vocab_path.exists() {
        let raw = fs::read_to_string(&vocab_path)
            .map_err(|e| format!("failed to read vocab {}: {}", vocab_path.display(), e))?;
        let tok = ZimeTokenizer::from_json_str(&raw)?;
        eprintln!(
            "[zime_datagen] Loaded Phase 3 tokenizer: {} (vocab_size={})",
            vocab_path.display(),
            tok.vocab_size()
        );
        Some(Arc::new(tok))
    } else {
        eprintln!(
            "[zime_datagen] Warning: vocab not found at {}, skipping V_dyn stats",
            vocab_path.display()
        );
        None
    };

    let records = load_input_records(&args.input_path, args.max_samples)?;
    eprintln!(
        "[zime_datagen] Loaded {} input records from {} (threads={}, mode={:?}, top_k={})",
        records.len(),
        args.input_path.display(),
        args.threads,
        args.mode,
        args.top_k
    );

    if let Some(parent) = args.output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {}", e))?;
        }
    }
    let out_file = File::create(&args.output_path)
        .map_err(|e| format!("failed to create {}: {}", args.output_path.display(), e))?;
    let writer = Arc::new(Mutex::new(BufWriter::with_capacity(1 << 20, out_file)));

    let dcfg = DatagenConfig {
        top_k: args.top_k,
        mode: args.mode,
        noise: NoiseConfig {
            sample_noise_prob: args.noise_prob,
            char_noise_rate: args.char_noise_rate,
            max_events_per_sample: 2,
        },
        max_single_chars_per_syllable: 12,
        include_raw_candidates: args.include_raw_candidates,
        include_dynamic_vocab_ids: args.include_vdyn_ids,
    };

    let next_idx = AtomicUsize::new(0);
    let global_stats = Mutex::new(RunStats::default());
    let gen_start = Instant::now();

    let engine = &loaded.engine;
    let dict_packs_idx = loaded.dict_packs.index();
    let emoji_mapper = &loaded.emoji_mapper;
    let records_ref = &records;
    let dcfg_ref = &dcfg;
    let tok_ref = tokenizer.as_deref();
    let only_hard = args.only_hard;
    let seed = args.seed;

    std::thread::scope(|s| {
        for tid in 0..args.threads {
            let writer = Arc::clone(&writer);
            let next_idx = &next_idx;
            let global_stats = &global_stats;
            s.spawn(move || {
                let mut local = RunStats::default();
                let mut local_lines: Vec<String> = Vec::with_capacity(64);
                let res = DecodeResources {
                    user: None,
                    context: None,
                    dict_packs: Some(dict_packs_idx),
                    emoji: Some(emoji_mapper),
                    neural: None,
                    now_ts: 0,
                };

                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= records_ref.len() {
                        break;
                    }
                    let rec = &records_ref[idx];
                    local.attempted += 1;
                    let mut rng = SplitMix64::new(
                        seed ^ ((idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                            ^ (tid as u64),
                    );
                    let sample: TrainingSample = if let Some(ref coords) = rec.coords {
                        let rec_mode = rec.mode.unwrap_or(dcfg_ref.mode);
                        let tokens: Vec<InputToken> = coords
                            .iter()
                            .map(|&[x, y]| InputToken::TouchPoint {
                                x,
                                y,
                                sigma: None,
                                timestamp_ms: None,
                            })
                            .collect();
                        let key_str = rec
                            .keys
                            .as_deref()
                            .or(rec.clean_keys.as_deref())
                            .unwrap_or("");
                        generate_sample_with_tokens(
                            engine,
                            &res,
                            tok_ref,
                            &rec.page,
                            &rec.left,
                            &rec.right,
                            &tokens,
                            key_str,
                            rec.clean_keys.as_deref(),
                            &rec.target,
                            rec_mode,
                            rec.has_noise.unwrap_or(true),
                            Vec::new(),
                            dcfg_ref,
                        )
                    } else if let Some(ref explicit_keys) = rec.keys {
                        let rec_mode = rec.mode.unwrap_or(dcfg_ref.mode);
                        let rec_noise = rec.has_noise.unwrap_or_else(|| {
                            rec.clean_keys
                                .as_deref()
                                .map(|ck| ck != explicit_keys.as_str())
                                .unwrap_or(false)
                        });
                        generate_sample_with_keys(
                            engine,
                            &res,
                            tok_ref,
                            &rec.page,
                            &rec.left,
                            &rec.right,
                            explicit_keys,
                            rec.clean_keys.as_deref(),
                            &rec.target,
                            rec_mode,
                            rec_noise,
                            Vec::new(),
                            dcfg_ref,
                        )
                    } else {
                        let mut per_rec_cfg = dcfg_ref.clone();
                        if let Some(m) = rec.mode {
                            per_rec_cfg.mode = m;
                        }
                        match generate_training_sample(
                            engine,
                            &res,
                            tok_ref,
                            &rec.page,
                            &rec.left,
                            &rec.right,
                            &rec.target,
                            &per_rec_cfg,
                            &mut rng,
                        ) {
                            Some(s) => s,
                            None => continue,
                        }
                    };

                    local.generated += 1;
                    if sample.top1_hit {
                        local.top1_hits += 1;
                    }
                    if sample.top5_hit {
                        local.top5_hits += 1;
                    }
                    if sample.top_k_hit {
                        local.topk_hits += 1;
                    }
                    if sample.has_noise {
                        local.noisy_count += 1;
                    }
                    if let Some(ref vs) = sample.vdyn_stats {
                        local.vdyn_total_sum += vs.total_tokens;
                    }
                    if sample.target_covered_by_vdyn == Some(true) {
                        local.vdyn_covered += 1;
                    }
                    let raw_len: usize = sample
                        .candidates
                        .iter()
                        .map(|c| c.len() + 5)
                        .sum();
                    local.raw_cands_bytes += raw_len;
                    local.comp_cands_bytes += sample.compressed_candidates.len();

                    if only_hard && !sample.is_hard_example {
                        continue;
                    }
                    let out_rec = OutputRecord {
                        id: rec.id.clone(),
                        category: rec.category.clone(),
                        sub_category: rec.sub_category.clone(),
                        literal_target: rec.literal_target.clone(),
                        notes: rec.notes.clone(),
                        sample,
                    };
                    if let Ok(line) = serde_json::to_string(&out_rec) {
                        local_lines.push(line);
                        local.written += 1;
                    }

                    if local_lines.len() >= 64 {
                        if let Ok(mut w) = writer.lock() {
                            for l in local_lines.drain(..) {
                                let _ = writeln!(w, "{}", l);
                            }
                        }
                    }
                }

                if !local_lines.is_empty() {
                    if let Ok(mut w) = writer.lock() {
                        for l in local_lines.drain(..) {
                            let _ = writeln!(w, "{}", l);
                        }
                    }
                }

                if let Ok(mut gs) = global_stats.lock() {
                    gs.attempted += local.attempted;
                    gs.generated += local.generated;
                    gs.written += local.written;
                    gs.top1_hits += local.top1_hits;
                    gs.top5_hits += local.top5_hits;
                    gs.topk_hits += local.topk_hits;
                    gs.noisy_count += local.noisy_count;
                    gs.vdyn_total_sum += local.vdyn_total_sum;
                    gs.vdyn_covered += local.vdyn_covered;
                    gs.raw_cands_bytes += local.raw_cands_bytes;
                    gs.comp_cands_bytes += local.comp_cands_bytes;
                }
            });
        }
    });

    if let Ok(mut w) = writer.lock() {
        let _ = w.flush();
    }

    let elapsed = gen_start.elapsed().as_secs_f64().max(1e-6);
    let st = global_stats.into_inner().unwrap();
    let gen = st.generated.max(1) as f64;
    let comp_ratio = if st.raw_cands_bytes > 0 {
        (st.comp_cands_bytes as f64 / st.raw_cands_bytes as f64) * 100.0
    } else {
        0.0
    };

    println!("=== ZIME PHASE 3 DATAGEN SUMMARY ===");
    println!("Output           : {}", args.output_path.display());
    println!(
        "Samples          : attempted={}, generated={}, written={} ({:.1} samples/s in {:.2}s)",
        st.attempted,
        st.generated,
        st.written,
        st.generated as f64 / elapsed,
        elapsed
    );
    println!(
        "Coarse Recall    : Top-1={:.2}% | Top-5={:.2}% | Top-{}={:.2}% | Hard={:.2}%",
        st.top1_hits as f64 * 100.0 / gen,
        st.top5_hits as f64 * 100.0 / gen,
        args.top_k,
        st.topk_hits as f64 * 100.0 / gen,
        (st.generated - st.top1_hits) as f64 * 100.0 / gen
    );
    println!(
        "Noisy Samples    : {} ({:.2}%)",
        st.noisy_count,
        st.noisy_count as f64 * 100.0 / gen
    );
    if st.raw_cands_bytes > 0 {
        println!(
            "Candidate <C>    : compressed to {:.1}% of raw joined bytes",
            comp_ratio
        );
    }
    if tokenizer.is_some() {
        println!(
            "Dynamic V_dyn    : avg {:.1} tokens | target coverage = {:.2}%",
            st.vdyn_total_sum as f64 / gen,
            st.vdyn_covered as f64 * 100.0 / gen
        );
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("[zime_datagen] ERROR: {}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_page_never_leaks_target_sentence() {
        let para = "第一句是背景信息。第二句包含增量编译缓存跑通，用来测试。第三句继续补充背景。";
        let mut out = Vec::new();
        extract_plain_text_records(para, &mut out, None);
        assert!(!out.is_empty());
        for r in &out {
            assert!(!r.page.contains(&r.target), "page leaked target: {}", r.page);
        }
        let rec = out
            .iter()
            .find(|r| r.target == "用来测试")
            .expect("expected target span from second sentence");
        assert!(rec.page.contains("第一句是背景信息。"));
        assert!(rec.page.contains("第三句继续补充背景。"));
    }
}
