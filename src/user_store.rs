use crate::logger::current_unix_ts;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use zime_core::context::is_cjk_char;
use zime_core::pinyin::id_to_syllable;
use zime_core::{
    is_valid_ascii_completion, ChannelKind, DecayedCount, EmojiMapper, Lexicon, SegmentDetail,
    UserEnWord, UserLexiconView, UserPhraseAtom, UserProfile, ZimeEngine,
};

/// Storage mode of the active user profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserProfileMode {
    /// Bound to a specific JSON file on disk; commits persist to this file on save.
    File(PathBuf),
    /// Ephemeral in-memory only mode (no profile file bound); learns only in memory
    /// during the current session and never writes to disk.
    InMemory,
}

/// Coalescing background saver so serializing and writing multi-megabyte `user_profile.json`
/// never blocks the typing/IPC thread on `Enter`, `Space`, `focus_out`, or `focus_in`.
#[derive(Clone)]
struct AsyncProfileSaver {
    state: Arc<(Mutex<SaverState>, Condvar)>,
}

#[derive(Default)]
struct SaverState {
    pending: Option<(Arc<UserLexiconView>, PathBuf)>,
    stop: bool,
    started: bool,
}

impl AsyncProfileSaver {
    fn new() -> Self {
        Self {
            state: Arc::new((Mutex::new(SaverState::default()), Condvar::new())),
        }
    }

    fn ensure_started(&self) {
        let mut st = self.state.0.lock().unwrap();
        if st.started {
            return;
        }
        st.started = true;
        let state = Arc::clone(&self.state);
        thread::Builder::new()
            .name("zime-profile-saver".to_string())
            .spawn(move || loop {
                let job = {
                    let mut guard = state.0.lock().unwrap();
                    while guard.pending.is_none() && !guard.stop {
                        guard = state.1.wait(guard).unwrap();
                    }
                    if let Some(j) = guard.pending.take() {
                        j
                    } else {
                        break;
                    }
                };
                let (view, path) = job;
                let _ = UserProfileManager::save_profile_file_compact(&view.profile, &path);
            })
            .ok();
    }

    fn enqueue(&self, view: Arc<UserLexiconView>, path: PathBuf) {
        self.ensure_started();
        let mut st = self.state.0.lock().unwrap();
        st.pending = Some((view, path));
        self.state.1.notify_one();
    }
}

impl Drop for AsyncProfileSaver {
    fn drop(&mut self) {
        if Arc::strong_count(&self.state) == 1 {
            let mut st = self.state.0.lock().unwrap();
            st.stop = true;
            self.state.1.notify_all();
        }
    }
}

/// Immutable confirmed baseline captured once when the first speculative commit enters memory.
/// Enables O(1) rollback on `Backspace` and guarantees unconfirmed commits never persist to disk.
struct ConfirmedCheckpoint {
    view: Arc<UserLexiconView>,
    last_single_commit: Option<(String, Vec<u16>, u64)>,
    last_custom_prefix: Option<(String, String, Vec<UserPhraseAtom>, u64)>,
    recent_committed: Vec<(String, u64)>,
}

/// Cross-platform owner of the mutable `UserProfile`, personalized learning state, disk
/// persistence, and compiled immutable `Arc<UserLexiconView>` snapshots handed to `zime-core`.
pub struct UserProfileManager {
    profile: UserProfile,
    profile_path: Option<PathBuf>,
    view: Arc<UserLexiconView>,
    checkpoint: Option<ConfirmedCheckpoint>,
    clock_offset_secs: i64,
    last_single_commit: Option<(String, Vec<u16>, u64)>,
    last_custom_prefix: Option<(String, String, Vec<UserPhraseAtom>, u64)>,
    recent_committed: Vec<(String, u64)>,
    commits_since_save: usize,
    last_saved_vocab_count: usize,
    saver: AsyncProfileSaver,
}

impl UserProfileManager {
    /// Load a user profile from disk (or initialize an in-memory profile if `profile_path` is `None`),
    /// then compile the initial read-only `UserLexiconView`.
    pub fn load(
        profile_path: Option<PathBuf>,
        half_life_hours: f64,
        base_lexicon: &Lexicon,
    ) -> Self {
        let mut profile = match &profile_path {
            Some(path) if path.exists() => Self::load_profile_file(path).unwrap_or_default(),
            _ => UserProfile::default(),
        };
        profile.half_life_hours = half_life_hours;
        // Drop any legacy coordinate-poisoned code_prefs keys (`@(0.72,0.77)...`) from earlier touchscreen builds.
        profile.code_prefs.retain(|k, _| !k.contains("@("));
        // Keep `user_profile.json` lean by pruning heavily decayed stale n-grams and zero-commit residues on startup.
        let has_dead_entries = profile.zh_words.iter().any(|w| w.count.commits == 0)
            || profile.en_words.iter().any(|w| w.count.commits == 0)
            || profile.unigrams.values().any(|c| c.commits == 0)
            || profile.code_prefs.values().any(|c| c.commits == 0);
        if has_dead_entries
            || profile.unigrams.len() + profile.bigrams.len() + profile.trigrams.len() > 20_000
        {
            profile.prune_stale(current_unix_ts(), 0.25);
        }
        let last_saved_vocab_count =
            profile.zh_words.len() + profile.en_words.len() + profile.custom_phrases.len();
        let view = Arc::new(UserLexiconView::build(profile.clone(), base_lexicon));
        Self {
            profile,
            profile_path,
            view,
            checkpoint: None,
            clock_offset_secs: 0,
            last_single_commit: None,
            last_custom_prefix: None,
            recent_committed: Vec::new(),
            commits_since_save: 0,
            last_saved_vocab_count,
            saver: AsyncProfileSaver::new(),
        }
    }

