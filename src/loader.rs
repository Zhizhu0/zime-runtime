use crate::logger::log_line;
use crate::mmap::open_readonly_buffer;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use zime_core::{
    stable_hash_bytes, DictPackManager, EmojiMapper, EngineConfig, Lexicon, MmapLexicon, TrigramLM,
    ZimeEngine, LEX_MAGIC_V1,
};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Filesystem metadata fingerprint `(resolved_path, Option<(byte_len, modified_nanos)>)`
/// for configured Emoji mapping files, used to detect in-place updates even when paths are unchanged.
pub type EmojiFilesStamp = Vec<(PathBuf, Option<(u64, u128)>)>;

/// Bundle of read-only core engine + loaded disk assets constructed by `AssetLoader`.
pub struct LoadedAssets {
    pub engine: Arc<ZimeEngine>,
    pub dict_packs: DictPackManager,
    pub emoji_mapper: EmojiMapper,
    pub emoji_stamp: EmojiFilesStamp,
}

/// Pure cross-platform disk asset loader & `.zlex` cache compiler.
/// Owns all filesystem reads/writes so `zime-core` remains 100% I/O-free.
pub struct AssetLoader;

impl AssetLoader {
    pub fn resolve_path(root: &Path, raw: &str) -> PathBuf {
        let pb = Path::new(raw);
        if pb.is_absolute() {
            pb.to_path_buf()
        } else {
            root.join(pb)
        }
    }

    /// Build a complete read-only `ZimeEngine`, `DictPackManager`, and `EmojiMapper` from disk.
    pub fn load_all(config: EngineConfig, root: &Path) -> Result<LoadedAssets, String> {
        let zh_paths: Vec<PathBuf> = config
            .zh_dicts
            .iter()
            .map(|p| Self::resolve_path(root, p))
            .filter(|p| p.exists())
            .collect();
        if zh_paths.is_empty() {
            return Err("未找到任何可用的中文词库文件".to_string());
        }
        let en_paths: Vec<PathBuf> = config
            .en_dicts
            .iter()
            .map(|p| Self::resolve_path(root, p))
            .filter(|p| p.exists())
            .collect();

        let lex_cache_path = root.join("data").join("lexicon.zlex");
        let lexicon = Self::load_or_build_lexicon(
            &zh_paths,
            &en_paths,
            config.jianpin_min_freq,
            &lex_cache_path,
        )?;

        let lm = Self::load_lm(&config, root)?;
        let char_lm = Self::load_char_lm(&config, root)?;

        let engine = Arc::new(ZimeEngine::new(config.clone(), lexicon, lm, char_lm));
        let dict_packs = Self::load_dict_packs(&config, root, engine.lexicon());
        let (emoji_mapper, emoji_stamp) = Self::load_emoji_mapper_with_stamp(&config, root);

        Ok(LoadedAssets {
            engine,
            dict_packs,
            emoji_mapper,
            emoji_stamp,
        })
    }

    /// Build an instant empty fallback engine (used during cold boot or when no dicts are installed).
    pub fn build_empty(config: EngineConfig) -> LoadedAssets {
        let engine = Arc::new(ZimeEngine::new(
            config,
            Lexicon::default(),
            TrigramLM::new(),
            None,
        ));
        LoadedAssets {
            engine,
            dict_packs: DictPackManager::new(),
            emoji_mapper: EmojiMapper::new(),
            emoji_stamp: Vec::new(),
        }
    }

    pub fn load_or_build_lexicon(
        zh_paths: &[PathBuf],
        en_paths: &[PathBuf],
        jianpin_min_freq: u64,
        cache_path: &Path,
    ) -> Result<Lexicon, String> {
        let fingerprint = compute_dict_fingerprint(zh_paths, jianpin_min_freq)?;
        let en_loaded = read_dict_contents(en_paths)?;
        let en_refs: Vec<(&str, bool)> = en_loaded
            .iter()
            .map(|(content, is_yaml)| (content.as_str(), *is_yaml))
            .collect();

        let try_open_mmap = |p: &Path| -> Result<MmapLexicon, String> {
            let buf = open_readonly_buffer(p)?;
            MmapLexicon::from_bytes(buf, Some(fingerprint))
        };

        let mmap_lex = match try_open_mmap(cache_path) {
            Ok(m) => Arc::new(m),
            Err(_) => {
                let tmp_path = unique_tmp_path(cache_path);
                {
                    let zh_loaded = read_dict_contents(zh_paths)?;
                    let zh_refs: Vec<(&str, bool)> = zh_loaded
                        .iter()
                        .map(|(content, is_yaml)| (content.as_str(), *is_yaml))
                        .collect();
                    let tmp_lex = Lexicon::from_dict_strs(&zh_refs, &[], jianpin_min_freq);
                    if let Some(parent) = tmp_path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = fs::create_dir_all(parent);
                        }
                    }
                    let file = File::create(&tmp_path).map_err(|e| {
                        format!("无法创建词库缓存 {}: {}", tmp_path.display(), e)
                    })?;
                    let mut w = BufWriter::with_capacity(1 << 20, file);
                    MmapLexicon::write_from_lexicon(&tmp_lex, fingerprint, &mut w)?;
                }

                if fs::rename(&tmp_path, cache_path).is_err() {
                    if try_open_mmap(cache_path).is_ok() {
                        let _ = fs::remove_file(&tmp_path);
                    } else {
                        let _ = fs::remove_file(cache_path);
                        if fs::rename(&tmp_path, cache_path).is_err() {
                            let _ = fs::remove_file(&tmp_path);
                            let zh_loaded = read_dict_contents(zh_paths)?;
                            let zh_refs: Vec<(&str, bool)> = zh_loaded
                                .iter()
                                .map(|(c, y)| (c.as_str(), *y))
                                .collect();
                            return Ok(Lexicon::from_dict_strs(
                                &zh_refs,
                                &en_refs,
                                jianpin_min_freq,
                            ));
                        }
                    }
                }

                Arc::new(try_open_mmap(cache_path)?)
            }
        };

        Ok(Lexicon::from_mmap(mmap_lex, &en_refs, jianpin_min_freq))
    }

    pub fn load_lm(config: &EngineConfig, root: &Path) -> Result<TrigramLM, String> {
        if let Some(bin_rel) = &config.lm_bin {
            let bin_path = Self::resolve_path(root, bin_rel);
            if bin_path.exists() {
                let buf = open_readonly_buffer(&bin_path)?;
                return TrigramLM::from_bytes(buf);
            }
        }
        let mut lm = TrigramLM::new();
        if let Some(corp_rel) = &config.corpus_path {
            let corp_path = Self::resolve_path(root, corp_rel);
            if corp_path.exists() {
                let content = fs::read_to_string(&corp_path)
                    .map_err(|e| format!("无法读取语料文件 {}: {}", corp_path.display(), e))?;
                lm.train_from_corpus(&content);
            }
        }
        Ok(lm)
    }

    pub fn load_char_lm(config: &EngineConfig, root: &Path) -> Result<Option<TrigramLM>, String> {
        let Some(clm_rel) = &config.char_lm_bin else {
            return Ok(None);
        };
        let clm_path = Self::resolve_path(root, clm_rel);
        if !clm_path.exists() {
            return Ok(None);
        }
        let buf = open_readonly_buffer(&clm_path)?;
        Ok(Some(TrigramLM::from_bytes(buf)?))
    }

    pub fn load_dict_packs(
        config: &EngineConfig,
        root: &Path,
        lexicon: &Lexicon,
    ) -> DictPackManager {
        let mut mgr = DictPackManager::new();
        let mut staged = false;
        for entry in &config.dict_packs.packs {
            let resolved = Self::resolve_path(root, &entry.path);
            if !resolved.exists() {
                continue;
            }
            match fs::read_to_string(&resolved) {
                Ok(content) => {
                    if let Err(err) = mgr.stage_pack_from_str(
                        entry.id.clone(),
                        &content,
                        Some(resolved.to_string_lossy().to_string()),
                        entry.enabled,
                        entry.boost,
                    ) {
                        log_line("PACK", &format!("加载词典包 '{}' 失败: {}", entry.id, err));
                    } else {
                        staged = true;
                    }
                }
                Err(err) => {
                    log_line(
                        "PACK",
                        &format!("读取词典包 '{}' ({}) 失败: {}", entry.id, resolved.display(), err),
                    );
                }
            }
        }
        if staged {
            mgr.rebuild_index(lexicon, config.dict_packs.max_boost_per_edge);
        }
        mgr
    }

    pub fn emoji_files_stamp(config: &EngineConfig, root: &Path) -> EmojiFilesStamp {
        config
            .emoji
            .dict_paths
            .iter()
            .map(|p| {
                let resolved = Self::resolve_path(root, p);
                let meta = fs::metadata(&resolved).ok().map(|m| {
                    let modified_nanos = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    (m.len(), modified_nanos)
                });
                (resolved, meta)
            })
            .collect()
    }

    pub fn load_emoji_mapper_with_stamp(
        config: &EngineConfig,
        root: &Path,
    ) -> (EmojiMapper, EmojiFilesStamp) {
        let stamp = Self::emoji_files_stamp(config, root);
        let mut mapper = EmojiMapper::new();
        let mut loaded_files = 0usize;
        for (resolved, meta) in &stamp {
            if meta.is_none() {
                continue;
            }
            match fs::read_to_string(resolved) {
                Ok(content) => {
                    mapper.load_from_str(&content);
                    loaded_files += 1;
                }
                Err(err) => {
                    log_line(
                        "EMOJI",
                        &format!("读取 Emoji 映射表 '{}' 失败: {}", resolved.display(), err),
                    );
                }
            }
        }
        if loaded_files > 0 || !config.emoji.dict_paths.is_empty() {
            log_line(
                "EMOJI",
                &format!(
                    "Loaded {} emoji mapping keys from {}/{} file(s)",
                    mapper.len(),
                    loaded_files,
                    config.emoji.dict_paths.len()
                ),
            );
        }
        (mapper, stamp)
    }

    pub fn load_emoji_mapper(config: &EngineConfig, root: &Path) -> EmojiMapper {
        Self::load_emoji_mapper_with_stamp(config, root).0
    }
}