    pub fn load_profile_file(path: &Path) -> Result<UserProfile, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("无法读取用户画像 {}: {}", path.display(), e))?;
        UserProfile::from_json_str(&text)
            .map_err(|e| format!("解析用户画像 {} 失败: {}", path.display(), e))
    }

    pub fn save_profile_file(profile: &UserProfile, path: &Path) -> Result<(), String> {
        Self::save_profile_file_compact(profile, path)
    }

    pub fn save_profile_file_compact(profile: &UserProfile, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let bytes = serde_json::to_vec(profile)
            .map_err(|e| format!("序列化用户画像失败: {}", e))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, bytes)
            .map_err(|e| format!("写入临时用户画像 {} 失败: {}", tmp_path.display(), e))?;
        if fs::rename(&tmp_path, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path)
                .map_err(|e| format!("替换用户画像 {} 失败: {}", path.display(), e))?;
        }
        Ok(())
    }

    #[inline]
    pub fn profile(&self) -> &UserProfile {
        &self.profile
    }

    #[inline]
    pub fn profile_mut(&mut self) -> &mut UserProfile {
        &mut self.profile
    }

    #[inline]
    pub fn view(&self) -> &UserLexiconView {
        &self.view
    }

    #[inline]
    pub fn view_arc(&self) -> Arc<UserLexiconView> {
        Arc::clone(&self.view)
    }

    #[inline]
    pub fn mode(&self) -> UserProfileMode {
        match &self.profile_path {
            Some(p) => UserProfileMode::File(p.clone()),
            None => UserProfileMode::InMemory,
        }
    }

    #[inline]
    pub fn path(&self) -> Option<&Path> {
        self.profile_path.as_deref()
    }

    #[inline]
    pub fn is_in_memory(&self) -> bool {
        self.profile_path.is_none()
    }

    #[inline]
    pub fn effective_now_ts(&self) -> u64 {
        let base = current_unix_ts() as i64;
        (base + self.clock_offset_secs).max(0) as u64
    }

    pub fn advance_virtual_clock_days(&mut self, days: f64) {
        self.clock_offset_secs += (days * 86400.0).round() as i64;
    }

    pub fn reset_virtual_clock(&mut self) {
        self.clock_offset_secs = 0;
    }

    pub fn clear_recent_context(&mut self) {
        self.recent_committed.clear();
        self.last_single_commit = None;
        self.last_custom_prefix = None;
    }

    pub fn rebuild_view(&mut self, base_lexicon: &Lexicon) {
        self.view = Arc::new(UserLexiconView::build(self.profile.clone(), base_lexicon));
    }

    pub fn set_half_life_hours(&mut self, hours: f64, base_lexicon: &Lexicon) {
        self.checkpoint = None;
        self.profile.half_life_hours = hours.max(0.01);
        self.rebuild_view(base_lexicon);
    }

    /// Capture the current confirmed state as a checkpoint if one is not already active (O(1) `Arc::clone`).
    pub fn begin_or_keep_checkpoint(&mut self) {
        if self.checkpoint.is_none() {
            self.checkpoint = Some(ConfirmedCheckpoint {
                view: Arc::clone(&self.view),
                last_single_commit: self.last_single_commit.clone(),
                last_custom_prefix: self.last_custom_prefix.clone(),
                recent_committed: self.recent_committed.clone(),
            });
        }
    }

    /// True when speculative in-memory commits are layered on top of an active confirmed checkpoint.
    #[inline]
    pub fn has_checkpoint(&self) -> bool {
        self.checkpoint.is_some()
    }

    /// Restore mutable learning state back to the confirmed checkpoint while keeping the checkpoint
    /// active (used before replaying surviving pending commits after a partial `Backspace` or batch confirmation).
    pub fn restore_checkpoint_keep(&mut self) {
        if let Some(cp) = &self.checkpoint {
            self.profile = cp.view.profile.clone();
            self.view = Arc::clone(&cp.view);
            self.last_single_commit = cp.last_single_commit.clone();
            self.last_custom_prefix = cp.last_custom_prefix.clone();
            self.recent_committed = cp.recent_committed.clone();
        }
    }

    /// Discard speculative in-memory commits and revert to the confirmed baseline (O(1) view restore).
    pub fn discard_checkpoint(&mut self) {
        if let Some(cp) = self.checkpoint.take() {
            self.profile = cp.view.profile.clone();
            self.view = cp.view;
            self.last_single_commit = cp.last_single_commit;
            self.last_custom_prefix = cp.last_custom_prefix;
            self.recent_committed = cp.recent_committed;
        }
    }

    /// Promote the current live in-memory state as the new confirmed baseline (zero rebuild/copy).
    pub fn promote_checkpoint(&mut self) {
        self.checkpoint = None;
    }

    pub fn save_if_persistent(&mut self) -> Result<Option<PathBuf>, String> {
        let Some(path) = &self.profile_path else {
            return Ok(None);
        };
        // Never persist unconfirmed speculative commits sitting above an active checkpoint.
        let target_profile = match &self.checkpoint {
            Some(cp) => &cp.view.profile,
            None => &self.profile,
        };
        Self::save_profile_file(target_profile, path)?;
        if self.checkpoint.is_none() {
            self.commits_since_save = 0;
            self.last_saved_vocab_count = target_profile.zh_words.len()
                + target_profile.en_words.len()
                + target_profile.custom_phrases.len();
        }
        Ok(Some(path.clone()))
    }

    /// Schedule a non-blocking coalesced background save using the confirmed immutable `Arc<UserLexiconView>`.
    pub fn schedule_background_save(&mut self) {
        let Some(path) = &self.profile_path else {
            return;
        };
        let target_view = match &self.checkpoint {
            Some(cp) => Arc::clone(&cp.view),
            None => Arc::clone(&self.view),
        };
        self.saver.enqueue(Arc::clone(&target_view), path.clone());
        if self.checkpoint.is_none() {
            self.commits_since_save = 0;
            self.last_saved_vocab_count = target_view.profile.zh_words.len()
                + target_view.profile.en_words.len()
                + target_view.profile.custom_phrases.len();
        }
    }

    pub fn bump_dirty_count(&mut self, n: usize) {
        self.commits_since_save += n;
    }

    pub fn autosave_if_due(&mut self) {
        self.commits_since_save += 1;
        let cur_vocab =
            self.profile.zh_words.len() + self.profile.en_words.len() + self.profile.custom_phrases.len();
        if self.commits_since_save >= 8 || cur_vocab != self.last_saved_vocab_count {
            self.schedule_background_save();
        }
    }

    pub fn flush_if_dirty(&mut self) {
        if self.commits_since_save > 0 {
            self.schedule_background_save();
        }
    }

    pub fn switch_profile(
        &mut self,
        path: PathBuf,
        half_life_hours: f64,
        save_previous: bool,
        base_lexicon: &Lexicon,
    ) -> Result<PathBuf, String> {
        if save_previous {
            let _ = self.save_if_persistent();
        }
        let mut next = if path.exists() {
            Self::load_profile_file(&path)?
        } else {
            UserProfile::default()
        };
        next.half_life_hours = half_life_hours;
        self.profile = next;
        self.profile_path = Some(path.clone());
        self.checkpoint = None;
        self.last_single_commit = None;
        self.last_custom_prefix = None;
        self.recent_committed.clear();
        self.commits_since_save = 0;
        self.last_saved_vocab_count = self.profile.zh_words.len() + self.profile.en_words.len();
        self.rebuild_view(base_lexicon);
        Ok(path)
    }

    pub fn use_in_memory(
        &mut self,
        half_life_hours: f64,
        save_previous: bool,
        base_lexicon: &Lexicon,
    ) -> Result<(), String> {
        if save_previous {
            let _ = self.save_if_persistent();
        }
        self.profile = UserProfile {
            half_life_hours,
            ..UserProfile::default()
        };
        self.profile_path = None;
        self.checkpoint = None;
        self.last_single_commit = None;
        self.last_custom_prefix = None;
        self.recent_committed.clear();
        self.commits_since_save = 0;
        self.last_saved_vocab_count = 0;
        self.rebuild_view(base_lexicon);
        Ok(())
    }

    pub fn reset(&mut self, base_lexicon: &Lexicon) {
        let hl = self.profile.half_life_hours;
        self.profile = UserProfile {
            half_life_hours: hl,
            ..UserProfile::default()
        };
        self.checkpoint = None;
        self.last_single_commit = None;
        self.last_custom_prefix = None;
        self.recent_committed.clear();
        self.commits_since_save = 0;
        self.last_saved_vocab_count = 0;
        self.rebuild_view(base_lexicon);
        let _ = self.save_if_persistent();
    }

    pub fn add_zh_word(
        &mut self,
        word: &str,
        pinyin: &str,
        base_lexicon: &Lexicon,
    ) -> Result<(), String> {
        let ts = self.effective_now_ts();
        self.add_zh_word_at(word, pinyin, ts, base_lexicon)
    }

    pub fn add_zh_word_at(
        &mut self,
        word: &str,
        pinyin: &str,
        now_ts: u64,
        base_lexicon: &Lexicon,
    ) -> Result<(), String> {
        let mut valid_count = 0usize;
        for raw_syl in pinyin.split_whitespace() {
            let norm = zime_core::pinyin::normalize_syllable(raw_syl);
            if zime_core::pinyin::syllable_to_id(&norm).is_none() {
                return Err(format!("拼音 '{}' 包含无法识别的音节", pinyin));
            }
            valid_count += 1;
        }
        if valid_count == 0 {
            return Err("拼音不能为空".to_string());
        }
        self.profile.add_or_boost_zh_word(word, pinyin, 2.0, now_ts);
        self.rebuild_view(base_lexicon);
        Ok(())
    }

    pub fn add_en_word(&mut self, word: &str, base_lexicon: &Lexicon) {
        let ts = self.effective_now_ts();
        self.add_en_word_at(word, ts, base_lexicon);
    }

    pub fn add_en_word_at(&mut self, word: &str, now_ts: u64, base_lexicon: &Lexicon) {
        self.profile.add_or_boost_en_word(word, 2.0, now_ts);
        self.rebuild_view(base_lexicon);
    }

    /// Record committed segments (always canonical Simplified for Chinese) into `UserProfile`,
    /// executing all personalized 1/2/3-gram, `code_prefs`, OOV auto-phrase, compound ASCII,
    /// partial-selection stitching, and consecutive single-char learning, then refreshing the
    /// read-only `UserLexiconView`.
    pub fn record_commit_segments(
        &mut self,
        engine: &ZimeEngine,
        segments: &[SegmentDetail],
        left_context: Option<&str>,
        from_partial_selection: bool,
    ) {
        let now_ts = self.effective_now_ts();
        self.record_commit_segments_at_with_emoji(
            engine,
            segments,
            left_context,
            from_partial_selection,
            None,
            now_ts,
        );
    }

    pub fn record_commit_segments_with_emoji(
        &mut self,
        engine: &ZimeEngine,
        segments: &[SegmentDetail],
        left_context: Option<&str>,
        from_partial_selection: bool,
        emoji: Option<&EmojiMapper>,
    ) {
        let now_ts = self.effective_now_ts();
        self.record_commit_segments_at_with_emoji(
            engine,
            segments,
            left_context,
            from_partial_selection,
            emoji,
            now_ts,
        );
    }

    /// Demote a rejected top-1 candidate (e.g. an accidentally committed OOV phrase in `zh_words`
    /// or stale `code_prefs`) when the user explicitly selects a different candidate for `raw_code`.
    pub fn demote_rejected_top1(
        &mut self,
        engine: &ZimeEngine,
        raw_code: &str,
        rejected_word: &str,
    ) {
        let now_ts = self.effective_now_ts();
        let norm_code = normalize_raw_code_for_pref(raw_code, engine.layout());
        if self
            .profile
            .demote_rejected_top1(&norm_code, rejected_word, now_ts)
        {
            self.rebuild_view(engine.lexicon());
        }
    }

    pub fn record_commit_segments_at(
        &mut self,
        engine: &ZimeEngine,
        segments: &[SegmentDetail],
        left_context: Option<&str>,
        from_partial_selection: bool,
        now_ts: u64,
    ) {
        self.record_commit_segments_at_with_emoji(
            engine,
            segments,
            left_context,
            from_partial_selection,
            None,
            now_ts,
        );
    }

    /// Record a commit batch while rebuilding `UserLexiconView` and scheduling async save **at most once**.
    pub fn record_commit_segments_at_with_emoji(
        &mut self,
        engine: &ZimeEngine,
        segments: &[SegmentDetail],
        left_context: Option<&str>,
        from_partial_selection: bool,
        emoji: Option<&EmojiMapper>,
        now_ts: u64,
    ) {
        self.record_commit_segments_inner(
            engine,
            segments,
            left_context,
            from_partial_selection,
            emoji,
            now_ts,
            true,
        );
    }

    /// Mutate `profile` without rebuilding `UserLexiconView` yet (pair with a single trailing
    /// `rebuild_view` when flushing a batch of pending commits).
    pub fn record_commit_segments_deferred_rebuild(
        &mut self,
        engine: &ZimeEngine,
        segments: &[SegmentDetail],
        left_context: Option<&str>,
        from_partial_selection: bool,
        emoji: Option<&EmojiMapper>,
        now_ts: u64,
    ) {
        self.record_commit_segments_inner(
            engine,
            segments,
            left_context,
            from_partial_selection,
            emoji,
            now_ts,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn record_commit_segments_inner(
        &mut self,
        engine: &ZimeEngine,
        segments: &[SegmentDetail],
        left_context: Option<&str>,
        from_partial_selection: bool,
        emoji: Option<&EmojiMapper>,
        now_ts: u64,
        do_rebuild: bool,
    ) {
        let lexicon = engine.lexicon();
        let tokens: Vec<String> = segments
            .iter()
            .map(|s| {
                if s.channel == ChannelKind::English {
                    s.text.to_ascii_lowercase()
                } else {
                    s.text.clone()
                }
            })
            .collect();

        let eff_left = left_context.filter(|s| !s.trim().is_empty());
        let (prev2, prev1) = if let Some(left_str) = eff_left {
            let hist = engine.build_left_history(left_str);
            (hist.prev2_word, hist.prev1_word)
        } else {
            self.recent_committed
                .retain(|(_, ts)| now_ts.saturating_sub(*ts) <= 30 && *ts <= now_ts);
            match self.recent_committed.len() {
                0 => ("<s>".to_string(), "<s>".to_string()),
                1 => ("<s>".to_string(), self.recent_committed[0].0.clone()),
                len => (
                    self.recent_committed[len - 2].0.clone(),
                    self.recent_committed[len - 1].0.clone(),
                ),
            }
        };

        self.profile
            .record_commit_tokens_with_history(&prev2, &prev1, &tokens, now_ts);

        for (seg, tok) in segments.iter().zip(tokens.iter()) {
            if !matches!(seg.channel, ChannelKind::Symbol | ChannelKind::Raw)
                && !seg.is_typo
            {
                let norm_raw = normalize_raw_code_for_pref(&seg.raw, engine.layout());
                if norm_raw.len() >= 2 {
                    self.profile.record_code_pref(&norm_raw, tok, 1.0, now_ts);
                }
            }
            if seg.channel == ChannelKind::English {
                self.profile.reinforce_existing_en_word(&seg.text, 1.0, now_ts);
            } else if matches!(
                seg.channel,
                ChannelKind::Shuangpin | ChannelKind::Quanpin | ChannelKind::Jianpin
            ) {
                self.profile.reinforce_existing_zh_word(&seg.text, 1.0, now_ts);
            }
            self.profile
                .reinforce_existing_custom_phrase(&seg.text, 1.0, now_ts);
        }

        for t in &tokens {
            self.recent_committed.push((t.clone(), now_ts));
        }
        if self.recent_committed.len() > 2 {
            let drop_n = self.recent_committed.len() - 2;
            self.recent_committed.drain(0..drop_n);
        }

        let is_zh_pinyin_seg = |s: &SegmentDetail| -> bool {
            matches!(s.channel, ChannelKind::Shuangpin | ChannelKind::Quanpin)
                && !s.syl_ids.is_empty()
                && s.text.chars().count() == s.syl_ids.len()
        };

        // 0. Auto-learn OOV Chinese segments committed from ContextIndex or DictPackIndex
        for seg in segments {
            if is_zh_pinyin_seg(seg)
                && (seg.ctx_score > 0.0 || seg.pack_score > 0.0)
                && !seg.is_typo
                && (2..=6).contains(&seg.text.chars().count())
                && !lexicon.contains_base_zh_word(&seg.text)
            {
                self.learn_auto_phrase_at(engine, &seg.text, &seg.syl_ids, now_ts, true);
            } else if seg.ctx_score > 0.0
                && !seg.is_typo
                && contains_custom_symbol(&seg.text)
            {
                // Auto-learn context-aware symbol/emoji phrases committed by the user (e.g. `斗⬆️`, `big🥚`)
                if let Some(atoms) =
                    compile_custom_phrase_atoms_from_surface(&seg.text, lexicon, emoji)
                {
                    self.profile
                        .add_or_boost_custom_phrase(&seg.text, atoms, 2.0, now_ts);
                    let norm_raw = normalize_raw_code_for_pref(&seg.raw, engine.layout());
                    if norm_raw.len() >= 2 {
                        self.profile
                            .record_code_pref(&norm_raw, &seg.text, 1.5, now_ts);
                    }
                }
            }
        }

        // 0.5. Auto-learn contiguous 2..=4 char context-boosted Chinese runs & repeated-char utterances
        {
            let mut idx = 0;
            while idx < segments.len() {
                if !is_zh_pinyin_seg(&segments[idx]) {
                    idx += 1;
                    continue;
                }
                let start = idx;
                while idx < segments.len() && is_zh_pinyin_seg(&segments[idx]) {
                    idx += 1;
                }
                let run = &segments[start..idx];
                if run.len() >= 2 {
                    let total_chars: usize = run.iter().map(|s| s.text.chars().count()).sum();
                    if (2..=4).contains(&total_chars) {
                        // Require EVERY segment in a multi-segment run to carry strong context
                        // backing (>= 2.0) before auto-promoting the concatenated run into permanent
                        // `zh_words`; otherwise a single ubiquitous screen char/word (`不`/`的`/`数据`)
                        // poisons accidental splits (`你不觉的`/`加数据`/`早一个`/`不充`) into `zh_words`.
                        let all_strong_ctx = run.iter().all(|s| s.ctx_score >= 2.0);
                        let word: String = run.iter().map(|s| s.text.as_str()).collect();
                        let mut chars_it = word.chars();
                        let all_same_char = chars_it
                            .next()
                            .map(|first| chars_it.all(|c| c == first))
                            .unwrap_or(false);
                        let is_whole_commit = start == 0 && idx == segments.len();
                        let should_learn = (all_strong_ctx && !lexicon.contains_base_zh_word(&word))
                            || (is_whole_commit && all_same_char && total_chars >= 3);
                        if should_learn {
                            let syls: Vec<u16> = run
                                .iter()
                                .flat_map(|s| s.syl_ids.iter().copied())
                                .collect();
                            self.learn_auto_phrase_at(engine, &word, &syls, now_ts, all_strong_ctx);
                            let raw_all: String = run.iter().map(|s| s.raw.as_str()).collect();
                            let norm_all = normalize_raw_code_for_pref(&raw_all, engine.layout());
                            if norm_all.len() >= 2 {
                                self.profile.record_code_pref(&norm_all, &word, 1.5, now_ts);
                            }
                        }
                    }
                }
            }
        }

        // 0.75. Auto-learn frequent ASCII / code-compound runs
        {
            let is_ascii_compound_seg = |s: &SegmentDetail| -> bool {
                if s.is_typo || s.text.is_empty() || !s.text.is_ascii() {
                    return false;
                }
                match s.channel {
                    ChannelKind::English | ChannelKind::Raw => s.text.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/')
                    }),
                    ChannelKind::Number => s.text.bytes().all(|b| b.is_ascii_digit()),
                    ChannelKind::Symbol => matches!(s.text.as_str(), "-" | "_" | "." | "/"),
                    _ => false,
                }
            };

            let mut idx = 0;
            while idx < segments.len() {
                if !is_ascii_compound_seg(&segments[idx]) {
                    idx += 1;
                    continue;
                }
                let start = idx;
                while idx < segments.len() && is_ascii_compound_seg(&segments[idx]) {
                    idx += 1;
                }
                let run = &segments[start..idx];
                let compound: String = run.iter().map(|s| s.text.as_str()).collect();
                if !is_valid_ascii_completion(&compound) || !is_valid_auto_en_word(&compound) {
                    continue;
                }
                let has_digit_or_sep = compound
                    .bytes()
                    .any(|b| b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.' | b'/'));
                let has_raw = run.iter().any(|s| s.channel == ChannelKind::Raw);
                let compound_lower = compound.to_ascii_lowercase();
                let is_oov_en = !lexicon.en_words.contains_key(&compound_lower)
                    && !self.view.en_words.contains_key(&compound_lower);
                if run.len() >= 2 {
                    if has_digit_or_sep || has_raw || is_oov_en {
                        self.profile.add_or_boost_en_word(&compound, 1.0, now_ts);
                        let raw_all: String = run.iter().map(|s| s.raw.as_str()).collect();
                        if (2..=24).contains(&raw_all.len()) {
                            self.profile.record_code_pref(
                                &raw_all,
                                &compound_lower,
                                1.2,
                                now_ts,
                            );
                        }
                    }
                } else if run[0].channel == ChannelKind::English
                    && (has_digit_or_sep || is_oov_en)
                    && !self
                        .profile
                        .en_words
                        .iter()
                        .any(|w| w.word.eq_ignore_ascii_case(&compound))
                {
                    self.profile.en_words.push(UserEnWord {
                        word: compound,
                        count: DecayedCount::new(1.0, now_ts),
                    });
                }
            }
        }

        // 1. Auto-learn compound phrases stitched via partial selection
        if from_partial_selection {
            // 1a. User-composed phrase containing an emoji or non-sentence symbol
            //     (e.g. `big` + `🥚` -> `big🥚`, `斗` + `⬆️` -> `斗⬆️`, `斗` + `→` -> `斗→`).
            if (2..=8).contains(&segments.len())
                && segments.iter().all(|s| !s.is_typo && !s.raw.is_empty())
                && segments
                    .iter()
                    .any(|s| s.channel == ChannelKind::Symbol && contains_custom_symbol(&s.text))
            {
                let mut atoms: Vec<UserPhraseAtom> = Vec::new();
                let mut valid = true;
                for s in segments {
                    match s.channel {
                        ChannelKind::Shuangpin | ChannelKind::Quanpin if !s.syl_ids.is_empty() => {
                            for &sid in &s.syl_ids {
                                atoms.push(UserPhraseAtom::Pinyin(sid));
                            }
                        }
                        ChannelKind::Symbol => {
                            if !s.syl_ids.is_empty() {
                                // Emoji injected by EmojiMapper: preserve its pinyin syllables
                                // so `big🥚` / `斗⬆️` works in both Shuangpin and Quanpin!
                                for &sid in &s.syl_ids {
                                    atoms.push(UserPhraseAtom::Pinyin(sid));
                                }
                            } else if s.raw.is_ascii() {
                                atoms.push(UserPhraseAtom::Literal(s.raw.to_ascii_lowercase()));
                            } else {
                                valid = false;
                                break;
                            }
                        }
                        ChannelKind::English | ChannelKind::Raw if s.raw.is_ascii() => {
                            atoms.push(UserPhraseAtom::Literal(s.raw.to_ascii_lowercase()));
                        }
                        ChannelKind::Number => {
                            for ch in s.text.chars() {
                                if ch.is_ascii_digit() {
                                    atoms.push(UserPhraseAtom::Digit(ch));
                                } else {
                                    valid = false;
                                    break;
                                }
                            }
                        }
                        _ => {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid && (2..=16).contains(&atoms.len()) {
                    let surface: String = segments.iter().map(|s| s.text.as_str()).collect();
                    let raw_all: String = segments.iter().map(|s| s.raw.as_str()).collect();
                    let norm_all = normalize_raw_code_for_pref(&raw_all, engine.layout());
                    self.profile
                        .add_or_boost_custom_phrase(&surface, atoms, 2.0, now_ts);
                    if norm_all.len() >= 2 {
                        self.profile.record_code_pref(&norm_all, &surface, 2.0, now_ts);
                    }
                }
            }

            let mut idx = 0;
            while idx < segments.len() {
                if !is_zh_pinyin_seg(&segments[idx]) {
                    idx += 1;
                    continue;
                }
                let start = idx;
                while idx < segments.len() && is_zh_pinyin_seg(&segments[idx]) {
                    idx += 1;
                }
                let run = &segments[start..idx];
                if run.len() >= 2 {
                    let total_chars: usize = run.iter().map(|s| s.text.chars().count()).sum();
                    if (2..=4).contains(&total_chars) {
                        let word: String = run.iter().map(|s| s.text.as_str()).collect();
                        let syls: Vec<u16> = run
                            .iter()
                            .flat_map(|s| s.syl_ids.iter().copied())
                            .collect();
                        self.learn_auto_phrase_at(engine, &word, &syls, now_ts, false);
                        let raw_all: String = run.iter().map(|s| s.raw.as_str()).collect();
                        let norm_all = normalize_raw_code_for_pref(&raw_all, engine.layout());
                        if norm_all.len() >= 2 {
                            self.profile.record_code_pref(&norm_all, &word, 1.5, now_ts);
                        }
                    } else {
                        let mut j = 0;
                        while j < run.len() {
                            if run[j].text.chars().count() != 1 {
                                j += 1;
                                continue;
                            }
                            let sub_start = j;
                            while j < run.len() && run[j].text.chars().count() == 1 {
                                j += 1;
                            }
                            let sub = &run[sub_start..j];
                            if (2..=4).contains(&sub.len()) {
                                let word: String = sub.iter().map(|s| s.text.as_str()).collect();
                                let syls: Vec<u16> = sub
                                    .iter()
                                    .flat_map(|s| s.syl_ids.iter().copied())
                                    .collect();
                                self.learn_auto_phrase_at(engine, &word, &syls, now_ts, false);
                                let raw_all: String = sub.iter().map(|s| s.raw.as_str()).collect();
                                if raw_all.len() >= 2 {
                                    self.profile.record_code_pref(&raw_all, &word, 1.5, now_ts);
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2.5. Detect consecutive `[short word/char/English] + [emoji/custom symbol]` commits
        //      within 10s (e.g. user commits `big` then `🥚`, or `斗` then `⬆️`).
        if segments.len() == 1 && !segments[0].is_typo && !segments[0].raw.is_empty() {
            let s0 = &segments[0];
            if s0.channel == ChannelKind::Symbol && contains_custom_symbol(&s0.text) {
                if let Some((prev_text, prev_raw, mut atoms, prev_ts)) =
                    self.last_custom_prefix.take()
                {
                    let adjacent_in_left = eff_left.is_none_or(|l| l.ends_with(&prev_text));
                    if adjacent_in_left && now_ts.saturating_sub(prev_ts) <= 10 {
                        let mut ok = true;
                        if !s0.syl_ids.is_empty() {
                            for &sid in &s0.syl_ids {
                                atoms.push(UserPhraseAtom::Pinyin(sid));
                            }
                        } else if s0.raw.is_ascii() {
                            atoms.push(UserPhraseAtom::Literal(s0.raw.to_ascii_lowercase()));
                        } else {
                            ok = false;
                        }
                        if ok && (2..=16).contains(&atoms.len()) {
                            let surface = format!("{}{}", prev_text, s0.text);
                            let raw_all = format!("{}{}", prev_raw, s0.raw.to_ascii_lowercase());
                            self.profile
                                .add_or_boost_custom_phrase(&surface, atoms, 2.0, now_ts);
                            if raw_all.len() >= 2 {
                                self.profile.record_code_pref(&raw_all, &surface, 2.0, now_ts);
                            }
                        }
                    }
                }
            } else if s0.text.chars().count() <= 8 {
                let mut prefix_atoms = Vec::new();
                let ok = match s0.channel {
                    ChannelKind::Shuangpin | ChannelKind::Quanpin if !s0.syl_ids.is_empty() => {
                        for &sid in &s0.syl_ids {
                            prefix_atoms.push(UserPhraseAtom::Pinyin(sid));
                        }
                        true
                    }
                    ChannelKind::English | ChannelKind::Raw if s0.raw.is_ascii() => {
                        prefix_atoms.push(UserPhraseAtom::Literal(s0.raw.to_ascii_lowercase()));
                        true
                    }
                    _ => false,
                };
                if ok && !prefix_atoms.is_empty() {
                    self.last_custom_prefix = Some((
                        s0.text.clone(),
                        s0.raw.to_ascii_lowercase(),
                        prefix_atoms,
                        now_ts,
                    ));
                } else {
                    self.last_custom_prefix = None;
                }
            } else {
                self.last_custom_prefix = None;
            }
        } else {
            self.last_custom_prefix = None;
        }

        // 2. Detect consecutive standalone single-char commits within 10s
        if segments.len() == 1
            && is_zh_pinyin_seg(&segments[0])
            && segments[0].text.chars().count() == 1
        {
            let cur_text = segments[0].text.clone();
            let cur_syls = segments[0].syl_ids.clone();
            if let Some((prev_word, prev_syls, prev_ts)) = self.last_single_commit.clone() {
                let adjacent_in_left = eff_left.is_none_or(|l| l.ends_with(&prev_word));
                if adjacent_in_left && now_ts.saturating_sub(prev_ts) <= 10 {
                    let combined_chars = prev_word.chars().count() + 1;
                    if (2..=4).contains(&combined_chars) {
                        let mut syls = prev_syls;
                        syls.extend_from_slice(&cur_syls);
                        let combined = format!("{}{}", prev_word, cur_text);
                        self.learn_auto_phrase_at(engine, &combined, &syls, now_ts, false);
                        self.last_single_commit = Some((combined, syls, now_ts));
                        if do_rebuild {
                            self.rebuild_view(lexicon);
                        }
                        return;
                    }
                }
            }
            self.last_single_commit = Some((cur_text, cur_syls, now_ts));
        } else {
            self.last_single_commit = None;
        }

        if do_rebuild {
            self.rebuild_view(lexicon);
        }
    }

    /// Record a direct raw-English commit (e.g. pressing Enter during composition).
    pub fn record_raw_english(
        &mut self,
        engine: &ZimeEngine,
        raw_en: &str,
        left_context: &str,
    ) {
        let now_ts = self.effective_now_ts();
        let trimmed = raw_en.trim();
        let len = trimmed.len();
        if !engine.config().user_model.enabled || !(2..=32).contains(&len) {
            return;
        }
        if !trimmed.bytes().all(|b| b.is_ascii_alphabetic()) || !is_valid_auto_en_word(trimmed) {
            return;
        }
        self.profile.add_or_boost_en_word(trimmed, 2.0, now_ts);
        let lower = trimmed.to_ascii_lowercase();
        self.profile.record_code_pref(&lower, &lower, 2.0, now_ts);
        let seg = SegmentDetail {
            raw: lower,
            raw_parts: Vec::new(),
            text: trimmed.to_string(),
            display_text: None,
            channel: ChannelKind::English,
            syl_ids: Vec::new(),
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
        };
        let left_opt = if left_context.is_empty() {
            None
        } else {
            Some(left_context)
        };
        self.record_commit_segments_at(engine, &[seg], left_opt, false, now_ts);
    }

    fn learn_auto_phrase_at(
        &mut self,
        engine: &ZimeEngine,
        word: &str,
        syl_ids: &[u16],
        now_ts: u64,
        from_strong_context: bool,
    ) {
        // Common base-corpus words (`lm_uni_count >= 500`, e.g. `有一`) or low-value
        // particle-bounded / 4-char accidental splices (e.g. `中的`/`的了`/`的话`/`像时对他`)
        // should live in normal 7-day n-grams rather than 35-day `zh_words` with OOV phrase bonuses.
        // Explicitly context-/pack-backed OOV terms (e.g. `未审先知`) are allowed up to 6 chars.
        let lm_id = engine.lm().get_id(word);
        if engine.lm().unigram_count_id(lm_id) >= 500.0
            || is_low_value_auto_zh_phrase(word, from_strong_context)
        {
            self.profile.reinforce_unigram(word, 1.0, now_ts);
            return;
        }
        let syl_strs: Option<Vec<&str>> = syl_ids.iter().map(|&id| id_to_syllable(id)).collect();
        if let Some(parts) = syl_strs {
            let pinyin = parts.join(" ");
            // Strong context-/pack-backed OOV terms keep full persistence weight (3.5) so a
            // newly learned proper noun/term survives without screen context; stitched fragments
            // use a conservative initial weight (1.6) to prevent one-off hijacks.
            let delta = if from_strong_context { 3.5 } else { 1.6 };
            self.profile.add_or_boost_zh_word(word, &pinyin, delta, now_ts);
        }
    }
}

/// Filter out auto-stitched multi-character phrases that are structural particle fragments
/// (e.g. `中的`, `的话`, `的出`, `提交吧`, `改吧`, `在修了在`) or one-off 4-char splices so
/// they stay in transient 7-day n-grams instead of polluting long-lived `zh_words`.
/// Repeated-character utterances (e.g. `好好好`, `哈哈哈哈`), context-/pack-confirmed OOV
/// terms (`未审先知`), and explicit user additions bypass the length/edge guard appropriately.
fn is_low_value_auto_zh_phrase(word: &str, from_strong_context: bool) -> bool {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return true;
    };
    let rest: Vec<char> = chars.collect();
    if rest.is_empty() {
        return true;
    }
    let char_len = 1 + rest.len();
    let all_same = rest.iter().all(|&c| c == first);
    if all_same {
        return false;
    }
    if char_len >= 4 && !from_strong_context {
        return true;
    }
    const TRAIL_PARTICLES: &str = "的了吗呢吧啊着过地得";
    const LEAD_PARTICLES: &str = "的了吗呢吧啊着过地得之";
    const SHORT_FUNC_EDGE: &str = "在就和是有";
    let last = *rest.last().unwrap();
    if TRAIL_PARTICLES.contains(last) || LEAD_PARTICLES.contains(first) {
        return true;
    }
    if char_len == 2 && (SHORT_FUNC_EDGE.contains(first) || SHORT_FUNC_EDGE.contains(last)) {
        return true;
    }
    false
}

/// Reject obvious key-mashing / repeated-character ASCII strings (e.g. `hhhhhhhv`, `aaaa`)
/// from being promoted into long-lived `en_words`.
fn is_valid_auto_en_word(word: &str) -> bool {
    let bytes = word.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let mut run = 1usize;
    for w in bytes.windows(2) {
        if w[0].eq_ignore_ascii_case(&w[1]) && w[0].is_ascii_alphabetic() {
            run += 1;
            if run >= 3 {
                return false;
            }
        } else {
            run = 1;
        }
    }
    true
}

/// True if `text` contains an emoji or decorative/technical symbol (excluding ordinary
/// sentence punctuation so normal clauses like `你好，` are never saved as custom phrases).
fn contains_custom_symbol(text: &str) -> bool {
    const PLAIN_PUNCT: &str = "，。？！；：、,.?!;:()（）\"\"''“”‘’《》【】[]{}—…·~～-_/\\|@#$%^&*+=<>";
    text.chars().any(|ch| {
        !ch.is_whitespace()
            && !ch.is_ascii_alphanumeric()
            && !is_cjk_char(ch)
            && ch != '\u{FE0F}'
            && !PLAIN_PUNCT.contains(ch)
    })
}

/// Compile a context-committed symbol/emoji phrase surface (e.g. `斗⬆️`, `big🥚`) into
/// `UserPhraseAtom`s using `lexicon` and `emoji` so it persists after context disappears.
fn compile_custom_phrase_atoms_from_surface(
    surface: &str,
    lexicon: &Lexicon,
    emoji: Option<&EmojiMapper>,
) -> Option<Vec<UserPhraseAtom>> {
    let chars: Vec<char> = surface.chars().collect();
    let mut atoms = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let w: String = chars[start..i]
                .iter()
                .map(|c| c.to_ascii_lowercase())
                .collect();
            atoms.push(UserPhraseAtom::Literal(w));
        } else if ch.is_ascii_digit() {
            atoms.push(UserPhraseAtom::Digit(ch));
            i += 1;
        } else if is_cjk_char(ch) {
            let simp = zime_core::to_simplified_char(ch);
            let mut buf = [0u16; 3];
            let cnt = lexicon.char_syllables(simp, &mut buf);
            if cnt == 0 {
                return None;
            }
            atoms.push(UserPhraseAtom::Pinyin(buf[0]));
            i += 1;
        } else if let Some((em_len, em_surf)) =
            emoji.and_then(|em| em.emoji_cluster_at(&chars, i))
        {
            let (em_atoms, _) = emoji?.emoji_atoms(&em_surf, lexicon)?;
            for ma in em_atoms {
                if let zime_core::context::MixedAtom::ZhChar(buf, cnt) = ma {
                    if cnt > 0 {
                        atoms.push(UserPhraseAtom::Pinyin(buf[0]));
                    }
                }
            }
            i += em_len;
        } else {
            return None;
        }
    }
    if (2..=16).contains(&atoms.len()) {
        Some(atoms)
    } else {
        None
    }
}

/// Translate any spatial `@(x,y)` touch coordinate tokens in `raw` into their nearest lowercase
/// key letters on `layout`, matching `Lattice::primary_slice` so touchscreen commits learn and
/// hit `UserProfile::code_prefs` identically to physical keyboard typing.
fn normalize_raw_code_for_pref(raw: &str, layout: &zime_core::KeyboardLayout) -> String {
    if !raw.contains("@(") {
        return raw.trim().to_ascii_lowercase();
    }
    let chars: Vec<char> = raw.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < n {
        if chars[i] == '@' && i + 1 < n && chars[i + 1] == '(' {
            if let Some(rel) = chars[(i + 2)..n].iter().position(|&c| c == ')') {
                let close = i + 2 + rel;
                let inner: String = chars[(i + 2)..close].iter().collect();
                let nums: Vec<f64> = inner
                    .split(',')
                    .filter_map(|s| s.trim().parse::<f64>().ok())
                    .collect();
                if nums.len() >= 2 {
                    if let Some((ch, _)) = layout.nearest_keys(nums[0], nums[1], 10.0, 1).first() {
                        out.push(ch.to_ascii_lowercase());
                        i = close + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i].to_ascii_lowercase());
        i += 1;
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_learning_filters_low_value_zh_and_garbage_en() {
        // Particle-edge & accidental 4-char splices should stay out of long-lived `zh_words`.
        for junk in ["中的", "的话", "提交吧", "改吧", "的出", "像时对他", "在修了在", "我在"] {
            assert!(
                is_low_value_auto_zh_phrase(junk, false),
                "expected {junk} to be filtered"
            );
        }
        // Legitimate personal/domain OOV terms, repeated utterances, and strong-context 4-char OOV pass.
        for good in ["徐支", "陈科", "丽水", "难例", "好好好", "哈哈哈哈", "荷叶鸡", "恐慌度"] {
            assert!(
                !is_low_value_auto_zh_phrase(good, false),
                "expected {good} to be allowed"
            );
        }
        assert!(!is_low_value_auto_zh_phrase("未审先知", true));

        assert!(!is_valid_auto_en_word("hhhhhhhv"));
        assert!(!is_valid_auto_en_word("aaa"));
        assert!(!is_valid_auto_en_word("a"));
        assert!(is_valid_auto_en_word("hello"));
        assert!(is_valid_auto_en_word("zime4windows"));
    }
}