fn read_dict_contents(paths: &[PathBuf]) -> Result<Vec<(String, bool)>, String> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("无法读取词库 {}: {}", path.display(), e))?;
        let is_yaml = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.ends_with(".yaml") || n.ends_with(".yml"))
            .unwrap_or(false);
        out.push((content, is_yaml));
    }
    Ok(out)
}

fn compute_dict_fingerprint(zh_paths: &[PathBuf], jianpin_min_freq: u64) -> Result<u64, String> {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(LEX_MAGIC_V1);
    buf.extend_from_slice(b"NPv2");
    buf.extend_from_slice(&jianpin_min_freq.to_le_bytes());
    buf.extend_from_slice(&(zh_paths.len() as u64).to_le_bytes());
    for path in zh_paths {
        let meta = fs::metadata(path)
            .map_err(|e| format!("无法读取词库元数据 {}: {}", path.display(), e))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        buf.extend_from_slice(name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&meta.len().to_le_bytes());
        if let Ok(mtime) = meta.modified() {
            if let Ok(dur) = mtime.duration_since(UNIX_EPOCH) {
                buf.extend_from_slice(&dur.as_secs().to_le_bytes());
                buf.extend_from_slice(&dur.subsec_nanos().to_le_bytes());
            }
        }
    }
    Ok(stable_hash_bytes(&buf))
}

fn unique_tmp_path(base: &Path) -> PathBuf {
    let pid = std::process::id();
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = base
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("lexicon.zlex");
    base.with_file_name(format!("{}.{}.{}.tmp", file_name, pid, seq))
}
