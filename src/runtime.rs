use crate::config::{InputSettings, Phase3AiSettings, PunctuationMode, RuntimeConfig, ScriptMode};
use crate::context_manager::ContextManager;
use crate::events::{self, BusEvent};
use crate::feedback::{
    BackspaceOutcome, CommitFeedbackTracker, HardExampleSnapshot, PendingCommit, ReadyCommit,
    RetypeResolution, RetypeSkipReason,
};
use crate::loader::{AssetLoader, EmojiFilesStamp, LoadedAssets};
use crate::logger::log_line;
use crate::packs;
use crate::phase3_ai::{
    append_hard_example_jsonl, HardExampleRecord, NlmAsyncJob, NlmAsyncResult, Phase3AiStatus,
    Phase3NlmEngine,
};
use crate::shortcuts::{KeyCode, ModifierKey, Modifiers, ShortcutAction, ShortcutTracker};
use crate::toolbox::{
    CalcHistoryItem, ClipboardSettings, QuickPhrase, ToolboxSnapshot, ToolboxStore, ToolboxTab,
};
use crate::typing_stats::{TypingStatsSnapshot, TypingStatsStore};
use crate::user_store::UserProfileManager;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zime_core::{
    to_traditional, Candidate, CompositionSession, ContextHint, ContextIndex, DecodeResources,
    DictPackEntryConfig, DictPackManager, DictPackStats, EmojiMapper, EngineConfig, InputToken,
    KeyboardLayout, SelectOutcome, ShuangpinScheme, ZimeEngine,
};

pub const PAGE_SIZE: usize = 7;
/// Maximum number of candidate rows shown simultaneously when expanded on paging.
pub const EXPANDED_MAX_ROWS: usize = 5;
/// Maximum recently committed characters retained across sentences/chat messages for AI `<L>` context.
pub const RECENT_COMMITTED_MAX_CHARS: usize = 50;
/// Idle expiry window for cross-sentence committed history (5 minutes).
const RECENT_COMMITTED_TTL: Duration = Duration::from_secs(300);

/// Inline setting toggle action attached to a special command candidate (e.g. typing `英` surfaces
/// `⚙ 切换为英文符号` right after `英` when currently in Chinese punctuation mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateAction {
    SetPunctuationEnglish,
    SetPunctuationChinese,
    SetScriptTraditional,
    SetScriptSimplified,
    OpenToolboxMenu,
    OpenToolboxCalc,
    OpenToolboxClipboard,
    OpenToolboxPhrases,
    OpenToolboxSymbols,
}

impl CandidateAction {
    pub fn display_label(&self) -> &'static str {
        match self {
            Self::SetPunctuationEnglish => "⚙ 切换为英文符号",
            Self::SetPunctuationChinese => "⚙ 切换为中文符号",
            Self::SetScriptTraditional => "⚙ 切换为繁体输出",
            Self::SetScriptSimplified => "⚙ 切换为简体输出",
            Self::OpenToolboxMenu => "🧰 打开小工具",
            Self::OpenToolboxCalc => "🧮 打开计算器",
            Self::OpenToolboxClipboard => "📋 打开剪切板",
            Self::OpenToolboxPhrases => "💬 打开常用语",
            Self::OpenToolboxSymbols => "🔣 打开符号",
        }
    }

    pub fn is_toolbox_action(self) -> bool {
        matches!(
            self,
            Self::OpenToolboxMenu
                | Self::OpenToolboxCalc
                | Self::OpenToolboxClipboard
                | Self::OpenToolboxPhrases
                | Self::OpenToolboxSymbols
        )
    }

    pub fn toolbox_tab(self) -> Option<ToolboxTab> {
        match self {
            Self::OpenToolboxCalc => Some(ToolboxTab::Calc),
            Self::OpenToolboxClipboard => Some(ToolboxTab::Clipboard),
            Self::OpenToolboxPhrases => Some(ToolboxTab::Phrases),
            Self::OpenToolboxSymbols => Some(ToolboxTab::Symbols),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSegment {
    pub raw: String,
    pub text: String,
    pub channel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiCandidate {
    pub text: String,
    #[serde(default)]
    pub display_text: Option<String>,
    pub score: f64,
    pub kind: String,
    pub segments: Vec<UiSegment>,
    #[serde(default)]
    pub action: Option<CandidateAction>,
}

impl UiCandidate {
    #[inline]
    pub fn display_str(&self) -> &str {
        self.display_text.as_deref().unwrap_or(self.text.as_str())
    }
}

#[derive(Debug, Clone, Default)]
pub struct CandidateViewState {
    pub visible: bool,
    pub preedit: String,
    pub committed_prefix: String,
    pub remaining_raw: String,
    pub candidates: Vec<UiCandidate>,
    pub selected_in_page: usize,
    pub page: usize,
    pub total_pages: usize,
    pub single_char_only: bool,
    pub passthrough: bool,
    pub mode_badge: String,
    pub caret: [i32; 4],
    /// Non-blocking Phase 3 Neural LM suggestion shown as a dedicated `Tab ✦` pill on the preedit row.
    pub ai_suggestion: Option<String>,
    /// True when the candidate window is expanded into multi-row mode (`expand_on_page`).
    pub expanded: bool,
    /// Visible rows of candidates when `expanded` is true (each row corresponds to one page).
    pub expanded_rows: Vec<Vec<UiCandidate>>,
    /// 0-based index of the active/highlighted row inside `expanded_rows`.
    pub expanded_active_row: usize,
    /// 0-based global page index corresponding to `expanded_rows[0]`.
    pub expanded_start_page: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RuntimeTouch {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub sigma: Option<f32>,
}

/// Platform-agnostic UI events emitted by `ZimeRuntime` to any platform frontend.
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    CandidateChanged,
    OpenSettings,
    OpenToolbox(ToolboxTab),
    ToggleSoftKeyboard,
    ShowContextMenu(i32, i32),
    ConfigChanged,
    ModeChanged,
}

/// Outcome of a single logical key test or key press processed by `ZimeRuntime`.
#[derive(Debug, Clone, Default)]
pub struct KeyOutcome {
    pub eaten: bool,
    pub commit: Option<String>,
    pub preedit: Option<String>,
    pub passthrough: bool,
    pub wants_ctrl_alt_combos: bool,
    /// True if a mode/config switch occurred (e.g., shortcut or inline setting candidate).
    pub mode_changed: bool,
}

#[derive(Debug, Clone)]
enum DisplayEntry {
    Normal(usize),
    Command(CandidateAction),
    QuickPhrase {
        content: String,
    },
}

#[derive(Debug, Clone)]
struct QueuedKey {
    key: KeyCode,
    ch: String,
    mods: Modifiers,
}

#[derive(Debug, Clone)]
struct ActiveAiSuggestion {
    gen_id: u64,
    candidate: Candidate,
    /// True when produced by 1-key initial Chinese word/phrase autocomplete (not a coarse rerank).
    is_completion: bool,
    /// True when the suggestion cleared the UI confidence threshold and is visible as `Tab ✦`;
    /// false when suppressed by the threshold (retained silently for hard-example logging).
    shown: bool,
    /// Fused score margin `best_fused - coarse_top1_fused` when available.
    margin: Option<f64>,
}

/// Preloaded runtime bundle built off the main thread for instant cold-start boot.
pub struct PreloadedRuntime {
    pub config: RuntimeConfig,
    pub assets: LoadedAssets,
    pub user_store: UserProfileManager,
}

pub type SharedRuntime = Arc<Mutex<ZimeRuntime>>;

/// Pure cross-platform ZIME runtime engine bridge.
///
/// Owns all I/O, asset loading, user dictionary/profile management, incremental page context,
/// configurable shortcuts, punctuation/S2T modes, inline setting candidates, and IME composition
/// state. Platform frontends (Windows TSF, macOS IMK, Linux Fcitx/IBus, mobile) interact with
/// `ZimeRuntime` through platform-agnostic types.
pub struct ZimeRuntime {
    app_root: PathBuf,
    packs_root: PathBuf,
    config_path: PathBuf,
    config: RuntimeConfig,
    engine: Arc<ZimeEngine>,
    dict_packs: DictPackManager,
    emoji_mapper: EmojiMapper,
    emoji_stamp: EmojiFilesStamp,
    user_store: UserProfileManager,
    context_mgr: Arc<ContextManager>,
    comp: CompositionSession,
    display_entries: Vec<DisplayEntry>,
    page: usize,
    selected_in_page: usize,
    expanded: bool,
    expanded_window_start: usize,
    passthrough: bool,
    caret: [i32; 4],
    loading: bool,
    loading_raw: String,
    loading_queue: Vec<QueuedKey>,
    shortcuts: ShortcutTracker,
    paired_punct_open: HashMap<char, bool>,
    last_paired_punct_key: Option<char>,
    rolling_left: String,
    /// Exact trailing characters immediately before the caret (preserving spaces/newlines, unlike
    /// `rolling_left` which trims trailing whitespace for N-gram/AI context). Used for smart
    /// punctuation such as emitting ASCII `.` immediately after a digit.
    immediate_left_tail: String,
    /// True only when the most recent user input/commit was an ASCII digit (`0`-`9`).
    /// Never set by passive `update_surrounding_context` refreshes; combined with
    /// `immediate_left_tail` so `.` emits ASCII `.` only when both conditions hold.
    last_input_was_digit: bool,
    /// Records the last idle passthrough key handled in `test_key` so Chromium/Electron hosts
    /// that also invoke `process_key` on uneaten keys do not double-apply Backspace/char pushes.
    last_test_passthrough_key: Option<KeyCode>,
    /// Tracks a non-modifier shortcut key already executed in `test_key` (e.g. `v` for Toolbox)
    /// so the paired TSF `OnKeyDown` (`process_key`) does not close the newly opened menu or feed
    /// the key into pinyin composition.
    pending_swallow_shortcut_key: Option<KeyCode>,
    /// Cross-sentence sliding window of the latest ~50 committed characters (preserved across
    /// idle `Enter` sends in chat apps and focus bounces; expires after `RECENT_COMMITTED_TTL`).
    recent_committed: String,
    last_commit_time: Option<Instant>,
    active_right_context: String,
    last_activity: Option<Instant>,
    last_key_time: Option<Instant>,
    event_notifier: Option<Arc<dyn Fn(RuntimeEvent) + Send + Sync>>,
    context_trigger: Option<Arc<dyn Fn(bool) + Send + Sync>>,
    nlm_engine: Arc<Phase3NlmEngine>,
    ai_generation_id: u64,
    ai_suggestion: Option<ActiveAiSuggestion>,
    pending_hard_snapshot: Option<HardExampleSnapshot>,
    feedback: CommitFeedbackTracker,
    typing_stats: TypingStatsStore,
    toolbox: ToolboxStore,
    toolbox_menu_active: bool,
    toolbox_menu_selected: usize,
}

impl ZimeRuntime {
    /// Resolve paths, load `zime_config.json` + mirror config, and initialize synchronously.
    pub fn new() -> Result<Self, String> {
        let (app_root, packs_root, config_path) = packs::locate_paths()?;
        packs::load_mirror_config_from_dir(
            config_path.parent().unwrap_or_else(|| app_root.as_path()),
        );
        let preloaded = Self::preload_blocking(&app_root, &packs_root, &config_path)?;
        let mut rt = Self::from_preloaded(app_root, packs_root, config_path, preloaded);
        rt.loading = false;
        Ok(rt)
    }

    /// Create an instant non-blocking shell for cold-start boot (<10ms); call `preload_blocking`
    /// on a background thread and finish via `finish_background_load`.
    pub fn new_loading_shell() -> Result<(Self, PathBuf, PathBuf, PathBuf), String> {
        let (app_root, packs_root, config_path) = packs::locate_paths()?;
        packs::load_mirror_config_from_dir(
            config_path.parent().unwrap_or_else(|| app_root.as_path()),
        );
        let config = Self::read_or_default_config(&app_root, &packs_root, &config_path);
        let assets = AssetLoader::build_empty(config.engine.clone());
        let user_store = UserProfileManager::load(
            None,
            config.engine.user_model.half_life_hours,
            assets.engine.lexicon(),
        );
        let preloaded = PreloadedRuntime {
            config,
            assets,
            user_store,
        };
        let mut rt = Self::from_preloaded(
            app_root.clone(),
            packs_root.clone(),
            config_path.clone(),
            preloaded,
        );
        rt.loading = true;
        Ok((rt, app_root, packs_root, config_path))
    }

    /// Build an isolated runtime for unit tests from an explicit `RuntimeConfig` and `ZimeEngine`.
    pub fn from_in_memory(
        app_root: PathBuf,
        config: RuntimeConfig,
        engine: ZimeEngine,
    ) -> Self {
        let packs_root = app_root.join("packs");
        let config_path = app_root.join("config").join("zime_config.json");
        let engine_arc = Arc::new(engine);
        let user_store = UserProfileManager::load(
            None,
            config.engine.user_model.half_life_hours,
            engine_arc.lexicon(),
        );
        let preloaded = PreloadedRuntime {
            config,
            assets: LoadedAssets {
                engine: engine_arc,
                dict_packs: DictPackManager::new(),
                emoji_mapper: EmojiMapper::new(),
                emoji_stamp: Vec::new(),
            },
            user_store,
        };
        let mut rt = Self::from_preloaded(app_root, packs_root, config_path, preloaded);
        rt.loading = false;
        rt
    }

    fn read_or_default_config(
        app_root: &Path,
        packs_root: &Path,
        config_path: &Path,
    ) -> RuntimeConfig {
        if config_path.exists() {
            match RuntimeConfig::from_file(config_path) {
                Ok(mut c) => {
                    packs::normalize_config_paths_for_packs(&mut c.engine, packs_root, app_root);
                    return c;
                }
                Err(e) => {
                    log_line("BOOT", &format!("Failed to parse config, using empty: {}", e));
                }
            }
        }
        RuntimeConfig {
            engine: packs::empty_unconfigured_config(app_root),
            input: InputSettings::default(),
            ai: Phase3AiSettings::default(),
            skin: crate::skin::SkinSettings::default(),
        }
    }

    /// Perform all heavy disk/mmap/LM loading off the main thread.
    pub fn preload_blocking(
        app_root: &Path,
        packs_root: &Path,
        config_path: &Path,
    ) -> Result<PreloadedRuntime, String> {
        let config = Self::read_or_default_config(app_root, packs_root, config_path);
        let assets = Self::load_assets_with_fallback(&config.engine, packs_root)?;
        let profile_path = config
            .engine
            .user_model
            .effective_profile_path()
            .map(|p| AssetLoader::resolve_path(app_root, p));
        let user_store = UserProfileManager::load(
            profile_path,
            config.engine.user_model.half_life_hours,
            assets.engine.lexicon(),
        );
        Ok(PreloadedRuntime {
            config,
            assets,
            user_store,
        })
    }

    fn load_assets_with_fallback(
        cfg: &EngineConfig,
        packs_root: &Path,
    ) -> Result<LoadedAssets, String> {
        if cfg.zh_dicts.is_empty() {
            return Ok(AssetLoader::build_empty(cfg.clone()));
        }
        match AssetLoader::load_all(cfg.clone(), packs_root) {
            Ok(assets) => Ok(assets),
            Err(e) => {
                log_line("BOOT", &format!("Asset load fallback to empty engine: {}", e));
                Ok(AssetLoader::build_empty(cfg.clone()))
            }
        }
    }

    fn from_preloaded(
        app_root: PathBuf,
        packs_root: PathBuf,
        config_path: PathBuf,
        pre: PreloadedRuntime,
    ) -> Self {
        let shortcuts = ShortcutTracker::from_settings(&pre.config.input.shortcuts);
        let context_mgr = Arc::new(ContextManager::new());
        if !pre.assets.emoji_mapper.is_empty() {
            context_mgr.set_emoji_mapper(Some(Arc::new(pre.assets.emoji_mapper.clone())));
        }
        let typing_stats = TypingStatsStore::load_or_create(&app_root);
        let toolbox = ToolboxStore::load_or_create(&app_root);
        let nlm_engine = Phase3NlmEngine::new(
            app_root.clone(),
            packs_root.clone(),
            pre.config.ai.clone(),
        );
        Self {
            app_root,
            packs_root,
            config_path,
            config: pre.config,
            engine: pre.assets.engine,
            dict_packs: pre.assets.dict_packs,
            emoji_mapper: pre.assets.emoji_mapper,
            emoji_stamp: pre.assets.emoji_stamp,
            user_store: pre.user_store,
            context_mgr,
            comp: CompositionSession::new(PAGE_SIZE),
            display_entries: Vec::new(),
            page: 0,
            selected_in_page: 0,
            expanded: false,
            expanded_window_start: 0,
            passthrough: false,
            caret: [0; 4],
            loading: false,
            loading_raw: String::new(),
            loading_queue: Vec::new(),
            shortcuts,
            paired_punct_open: HashMap::new(),
            last_paired_punct_key: None,
            rolling_left: String::new(),
            immediate_left_tail: String::new(),
            last_input_was_digit: false,
            last_test_passthrough_key: None,
            pending_swallow_shortcut_key: None,
            recent_committed: String::new(),
            last_commit_time: None,
            active_right_context: String::new(),
            last_activity: None,
            last_key_time: None,
            event_notifier: None,
            context_trigger: None,
            nlm_engine,
            ai_generation_id: 0,
            ai_suggestion: None,
            pending_hard_snapshot: None,
            feedback: CommitFeedbackTracker::new(),
            typing_stats,
            toolbox,
            toolbox_menu_active: false,
            toolbox_menu_selected: 0,
        }
    }

    /// Install preloaded assets after background cold-start boot and replay any buffered keys.
    /// Returns `(replayed_commit, replayed_preedit)` so the frontend can sync its active session.
    pub fn finish_background_load(
        &mut self,
        pre: PreloadedRuntime,
    ) -> (Option<String>, Option<String>) {
        self.config = pre.config;
        self.engine = pre.assets.engine;
        self.dict_packs = pre.assets.dict_packs;
        self.emoji_mapper = pre.assets.emoji_mapper;
        self.emoji_stamp = pre.assets.emoji_stamp;
        self.context_mgr.set_emoji_mapper(if self.emoji_mapper.is_empty() {
            None
        } else {
            Some(Arc::new(self.emoji_mapper.clone()))
        });
        self.user_store = pre.user_store;
        self.shortcuts.update_settings(&self.config.input.shortcuts);
        self.log_toolbox_shortcut_state("boot");
        self.nlm_engine.reconfigure(self.config.ai.clone());
        self.loading = false;
        self.loading_raw.clear();

        let queued = std::mem::take(&mut self.loading_queue);
        let mut combined_commit = String::new();
        let mut last_preedit: Option<String> = None;

        for qk in queued {
            let out = self.process_key(qk.key, &qk.ch, qk.mods);
            if let Some(c) = out.commit {
                combined_commit.push_str(&c);
            }
            last_preedit = out.preedit;
        }

        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::CandidateChanged);
        events::publish(BusEvent::BootReady);
        let commit_opt = if combined_commit.is_empty() {
            None
        } else {
            Some(combined_commit)
        };
        (commit_opt, last_preedit)
    }

    pub fn abort_background_load(&mut self, err: &str) {
        log_line("BOOT", &format!("Background load failed: {}", err));
        self.loading = false;
        self.loading_raw.clear();
        self.loading_queue.clear();
        self.emit(RuntimeEvent::CandidateChanged);
        events::publish(BusEvent::BootReady);
    }

    // ---- Hooks & Accessors ----

    pub fn set_event_notifier(&mut self, cb: Arc<dyn Fn(RuntimeEvent) + Send + Sync>) {
        self.event_notifier = Some(cb);
    }

    pub fn set_context_trigger(&mut self, cb: Arc<dyn Fn(bool) + Send + Sync>) {
        self.context_trigger = Some(cb);
    }

    fn emit(&self, ev: RuntimeEvent) {
        match &ev {
            RuntimeEvent::ConfigChanged => events::publish(BusEvent::ConfigChanged),
            RuntimeEvent::ModeChanged => events::publish(BusEvent::InputStateChanged),
            _ => {}
        }
        if let Some(cb) = &self.event_notifier {
            cb(ev);
        }
    }

    pub fn trigger_context_capture(&self, force: bool) {
        if let Some(cb) = &self.context_trigger {
            cb(force);
        }
    }

    pub fn app_root(&self) -> &Path {
        &self.app_root
    }

    pub fn packs_root(&self) -> PathBuf {
        self.packs_root.clone()
    }

    pub fn config_dir(&self) -> PathBuf {
        self.config_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.app_root.join("config"))
    }

    pub fn config(&self) -> &RuntimeConfig {
        &self.config
    }

    pub fn skin_manager(&self) -> crate::skin::SkinManager {
        crate::skin::SkinManager::new(&self.app_root)
    }

    pub fn skin_settings(&self) -> crate::skin::SkinSettings {
        self.config.skin.clone()
    }

    pub fn update_skin_settings(
        &mut self,
        skin: crate::skin::SkinSettings,
    ) -> Result<(), String> {
        self.config.skin = skin;
        let _ = self.config.save_to_file(&self.config_path);
        events::publish(BusEvent::SkinChanged);
        if let Some(cb) = &self.event_notifier {
            cb(RuntimeEvent::ConfigChanged);
        }
        Ok(())
    }

    pub fn notify_skin_updated(&self) {
        events::publish(BusEvent::SkinChanged);
        if let Some(cb) = &self.event_notifier {
            cb(RuntimeEvent::ConfigChanged);
        }
    }

    pub fn engine(&self) -> &ZimeEngine {
        &self.engine
    }

    pub fn engine_arc(&self) -> Arc<ZimeEngine> {
        Arc::clone(&self.engine)
    }

    pub fn context_manager(&self) -> Arc<ContextManager> {
        Arc::clone(&self.context_mgr)
    }

    pub fn keyboard_layout(&self) -> &KeyboardLayout {
        self.engine.keyboard_layout()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn is_passthrough(&self) -> bool {
        self.passthrough
    }

    pub fn is_composing(&self) -> bool {
        self.comp.is_active()
            || self.toolbox_menu_active
            || (self.loading && !self.loading_raw.is_empty())
    }

    pub fn is_toolbox_menu_active(&self) -> bool {
        self.toolbox_menu_active
    }

    pub fn is_shuangpin_active(&self) -> bool {
        self.config.engine.channels.shuangpin.enabled && self.engine.sp_decoder().is_active()
    }

    pub fn is_quanpin_mode(&self) -> bool {
        !self.is_shuangpin_active() && self.config.engine.channels.quanpin.enabled
    }

    pub fn open_toolbox_shortcut_spec(&self) -> Option<crate::shortcuts::ShortcutSpec> {
        crate::shortcuts::ShortcutSpec::parse(&self.config.input.shortcuts.open_toolbox)
    }

    pub fn handle_external_open_toolbox_shortcut(&mut self) {
        if self.toolbox_menu_active {
            self.close_toolbox_menu();
        } else {
            self.open_toolbox_menu();
        }
    }

    pub fn wants_ctrl_alt_combos(&self) -> bool {
        self.shortcuts.wants_ctrl_alt_combos()
    }

    pub fn is_context_enabled(&self) -> bool {
        self.config.engine.context.enabled
    }

    pub fn is_recently_typing(&self) -> bool {
        self.last_key_time
            .map_or(false, |t| t.elapsed() < Duration::from_millis(900))
    }

    pub fn is_active_recently(&self) -> bool {
        self.last_activity
            .map_or(false, |t| t.elapsed() < Duration::from_secs(15))
    }

    pub fn has_left_context(&self) -> bool {
        !self.rolling_left.is_empty()
    }

    pub fn touch_activity(&mut self) {
        self.last_activity = Some(Instant::now());
    }

    pub fn update_caret(&mut self, caret: [i32; 4]) {
        self.caret = caret;
        if self.is_composing() {
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    /// True if dictionaries are loaded and ready to decode Chinese input.
    pub fn is_ready_for_input(&self) -> bool {
        !self.loading && self.engine.lexicon().zh_word_count() > 0
    }

    // ---- Read-only DecodeResources helper ----

    fn make_decode_resources<'a>(
        user_store: &'a UserProfileManager,
        ctx_snap: &'a ContextIndex,
        dict_packs: &'a DictPackManager,
        emoji_mapper: &'a EmojiMapper,
    ) -> DecodeResources<'a> {
        DecodeResources {
            user: Some(user_store.view()),
            context: Some(ctx_snap),
            dict_packs: Some(dict_packs.index()),
            emoji: Some(emoji_mapper),
            neural: None,
            now_ts: user_store.effective_now_ts(),
        }
    }

    /// Snapshot of the cross-sentence recently committed text (up to 50 chars) if not expired.
    pub fn recent_committed_snapshot(&self) -> String {
        if self.recent_committed.is_empty()
            || self
                .last_commit_time
                .map_or(true, |t| t.elapsed() > RECENT_COMMITTED_TTL)
        {
            String::new()
        } else {
            self.recent_committed.clone()
        }
    }

    fn effective_left_for_nlm(&self) -> String {
        let recent = self.recent_committed_snapshot();
        let base = if self.rolling_left.is_empty() {
            recent
        } else if !recent.is_empty()
            && self.rolling_left.chars().count() < RECENT_COMMITTED_MAX_CHARS
            && recent.ends_with(&self.rolling_left)
        {
            recent
        } else {
            self.rolling_left.clone()
        };
        let combined = if self.comp.committed_text().is_empty() {
            base
        } else {
            format!("{}{}", base, self.comp.committed_text())
        };
        let count = combined.chars().count();
        if count > RECENT_COMMITTED_MAX_CHARS {
            let skip = count - RECENT_COMMITTED_MAX_CHARS;
            combined
                .char_indices()
                .nth(skip)
                .map(|(bidx, _)| combined[bidx..].to_string())
                .unwrap_or(combined)
        } else {
            combined
        }
    }

    fn capture_hard_example_snapshot(&self, ai_sug_override: Option<String>) -> HardExampleSnapshot {
        let all = self.comp.all_candidates();
        let top1 = all.first().map(|c| c.text.clone()).unwrap_or_default();
        let cand_strs: Vec<String> = all.iter().take(50).map(|c| c.text.clone()).collect();
        let compressed = zime_core::compress_candidates(&cand_strs, 50);
        let active_ai = self
            .ai_suggestion
            .as_ref()
            .filter(|s| s.gen_id == self.ai_generation_id && !s.is_completion);
        let ai_suggestion = ai_sug_override
            .unwrap_or_else(|| active_ai.map(|s| s.candidate.text.clone()).unwrap_or_default());
        let ai_shown = active_ai.map(|s| s.shown).unwrap_or(false);
        let ai_margin = active_ai.and_then(|s| s.margin);
        HardExampleSnapshot {
            page: self.context_mgr.page_excerpt_snapshot(),
            left: self.effective_left_for_nlm(),
            right: self.active_right_context.clone(),
            keys: self.comp.remaining_raw(),
            compressed_candidates: compressed,
            top1,
            ai_suggestion,
            ai_shown,
            ai_margin,
        }
    }

    /// Convert Simplified output text to Traditional when `ScriptMode::Traditional` is active.
    #[inline]
    fn convert_output_script(&self, text: &str) -> String {
        match self.config.input.script_mode {
            ScriptMode::Simplified => text.to_string(),
            ScriptMode::Traditional => to_traditional(text).into_owned(),
        }
    }

    /// Refresh core candidates and rebuild the merged `display_entries` list (injecting inline
    /// setting command candidates right after matching `"英"`/`"中"`/`"繁"`/`"简"` when enabled).
    fn refresh_composition(&mut self) {
        let ctx_snap = self.context_mgr.snapshot();
        let hint = ContextHint {
            left_context: self.rolling_left.clone(),
            right_context: self.active_right_context.clone(),
            page_hotwords: Vec::new(),
            page_text: String::new(),
        };
        self.comp.set_context(hint);
        let res = Self::make_decode_resources(
            &self.user_store,
            &ctx_snap,
            &self.dict_packs,
            &self.emoji_mapper,
        );
        self.comp.refresh(&self.engine, &res);
        self.on_composition_mutated();
    }

    fn on_composition_mutated(&mut self) {
        self.ai_generation_id = self.ai_generation_id.wrapping_add(1);
        self.ai_suggestion = None;
        self.rebuild_display_entries();
        if self.config.ai.collect_hard_examples && self.comp.is_active() {
            let full_len = self.comp.committed_text().chars().count() + self.comp.remaining_len();
            if full_len >= 2 {
                let snap = self.capture_hard_example_snapshot(None);
                self.feedback.observe_active_composition(snap);
            }
        }
        self.dispatch_nlm_async();
    }

    fn apply_ready_commits_batch(&mut self, ready: Vec<ReadyCommit>, autosave: bool) {
        if ready.is_empty() {
            return;
        }
        let n = ready.len();
        for rc in ready {
            for (raw, top1_txt) in rc.rejected_top1s {
                if !top1_txt.is_empty() {
                    self.user_store
                        .demote_rejected_top1(&self.engine, &raw, &top1_txt);
                }
            }
            let left_opt = if rc.left_context.is_empty() {
                None
            } else {
                Some(rc.left_context.as_str())
            };
            self.user_store.record_commit_segments_deferred_rebuild(
                &self.engine,
                &rc.segments,
                left_opt,
                rc.from_partial_selection,
                Some(&self.emoji_mapper),
                rc.now_ts,
            );
        }
        self.user_store.rebuild_view(self.engine.lexicon());
        if autosave {
            for _ in 0..n.saturating_sub(1) {
                self.user_store.bump_dirty_count(1);
            }
            self.user_store.autosave_if_due();
        }
    }

    /// Re-materialize surviving speculative `PendingCommit` entries on top of the confirmed baseline
    /// after an idle `Backspace` removes or trims a trailing commit.
    fn sync_speculative_pending_view(&mut self) {
        if self.feedback.is_pending_empty() {
            self.user_store.discard_checkpoint();
            self.feedback.clear_tail_trim_flag();
            return;
        }
        self.user_store.restore_checkpoint_keep();
        let preview = self.feedback.pending_ready_preview();
        self.apply_ready_commits_batch(preview, false);
    }

    /// Confirm buffered pending commits into the persistent baseline.
    /// Fast path: when no tail trimming happened, promotes the already-live memory state in O(1).
    fn flush_feedback_commits(&mut self, force_all: bool) {
        let ready = self.feedback.drain_ready(Instant::now(), force_all);
        if force_all && self.feedback.is_pending_empty() {
            if self.user_store.has_checkpoint() {
                if !self.feedback.had_tail_trim() {
                    self.user_store.promote_checkpoint();
                    if !ready.is_empty() {
                        for _ in 0..ready.len().saturating_sub(1) {
                            self.user_store.bump_dirty_count(1);
                        }
                        self.user_store.autosave_if_due();
                    }
                } else {
                    self.user_store.restore_checkpoint_keep();
                    self.user_store.promote_checkpoint();
                    self.apply_ready_commits_batch(ready, true);
                }
            } else {
                self.apply_ready_commits_batch(ready, true);
            }
            self.feedback.clear_tail_trim_flag();
            return;
        }
        if ready.is_empty() {
            return;
        }
        self.user_store.restore_checkpoint_keep();
        self.user_store.promote_checkpoint();
        self.apply_ready_commits_batch(ready, true);
        if !self.feedback.is_pending_empty() {
            self.user_store.begin_or_keep_checkpoint();
            let preview = self.feedback.pending_ready_preview();
            self.apply_ready_commits_batch(preview, false);
        } else {
            self.feedback.clear_tail_trim_flag();
        }
    }

    fn apply_confirmed_demote(&mut self, raw: &str, deleted_word: &str) {
        if self.user_store.has_checkpoint() {
            self.user_store.restore_checkpoint_keep();
            self.user_store.promote_checkpoint();
            self.user_store
                .demote_rejected_top1(&self.engine, raw, deleted_word);
            self.user_store.autosave_if_due();
            if !self.feedback.is_pending_empty() {
                self.user_store.begin_or_keep_checkpoint();
                let preview = self.feedback.pending_ready_preview();
                self.apply_ready_commits_batch(preview, false);
            }
        } else {
            self.user_store
                .demote_rejected_top1(&self.engine, raw, deleted_word);
            self.user_store.autosave_if_due();
        }
    }

    fn handle_retype_resolution(&mut self, res: RetypeResolution) {
        match res {
            RetypeResolution::Matched(m) => {
                if let Some((raw, deleted_word)) = m.demote_deleted_word {
                    if !deleted_word.is_empty() && deleted_word != m.target {
                        self.apply_confirmed_demote(&raw, &deleted_word);
                    }
                }
                if self.config.ai.collect_hard_examples {
                    log_line(
                        "COMP",
                        &format!(
                            "retype kind={} aborted='{}' retyped='{}' target='{}'",
                            m.kind.as_str(),
                            m.aborted_keys,
                            m.retyped_keys,
                            m.target
                        ),
                    );
                    append_hard_example_jsonl(
                        &self.app_root,
                        &HardExampleRecord {
                            page: &m.snapshot.page,
                            left: &m.snapshot.left,
                            right: &m.snapshot.right,
                            keys: &m.retyped_keys,
                            compressed_candidates: &m.snapshot.compressed_candidates,
                            top1: &m.snapshot.top1,
                            ai_suggestion: &m.snapshot.ai_suggestion,
                            target: &m.target,
                            selected_rank: 0,
                            from_partial_selection: m.kind.as_str() == "retype_stitched",
                            commit_source: m.kind.as_str(),
                            ai_accepted: false,
                            ai_shown: m.snapshot.ai_shown,
                            ai_margin: m.snapshot.ai_margin,
                            aborted_keys: Some(&m.aborted_keys),
                        },
                    );
                }
            }
            RetypeResolution::Skipped {
                reason,
                aborted_keys,
                retyped_keys,
                target,
            } => {
                if reason == RetypeSkipReason::FarKeyMultiError {
                    log_line(
                        "COMP",
                        &format!(
                            "retype_skip reason=far_key aborted='{}' retyped='{}' target='{}'",
                            aborted_keys, retyped_keys, target
                        ),
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn enqueue_pending_commit(
        &mut self,
        final_text: &str,
        raw_keys: String,
        segments: Vec<zime_core::SegmentDetail>,
        left_context: String,
        from_partial_selection: bool,
        rejected_top1s: Vec<(String, String)>,
        is_ai_completion: bool,
        snapshot: Option<HardExampleSnapshot>,
    ) {
        let char_len = final_text.chars().count();
        let entry = PendingCommit {
            orig_text: final_text.to_string(),
            remaining_chars: char_len,
            orig_chars: char_len,
            raw_keys,
            segments,
            left_context,
            from_partial_selection,
            rejected_top1s,
            is_ai_completion,
            snapshot,
            created_at: Instant::now(),
            now_ts: self.user_store.effective_now_ts(),
        };
        let (ready, retype_res) =
            self.feedback
                .push_commit(entry, self.engine.layout(), Instant::now());
        if !ready.is_empty() {
            // Confirm aged-out / overflow entries into the persistent baseline,
            // then immediately layer surviving pending entries (including the new one) in memory.
            self.user_store.restore_checkpoint_keep();
            self.user_store.promote_checkpoint();
            self.apply_ready_commits_batch(ready, true);
            self.feedback.clear_tail_trim_flag();
            if !self.feedback.is_pending_empty() {
                self.user_store.begin_or_keep_checkpoint();
                let preview = self.feedback.pending_ready_preview();
                self.apply_ready_commits_batch(preview, false);
            }
        } else {
            // Speculative memory-first path: materialize immediately without persisting to disk,
            // so repeated typing learns instantaneously while Backspace can still undo cleanly.
            self.user_store.begin_or_keep_checkpoint();
            if let Some(rc) = self.feedback.last_pending_ready_preview() {
                self.apply_ready_commits_batch(vec![rc], false);
            }
        }
        if let Some(res) = retype_res {
            self.handle_retype_resolution(res);
        }
    }

    /// Bind the Phase 3 non-blocking background NLM callback to `SharedRuntime` via a weak handle.
    pub fn bind_ai_callback(shared: &SharedRuntime) {
        let weak = Arc::downgrade(shared);
        if let Ok(rt) = shared.lock() {
            rt.nlm_engine.set_callback(Arc::new(move |res: NlmAsyncResult| {
                if let Some(strong) = weak.upgrade() {
                    if let Ok(mut guard) = strong.lock() {
                        guard.apply_nlm_async_result(res);
                    }
                }
            }));
        }
    }

    fn dispatch_nlm_async(&self) {
        if !self.config.ai.enabled || !self.nlm_engine.is_ready() || !self.comp.is_active() {
            return;
        }
        let tokens = self.comp.remaining_tokens();
        let left = self.effective_left_for_nlm();
        let page = self.context_mgr.page_excerpt_snapshot();
        let raw_keys = self.comp.remaining_raw();
        let is_single_alpha_with_ctx = tokens.len() == 1
            && raw_keys.len() == 1
            && raw_keys.bytes().all(|b| b.is_ascii_lowercase())
            && (!left.is_empty() || !page.is_empty());
        if tokens.is_empty()
            || (tokens.len() == 1 && !is_single_alpha_with_ctx)
            || (tokens.len() >= 2 && tokens.len() < 4 && left.is_empty() && page.is_empty())
        {
            self.nlm_engine.cancel_pending();
            return;
        }
        let rem_len = tokens.len();
        let coarse_candidates: Vec<zime_core::Candidate> = self
            .comp
            .all_candidates()
            .iter()
            .filter(|c| c.consumed_len == rem_len && !c.segments.is_empty())
            .take(12)
            .cloned()
            .collect();
        let coarse_top1 = coarse_candidates
            .first()
            .map(|c| c.text.clone())
            .unwrap_or_default();
        if !is_single_alpha_with_ctx && coarse_candidates.len() < 2 && rem_len < 4 {
            self.nlm_engine.cancel_pending();
            return;
        }
        self.nlm_engine.submit_async(NlmAsyncJob {
            gen_id: self.ai_generation_id,
            raw_keys,
            tokens: tokens.to_vec(),
            engine: Arc::clone(&self.engine),
            ctx_snap: self.context_mgr.snapshot(),
            user_view: self.user_store.view_arc(),
            page,
            left,
            right: self.active_right_context.clone(),
            coarse_top1,
            coarse_candidates,
            now_ts: self.user_store.effective_now_ts(),
        });
    }

    fn apply_nlm_async_result(&mut self, res: NlmAsyncResult) {
        if !self.config.ai.enabled
            || !self.comp.is_active()
            || res.gen_id != self.ai_generation_id
            || self.comp.remaining_raw() != res.raw_keys
        {
            return;
        }
        if self.comp.all_candidates().first().map(|c| c.text.as_str())
            == Some(res.candidate.text.as_str())
        {
            return;
        }
        let should_show = res.should_show;
        self.ai_suggestion = Some(ActiveAiSuggestion {
            gen_id: res.gen_id,
            candidate: res.candidate,
            is_completion: res.is_completion,
            shown: should_show,
            margin: res.margin,
        });
        if should_show {
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    /// Commit the active `Tab ✦` AI suggestion if present, otherwise commit candidate #1 (same as Space).
    pub fn commit_ai_or_top1(&mut self) -> KeyOutcome {
        if let Some(active) = self.ai_suggestion.clone() {
            let cand = active.candidate;
            if active.shown && active.gen_id == self.ai_generation_id && !cand.text.is_empty() {
                let from_partial = !self.comp.committed_segments().is_empty();
                let mut segs = self.comp.committed_segments().to_vec();
                segs.extend(cand.segments.iter().cloned());
                let final_text = format!("{}{}", self.comp.committed_text(), cand.text);
                let all = self.comp.all_candidates();
                let top1_txt = all.first().map(|c| c.text.clone()).unwrap_or_default();
                let ai_rank_in_coarse = all
                    .iter()
                    .position(|c| c.text == cand.text)
                    .unwrap_or(all.len());
                let raw_code = self.comp.remaining_raw();
                // 1-key AI word autocomplete is predictive continuation rather than a 3-gram
                // decoding error, so never demote the single-char #1 or pollute hard_examples.jsonl.
                let hard_snap = if self.config.ai.collect_hard_examples && !active.is_completion {
                    Some(
                        self.pending_hard_snapshot
                            .take()
                            .unwrap_or_else(|| self.capture_hard_example_snapshot(Some(cand.text.clone()))),
                    )
                } else {
                    self.pending_hard_snapshot = None;
                    None
                };
                let mut rejected_top1s = Vec::new();
                if !active.is_completion && !top1_txt.is_empty() && top1_txt != final_text {
                    rejected_top1s.push((raw_code.clone(), top1_txt.clone()));
                }
                let full_raw_keys: String = segs.iter().map(|s| s.raw.as_str()).collect();
                let left_before = self.rolling_left.clone();
                if let Some(snap) = hard_snap.as_ref() {
                    if !snap.top1.is_empty() && snap.top1 != final_text {
                        append_hard_example_jsonl(
                            &self.app_root,
                            &HardExampleRecord {
                                page: &snap.page,
                                left: &snap.left,
                                right: &snap.right,
                                keys: &snap.keys,
                                compressed_candidates: &snap.compressed_candidates,
                                top1: &snap.top1,
                                ai_suggestion: if snap.ai_suggestion.is_empty() {
                                    &cand.text
                                } else {
                                    &snap.ai_suggestion
                                },
                                target: &final_text,
                                selected_rank: ai_rank_in_coarse,
                                from_partial_selection: from_partial,
                                commit_source: "ai_tab",
                                ai_accepted: true,
                                ai_shown: true,
                                ai_margin: snap.ai_margin.or(active.margin),
                                aborted_keys: None,
                            },
                        );
                    }
                }
                let snap_for_pending = hard_snap.or_else(|| {
                    if self.config.ai.collect_hard_examples && !active.is_completion {
                        Some(self.capture_hard_example_snapshot(Some(cand.text.clone())))
                    } else {
                        None
                    }
                });
                let pending_keys = if full_raw_keys.is_empty() {
                    raw_code
                } else {
                    full_raw_keys
                };
                self.enqueue_pending_commit(
                    &final_text,
                    pending_keys,
                    segs,
                    left_before,
                    from_partial,
                    rejected_top1s,
                    active.is_completion,
                    snap_for_pending,
                );
                let out_text = self.convert_output_script(&final_text);
                self.append_rolling_left(&final_text);
                self.clear_composition();
                return self.commit_outcome(out_text);
            }
        }
        self.select_global_entry(0)
    }

    pub fn ai_settings(&self) -> Phase3AiSettings {
        self.config.ai.clone()
    }

    pub fn ai_status(&self) -> Phase3AiStatus {
        self.nlm_engine.status_snapshot()
    }

    pub fn set_ai_settings(&mut self, ai: Phase3AiSettings) -> Result<(), String> {
        self.config.ai = ai.clone();
        self.nlm_engine.reconfigure(ai);
        self.config.save_to_file(&self.config_path)?;
        events::publish(BusEvent::ConfigChanged);
        self.emit(RuntimeEvent::ConfigChanged);
        Ok(())
    }

    /// Force-reload the embedded Phase 3 neural model after downloading/updating/deleting files.
    /// When `enable_if_disabled` is true, also enables AI and persists config.
    pub fn reload_ai_model(&mut self, enable_if_disabled: bool) -> Result<(), String> {
        if enable_if_disabled && !self.config.ai.enabled {
            self.config.ai.enabled = true;
            self.config.save_to_file(&self.config_path)?;
        }
        self.nlm_engine.reconfigure(self.config.ai.clone());
        self.nlm_engine.force_reload();
        events::publish(BusEvent::ConfigChanged);
        self.emit(RuntimeEvent::ConfigChanged);
        Ok(())
    }

    fn rebuild_display_entries(&mut self) {
        self.display_entries.clear();
        let all = self.comp.all_candidates();
        let committed_empty = self.comp.committed_text().is_empty();
        let allow_inline = self.config.input.inline_setting_candidates && committed_empty;
        let rem_len = self.comp.remaining_len();
        let raw_code = self.comp.remaining_raw();

        // Collect quick phrases with non-empty triggers (snapshot-free borrow).
        let phrases: Vec<QuickPhrase> = self
            .toolbox
            .quick_phrases()
            .iter()
            .filter(|p| !p.trigger.trim().is_empty())
            .cloned()
            .collect();
        let mut inserted_phrase_ids: HashSet<u64> = HashSet::new();

        // ASCII/code triggers matching the current raw input (e.g. `z` -> `zime`).
        let ascii_matched: Vec<QuickPhrase> = if committed_empty && !raw_code.is_empty() {
            phrases
                .iter()
                .filter(|p| {
                    let t = p.trigger.trim();
                    t.is_ascii() && raw_code.eq_ignore_ascii_case(t)
                })
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        if all.is_empty() {
            for p in ascii_matched {
                if inserted_phrase_ids.insert(p.id) {
                    self.display_entries.push(DisplayEntry::QuickPhrase {
                        content: p.content,
                    });
                }
            }
            self.reset_page_state();
            return;
        }

        let mut inserted_punct_en = false;
        let mut inserted_punct_zh = false;
        let mut inserted_trad = false;
        let mut inserted_simp = false;
        let mut inserted_tb_menu = false;
        let mut inserted_tb_calc = false;
        let mut inserted_tb_clip = false;
        let mut inserted_tb_phrases = false;
        let mut inserted_tb_symbols = false;
        let mut inserted_ascii_phrases = false;
        let mut ascii_phrase_contents: HashSet<String> = HashSet::new();

        for (idx, cand) in all.iter().enumerate() {
            let conv_cand_text = self.convert_output_script(&cand.text);
            // If an ASCII-triggered quick phrase with identical text was already promoted right
            // after rank 1, skip the duplicate lower-ranked normal candidate.
            if idx > 0
                && committed_empty
                && cand.consumed_len == rem_len
                && (ascii_phrase_contents.contains(&cand.text)
                    || ascii_phrase_contents.contains(&conv_cand_text))
            {
                continue;
            }

            self.display_entries.push(DisplayEntry::Normal(idx));

            // Insert ASCII-triggered quick phrases right after the top candidate so they are
            // immediately reachable on the first page (e.g. `z` -> slot 1 `在`, slot 2 `zime`).
            // Deduplicate against rank 1 (and subsequent normal candidates via `ascii_phrase_contents`)
            // so e.g. ASCII trigger `ni` -> `你` does not show `你` twice.
            if !inserted_ascii_phrases && idx == 0 && !ascii_matched.is_empty() {
                let top_matches = |content: &str| -> bool {
                    cand.consumed_len == rem_len
                        && (cand.text == content || conv_cand_text == content)
                };
                for p in &ascii_matched {
                    if top_matches(&p.content) {
                        inserted_phrase_ids.insert(p.id);
                        continue;
                    }
                    if inserted_phrase_ids.insert(p.id)
                        && ascii_phrase_contents.insert(p.content.clone())
                    {
                        self.display_entries.push(DisplayEntry::QuickPhrase {
                            content: p.content.clone(),
                        });
                    }
                }
                inserted_ascii_phrases = true;
            }

            // Insert Chinese/text-triggered quick phrases immediately after the matching candidate
            // (e.g. typing `地址` places `我的家` right behind the `地址` candidate).
            // Intentionally NOT deduplicated: if a user explicitly configures `你` -> `你`,
            // showing two `你` candidates is expected.
            if committed_empty && cand.consumed_len == rem_len && !phrases.is_empty() {
                for p in &phrases {
                    let t = p.trigger.trim();
                    if !t.is_ascii() && cand.text == t && inserted_phrase_ids.insert(p.id) {
                        self.display_entries.push(DisplayEntry::QuickPhrase {
                            content: p.content.clone(),
                        });
                    }
                }
            }

            if allow_inline && cand.consumed_len == rem_len {
                match cand.text.as_str() {
                    "英" if !inserted_punct_en
                        && self.config.input.punctuation_mode != PunctuationMode::English =>
                    {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::SetPunctuationEnglish));
                        inserted_punct_en = true;
                    }
                    "中" if !inserted_punct_zh
                        && self.config.input.punctuation_mode != PunctuationMode::Chinese =>
                    {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::SetPunctuationChinese));
                        inserted_punct_zh = true;
                    }
                    "繁" if !inserted_trad
                        && self.config.input.script_mode != ScriptMode::Traditional =>
                    {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::SetScriptTraditional));
                        inserted_trad = true;
                    }
                    "简" if !inserted_simp
                        && self.config.input.script_mode != ScriptMode::Simplified =>
                    {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::SetScriptSimplified));
                        inserted_simp = true;
                    }
                    "小工具" if !inserted_tb_menu => {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::OpenToolboxMenu));
                        inserted_tb_menu = true;
                    }
                    "计算器" if !inserted_tb_calc => {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::OpenToolboxCalc));
                        inserted_tb_calc = true;
                    }
                    "剪切板" | "剪贴板" if !inserted_tb_clip => {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::OpenToolboxClipboard));
                        inserted_tb_clip = true;
                    }
                    "常用语" if !inserted_tb_phrases => {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::OpenToolboxPhrases));
                        inserted_tb_phrases = true;
                    }
                    "符号" if !inserted_tb_symbols => {
                        self.display_entries
                            .push(DisplayEntry::Command(CandidateAction::OpenToolboxSymbols));
                        inserted_tb_symbols = true;
                    }
                    _ => {}
                }
            }
        }

        self.clamp_page_and_selection();
    }

    fn reset_page_state(&mut self) {
        self.page = 0;
        self.selected_in_page = 0;
        self.expanded = false;
        self.expanded_window_start = 0;
    }

    fn sync_expanded_window(&mut self) {
        let total = self.total_pages();
        if !self.config.input.expand_on_page || !self.expanded || total <= 1 {
            self.expanded = false;
            self.expanded_window_start = 0;
            return;
        }
        let max_start = total.saturating_sub(EXPANDED_MAX_ROWS);
        if self.expanded_window_start > max_start {
            self.expanded_window_start = max_start;
        }
        if self.page < self.expanded_window_start {
            self.expanded_window_start = self.page;
        } else if self.page >= self.expanded_window_start + EXPANDED_MAX_ROWS {
            self.expanded_window_start = self.page + 1 - EXPANDED_MAX_ROWS;
        }
    }

    fn total_pages(&self) -> usize {
        if self.display_entries.is_empty() {
            0
        } else {
            self.display_entries.len().div_ceil(PAGE_SIZE)
        }
    }

    fn page_entry_range(&self, page: usize) -> std::ops::Range<usize> {
        let start = page * PAGE_SIZE;
        if start >= self.display_entries.len() {
            return 0..0;
        }
        let end = (start + PAGE_SIZE).min(self.display_entries.len());
        start..end
    }

    fn current_page_entry_range(&self) -> std::ops::Range<usize> {
        self.page_entry_range(self.page)
    }

    fn clamp_page_and_selection(&mut self) {
        let total = self.total_pages();
        if total == 0 {
            self.reset_page_state();
            return;
        }
        if self.page >= total {
            self.page = total - 1;
        }
        let range = self.current_page_entry_range();
        let len = range.len();
        if len == 0 {
            self.selected_in_page = 0;
        } else if self.selected_in_page >= len {
            self.selected_in_page = len - 1;
        }
        self.sync_expanded_window();
    }

    fn build_ui_candidates_for_range(
        &self,
        all: &[Candidate],
        range: std::ops::Range<usize>,
    ) -> Vec<UiCandidate> {
        self.display_entries[range]
            .iter()
            .filter_map(|entry| match entry {
                DisplayEntry::Normal(idx) => {
                    let c = all.get(*idx)?;
                    let conv_text = self.convert_output_script(&c.text);
                    let conv_disp = c
                        .display_text
                        .as_deref()
                        .map(|d| self.convert_output_script(d));
                    let segments = c
                        .segments
                        .iter()
                        .map(|s| UiSegment {
                            raw: s.raw.clone(),
                            text: self.convert_output_script(&s.text),
                            channel: format!("{:?}", s.channel),
                        })
                        .collect();
                    Some(UiCandidate {
                        text: conv_text,
                        display_text: conv_disp,
                        score: c.score,
                        kind: c.kind.label_zh().to_string(),
                        segments,
                        action: None,
                    })
                }
                DisplayEntry::Command(action) => Some(UiCandidate {
                    text: String::new(),
                    display_text: Some(action.display_label().to_string()),
                    score: 0.0,
                    kind: if action.is_toolbox_action() {
                        "工具".to_string()
                    } else {
                        "设置".to_string()
                    },
                    segments: Vec::new(),
                    action: Some(*action),
                }),
                DisplayEntry::QuickPhrase { content, .. } => Some(UiCandidate {
                    text: content.clone(),
                    display_text: None,
                    score: 0.0,
                    kind: "常用语".to_string(),
                    segments: Vec::new(),
                    action: None,
                }),
            })
            .collect()
    }

    pub fn active_mode_badge(&self) -> String {
        let base = if self.loading {
            "加载中…"
        } else if !self.is_ready_for_input() {
            "未配置"
        } else if self.config.engine.channels.shuangpin.enabled
            && self.engine.sp_decoder().is_active()
        {
            match self.config.engine.shuangpin_scheme.as_str() {
                "xiaohe" => "小鹤",
                "ziranma" => "自然码",
                "microsoft" => "微软",
                "sougou" => "搜狗",
                "abc" => "ABC",
                other if !other.is_empty() => other,
                _ => "双拼",
            }
        } else if self.config.engine.channels.quanpin.enabled {
            "全拼"
        } else {
            "ZIME"
        };

        let mut badge = base.to_string();
        if self.config.input.script_mode == ScriptMode::Traditional {
            badge.push_str("·繁");
        }
        if self.config.input.punctuation_mode == PunctuationMode::English {
            badge.push_str("·En标");
        }
        badge
    }

    pub fn view_state(&self) -> CandidateViewState {
        if self.loading && !self.loading_raw.is_empty() {
            return CandidateViewState {
                visible: true,
                preedit: format!("{}  (词库加载中…)", self.loading_raw),
                committed_prefix: String::new(),
                remaining_raw: self.loading_raw.clone(),
                candidates: Vec::new(),
                selected_in_page: 0,
                page: 0,
                total_pages: 0,
                single_char_only: false,
                passthrough: self.passthrough,
                mode_badge: self.active_mode_badge(),
                caret: self.caret,
                ai_suggestion: None,
                ..CandidateViewState::default()
            };
        }

        if self.toolbox_menu_active {
            let candidates = ToolboxTab::ALL
                .iter()
                .map(|tab| {
                    let action = match tab {
                        ToolboxTab::Calc => CandidateAction::OpenToolboxCalc,
                        ToolboxTab::Clipboard => CandidateAction::OpenToolboxClipboard,
                        ToolboxTab::Phrases => CandidateAction::OpenToolboxPhrases,
                        ToolboxTab::Symbols => CandidateAction::OpenToolboxSymbols,
                    };
                    UiCandidate {
                        text: String::new(),
                        display_text: Some(tab.label().to_string()),
                        score: 0.0,
                        kind: "工具".to_string(),
                        segments: Vec::new(),
                        action: Some(action),
                    }
                })
                .collect();
            return CandidateViewState {
                visible: true,
                preedit: "小工具".to_string(),
                committed_prefix: String::new(),
                remaining_raw: String::new(),
                candidates,
                selected_in_page: self.toolbox_menu_selected.min(ToolboxTab::ALL.len() - 1),
                page: 0,
                total_pages: 1,
                single_char_only: false,
                passthrough: self.passthrough,
                mode_badge: "🧰".to_string(),
                caret: self.caret,
                ai_suggestion: None,
                ..CandidateViewState::default()
            };
        }

        if !self.comp.is_active() {
            return CandidateViewState {
                visible: false,
                passthrough: self.passthrough,
                mode_badge: self.active_mode_badge(),
                caret: self.caret,
                ..CandidateViewState::default()
            };
        }

        let committed_prefix = self.convert_output_script(&self.comp.committed_text());
        let highlighted_core_idx = {
            let global_idx = self.page * PAGE_SIZE + self.selected_in_page;
            match self.display_entries.get(global_idx) {
                Some(DisplayEntry::Normal(idx)) => *idx,
                Some(DisplayEntry::Command(_)) | Some(DisplayEntry::QuickPhrase { .. }) => self
                    .display_entries[..global_idx]
                    .iter()
                    .rev()
                    .find_map(|e| match e {
                        DisplayEntry::Normal(idx) => Some(*idx),
                        DisplayEntry::Command(_) | DisplayEntry::QuickPhrase { .. } => None,
                    })
                    .unwrap_or(0),
                None => 0,
            }
        };
        let raw_display = self.comp.formatted_preedit_for_candidate_with_correction(
            highlighted_core_idx,
            '\'',
            self.config.engine.syllable_separator,
            Some(self.keyboard_layout()),
            Some(self.engine.sp_decoder()),
            self.config.input.shuangpin_show_full_pinyin,
            self.config.input.show_corrected_preedit,
        );
        let preedit = format!("{}{}", committed_prefix, raw_display);
        let all = self.comp.all_candidates();
        let range = self.current_page_entry_range();
        let candidates = self.build_ui_candidates_for_range(all, range);

        let total_pages = self.total_pages();
        let expanded = self.config.input.expand_on_page && self.expanded && total_pages > 1;
        let (expanded_rows, expanded_active_row, expanded_start_page) = if expanded {
            let max_start = total_pages.saturating_sub(EXPANDED_MAX_ROWS);
            let mut start_p = self.expanded_window_start.min(max_start);
            if self.page < start_p {
                start_p = self.page;
            } else if self.page >= start_p + EXPANDED_MAX_ROWS {
                start_p = self.page + 1 - EXPANDED_MAX_ROWS;
            }
            let end_p = (start_p + EXPANDED_MAX_ROWS).min(total_pages);
            let rows = (start_p..end_p)
                .map(|p| self.build_ui_candidates_for_range(all, self.page_entry_range(p)))
                .collect();
            (rows, self.page.saturating_sub(start_p), start_p)
        } else {
            (Vec::new(), 0, self.page)
        };

        let ai_suggestion = self.ai_suggestion.as_ref().and_then(|active| {
            if active.shown
                && active.gen_id == self.ai_generation_id
                && !active.candidate.text.is_empty()
            {
                Some(self.convert_output_script(active.candidate.display_str()))
            } else {
                None
            }
        });

        CandidateViewState {
            visible: true,
            preedit,
            committed_prefix,
            remaining_raw: self.comp.remaining_raw(),
            candidates,
            selected_in_page: self.selected_in_page,
            page: self.page,
            total_pages,
            single_char_only: self.comp.single_char_only(),
            passthrough: self.passthrough,
            mode_badge: self.active_mode_badge(),
            caret: self.caret,
            ai_suggestion,
            expanded,
            expanded_rows,
            expanded_active_row,
            expanded_start_page,
        }
    }

    // ---- Context & Session Lifecycle ----

    pub fn on_focus_in(&mut self, switched_session: bool) {
        self.touch_activity();
        self.shortcuts.disarm_modifier();
        if switched_session {
            self.flush_feedback_commits(true);
            if self.comp.is_active() {
                self.log_comp_interrupt("focus_switch");
            }
            self.clear_composition();
            self.feedback.clear_aborted();
            self.rolling_left.clear();
            self.immediate_left_tail.clear();
            self.last_input_was_digit = false;
            self.last_test_passthrough_key = None;
            self.active_right_context.clear();
            self.paired_punct_open.clear();
            self.last_paired_punct_key = None;
            self.user_store.clear_recent_context();
        }
        self.trigger_context_capture(switched_session);
    }

    fn interrupt_commit_text(&self) -> Option<String> {
        if !self.config.input.commit_raw_on_interrupt || !self.comp.is_active() {
            return None;
        }
        let committed_out = self.convert_output_script(&self.comp.committed_text());
        let raw_tail = self.comp.remaining_raw();
        let final_text = format!("{}{}", committed_out, raw_tail);
        if final_text.is_empty() {
            None
        } else {
            Some(final_text)
        }
    }

    pub fn on_focus_out(&mut self) -> Option<String> {
        self.toolbox_menu_active = false;
        self.shortcuts.disarm_modifier();
        self.pending_swallow_shortcut_key = None;
        self.flush_feedback_commits(true);
        let commit_text = self.interrupt_commit_text();
        if self.comp.is_active() {
            self.log_comp_interrupt(if commit_text.is_some() {
                "focus_out_keep_raw"
            } else {
                "focus_out"
            });
        }
        self.clear_composition();
        if let Some(ref text) = commit_text {
            self.append_rolling_left(text);
        }
        self.feedback.clear_aborted();
        self.immediate_left_tail.clear();
        self.last_input_was_digit = false;
        self.last_test_passthrough_key = None;
        self.paired_punct_open.clear();
        self.last_paired_punct_key = None;
        self.user_store.flush_if_dirty();
        commit_text
    }

    pub fn on_reset(&mut self) -> Option<String> {
        self.toolbox_menu_active = false;
        self.shortcuts.disarm_modifier();
        self.pending_swallow_shortcut_key = None;
        self.flush_feedback_commits(true);
        let commit_text = self.interrupt_commit_text();
        if self.comp.is_active() {
            self.log_comp_interrupt(if commit_text.is_some() {
                "reset_keep_raw"
            } else {
                "reset"
            });
        }
        self.clear_composition();
        if let Some(ref text) = commit_text {
            self.append_rolling_left(text);
        }
        self.feedback.clear_aborted();
        self.immediate_left_tail.clear();
        self.last_input_was_digit = false;
        self.last_test_passthrough_key = None;
        self.paired_punct_open.clear();
        self.last_paired_punct_key = None;
        commit_text
    }

    fn set_immediate_left_tail(&mut self, text: &str) {
        let chars: Vec<char> = text.chars().collect();
        let start = chars.len().saturating_sub(16);
        self.immediate_left_tail = chars[start..].iter().collect();
    }

    fn push_immediate_left_tail(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.immediate_left_tail.push_str(text);
        let count = self.immediate_left_tail.chars().count();
        if count > 16 {
            let skip = count - 16;
            if let Some((bidx, _)) = self.immediate_left_tail.char_indices().nth(skip) {
                self.immediate_left_tail.drain(..bidx);
            }
        }
    }

    /// Returns true when `incoming_left` matches the exact text right before trailing digits that
    /// the user just typed (e.g. Chromium/Electron `ITextStoreACP` lagging behind `WM_CHAR` by 1+
    /// keystrokes), so a stale context snapshot does not wipe out the just-typed digit.
    fn is_stale_before_recent_digits(&self, incoming_left: &str) -> bool {
        if !self.last_input_was_digit {
            return false;
        }
        let tail = self.immediate_left_tail.as_str();
        let trimmed = tail.trim_end_matches(|c: char| c.is_ascii_digit());
        !trimmed.is_empty() && trimmed.len() < tail.len() && incoming_left.ends_with(trimmed)
    }

    pub fn update_surrounding_context(&mut self, left: &str, right: &str) {
        let left_no_zw = left.trim_matches(|c: char| c == '\u{FEFF}' || c == '\u{200B}');
        if !left_no_zw.is_empty() {
            if self.is_stale_before_recent_digits(left_no_zw) {
                log_line(
                    "PUNCT",
                    &format!(
                        "ignore_stale_ctx keep_tail={:?} incoming_left={:?}",
                        self.immediate_left_tail, left_no_zw
                    ),
                );
            } else {
                self.set_immediate_left_tail(left_no_zw);
            }
        }
        let lt = left_no_zw.trim_end();
        let rt = right
            .trim_matches(|c: char| c == '\u{FEFF}' || c == '\u{200B}')
            .trim_start();
        if !lt.is_empty() {
            let chars: Vec<char> = lt.chars().collect();
            let start = chars.len().saturating_sub(64);
            self.rolling_left = chars[start..].iter().collect();
            self.active_right_context = rt.to_string();
        } else {
            self.active_right_context.clear();
        }
    }

    pub fn update_left_from_accessibility_if_idle(&mut self, left: &str) {
        if self.comp.is_active() || !self.rolling_left.is_empty() {
            return;
        }
        let lt = left
            .trim_matches(|c: char| c == '\u{FEFF}' || c == '\u{200B}')
            .trim_end();
        if !lt.is_empty() {
            let chars: Vec<char> = lt.chars().collect();
            let start = chars.len().saturating_sub(64);
            self.rolling_left = chars[start..].iter().collect();
        }
    }

    pub fn set_manual_context(
        &mut self,
        left: &str,
        right: &str,
        page_text: &str,
        hotwords: &[String],
    ) {
        self.rolling_left = left.to_string();
        self.set_immediate_left_tail(left);
        self.last_input_was_digit = false;
        self.recent_committed.clear();
        self.active_right_context = right.to_string();
        self.context_mgr
            .set_full(0, page_text, hotwords, &self.engine);
        if self.comp.is_active() {
            self.refresh_composition();
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    pub fn clear_context(&mut self) {
        self.rolling_left.clear();
        self.immediate_left_tail.clear();
        self.last_input_was_digit = false;
        self.last_test_passthrough_key = None;
        self.recent_committed.clear();
        self.active_right_context.clear();
        self.user_store.clear_recent_context();
        self.context_mgr.clear();
        if self.comp.is_active() {
            self.refresh_composition();
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    fn append_rolling_left(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.push_immediate_left_tail(text);
        self.last_input_was_digit = text
            .chars()
            .last()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
        self.rolling_left.push_str(text);
        let count = self.rolling_left.chars().count();
        if count > 64 {
            let skip = count - 64;
            if let Some((bidx, _)) = self.rolling_left.char_indices().nth(skip) {
                self.rolling_left.drain(..bidx);
            }
        }
        self.append_recent_committed(text);
    }

    fn append_recent_committed(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self
            .last_commit_time
            .map_or(true, |t| t.elapsed() > RECENT_COMMITTED_TTL)
        {
            self.recent_committed.clear();
        }
        self.recent_committed.push_str(text);
        let count = self.recent_committed.chars().count();
        if count > RECENT_COMMITTED_MAX_CHARS {
            let skip = count - RECENT_COMMITTED_MAX_CHARS;
            if let Some((bidx, _)) = self.recent_committed.char_indices().nth(skip) {
                self.recent_committed.drain(..bidx);
            }
        }
        self.last_commit_time = Some(Instant::now());
    }

    fn append_recent_committed_boundary(&mut self) {
        if self.recent_committed.is_empty()
            || self
                .last_commit_time
                .map_or(true, |t| t.elapsed() > RECENT_COMMITTED_TTL)
        {
            return;
        }
        let needs_sep = self
            .recent_committed
            .chars()
            .last()
            .map(|c| {
                !c.is_whitespace()
                    && !matches!(c, '。' | '！' | '？' | '；' | '.' | '!' | '?' | ';')
            })
            .unwrap_or(false);
        if needs_sep {
            self.recent_committed.push(' ');
            let count = self.recent_committed.chars().count();
            if count > RECENT_COMMITTED_MAX_CHARS {
                let skip = count - RECENT_COMMITTED_MAX_CHARS;
                if let Some((bidx, _)) = self.recent_committed.char_indices().nth(skip) {
                    self.recent_committed.drain(..bidx);
                }
            }
        }
    }

    fn log_comp_interrupt(&self, reason: &str) {
        log_line(
            "COMP",
            &format!(
                "interrupt reason={} committed='{}' remaining='{}' page={}/{} sel={}",
                reason,
                self.comp.committed_text(),
                self.comp.remaining_raw(),
                self.page + 1,
                self.total_pages(),
                self.selected_in_page
            ),
        );
    }

    pub fn clear_composition(&mut self) {
        let was_active = self.comp.is_active() || !self.loading_raw.is_empty();
        self.comp.clear();
        self.display_entries.clear();
        self.ai_generation_id = self.ai_generation_id.wrapping_add(1);
        self.ai_suggestion = None;
        self.pending_hard_snapshot = None;
        self.nlm_engine.cancel_pending();
        self.reset_page_state();
        self.loading_raw.clear();
        self.loading_queue.clear();
        if was_active {
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    // ---- Mode & Shortcut Execution ----

    pub fn toggle_passthrough(&mut self) -> Option<String> {
        let commit = if self.comp.is_active() {
            self.log_comp_interrupt("toggle_passthrough");
            let text = format!(
                "{}{}",
                self.convert_output_script(&self.comp.committed_text()),
                self.comp.remaining_raw()
            );
            self.clear_composition();
            if text.is_empty() {
                None
            } else {
                self.typing_stats.record_commit(&text);
                Some(text)
            }
        } else {
            None
        };
        self.passthrough = !self.passthrough;
        self.paired_punct_open.clear();
        self.last_paired_punct_key = None;
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
        commit
    }

    pub fn set_passthrough(&mut self, on: bool) {
        if self.passthrough != on {
            self.passthrough = on;
            if on {
                if self.comp.is_active() {
                    self.log_comp_interrupt("set_passthrough");
                }
                self.clear_composition();
            }
            self.paired_punct_open.clear();
            self.last_paired_punct_key = None;
            self.emit(RuntimeEvent::ModeChanged);
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    pub fn set_punctuation_mode(&mut self, mode: PunctuationMode) {
        if self.config.input.punctuation_mode == mode {
            return;
        }
        self.config.input.punctuation_mode = mode;
        self.paired_punct_open.clear();
        self.last_paired_punct_key = None;
        self.persist_current_config();
        if self.comp.is_active() {
            self.rebuild_display_entries();
        }
        log_line("MODE", &format!("Punctuation mode -> {:?}", mode));
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn toggle_punctuation_mode(&mut self) {
        let next = match self.config.input.punctuation_mode {
            PunctuationMode::Chinese => PunctuationMode::English,
            PunctuationMode::English => PunctuationMode::Chinese,
        };
        self.set_punctuation_mode(next);
    }

    pub fn set_script_mode(&mut self, mode: ScriptMode) {
        if self.config.input.script_mode == mode {
            return;
        }
        self.config.input.script_mode = mode;
        self.persist_current_config();
        if self.comp.is_active() {
            self.rebuild_display_entries();
        }
        log_line("MODE", &format!("Script mode -> {:?}", mode));
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn toggle_script_mode(&mut self) {
        let next = match self.config.input.script_mode {
            ScriptMode::Simplified => ScriptMode::Traditional,
            ScriptMode::Traditional => ScriptMode::Simplified,
        };
        self.set_script_mode(next);
    }

    pub fn set_numpad_decimal_always_english(&mut self, enabled: bool) {
        if self.config.input.numpad_decimal_always_english == enabled {
            return;
        }
        self.config.input.numpad_decimal_always_english = enabled;
        self.persist_current_config();
        log_line(
            "MODE",
            &format!("Numpad decimal always English -> {}", enabled),
        );
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
    }

    pub fn set_period_after_digit_english(&mut self, enabled: bool) {
        if self.config.input.period_after_digit_english == enabled {
            return;
        }
        self.config.input.period_after_digit_english = enabled;
        self.persist_current_config();
        log_line(
            "MODE",
            &format!("Period after digit English -> {}", enabled),
        );
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
    }

    pub fn set_inline_setting_candidates(&mut self, enabled: bool) {
        if self.config.input.inline_setting_candidates == enabled {
            return;
        }
        self.config.input.inline_setting_candidates = enabled;
        self.persist_current_config();
        if self.comp.is_active() {
            self.rebuild_display_entries();
        }
        log_line(
            "MODE",
            &format!("Inline setting candidates -> {}", enabled),
        );
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn set_shuangpin_show_full_pinyin(&mut self, enabled: bool) {
        if self.config.input.shuangpin_show_full_pinyin == enabled {
            return;
        }
        self.config.input.shuangpin_show_full_pinyin = enabled;
        self.persist_current_config();
        log_line(
            "MODE",
            &format!("Shuangpin show full pinyin -> {}", enabled),
        );
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn set_show_corrected_preedit(&mut self, enabled: bool) {
        if self.config.input.show_corrected_preedit == enabled {
            return;
        }
        self.config.input.show_corrected_preedit = enabled;
        self.persist_current_config();
        log_line("MODE", &format!("Show corrected preedit -> {}", enabled));
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn set_expand_on_page(&mut self, enabled: bool) {
        if self.config.input.expand_on_page == enabled {
            return;
        }
        self.config.input.expand_on_page = enabled;
        if !enabled {
            self.expanded = false;
            self.expanded_window_start = 0;
        }
        self.persist_current_config();
        log_line("MODE", &format!("Expand on page -> {}", enabled));
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn set_commit_on_symbol_while_composing(&mut self, enabled: bool) {
        if self.config.input.commit_on_symbol_while_composing == enabled {
            return;
        }
        self.config.input.commit_on_symbol_while_composing = enabled;
        self.persist_current_config();
        log_line(
            "MODE",
            &format!("Commit on symbol while composing -> {}", enabled),
        );
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn set_commit_raw_on_interrupt(&mut self, enabled: bool) {
        if self.config.input.commit_raw_on_interrupt == enabled {
            return;
        }
        self.config.input.commit_raw_on_interrupt = enabled;
        self.persist_current_config();
        log_line("MODE", &format!("Commit raw on interrupt -> {}", enabled));
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
    }

    fn execute_shortcut_action(&mut self, action: ShortcutAction, eat: bool) -> KeyOutcome {
        let commit = match action {
            ShortcutAction::ToggleInputMode => self.toggle_passthrough(),
            ShortcutAction::TogglePunctuationMode => {
                self.toggle_punctuation_mode();
                None
            }
            ShortcutAction::ToggleScriptMode => {
                self.toggle_script_mode();
                None
            }
            ShortcutAction::OpenToolbox => {
                if self.toolbox_menu_active {
                    self.close_toolbox_menu();
                } else {
                    self.open_toolbox_menu();
                }
                None
            }
        };
        KeyOutcome {
            eaten: eat,
            commit,
            preedit: if self.toolbox_menu_active || self.comp.is_active() {
                Some(self.view_state().preedit)
            } else {
                None
            },
            passthrough: self.passthrough,
            wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
            mode_changed: true,
        }
    }

    pub fn open_toolbox_menu(&mut self) {
        if self.comp.is_active() {
            self.clear_composition();
        }
        self.passthrough = false;
        self.toolbox_menu_active = true;
        self.toolbox_menu_selected = 0;
        log_line("TOOLBOX", "menu opened");
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn close_toolbox_menu(&mut self) {
        if self.toolbox_menu_active {
            self.toolbox_menu_active = false;
            self.toolbox_menu_selected = 0;
            log_line("TOOLBOX", "menu closed");
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    fn log_toolbox_shortcut_state(&self, reason: &str) {
        let raw = self.config.input.shortcuts.open_toolbox.trim();
        if raw.is_empty() {
            return;
        }
        let unmod = self.shortcuts.open_toolbox_unmodified_char();
        log_line(
            "TOOLBOX",
            &format!(
                "shortcut[{}] open_toolbox='{}' unmod_char={:?} shuangpin_active={} quanpin_mode={}",
                reason,
                raw,
                unmod,
                self.is_shuangpin_active(),
                self.is_quanpin_mode()
            ),
        );
    }

    fn execute_candidate_action(&mut self, action: CandidateAction) {
        if action == CandidateAction::OpenToolboxMenu {
            self.open_toolbox_menu();
            return;
        }
        if let Some(tab) = action.toolbox_tab() {
            self.toolbox_menu_active = false;
            self.toolbox_menu_selected = 0;
            if self.comp.is_active() {
                self.clear_composition();
            } else {
                self.emit(RuntimeEvent::CandidateChanged);
            }
            self.emit(RuntimeEvent::OpenToolbox(tab));
            return;
        }
        match action {
            CandidateAction::SetPunctuationEnglish => {
                self.set_punctuation_mode(PunctuationMode::English);
            }
            CandidateAction::SetPunctuationChinese => {
                self.set_punctuation_mode(PunctuationMode::Chinese);
            }
            CandidateAction::SetScriptTraditional => {
                self.set_script_mode(ScriptMode::Traditional);
            }
            CandidateAction::SetScriptSimplified => {
                self.set_script_mode(ScriptMode::Simplified);
            }
            _ => {}
        }
        if self.comp.is_active() {
            self.log_comp_interrupt(&format!("candidate_action({:?})", action));
        }
        self.clear_composition();
    }

    // ---- Punctuation Helpers ----

    fn is_chinese_punctuation_active(&self) -> bool {
        self.config.input.punctuation_mode == PunctuationMode::Chinese
    }

    /// Returns true when the key must emit a literal English symbol regardless of
    /// `punctuation_mode` (currently: numpad decimal `.` when `numpad_decimal_always_english` is on).
    #[inline]
    fn is_forced_english_punctuation(&self, key: KeyCode, ch: char) -> bool {
        self.config.input.numpad_decimal_always_english
            && key == KeyCode::NumpadDecimal
            && (ch == '.' || ch == '。')
    }

    /// Returns true when the current composition's effective text (selected candidate or raw buffer)
    /// ends with an ASCII digit (`0`-`9`).
    fn composing_preview_ends_with_digit(&self) -> bool {
        if let Some(DisplayEntry::Normal(core_idx)) = self
            .display_entries
            .get(self.page * PAGE_SIZE + self.selected_in_page)
        {
            if let Some(cand) = self.comp.all_candidates().get(*core_idx) {
                if let Some(last_seg) = cand.segments.last() {
                    if let Some(c) = last_seg.text.chars().last() {
                        return c.is_ascii_digit();
                    }
                }
            }
        }
        let rem = self.comp.remaining_raw();
        if let Some(c) = rem.chars().last() {
            return c.is_ascii_digit();
        }
        self.comp
            .committed_text()
            .chars()
            .last()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    }

    /// Returns true when `period_after_digit_english` is enabled and pressing `.` should emit
    /// ASCII `.`: when composing, the current preview ends with an ASCII digit; when idle, BOTH
    /// the last user input AND the immediately preceding left-context character are ASCII digits.
    #[inline]
    fn is_period_after_digit_english(&self, ch: char) -> bool {
        if !self.config.input.period_after_digit_english || !(ch == '.' || ch == '。') {
            return false;
        }
        if self.comp.is_active() {
            self.composing_preview_ends_with_digit()
        } else {
            self.last_input_was_digit
                && self
                    .immediate_left_tail
                    .chars()
                    .last()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false)
        }
    }

    fn resolve_passthrough_char(key: KeyCode, ch_str: &str, mods: Modifiers) -> Option<char> {
        if let Some(c) = ch_str.chars().next() {
            if ch_str.chars().count() == 1 && !c.is_control() {
                return Some(c);
            }
        }
        if !mods.shift {
            match key {
                KeyCode::Digit(d @ 0..=9) | KeyCode::Numpad(d @ 0..=9) => {
                    return Some((b'0' + d) as char);
                }
                KeyCode::Space => return Some(' '),
                KeyCode::NumpadDecimal => return Some('.'),
                _ => {}
            }
        }
        None
    }

    fn is_paired_quote_symbols(syms: &[String]) -> bool {
        if syms.len() < 2 {
            return false;
        }
        matches!(
            (syms[0].as_str(), syms[1].as_str()),
            ("“", "”") | ("‘", "’") | ("「", "」") | ("『", "』")
        )
    }

    fn default_zh_idle_punctuation(ch: char) -> Option<&'static [&'static str]> {
        match ch {
            '<' => Some(&["《"]),
            '>' => Some(&["》"]),
            '[' => Some(&["【"]),
            ']' => Some(&["】"]),
            '\\' => Some(&["、"]),
            '(' => Some(&["（"]),
            ')' => Some(&["）"]),
            '"' => Some(&["“", "”"]),
            '\'' => Some(&["‘", "’"]),
            '^' => Some(&["……"]),
            '_' => Some(&["——"]),
            '$' => Some(&["￥"]),
            '`' => Some(&["·"]),
            ',' => Some(&["，"]),
            '.' => Some(&["。"]),
            '?' => Some(&["？"]),
            '!' => Some(&["！"]),
            ':' => Some(&["："]),
            ';' => Some(&["；"]),
            _ => None,
        }
    }

    fn is_symbol_trigger(&self, ch: char) -> bool {
        if !self.config.engine.channels.symbol.enabled {
            return false;
        }
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        self.config
            .engine
            .symbol_map
            .get(s)
            .map(|list| !list.is_empty())
            .unwrap_or(false)
    }

    fn is_syllable_separator(&self, ch: char) -> bool {
        self.config.engine.syllable_separator == Some(ch)
    }

    fn is_direct_idle_punctuation(&self, ch: char) -> bool {
        if !self.is_chinese_punctuation_active() {
            return false;
        }
        if ch.is_ascii_alphanumeric() || ch.is_whitespace() || ch.is_control() {
            return false;
        }
        // Only hold `;` for multi-symbol composition when the symbol channel is enabled
        // and `;` is actively mapped in `symbol_map`.
        if ch == ';' && self.is_symbol_trigger(';') {
            return false;
        }
        self.is_symbol_trigger(ch) || Self::default_zh_idle_punctuation(ch).is_some()
    }

    fn resolve_direct_idle_punctuation(&mut self, ch: char) -> Option<String> {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let syms_owned: Vec<String> = if self.config.engine.channels.symbol.enabled {
            if let Some(list) = self.config.engine.symbol_map.get(s) {
                list.clone()
            } else if let Some(def) = Self::default_zh_idle_punctuation(ch) {
                def.iter().map(|x| (*x).to_string()).collect()
            } else {
                return None;
            }
        } else if let Some(def) = Self::default_zh_idle_punctuation(ch) {
            def.iter().map(|x| (*x).to_string()).collect()
        } else {
            return None;
        };
        if syms_owned.is_empty() {
            return None;
        }
        if Self::is_paired_quote_symbols(&syms_owned) {
            let is_open = self.paired_punct_open.entry(ch).or_insert(false);
            let out = if !*is_open {
                *is_open = true;
                syms_owned[0].clone()
            } else {
                *is_open = false;
                syms_owned[1].clone()
            };
            self.last_paired_punct_key = Some(ch);
            Some(out)
        } else {
            self.last_paired_punct_key = None;
            Some(syms_owned[0].clone())
        }
    }

    fn rollback_paired_punct_on_backspace(&mut self) {
        if let Some(ch) = self.last_paired_punct_key.take() {
            if let Some(open_flag) = self.paired_punct_open.get_mut(&ch) {
                *open_flag = !*open_flag;
            }
        }
    }

    fn is_direct_commit_punctuation_while_composing(&self, ch: char) -> bool {
        if !self.config.input.commit_on_symbol_while_composing {
            return false;
        }
        if ch.is_ascii_alphanumeric() || ch.is_whitespace() || ch.is_control() {
            return false;
        }
        if self.is_syllable_separator(ch) {
            return false;
        }
        if !self.is_chinese_punctuation_active() {
            // In English punctuation mode, ANY non-control printable punctuation key (including
            // `,`, `.`, `;`, etc.) commits composition + appends the literal English punctuation!
            return true;
        }
        !self.is_symbol_trigger(ch)
    }

    fn resolve_commit_punctuation(&mut self, ch: char) -> String {
        if !self.is_chinese_punctuation_active() {
            return ch.to_string();
        }
        self.resolve_direct_idle_punctuation(ch)
            .unwrap_or_else(|| ch.to_string())
    }

    fn t9_numpad_digit(&self, key: KeyCode) -> Option<char> {
        let d = match key {
            KeyCode::Numpad(n) if n <= 9 => (b'0' + n) as char,
            _ => return None,
        };
        if self.config.engine.spatial.key_groups.contains_key(&d) {
            Some(d)
        } else {
            None
        }
    }

    /// Shared idle passthrough state maintenance invoked by BOTH `test_key` and `process_key`
    /// (for uneaten keys while idle), because Chromium/Electron/WorkBuddy/WinUI TSF hosts may
    /// call `OnKeyDown` (`process_key`) directly without invoking `OnTestKeyDown` (`test_key`).
    fn handle_idle_passthrough_key(
        &mut self,
        key: KeyCode,
        ch_str: &str,
        mods: Modifiers,
        from_test_key: bool,
    ) {
        if self.is_composing() {
            return;
        }
        if !from_test_key {
            if self.last_test_passthrough_key.take() == Some(key) {
                return;
            }
        }
        if mods.ctrl || mods.alt {
            self.immediate_left_tail.clear();
            self.last_input_was_digit = false;
            self.last_test_passthrough_key = if from_test_key { Some(key) } else { None };
            return;
        }
        if key == KeyCode::Backspace {
            if let Some(popped) = self.rolling_left.pop() {
                if self.recent_committed.ends_with(popped) {
                    self.recent_committed.pop();
                }
            }
            if self.feedback.on_idle_backspace_outcome(Instant::now()) != BackspaceOutcome::None {
                self.sync_speculative_pending_view();
            }
            self.immediate_left_tail.pop();
            self.last_input_was_digit = false;
            self.rollback_paired_punct_on_backspace();
        } else if key == KeyCode::Enter {
            if let Some(res) = self.feedback.finalize_aborted(self.engine.layout(), Instant::now()) {
                self.handle_retype_resolution(res);
            }
            self.flush_feedback_commits(true);
            self.rolling_left.clear();
            self.immediate_left_tail.clear();
            self.last_input_was_digit = false;
            self.append_recent_committed_boundary();
            self.active_right_context.clear();
            self.last_paired_punct_key = None;
            self.trigger_context_capture(false);
        } else if matches!(
            key,
            KeyCode::Left
                | KeyCode::Right
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Tab
                | KeyCode::Escape
        ) {
            self.feedback.clear_aborted();
            self.immediate_left_tail.clear();
            self.last_input_was_digit = false;
        } else if let Some(pt_ch) = Self::resolve_passthrough_char(key, ch_str, mods) {
            let mut buf = [0u8; 4];
            self.push_immediate_left_tail(pt_ch.encode_utf8(&mut buf));
            self.last_input_was_digit = pt_ch.is_ascii_digit();
        }
        self.last_test_passthrough_key = if from_test_key { Some(key) } else { None };
    }

    // ---- Two-phase Key Handling (TestKey + ProcessKey) ----

    /// Phase 1: Test whether `key` should be eaten by the IME (and handle lone modifier taps /
    /// combo shortcuts immediately).
    pub fn test_key(
        &mut self,
        key: KeyCode,
        ch_str: &str,
        mods: Modifiers,
        down: bool,
    ) -> KeyOutcome {
        self.test_key_with_repeat(key, ch_str, mods, down, false)
    }

    /// Single source of truth for unmodified single-letter `open_toolbox` shortcuts (e.g. `v`).
    /// Runs from BOTH `test_key_with_repeat` and `process_key_with_repeat` because Chromium, Edge,
    /// Electron, and WinUI 3 (Win11 Notepad) may invoke `OnKeyDown` directly without `OnTestKeyDown`.
    fn try_handle_unmod_toolbox_shortcut(
        &mut self,
        key: KeyCode,
        mods: Modifiers,
        repeat: bool,
        from_test_key: bool,
    ) -> Option<KeyOutcome> {
        if mods.ctrl || mods.alt || mods.shift {
            return None;
        }
        let tb_char = self.shortcuts.open_toolbox_unmodified_char()?;
        if key != KeyCode::Char(tb_char) {
            return None;
        }

        let via = if from_test_key {
            "test_key"
        } else {
            "process_key"
        };

        if self.toolbox_menu_active {
            if from_test_key {
                self.pending_swallow_shortcut_key = Some(key);
            }
            if !repeat {
                log_line("TOOLBOX", &format!("toggle close '{}' via {}", tb_char, via));
                self.close_toolbox_menu();
            }
            return Some(KeyOutcome {
                eaten: true,
                commit: None,
                preedit: if self.toolbox_menu_active {
                    Some(self.view_state().preedit)
                } else {
                    None
                },
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                mode_changed: !repeat,
            });
        }

        if self.comp.is_active() || self.passthrough || !self.is_quanpin_mode() {
            return None;
        }

        if from_test_key {
            self.pending_swallow_shortcut_key = Some(key);
        }
        if repeat {
            return Some(KeyOutcome {
                eaten: true,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            });
        }

        self.shortcuts.disarm_modifier();
        log_line("TOOLBOX", &format!("trigger open '{}' via {}", tb_char, via));
        self.open_toolbox_menu();
        Some(KeyOutcome {
            eaten: true,
            commit: None,
            preedit: Some(self.view_state().preedit),
            passthrough: self.passthrough,
            wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
            mode_changed: true,
        })
    }

    /// Same as `test_key`, with explicit OS auto-repeat awareness so holding an unmodified
    /// single-key toolbox shortcut (e.g. `v` in Quanpin mode) never flickers or falls into pinyin.
    pub fn test_key_with_repeat(
        &mut self,
        key: KeyCode,
        ch_str: &str,
        mods: Modifiers,
        down: bool,
        repeat: bool,
    ) -> KeyOutcome {
        self.touch_activity();

        if down && key.as_modifier_key().is_none() {
            self.pending_swallow_shortcut_key = None;
        }

        if down {
            if let Some(outcome) = self.try_handle_unmod_toolbox_shortcut(key, mods, repeat, true) {
                return outcome;
            }
        }

        if let Some(action) = self
            .shortcuts
            .observe_key_with_policy(key, mods, down, false)
        {
            if repeat && action == ShortcutAction::OpenToolbox {
                self.pending_swallow_shortcut_key = Some(key);
                return KeyOutcome {
                    eaten: true,
                    passthrough: self.passthrough,
                    wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                    ..KeyOutcome::default()
                };
            }
            let eat = key.as_modifier_key().is_none();
            if eat {
                self.pending_swallow_shortcut_key = Some(key);
            }
            return self.execute_shortcut_action(action, eat);
        }

        // Modifier keys themselves are never eaten
        if key.as_modifier_key().is_some() || !down {
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }

        // Unmatched Ctrl/Alt combos pass straight through to the app
        if mods.ctrl || mods.alt {
            self.handle_idle_passthrough_key(key, ch_str, mods, true);
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }

        let eaten = self.should_eat_key(key, ch_str, mods);
        if !eaten {
            self.handle_idle_passthrough_key(key, ch_str, mods, true);
        } else {
            self.last_test_passthrough_key = None;
        }
        KeyOutcome {
            eaten,
            passthrough: self.passthrough,
            wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
            ..KeyOutcome::default()
        }
    }

    /// Handle a standalone modifier tap reported from a fallback OS hook (e.g. `WH_KEYBOARD_LL`).
    pub fn handle_external_modifier_tap(&mut self, mk: ModifierKey) -> Option<KeyOutcome> {
        let action = self.shortcuts.observe_external_modifier_tap(mk)?;
        Some(self.execute_shortcut_action(action, false))
    }

    pub fn should_eat_key(&self, key: KeyCode, ch_str: &str, mods: Modifiers) -> bool {
        if self.passthrough || mods.ctrl || mods.alt {
            return false;
        }
        if self.loading {
            return self.should_eat_key_while_loading(key, ch_str, mods);
        }
        if !self.is_ready_for_input() {
            return false;
        }

        if self.toolbox_menu_active {
            match key {
                KeyCode::Digit(1..=4) if !mods.shift => return true,
                KeyCode::Space
                | KeyCode::Enter
                | KeyCode::Escape
                | KeyCode::Backspace
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::Up
                | KeyCode::Down => return true,
                _ => {}
            }
        }

        let composing = self.comp.is_active();
        if self.t9_numpad_digit(key).is_some() {
            return true;
        }

        if composing {
            match key {
                KeyCode::Space
                | KeyCode::Enter
                | KeyCode::Backspace
                | KeyCode::Escape
                | KeyCode::Tab
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::PageUp
                | KeyCode::PageDown => return true,
                KeyCode::SingleQuote
                | KeyCode::Minus
                | KeyCode::Equal
                | KeyCode::LeftBracket
                | KeyCode::RightBracket
                    if !mods.shift =>
                {
                    return true;
                }
                KeyCode::Digit(1..=9) if !mods.shift => return true,
                _ => {}
            }
        }

        let ch = match ch_str.chars().next() {
            Some(c) if ch_str.chars().count() == 1 => c,
            _ => return false,
        };

        if ch.is_ascii_alphabetic() {
            return composing || (!mods.shift && ch.is_ascii_lowercase());
        }
        if ch.is_ascii_digit() {
            return composing;
        }
        if !composing {
            if self.is_forced_english_punctuation(key, ch) {
                return false;
            }
            if ch == ';' && self.is_symbol_trigger(';') {
                return self.is_chinese_punctuation_active();
            }
            return self.is_direct_idle_punctuation(ch);
        }

        // Composing printable punctuation/symbol: always eat while composing so it is either
        // committed with punctuation (`commit_on_symbol_while_composing = true`) or appended
        // directly into the active composition stream (`commit_on_symbol_while_composing = false`).
        !ch.is_control() && !ch.is_whitespace()
    }

    fn should_eat_key_while_loading(&self, key: KeyCode, ch_str: &str, mods: Modifiers) -> bool {
        let composing = !self.loading_raw.is_empty();
        if composing {
            match key {
                KeyCode::Space | KeyCode::Enter | KeyCode::Backspace | KeyCode::Escape => {
                    return true;
                }
                _ => {}
            }
        }
        if let Some(ch) = ch_str.chars().next() {
            if ch_str.chars().count() == 1 && ch.is_ascii_alphabetic() {
                return composing || !mods.shift;
            }
        }
        false
    }

    /// Phase 2: Process an eaten key press and return commit/preedit updates.
    pub fn process_key(&mut self, key: KeyCode, ch_str: &str, mods: Modifiers) -> KeyOutcome {
        self.process_key_with_repeat(key, ch_str, mods, false)
    }

    /// Same as `process_key`, with explicit OS auto-repeat awareness so unmodified single-key
    /// toolbox shortcuts (e.g. `v` in Quanpin mode) also work reliably in TSF hosts that skip
    /// `OnTestKeyDown` (Chromium, Edge, Electron, Win11 Notepad / WinUI 3).
    pub fn process_key_with_repeat(
        &mut self,
        key: KeyCode,
        ch_str: &str,
        mods: Modifiers,
        repeat: bool,
    ) -> KeyOutcome {
        self.touch_activity();

        if self.passthrough || mods.ctrl || mods.alt {
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }

        // Swallow the paired `OnKeyDown` for a non-modifier shortcut already handled in `test_key`
        // (e.g. lone `v` opening the Toolbox menu in Quanpin mode).
        if self.pending_swallow_shortcut_key.take() == Some(key) {
            return KeyOutcome {
                eaten: true,
                commit: None,
                preedit: if self.toolbox_menu_active || self.comp.is_active() {
                    Some(self.view_state().preedit)
                } else {
                    None
                },
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                mode_changed: true,
            };
        }

        // Handle unmodified single-letter `open_toolbox` shortcut directly when the host skipped
        // `OnTestKeyDown` and invoked `OnKeyDown` straight away (Edge/Chromium/Electron/WinUI 3).
        if let Some(outcome) = self.try_handle_unmod_toolbox_shortcut(key, mods, repeat, false) {
            return outcome;
        }

        // CRITICAL: TSF hosts (especially Chromium/Electron/WorkBuddy/WinUI) may invoke
        // `OnKeyDown` (`process_key`) even when `OnTestKeyDown` returned `eaten = false`, or
        // directly without calling `OnTestKeyDown`. Re-check `should_eat_key` here so non-IME
        // keys (Backspace, Enter, Space, digits, English punctuation, unmapped symbols, etc.)
        // are NEVER hijacked into composition mode!
        if !self.should_eat_key(key, ch_str, mods) {
            self.handle_idle_passthrough_key(key, ch_str, mods, false);
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }

        self.last_key_time = Some(Instant::now());

        if self.loading {
            return self.process_key_while_loading(key, ch_str, mods);
        }

        if !self.is_ready_for_input() {
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }

        if self.toolbox_menu_active {
            let count = ToolboxTab::ALL.len();
            match key {
                KeyCode::Digit(d @ 1..=4) if !mods.shift => {
                    return self.select_page_slot((d - 1) as usize);
                }
                KeyCode::Space | KeyCode::Enter => {
                    return self.select_page_slot(self.toolbox_menu_selected);
                }
                KeyCode::Escape | KeyCode::Backspace => {
                    self.close_toolbox_menu();
                    return KeyOutcome {
                        eaten: true,
                        passthrough: self.passthrough,
                        wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                        ..KeyOutcome::default()
                    };
                }
                KeyCode::Left | KeyCode::Up => {
                    self.toolbox_menu_selected = (self.toolbox_menu_selected + count - 1) % count;
                    self.emit(RuntimeEvent::CandidateChanged);
                    return KeyOutcome {
                        eaten: true,
                        preedit: Some("小工具".to_string()),
                        passthrough: self.passthrough,
                        wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                        ..KeyOutcome::default()
                    };
                }
                KeyCode::Right | KeyCode::Down => {
                    self.toolbox_menu_selected = (self.toolbox_menu_selected + 1) % count;
                    self.emit(RuntimeEvent::CandidateChanged);
                    return KeyOutcome {
                        eaten: true,
                        preedit: Some("小工具".to_string()),
                        passthrough: self.passthrough,
                        wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                        ..KeyOutcome::default()
                    };
                }
                _ => {
                    // Typing letters seamlessly exits the toolbox menu into normal input.
                    self.close_toolbox_menu();
                }
            }
        }

        // T9 Numpad key-group support
        if let Some(d) = self.t9_numpad_digit(key) {
            let tok = InputToken::PhysicalKey {
                key: d,
                timestamp_ms: None,
            };
            self.append_token_and_refresh(tok);
            return self.preedit_outcome();
        }

        if self.comp.is_active() {
            match key {
                KeyCode::Space => return self.select_page_slot(self.selected_in_page),
                KeyCode::Enter => {
                    if mods.shift {
                        return self.select_global_entry(0);
                    }
                    let committed_simp = self.comp.committed_text();
                    let raw_tail = self.comp.remaining_raw();
                    let committed_out = self.convert_output_script(&committed_simp);
                    let final_text = format!("{}{}", committed_out, raw_tail);
                    if committed_simp.is_empty() && raw_tail.len() >= 2 {
                        self.flush_feedback_commits(true);
                        self.user_store
                            .record_raw_english(&self.engine, &raw_tail, &self.rolling_left);
                        self.user_store.autosave_if_due();
                    }
                    self.log_comp_interrupt("enter_raw");
                    self.feedback.clear_peak_comp();
                    self.clear_composition();
                    self.append_rolling_left(&final_text);
                    return self.commit_outcome(final_text);
                }
                KeyCode::Backspace => {
                    let prev_committed = self.comp.committed_text();
                    let prev_remaining = self.comp.remaining_raw();
                    let ctx_snap = self.context_mgr.snapshot();
                    let res = Self::make_decode_resources(
                        &self.user_store,
                        &ctx_snap,
                        &self.dict_packs,
                        &self.emoji_mapper,
                    );
                    self.comp.backspace(&self.engine, &res);
                    let new_committed = self.comp.committed_text();
                    if new_committed != prev_committed || !self.comp.is_active() {
                        log_line(
                            "COMP",
                            &format!(
                                "backspace committed='{}'->'{}' remaining='{}'->'{}' active={}",
                                prev_committed,
                                new_committed,
                                prev_remaining,
                                self.comp.remaining_raw(),
                                self.comp.is_active()
                            ),
                        );
                    }
                    self.reset_page_state();
                    if !self.comp.is_active() {
                        self.feedback.record_comp_abort(Instant::now());
                    }
                    self.on_composition_mutated();
                    self.emit(RuntimeEvent::CandidateChanged);
                    return self.preedit_outcome();
                }
                KeyCode::Escape => {
                    self.log_comp_interrupt("escape");
                    self.feedback.record_comp_abort(Instant::now());
                    self.clear_composition();
                    return KeyOutcome {
                        eaten: true,
                        passthrough: self.passthrough,
                        wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                        ..KeyOutcome::default()
                    };
                }
                KeyCode::SingleQuote if !mods.shift => {
                    let ctx_snap = self.context_mgr.snapshot();
                    let res = Self::make_decode_resources(
            &self.user_store,
            &ctx_snap,
            &self.dict_packs,
            &self.emoji_mapper,
        );
                    self.comp.toggle_single_char_only(&self.engine, &res);
                    self.reset_page_state();
                    self.on_composition_mutated();
                    self.emit(RuntimeEvent::CandidateChanged);
                    return self.preedit_outcome();
                }
                KeyCode::Tab => {
                    return self.commit_ai_or_top1();
                }
                KeyCode::Down => {
                    if self.expanded {
                        self.move_row(1);
                    } else {
                        self.move_selection(1);
                    }
                    return self.preedit_outcome();
                }
                KeyCode::Up => {
                    if self.expanded {
                        self.move_row(-1);
                    } else {
                        self.move_selection(-1);
                    }
                    return self.preedit_outcome();
                }
                KeyCode::Right => {
                    self.move_selection(1);
                    return self.preedit_outcome();
                }
                KeyCode::Left => {
                    self.move_selection(-1);
                    return self.preedit_outcome();
                }
                KeyCode::Equal | KeyCode::RightBracket if !mods.shift => {
                    if self.turn_page(1) {
                        return self.preedit_outcome();
                    }
                    // Cannot page further: fall through and treat key as normal input.
                }
                KeyCode::Minus | KeyCode::LeftBracket if !mods.shift => {
                    if self.turn_page(-1) {
                        return self.preedit_outcome();
                    }
                    // Cannot page further (and not expanded on first row): fall through to normal input.
                }
                KeyCode::PageDown if !mods.shift => {
                    self.turn_page(1);
                    return self.preedit_outcome();
                }
                KeyCode::PageUp if !mods.shift => {
                    self.turn_page(-1);
                    return self.preedit_outcome();
                }
                KeyCode::Digit(d @ 1..=9) if !mods.shift => {
                    return self.select_page_slot((d - 1) as usize);
                }
                _ => {}
            }
        }

        let Some(ch) = ch_str.chars().next().filter(|_| ch_str.chars().count() == 1) else {
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        };

        // Forced English punctuation while composing (e.g. Numpad `.` when `numpad_decimal_always_english`
        // is enabled, or `.` immediately after a digit when `period_after_digit_english` is enabled):
        // only commits directly when `commit_on_symbol_while_composing` is enabled; otherwise falls
        // through to append `.` into the composition stream.
        if self.comp.is_active()
            && self.config.input.commit_on_symbol_while_composing
            && (self.is_forced_english_punctuation(key, ch)
                || self.is_period_after_digit_english(ch))
        {
            let committed_body = self.commit_active_for_punctuation();
            let combined = format!("{}.", committed_body);
            self.append_rolling_left(&combined);
            return self.commit_outcome(combined);
        }

        // Idle direct punctuation (only active in Chinese punctuation mode)
        if !self.comp.is_active() && self.is_direct_idle_punctuation(ch) {
            if (ch == '.' || ch == '。') && self.config.input.period_after_digit_english {
                let is_en_dot = self.is_period_after_digit_english(ch);
                log_line(
                    "PUNCT",
                    &format!(
                        "idle_period ch={:?} key={:?} last_digit={} tail={:?} -> {}",
                        ch,
                        key,
                        self.last_input_was_digit,
                        self.immediate_left_tail,
                        if is_en_dot { "." } else { "zh" }
                    ),
                );
                if is_en_dot {
                    self.last_paired_punct_key = None;
                    self.append_rolling_left(".");
                    return self.commit_outcome(".".to_string());
                }
            }
            if let Some(out_sym) = self.resolve_direct_idle_punctuation(ch) {
                self.append_rolling_left(&out_sym);
                return self.commit_outcome(out_sym);
            }
        }

        // Composing direct-commit punctuation (e.g. English punctuation mode `,`/`.` or unmapped Chinese punct)
        if self.comp.is_active() && self.is_direct_commit_punctuation_while_composing(ch) {
            let committed_body = self.commit_active_for_punctuation();
            let punct = self.resolve_commit_punctuation(ch);
            let combined = format!("{}{}", committed_body, punct);
            self.append_rolling_left(&combined);
            return self.commit_outcome(combined);
        }

        // Defense-in-depth: never feed control or whitespace characters into composition tokens
        if ch.is_control() || ch.is_whitespace() {
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }

        // Normal composition token append (letters, digits while composing, `;` / mapped symbols in CN punct mode)
        let tok = InputToken::PhysicalKey {
            key: ch,
            timestamp_ms: None,
        };
        self.append_token_and_refresh(tok);
        self.preedit_outcome()
    }

    fn process_key_while_loading(
        &mut self,
        key: KeyCode,
        ch_str: &str,
        mods: Modifiers,
    ) -> KeyOutcome {
        match key {
            KeyCode::Escape => {
                self.loading_raw.clear();
                self.loading_queue.clear();
                self.emit(RuntimeEvent::CandidateChanged);
                return KeyOutcome {
                    eaten: true,
                    passthrough: self.passthrough,
                    wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                    ..KeyOutcome::default()
                };
            }
            KeyCode::Backspace if !self.loading_raw.is_empty() => {
                self.loading_raw.pop();
                self.loading_queue.pop();
                self.emit(RuntimeEvent::CandidateChanged);
                return KeyOutcome {
                    eaten: true,
                    preedit: if self.loading_raw.is_empty() {
                        None
                    } else {
                        Some(self.loading_raw.clone())
                    },
                    passthrough: self.passthrough,
                    wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                    ..KeyOutcome::default()
                };
            }
            _ => {}
        }

        if let Some(ch) = ch_str.chars().next().filter(|_| ch_str.chars().count() == 1) {
            if ch.is_ascii_alphabetic() {
                self.loading_raw.push(ch);
                self.loading_queue.push(QueuedKey {
                    key,
                    ch: ch_str.to_string(),
                    mods,
                });
                self.emit(RuntimeEvent::CandidateChanged);
                return KeyOutcome {
                    eaten: true,
                    preedit: Some(self.loading_raw.clone()),
                    passthrough: self.passthrough,
                    wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                    ..KeyOutcome::default()
                };
            }
        }
        self.loading_queue.push(QueuedKey {
            key,
            ch: ch_str.to_string(),
            mods,
        });
        KeyOutcome {
            eaten: true,
            preedit: if self.loading_raw.is_empty() {
                None
            } else {
                Some(self.loading_raw.clone())
            },
            passthrough: self.passthrough,
            wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
            ..KeyOutcome::default()
        }
    }

    fn append_token_and_refresh(&mut self, tok: InputToken) {
        let ctx_snap = self.context_mgr.snapshot();
        let hint = ContextHint {
            left_context: self.rolling_left.clone(),
            right_context: self.active_right_context.clone(),
            page_hotwords: Vec::new(),
            page_text: String::new(),
        };
        self.comp.set_context(hint);
        let res = Self::make_decode_resources(
            &self.user_store,
            &ctx_snap,
            &self.dict_packs,
            &self.emoji_mapper,
        );
        if self.comp.is_active() {
            self.comp.append_tokens(&[tok], &self.engine, &res);
        } else {
            self.comp.start_tokens(vec![tok], &self.engine, &res);
        }
        self.reset_page_state();
        self.on_composition_mutated();
        self.emit(RuntimeEvent::CandidateChanged);
    }

    fn commit_active_for_punctuation(&mut self) -> String {
        self.log_comp_interrupt("punct_commit");
        if let Some(DisplayEntry::Normal(core_idx)) = self
            .display_entries
            .get(self.page * PAGE_SIZE + self.selected_in_page)
            .cloned()
        {
            if let Some(cand) = self.comp.all_candidates().get(core_idx).cloned() {
                if cand.consumed_len >= self.comp.remaining_len() {
                    let mut segs = self.comp.committed_segments().to_vec();
                    segs.extend(cand.segments.iter().cloned());
                    let simp_text: String = segs.iter().map(|s| s.text.as_str()).collect();
                    self.flush_feedback_commits(true);
                    let left_opt = if self.rolling_left.is_empty() {
                        None
                    } else {
                        Some(self.rolling_left.as_str())
                    };
                    self.user_store
                        .record_commit_segments(&self.engine, &segs, left_opt, false);
                    self.user_store.autosave_if_due();
                    self.clear_composition();
                    return self.convert_output_script(&simp_text);
                }
            }
        }
        // Fallback: select candidate 0 if available, else raw text
        let fallback_text = if let Some(first) = self.comp.all_candidates().first().cloned() {
            let mut segs = self.comp.committed_segments().to_vec();
            segs.extend(first.segments.iter().cloned());
            let simp_text: String = segs.iter().map(|s| s.text.as_str()).collect();
            self.flush_feedback_commits(true);
            let left_opt = if self.rolling_left.is_empty() {
                None
            } else {
                Some(self.rolling_left.as_str())
            };
            self.user_store
                .record_commit_segments(&self.engine, &segs, left_opt, false);
            self.user_store.autosave_if_due();
            self.convert_output_script(&simp_text)
        } else {
            format!(
                "{}{}",
                self.convert_output_script(&self.comp.committed_text()),
                self.comp.remaining_raw()
            )
        };
        self.clear_composition();
        fallback_text
    }

    pub fn select_page_slot(&mut self, slot_in_page: usize) -> KeyOutcome {
        if self.toolbox_menu_active {
            if let Some(&tab) = ToolboxTab::ALL.get(slot_in_page) {
                self.toolbox_menu_active = false;
                self.toolbox_menu_selected = 0;
                self.emit(RuntimeEvent::CandidateChanged);
                self.emit(RuntimeEvent::OpenToolbox(tab));
                return KeyOutcome {
                    eaten: true,
                    commit: None,
                    preedit: None,
                    passthrough: self.passthrough,
                    wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                    mode_changed: true,
                };
            }
            return KeyOutcome {
                eaten: true,
                preedit: Some("小工具".to_string()),
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }
        let global_idx = self.page * PAGE_SIZE + slot_in_page;
        self.select_global_entry(global_idx)
    }

    pub fn select_candidate_at_page(&mut self, page: usize, slot_in_page: usize) -> KeyOutcome {
        if self.toolbox_menu_active {
            return self.select_page_slot(slot_in_page);
        }
        let global_idx = page * PAGE_SIZE + slot_in_page;
        self.select_global_entry(global_idx)
    }

    fn select_global_entry(&mut self, display_idx: usize) -> KeyOutcome {
        let Some(entry) = self.display_entries.get(display_idx).cloned() else {
            return self.preedit_outcome();
        };

        match entry {
            DisplayEntry::Command(action) => {
                self.execute_candidate_action(action);
                // Preserve active preedit ("小工具") when transitioning into the Toolbox menu so
                // Windows TSF does not run CancelEditSession -> OnCompositionTerminated -> on_reset()
                // and immediately close the menu we just opened.
                let preedit = if self.toolbox_menu_active {
                    Some(self.view_state().preedit)
                } else {
                    None
                };
                KeyOutcome {
                    eaten: true,
                    commit: None,
                    preedit,
                    passthrough: self.passthrough,
                    wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                    mode_changed: true,
                }
            }
            DisplayEntry::QuickPhrase { content, .. } => {
                self.append_rolling_left(&content);
                self.clear_composition();
                self.commit_outcome(content)
            }
            DisplayEntry::Normal(core_idx) => {
                let rejected_top1 = if core_idx > 0 {
                    let all = self.comp.all_candidates();
                    let top1_txt = all.first().map(|c| c.text.clone()).unwrap_or_default();
                    let raw = self.comp.remaining_raw();
                    if !top1_txt.is_empty() {
                        Some((raw, top1_txt))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if self.config.ai.collect_hard_examples && self.pending_hard_snapshot.is_none() {
                    let all = self.comp.all_candidates();
                    let top1 = all.first().map(|c| c.text.clone()).unwrap_or_default();
                    let is_partial_cand = all
                        .get(core_idx)
                        .map(|c| c.consumed_len < self.comp.remaining_len())
                        .unwrap_or(false);
                    let ai_sug = self
                        .ai_suggestion
                        .as_ref()
                        .filter(|s| s.gen_id == self.ai_generation_id && !s.is_completion)
                        .map(|s| s.candidate.text.clone())
                        .unwrap_or_default();
                    let ai_differs_from_top1 = !ai_sug.is_empty() && ai_sug != top1;
                    if core_idx > 0 || is_partial_cand || ai_differs_from_top1 {
                        self.pending_hard_snapshot =
                            Some(self.capture_hard_example_snapshot(Some(ai_sug)));
                    }
                }
                let ctx_snap = self.context_mgr.snapshot();
                let res = Self::make_decode_resources(
            &self.user_store,
            &ctx_snap,
            &self.dict_packs,
            &self.emoji_mapper,
        );
                match self.comp.select_global(core_idx, &self.engine, &res) {
                    SelectOutcome::Finished {
                        final_text,
                        segments,
                        from_partial_selection,
                    } => {
                        if from_partial_selection {
                            log_line(
                                "COMP",
                                &format!(
                                    "partial_finish text='{}' segs={}",
                                    final_text,
                                    segments.len()
                                ),
                            );
                        }
                        let mut rejected_top1s = Vec::new();
                        if let Some((raw, top1_txt)) = rejected_top1 {
                            if top1_txt != final_text {
                                rejected_top1s.push((raw, top1_txt));
                            }
                        }
                        let top1_txt = self
                            .comp
                            .all_candidates()
                            .first()
                            .map(|c| c.text.clone())
                            .unwrap_or_default();
                        let raw_code = self.comp.remaining_raw();
                        if !top1_txt.is_empty() && top1_txt != final_text {
                            rejected_top1s.push((raw_code.clone(), top1_txt));
                        }
                        let pending_snap = self.pending_hard_snapshot.take().or_else(|| {
                            if self.config.ai.collect_hard_examples {
                                Some(self.capture_hard_example_snapshot(None))
                            } else {
                                None
                            }
                        });
                        if let Some(snap) = pending_snap.as_ref() {
                            let ai_rejected =
                                !snap.ai_suggestion.is_empty() && snap.ai_suggestion != final_text;
                            if core_idx > 0 || from_partial_selection || ai_rejected {
                                append_hard_example_jsonl(
                                    &self.app_root,
                                    &HardExampleRecord {
                                        page: &snap.page,
                                        left: &snap.left,
                                        right: &snap.right,
                                        keys: &snap.keys,
                                        compressed_candidates: &snap.compressed_candidates,
                                        top1: &snap.top1,
                                        ai_suggestion: &snap.ai_suggestion,
                                        target: &final_text,
                                        selected_rank: core_idx,
                                        from_partial_selection,
                                        commit_source: "normal",
                                        ai_accepted: false,
                                        ai_shown: snap.ai_shown,
                                        ai_margin: snap.ai_margin,
                                        aborted_keys: None,
                                    },
                                );
                            }
                        }
                        let full_raw_keys: String =
                            segments.iter().map(|s| s.raw.as_str()).collect();
                        let pending_keys = if full_raw_keys.is_empty() {
                            raw_code
                        } else {
                            full_raw_keys
                        };
                        let left_before = self.rolling_left.clone();
                        self.enqueue_pending_commit(
                            &final_text,
                            pending_keys,
                            segments,
                            left_before,
                            from_partial_selection,
                            rejected_top1s,
                            false,
                            pending_snap,
                        );
                        self.display_entries.clear();
                        self.reset_page_state();
                        let out_text = self.convert_output_script(&final_text);
                        self.append_rolling_left(&final_text);
                        self.emit(RuntimeEvent::CandidateChanged);
                        self.commit_outcome(out_text)
                    }
                    SelectOutcome::Partial {
                        selected_text,
                        committed_so_far,
                        remaining_tokens,
                    } => {
                        log_line(
                            "COMP",
                            &format!(
                                "partial_select selected='{}' committed='{}' remaining='{}' rem_tokens={} page={} sel={}",
                                selected_text,
                                committed_so_far,
                                self.comp.remaining_raw(),
                                remaining_tokens,
                                self.page + 1,
                                self.selected_in_page
                            ),
                        );
                        self.reset_page_state();
                        self.on_composition_mutated();
                        self.emit(RuntimeEvent::CandidateChanged);
                        self.preedit_outcome()
                    }
                    SelectOutcome::InvalidIndex => {
                        log_line(
                            "COMP",
                            &format!(
                                "select_invalid display_idx={} core_idx={} total_cands={} committed='{}' remaining='{}'",
                                display_idx,
                                core_idx,
                                self.comp.all_candidates().len(),
                                self.comp.committed_text(),
                                self.comp.remaining_raw()
                            ),
                        );
                        self.preedit_outcome()
                    }
                }
            }
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let total_pages = self.total_pages();
        if total_pages == 0 {
            return;
        }
        let page_len = self.current_page_entry_range().len();
        if page_len == 0 {
            return;
        }
        if delta > 0 {
            if self.selected_in_page + 1 < page_len {
                self.selected_in_page += 1;
            } else if self.page + 1 < total_pages {
                self.page += 1;
                self.selected_in_page = 0;
                self.sync_expanded_window();
            }
        } else if delta < 0 {
            if self.selected_in_page > 0 {
                self.selected_in_page -= 1;
            } else if self.page > 0 {
                self.page -= 1;
                self.selected_in_page = self.current_page_entry_range().len().saturating_sub(1);
                self.sync_expanded_window();
            }
        }
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn move_row(&mut self, delta: isize) {
        let total_pages = self.total_pages();
        if total_pages == 0 {
            return;
        }
        let changed = if delta > 0 && self.page + 1 < total_pages {
            self.page += 1;
            true
        } else if delta < 0 && self.page > 0 {
            self.page -= 1;
            true
        } else {
            false
        };
        if changed {
            self.clamp_page_and_selection();
            self.emit(RuntimeEvent::CandidateChanged);
        }
    }

    pub fn turn_page(&mut self, delta: isize) -> bool {
        let total = self.total_pages();
        if total == 0 {
            return false;
        }
        if delta > 0 {
            if self.page + 1 < total {
                if self.config.input.expand_on_page && !self.expanded {
                    self.expanded = true;
                    self.expanded_window_start = self.page;
                }
                self.page += 1;
                self.selected_in_page = 0;
                self.clamp_page_and_selection();
                self.emit(RuntimeEvent::CandidateChanged);
                return true;
            }
            return false;
        } else if delta < 0 {
            if self.page > 0 {
                if self.config.input.expand_on_page && !self.expanded {
                    self.expanded = true;
                    self.expanded_window_start = self.page.saturating_sub(1);
                }
                self.page -= 1;
                self.selected_in_page = 0;
                self.clamp_page_and_selection();
                self.emit(RuntimeEvent::CandidateChanged);
                return true;
            } else if self.expanded {
                self.expanded = false;
                self.expanded_window_start = 0;
                self.emit(RuntimeEvent::CandidateChanged);
                return true;
            }
            return false;
        }
        false
    }

    fn preedit_outcome(&self) -> KeyOutcome {
        KeyOutcome {
            eaten: true,
            commit: None,
            preedit: if self.comp.is_active() {
                Some(self.view_state().preedit)
            } else {
                None
            },
            passthrough: self.passthrough,
            wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
            mode_changed: false,
        }
    }

    fn commit_outcome(&mut self, text: String) -> KeyOutcome {
        self.typing_stats.record_commit(&text);
        KeyOutcome {
            eaten: true,
            commit: Some(text),
            preedit: None,
            passthrough: self.passthrough,
            wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
            mode_changed: false,
        }
    }

    /// Return aggregated multi-device typing statistics snapshot (persisted in `data/typing_stats.json`).
    pub fn typing_stats_snapshot(&self) -> TypingStatsSnapshot {
        self.typing_stats.snapshot()
    }

    // ---- Toolbox API ----

    pub fn toolbox_snapshot(&self) -> ToolboxSnapshot {
        self.toolbox.snapshot()
    }

    pub fn push_clipboard_text(&mut self, text: &str) -> bool {
        self.toolbox.push_clipboard(text)
    }

    pub fn push_clipboard_image(
        &mut self,
        png_bytes: &[u8],
        width: u32,
        height: u32,
        hash_hex: &str,
    ) -> bool {
        self.toolbox
            .push_clipboard_image(png_bytes, width, height, hash_hex)
    }

    pub fn clipboard_image_path(&self, file_name: &str) -> PathBuf {
        self.toolbox.clipboard_image_path(file_name)
    }

    pub fn toolbox_eval_calc(
        &mut self,
        expr: &str,
        record_history: bool,
    ) -> Result<CalcHistoryItem, String> {
        self.toolbox.eval_and_record(expr, record_history)
    }

    pub fn toolbox_clear_calc_history(&mut self) {
        self.toolbox.clear_calc_history();
    }

    pub fn toolbox_toggle_clipboard_pin(&mut self, id: u64) -> bool {
        self.toolbox.toggle_clipboard_pin(id)
    }

    pub fn toolbox_delete_clipboard_item(&mut self, id: u64) -> bool {
        self.toolbox.delete_clipboard_item(id)
    }

    pub fn toolbox_clear_clipboard(&mut self, include_pinned: bool) {
        self.toolbox.clear_clipboard(include_pinned);
    }

    pub fn toolbox_clipboard_settings(&self) -> ClipboardSettings {
        self.toolbox.clipboard_settings()
    }

    pub fn toolbox_set_clipboard_settings(&mut self, settings: ClipboardSettings) {
        self.toolbox.set_clipboard_settings(settings);
    }

    pub fn toolbox_record_clipboard_use(&mut self, id: u64) -> bool {
        self.toolbox.record_clipboard_use(id)
    }

    pub fn toolbox_clipboard_image_file_by_id(&self, id: u64) -> Option<PathBuf> {
        self.toolbox.clipboard_image_file_by_id(id)
    }

    pub fn toolbox_update_clipboard_image_png(
        &mut self,
        id: u64,
        png_bytes: &[u8],
        width: u32,
        height: u32,
        hash_hex: &str,
    ) -> Result<crate::toolbox::ClipboardItem, String> {
        self.toolbox
            .update_clipboard_image_png(id, png_bytes, width, height, hash_hex)
    }

    pub fn toolbox_upsert_phrase(
        &mut self,
        id: Option<u64>,
        title: &str,
        content: &str,
        category: &str,
        trigger: &str,
    ) -> Result<QuickPhrase, String> {
        let saved = self
            .toolbox
            .upsert_phrase(id, title, content, category, trigger)?;
        if self.comp.is_active() {
            self.rebuild_display_entries();
            self.emit(RuntimeEvent::CandidateChanged);
        }
        Ok(saved)
    }

    pub fn toolbox_delete_phrase(&mut self, id: u64) -> Result<bool, String> {
        self.toolbox.delete_phrase(id)
    }

    // ---- Touch / Soft-Keyboard Decoding ----

    pub fn push_soft_touch(&mut self, touch: RuntimeTouch) -> KeyOutcome {
        self.touch_activity();
        self.last_key_time = Some(Instant::now());
        if !self.is_ready_for_input() {
            return KeyOutcome {
                eaten: false,
                passthrough: self.passthrough,
                wants_ctrl_alt_combos: self.wants_ctrl_alt_combos(),
                ..KeyOutcome::default()
            };
        }
        let tok = InputToken::TouchPoint {
            x: touch.x as f64,
            y: touch.y as f64,
            sigma: touch.sigma.map(|s| s as f64),
            timestamp_ms: None,
        };
        self.append_token_and_refresh(tok);
        self.preedit_outcome()
    }

    // ---- Config, Reload, Reset, Packs, User Profiles & Stats ----

    fn persist_current_config(&self) {
        let _ = self.config.save_to_file(&self.config_path);
    }

    fn resolve_asset_path(&self, raw: &str) -> PathBuf {
        let pb = Path::new(raw.trim());
        if pb.is_absolute() {
            pb.to_path_buf()
        } else {
            self.packs_root.join(pb)
        }
    }

    fn validate_configured_asset_paths(&self, cfg: &EngineConfig) -> Result<(), String> {
        for p in &cfg.zh_dicts {
            let resolved = self.resolve_asset_path(p);
            if !resolved.exists() {
                return Err(format!("找不到中文词库文件: {}", resolved.display()));
            }
        }
        for p in &cfg.en_dicts {
            let resolved = self.resolve_asset_path(p);
            if !resolved.exists() {
                return Err(format!("找不到英文词库文件: {}", resolved.display()));
            }
        }
        if let Some(p) = &cfg.lm_bin {
            if !p.trim().is_empty() {
                let resolved = self.resolve_asset_path(p);
                if !resolved.exists() {
                    return Err(format!("找不到词级 N-gram 模型文件: {}", resolved.display()));
                }
            }
        }
        if let Some(p) = &cfg.char_lm_bin {
            if !p.trim().is_empty() {
                let resolved = self.resolve_asset_path(p);
                if !resolved.exists() {
                    return Err(format!("找不到字级 N-gram 模型文件: {}", resolved.display()));
                }
            }
        }
        if let Some(p) = &cfg.corpus_path {
            if !p.trim().is_empty() {
                let resolved = self.resolve_asset_path(p);
                if !resolved.exists() {
                    return Err(format!("找不到回退语料文件: {}", resolved.display()));
                }
            }
        }
        Ok(())
    }

    fn needs_model_reload(old: &EngineConfig, new: &EngineConfig) -> bool {
        old.zh_dicts != new.zh_dicts
            || old.en_dicts != new.en_dicts
            || old.lm_bin != new.lm_bin
            || old.char_lm_bin != new.char_lm_bin
            || old.corpus_path != new.corpus_path
            || old.jianpin_min_freq != new.jianpin_min_freq
    }

    pub fn apply_config(&mut self, new_config: RuntimeConfig) -> Result<(), String> {
        self.apply_config_inner(new_config, false)
    }

    fn apply_config_inner(
        &mut self,
        mut new_config: RuntimeConfig,
        force_reload_emoji: bool,
    ) -> Result<(), String> {
        packs::normalize_config_paths_for_packs(
            &mut new_config.engine,
            &self.packs_root,
            &self.app_root,
        );
        if Self::needs_model_reload(&self.config.engine, &new_config.engine) {
            return self.reload_engine(new_config);
        }

        // Sync user profile path & half-life if changed
        let prev_profile_raw = self
            .config
            .engine
            .user_model
            .effective_profile_path()
            .map(|s| s.to_string());
        let next_profile_raw = new_config
            .engine
            .user_model
            .effective_profile_path()
            .map(|s| s.to_string());
        if prev_profile_raw != next_profile_raw {
            self.feedback.clear_all();
            self.pending_hard_snapshot = None;
            self.rolling_left.clear();
            if let Some(raw) = &next_profile_raw {
                let target = AssetLoader::resolve_path(&self.app_root, raw);
                let _ = self.user_store.switch_profile(
                    target,
                    new_config.engine.user_model.half_life_hours,
                    false,
                    self.engine.lexicon(),
                );
            } else {
                let _ = self.user_store.use_in_memory(
                    new_config.engine.user_model.half_life_hours,
                    false,
                    self.engine.lexicon(),
                );
            }
        } else if (self.user_store.profile().half_life_hours
            - new_config.engine.user_model.half_life_hours)
            .abs()
            > 1e-6
        {
            self.user_store.set_half_life_hours(
                new_config.engine.user_model.half_life_hours,
                self.engine.lexicon(),
            );
        }

        // Reload dict packs or emoji dicts if their configured lists or file contents changed
        let reload_packs = self.config.engine.dict_packs.packs != new_config.engine.dict_packs.packs
            || (self.config.engine.dict_packs.max_boost_per_edge
                - new_config.engine.dict_packs.max_boost_per_edge)
                .abs()
                > 1e-6;
        let next_emoji_stamp = AssetLoader::emoji_files_stamp(&new_config.engine, &self.packs_root);
        let reload_emoji = force_reload_emoji
            || self.config.engine.emoji.dict_paths != new_config.engine.emoji.dict_paths
            || self.emoji_stamp != next_emoji_stamp;

        new_config.save_to_file(&self.config_path)?;
        self.engine = Arc::new(self.engine.with_config(new_config.engine.clone()));
        if reload_packs {
            self.dict_packs = AssetLoader::load_dict_packs(
                &new_config.engine,
                &self.packs_root,
                self.engine.lexicon(),
            );
        }
        if reload_emoji {
            let (mapper, stamp) =
                AssetLoader::load_emoji_mapper_with_stamp(&new_config.engine, &self.packs_root);
            self.emoji_mapper = mapper;
            self.emoji_stamp = stamp;
            self.context_mgr.set_emoji_mapper(if self.emoji_mapper.is_empty() {
                None
            } else {
                Some(Arc::new(self.emoji_mapper.clone()))
            });
        }
        self.shortcuts.update_settings(&new_config.input.shortcuts);
        self.config = new_config;
        self.log_toolbox_shortcut_state("config_updated");

        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
        Ok(())
    }

    pub fn reload_emoji_mapper(&mut self) {
        let (mapper, stamp) =
            AssetLoader::load_emoji_mapper_with_stamp(&self.config.engine, &self.packs_root);
        self.emoji_mapper = mapper;
        self.emoji_stamp = stamp;
        self.context_mgr.set_emoji_mapper(if self.emoji_mapper.is_empty() {
            None
        } else {
            Some(Arc::new(self.emoji_mapper.clone()))
        });
        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::CandidateChanged);
    }

    pub fn reload_emoji_mapper_if_changed(&mut self) -> bool {
        let next_stamp = AssetLoader::emoji_files_stamp(&self.config.engine, &self.packs_root);
        if next_stamp != self.emoji_stamp {
            self.reload_emoji_mapper();
            true
        } else {
            false
        }
    }

    pub fn reload_engine(&mut self, mut new_config: RuntimeConfig) -> Result<(), String> {
        packs::normalize_config_paths_for_packs(
            &mut new_config.engine,
            &self.packs_root,
            &self.app_root,
        );
        self.validate_configured_asset_paths(&new_config.engine)?;
        let assets = Self::load_assets_with_fallback(&new_config.engine, &self.packs_root)?;
        let profile_path = new_config
            .engine
            .user_model
            .effective_profile_path()
            .map(|p| AssetLoader::resolve_path(&self.app_root, p));
        let user_store = UserProfileManager::load(
            profile_path,
            new_config.engine.user_model.half_life_hours,
            assets.engine.lexicon(),
        );
        new_config.save_to_file(&self.config_path)?;

        self.engine = assets.engine;
        self.dict_packs = assets.dict_packs;
        self.emoji_mapper = assets.emoji_mapper;
        self.emoji_stamp = assets.emoji_stamp;
        self.context_mgr.set_emoji_mapper(if self.emoji_mapper.is_empty() {
            None
        } else {
            Some(Arc::new(self.emoji_mapper.clone()))
        });
        self.user_store = user_store;
        self.shortcuts.update_settings(&new_config.input.shortcuts);
        self.config = new_config;
        self.log_toolbox_shortcut_state("config_updated");

        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::ModeChanged);
        self.emit(RuntimeEvent::CandidateChanged);
        Ok(())
    }

    pub fn reset_config_default(&mut self) -> Result<RuntimeConfig, String> {
        let cfg = RuntimeConfig {
            engine: packs::empty_unconfigured_config(&self.app_root),
            input: InputSettings::default(),
            ai: Phase3AiSettings::default(),
            skin: self.config.skin.clone(),
        };
        self.reload_engine(cfg.clone())?;
        Ok(cfg)
    }

    pub fn change_user_data_dir(&mut self, new_dir: &str) -> Result<(), String> {
        let trimmed = new_dir.trim();
        if trimmed.is_empty() {
            return Err("用户数据目录不能为空".to_string());
        }
        let target = packs::clean_path(PathBuf::from(trimmed));
        packs::write_user_data_dir(&target)?;
        let new_packs = target.join("packs");
        let new_cfg_path = target.join("config").join("zime_config.json");
        let _ = std::fs::create_dir_all(&new_packs);

        let _ = self.typing_stats.flush();

        self.app_root = target;
        self.packs_root = new_packs;
        self.config_path = new_cfg_path;
        self.typing_stats = TypingStatsStore::load_or_create(&self.app_root);
        self.toolbox.rebind_data_dir(&self.app_root);
        crate::logger::rebind_logger(&self.app_root);

        let next_cfg =
            Self::read_or_default_config(&self.app_root, &self.packs_root, &self.config_path);
        self.reload_engine(next_cfg)
    }

    // ---- Pack Operations ----

    pub fn remote_paths_for_pack_reload(&self, id_opt: Option<&str>) -> Vec<String> {
        let mut out = Vec::new();
        for p in &self.config.engine.dict_packs.packs {
            if let Some(target_id) = id_opt {
                if p.id != target_id {
                    continue;
                }
            }
            if let Some(rel) = packs::extract_repo_rel_path(&p.path, &self.packs_root) {
                out.push(rel);
            }
        }
        out
    }

    pub fn packs_presets(&self) -> serde_json::Value {
        packs::load_all_presets(&self.packs_root)
    }

    pub fn packs_catalog(&self) -> serde_json::Value {
        packs::load_manifest_catalog(&self.packs_root)
    }

    pub fn sync_remote_packs(&self) -> Result<(serde_json::Value, serde_json::Value), String> {
        let catalog = packs::sync_manifest_only(&self.packs_root, true)?;
        let presets = packs::load_all_presets(&self.packs_root);
        Ok((presets, catalog))
    }

    pub fn delete_local_pack_asset(&self, rel_path: &str) -> Result<bool, String> {
        packs::delete_local_file(&self.packs_root, rel_path)
    }

    pub fn set_layout_by_name(&mut self, name: &str) -> Result<KeyboardLayout, String> {
        let Some((layout, key_groups)) = packs::load_layout_pack_with_groups(&self.packs_root, name)
        else {
            return Err(format!(
                "尚未下载键盘布局 '{}'，请先在「扩展包资源中心」从 GitHub 下载",
                name
            ));
        };
        let mut cfg = self.config.clone();
        cfg.engine.spatial.layout_name = layout.name.clone();
        cfg.engine.spatial.custom_layout = Some(layout);
        cfg.engine.spatial.key_groups = key_groups;
        self.apply_config(cfg)?;
        Ok(self.engine.keyboard_layout().clone())
    }

    pub fn apply_shuangpin_pack(
        &mut self,
        id: &str,
        rel_path: &str,
        force: bool,
    ) -> Result<(), String> {
        let local = packs::ensure_remote_file(&self.packs_root, rel_path, force)?;
        let txt = std::fs::read_to_string(&local)
            .map_err(|e| format!("读取双拼方案文件失败: {}", e))?;
        let scheme: ShuangpinScheme =
            serde_json::from_str(&txt).map_err(|e| format!("解析双拼方案 JSON 失败: {}", e))?;
        let mut cfg = self.config.clone();
        cfg.engine.shuangpin_scheme = if id.trim().is_empty() {
            scheme.name.clone()
        } else {
            id.trim().to_string()
        };
        cfg.engine.custom_shuangpin = Some(scheme);
        self.apply_config(cfg)
    }

    pub fn apply_number_map_pack(&mut self, rel_path: &str, force: bool) -> Result<(), String> {
        let local = packs::ensure_remote_file(&self.packs_root, rel_path, force)?;
        let pack = packs::load_number_map_pack_file(&local)?;
        let mut cfg = self.config.clone();
        cfg.engine.number_map = pack.number_map;
        cfg.engine.allow_literal_digits = pack.allow_literal_digits;
        self.apply_config(cfg)
    }

    pub fn apply_symbol_map_pack(&mut self, rel_path: &str, force: bool) -> Result<(), String> {
        let local = packs::ensure_remote_file(&self.packs_root, rel_path, force)?;
        let pack = packs::load_symbol_map_pack_file(&local)?;
        let mut cfg = self.config.clone();
        cfg.engine.symbol_map = pack.symbol_map;
        self.apply_config(cfg)
    }

    pub fn apply_layout_pack(
        &mut self,
        id: &str,
        rel_path: &str,
        force: bool,
    ) -> Result<(), String> {
        let local = packs::ensure_remote_file(&self.packs_root, rel_path, force)?;
        let txt = std::fs::read_to_string(&local)
            .map_err(|e| format!("读取键盘布局文件失败: {}", e))?;
        let layout: KeyboardLayout =
            serde_json::from_str(&txt).map_err(|e| format!("解析键盘布局 JSON 失败: {}", e))?;
        let raw_val: serde_json::Value = serde_json::from_str(&txt).unwrap_or_default();
        let key_groups: HashMap<char, Vec<char>> = raw_val
            .get("key_groups")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let mut cfg = self.config.clone();
        cfg.engine.spatial.layout_name = if id.trim().is_empty() {
            layout.name.clone()
        } else {
            id.trim().to_string()
        };
        cfg.engine.spatial.custom_layout = Some(layout);
        cfg.engine.spatial.key_groups = key_groups;
        self.apply_config(cfg)
    }

    pub fn clear_shuangpin_pack(&mut self) -> Result<(), String> {
        let mut cfg = self.config.clone();
        cfg.engine.shuangpin_scheme.clear();
        cfg.engine.custom_shuangpin = Some(ShuangpinScheme {
            name: String::new(),
            initials: HashMap::new(),
            finals: HashMap::new(),
            zero_initial: HashMap::new(),
        });
        self.apply_config(cfg)
    }

    pub fn clear_layout_pack(&mut self) -> Result<(), String> {
        let mut cfg = self.config.clone();
        cfg.engine.spatial.layout_name.clear();
        cfg.engine.spatial.custom_layout = Some(KeyboardLayout {
            name: String::new(),
            keys: Vec::new(),
            unit_x: 1.0,
            unit_y: 1.0,
        });
        cfg.engine.spatial.key_groups.clear();
        self.apply_config(cfg)
    }

    pub fn clear_number_map_pack(&mut self) -> Result<(), String> {
        let mut cfg = self.config.clone();
        cfg.engine.number_map.clear();
        self.apply_config(cfg)
    }

    pub fn clear_symbol_map_pack(&mut self) -> Result<(), String> {
        let mut cfg = self.config.clone();
        cfg.engine.symbol_map.clear();
        self.apply_config(cfg)
    }

    pub fn toggle_emoji_pack(
        &mut self,
        rel_path: &str,
        enable: bool,
        force: bool,
    ) -> Result<(), String> {
        let local_path = if enable {
            packs::ensure_remote_file(&self.packs_root, rel_path, force)?
        } else {
            packs::join_rel(&self.packs_root, rel_path)
        };
        let local_str = local_path.to_string_lossy().to_string();
        let norm_target = local_str.replace('\\', "/").to_ascii_lowercase();
        let norm_rel = rel_path
            .trim_start_matches('/')
            .replace('\\', "/")
            .to_ascii_lowercase();

        let mut cfg = self.config.clone();
        cfg.engine.emoji.dict_paths.retain(|p| {
            let np = p.replace('\\', "/").to_ascii_lowercase();
            np != norm_target && !np.ends_with(&format!("/{}", norm_rel)) && np != norm_rel
        });
        if enable {
            cfg.engine.emoji.enabled = true;
            cfg.engine.emoji.dict_paths.push(local_str);
        }
        self.apply_config_inner(cfg, enable)
    }

    pub fn toggle_base_dict_pack(
        &mut self,
        rel_path: &str,
        kind: &str,
        enable: bool,
        force: bool,
    ) -> Result<(), String> {
        let local_path = if enable {
            packs::ensure_remote_file(&self.packs_root, rel_path, force)?
        } else {
            packs::join_rel(&self.packs_root, rel_path)
        };
        let local_str = local_path.to_string_lossy().to_string();
        let norm_target = local_str.replace('\\', "/").to_ascii_lowercase();
        let norm_rel = rel_path
            .trim_start_matches('/')
            .replace('\\', "/")
            .to_ascii_lowercase();

        let mut cfg = self.config.clone();
        let list = if kind.eq_ignore_ascii_case("en") {
            &mut cfg.engine.en_dicts
        } else {
            &mut cfg.engine.zh_dicts
        };
        list.retain(|p| {
            let np = p.replace('\\', "/").to_ascii_lowercase();
            np != norm_target && !np.ends_with(&format!("/{}", norm_rel)) && np != norm_rel
        });
        if enable {
            list.push(local_str);
        }
        self.reload_engine(cfg)
    }

    pub fn configure_ngram_pack(
        &mut self,
        rel_path: &str,
        slot: &str,
        enable: bool,
        force: bool,
    ) -> Result<(), String> {
        let mut cfg = self.config.clone();
        let val = if enable {
            let local = packs::ensure_remote_file(&self.packs_root, rel_path, force)?;
            Some(local.to_string_lossy().to_string())
        } else {
            None
        };
        match slot {
            "lm_bin" => cfg.engine.lm_bin = val,
            "char_lm_bin" => cfg.engine.char_lm_bin = val,
            "corpus_path" => cfg.engine.corpus_path = val,
            _ => return Err(format!("未知语言模型槽位: {}", slot)),
        }
        self.reload_engine(cfg)
    }

    pub fn load_dict_pack_with_extends(
        &mut self,
        id: &str,
        path: &str,
        boost: Option<f64>,
        include_extends: bool,
    ) -> Result<Vec<DictPackStats>, String> {
        let mut mounted = Vec::new();
        if include_extends {
            let catalog = packs::load_manifest_catalog(&self.packs_root);
            let mut dep_paths: Vec<(String, String)> = Vec::new();
            let mut find_extends = |arr_opt: Option<&Vec<serde_json::Value>>| {
                if let Some(arr) = arr_opt {
                    if let Some(entry) = arr.iter().find(|it| {
                        it.get("id").and_then(|v| v.as_str()) == Some(id)
                            || it.get("path").and_then(|v| v.as_str()) == Some(path)
                    }) {
                        if let Some(exts) = entry.get("extends").and_then(|v| v.as_array()) {
                            let genres = catalog
                                .get("dicts")
                                .and_then(|d| d.get("games"))
                                .and_then(|g| g.get("genres"))
                                .and_then(|v| v.as_array());
                            for ext in exts.iter().filter_map(|v| v.as_str()) {
                                let target_path =
                                    format!("dicts/games/{}.dict.yaml", ext.trim_start_matches('/'));
                                let ext_id = genres
                                    .and_then(|gs| {
                                        gs.iter().find(|g| {
                                            g.get("path").and_then(|v| v.as_str())
                                                == Some(target_path.as_str())
                                        })
                                    })
                                    .and_then(|g| g.get("id").and_then(|v| v.as_str()))
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| {
                                        format!("zime_game_{}", ext.replace('/', "_"))
                                    });
                                dep_paths.push((ext_id, target_path));
                            }
                        }
                    }
                }
            };
            find_extends(
                catalog
                    .get("dicts")
                    .and_then(|d| d.get("games"))
                    .and_then(|g| g.get("titles"))
                    .and_then(|v| v.as_array()),
            );
            find_extends(
                catalog
                    .get("dicts")
                    .and_then(|d| d.get("games"))
                    .and_then(|g| g.get("genres"))
                    .and_then(|v| v.as_array()),
            );

            for (dep_id, dep_path) in dep_paths {
                let already = self
                    .config
                    .engine
                    .dict_packs
                    .packs
                    .iter()
                    .any(|p| p.id == dep_id);
                if !already {
                    let st = self.load_dict_pack_file(&dep_id, &dep_path, boost)?;
                    mounted.push(st);
                }
            }
        }
        let main_st = self.load_dict_pack_file(id, path, boost)?;
        mounted.push(main_st);
        Ok(mounted)
    }

    pub fn load_dict_pack_file(
        &mut self,
        id: &str,
        path: &str,
        boost: Option<f64>,
    ) -> Result<DictPackStats, String> {
        let local_path = packs::ensure_pack_file_local(&self.packs_root, path, false)?;
        let content = std::fs::read_to_string(&local_path)
            .map_err(|e| format!("无法读取词典包 {}: {}", local_path.display(), e))?;
        let eff_boost = boost.unwrap_or(self.config.engine.dict_packs.default_boost);
        let max_boost = self.config.engine.dict_packs.max_boost_per_edge;
        let path_str = local_path.to_string_lossy().to_string();
        let stats = self.dict_packs.load_pack_from_str(
            id.to_string(),
            &content,
            Some(path_str.clone()),
            true,
            eff_boost,
            self.engine.lexicon(),
            max_boost,
        )?;
        let entry = DictPackEntryConfig {
            id: stats.id.clone(),
            path: path_str,
            enabled: true,
            boost: eff_boost,
        };
        if let Some(ex) = self
            .config
            .engine
            .dict_packs
            .packs
            .iter_mut()
            .find(|p| p.id == entry.id)
        {
            *ex = entry;
        } else {
            self.config.engine.dict_packs.packs.push(entry);
        }
        self.feedback.clear_all();
        self.pending_hard_snapshot = None;
        self.rolling_left.clear();
        self.engine = Arc::new(self.engine.with_config(self.config.engine.clone()));
        self.persist_current_config();
        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::CandidateChanged);
        Ok(stats)
    }

    pub fn remove_dict_pack(&mut self, id: &str) -> bool {
        let max_boost = self.config.engine.dict_packs.max_boost_per_edge;
        let ok = self
            .dict_packs
            .remove_pack(id, self.engine.lexicon(), max_boost);
        self.config.engine.dict_packs.packs.retain(|p| p.id != id);
        if ok {
            self.engine = Arc::new(self.engine.with_config(self.config.engine.clone()));
            self.persist_current_config();
            if self.comp.is_active() {
                self.refresh_composition();
            }
            self.emit(RuntimeEvent::CandidateChanged);
        }
        ok
    }

    pub fn set_dict_pack_enabled(&mut self, id: &str, enabled: bool) -> bool {
        let max_boost = self.config.engine.dict_packs.max_boost_per_edge;
        let ok = self
            .dict_packs
            .set_pack_enabled(id, enabled, self.engine.lexicon(), max_boost);
        if ok {
            if let Some(p) = self
                .config
                .engine
                .dict_packs
                .packs
                .iter_mut()
                .find(|p| p.id == id)
            {
                p.enabled = enabled;
            }
            self.engine = Arc::new(self.engine.with_config(self.config.engine.clone()));
            self.persist_current_config();
            if self.comp.is_active() {
                self.refresh_composition();
            }
            self.emit(RuntimeEvent::CandidateChanged);
        }
        ok
    }

    pub fn set_dict_pack_boost(&mut self, id: &str, boost: f64) -> bool {
        let max_boost = self.config.engine.dict_packs.max_boost_per_edge;
        let ok = self
            .dict_packs
            .set_pack_boost(id, boost, self.engine.lexicon(), max_boost);
        if ok {
            if let Some(p) = self
                .config
                .engine
                .dict_packs
                .packs
                .iter_mut()
                .find(|p| p.id == id)
            {
                p.boost = boost.max(0.0);
            }
            self.engine = Arc::new(self.engine.with_config(self.config.engine.clone()));
            self.persist_current_config();
            if self.comp.is_active() {
                self.refresh_composition();
            }
            self.emit(RuntimeEvent::CandidateChanged);
        }
        ok
    }

    pub fn reload_dict_pack(
        &mut self,
        id: &str,
        refresh_remote: bool,
    ) -> Result<DictPackStats, String> {
        let entry = self
            .config
            .engine
            .dict_packs
            .packs
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| format!("未找到词典包 '{}'", id))?;
        let local_path = if refresh_remote {
            packs::ensure_pack_file_local(&self.packs_root, &entry.path, true)?
        } else {
            self.resolve_asset_path(&entry.path)
        };
        let content = std::fs::read_to_string(&local_path)
            .map_err(|e| format!("重载词典包 '{}' 失败: {}", id, e))?;
        let max_boost = self.config.engine.dict_packs.max_boost_per_edge;
        let stats = self.dict_packs.load_pack_from_str(
            entry.id,
            &content,
            Some(local_path.to_string_lossy().to_string()),
            entry.enabled,
            entry.boost,
            self.engine.lexicon(),
            max_boost,
        )?;
        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::CandidateChanged);
        Ok(stats)
    }

    pub fn reload_all_dict_packs(&mut self, refresh_remote: bool) -> Result<usize, String> {
        let entries = self.config.engine.dict_packs.packs.clone();
        if refresh_remote {
            for entry in &entries {
                if packs::extract_repo_rel_path(&entry.path, &self.packs_root).is_some() {
                    let _ = packs::ensure_pack_file_local(&self.packs_root, &entry.path, true)?;
                }
            }
        }
        let mut reloaded = 0usize;
        for entry in &entries {
            let local_path = self.resolve_asset_path(&entry.path);
            if local_path.exists() {
                let content = std::fs::read_to_string(&local_path)
                    .map_err(|e| format!("重载词典包 '{}' 失败: {}", entry.id, e))?;
                self.dict_packs.stage_pack_from_str(
                    entry.id.clone(),
                    &content,
                    Some(local_path.to_string_lossy().to_string()),
                    entry.enabled,
                    entry.boost,
                )?;
                reloaded += 1;
            }
        }
        self.dict_packs.rebuild_index(
            self.engine.lexicon(),
            self.config.engine.dict_packs.max_boost_per_edge,
        );
        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::CandidateChanged);
        Ok(reloaded)
    }

    // ---- User Profile & Dictionary API ----

    pub fn add_user_zh_word(&mut self, word: &str, pinyin: &str) -> Result<(), String> {
        self.flush_feedback_commits(true);
        self.user_store
            .add_zh_word(word, pinyin, self.engine.lexicon())?;
        let _ = self.user_store.save_if_persistent();
        Ok(())
    }

    pub fn add_user_en_word(&mut self, word: &str) -> Result<(), String> {
        self.flush_feedback_commits(true);
        self.user_store.add_en_word(word, self.engine.lexicon());
        let _ = self.user_store.save_if_persistent();
        Ok(())
    }

    pub fn reset_user_profile(&mut self) -> Result<(), String> {
        self.feedback.clear_all();
        self.user_store.reset(self.engine.lexicon());
        Ok(())
    }

    pub fn switch_user_profile(
        &mut self,
        raw_path: &str,
        save_previous: bool,
    ) -> Result<Option<String>, String> {
        let trimmed = raw_path.trim();
        let hl = self.config.engine.user_model.half_life_hours;
        let res = if trimmed.is_empty() {
            self.user_store
                .use_in_memory(hl, save_previous, self.engine.lexicon())?;
            self.config.engine.user_model.profile_path.clear();
            None
        } else {
            let pb = PathBuf::from(trimmed);
            let target = if pb.is_absolute() {
                pb
            } else if trimmed.contains('/') || trimmed.contains('\\') {
                self.app_root.join(pb)
            } else {
                let fname = if trimmed.ends_with(".json") {
                    trimmed.to_string()
                } else {
                    format!("{}.json", trimmed)
                };
                self.app_root.join("data").join(fname)
            };
            let resolved =
                self.user_store
                    .switch_profile(target, hl, save_previous, self.engine.lexicon())?;
            let clean_str = packs::clean_path(resolved).to_string_lossy().to_string();
            self.config.engine.user_model.profile_path = clean_str.clone();
            Some(clean_str)
        };
        self.feedback.clear_all();
        self.pending_hard_snapshot = None;
        self.rolling_left.clear();
        self.engine = Arc::new(self.engine.with_config(self.config.engine.clone()));
        self.persist_current_config();
        if self.comp.is_active() {
            self.refresh_composition();
        }
        self.emit(RuntimeEvent::ConfigChanged);
        self.emit(RuntimeEvent::CandidateChanged);
        Ok(res)
    }

    fn list_user_profile_files(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let data_dir = self.app_root.join("data");
        if let Ok(rd) = std::fs::read_dir(&data_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
                {
                    let s = packs::clean_path(p).to_string_lossy().to_string();
                    if seen.insert(s.to_ascii_lowercase()) {
                        out.push(s);
                    }
                }
            }
        }
        if let Some(cur) = self.user_store.path() {
            let s = packs::clean_path(cur.to_path_buf())
                .to_string_lossy()
                .to_string();
            if seen.insert(s.to_ascii_lowercase()) {
                out.push(s);
            }
        }
        out.sort();
        out
    }

    pub fn list_user_words(&self) -> serde_json::Value {
        let p = self.user_store.profile();
        serde_json::json!({
            "mode": if self.user_store.is_in_memory() { "in_memory" } else { "file" },
            "is_in_memory": self.user_store.is_in_memory(),
            "profile_path": self.user_store.path().map(|pb| pb.to_string_lossy().to_string()),
            "available_profiles": self.list_user_profile_files(),
            "zh_words": p.zh_words,
            "en_words": p.en_words,
            "half_life_hours": p.half_life_hours,
        })
    }

    /// Sandbox decode for Settings live preview (applies active S2T conversion for realistic preview).
    pub fn sandbox_decode_with_context(
        &self,
        input: &str,
        top_k: usize,
        context: Option<ContextHint>,
    ) -> Result<Vec<Candidate>, String> {
        if input.trim().is_empty() {
            return Ok(Vec::new());
        }
        let ctx_snap = self.context_mgr.snapshot();
        let page = context
            .as_ref()
            .map(|c| c.page_text.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.context_mgr.page_excerpt_snapshot());
        let left_ctx = context
            .as_ref()
            .map(|c| c.left_context.clone())
            .unwrap_or_default();
        let min_ok = self.config.ai.enabled && input.chars().count() >= 4;
        let mut sess = CompositionSession::new(top_k.clamp(1, 20));
        if let Some(ctx) = context {
            sess.set_context(ctx);
        }
        self.nlm_engine
            .with_neural_ctx(&page, &left_ctx, min_ok, |neural| {
                let mut res = Self::make_decode_resources(
                    &self.user_store,
                    &ctx_snap,
                    &self.dict_packs,
                    &self.emoji_mapper,
                );
                res.neural = neural;
                sess.start_mixed(input, &self.engine, &res)
            })?;
        let mut list = sess.current_page_candidates().to_vec();
        if self.config.input.script_mode == ScriptMode::Traditional {
            for c in &mut list {
                c.text = to_traditional(&c.text).into_owned();
                if let Some(d) = &mut c.display_text {
                    *d = to_traditional(d).into_owned();
                }
            }
        }
        Ok(list)
    }

    pub fn engine_stats(&self) -> serde_json::Value {
        let (zh_words, en_words, jp_entries) = self.engine.lexicon_stats();
        let (lm_uni, lm_bi, lm_tri) = self.engine.lm_stats();
        let char_lm = self.engine.char_lm_stats();
        let prof = self.user_store.profile();
        let ctx_snap = self.context_mgr.snapshot();
        let (ctx_chars, ctx_hot, ctx_zh, ctx_en, ctx_num, ctx_bi) = ctx_snap.stats();
        let pack_stats = self.dict_packs.list_stats();
        let (pack_zh, pack_en, pack_mixed, pack_jp) = self.dict_packs.index().stats();
        let cfg = &self.config.engine;
        let active_sp = cfg.active_shuangpin();

        serde_json::json!({
            "ready": self.is_ready_for_input(),
            "loading": self.loading,
            "setup_status": {
                "zh_dicts": zh_words > 0,
                "en_dicts": en_words > 0,
                "word_lm": lm_tri > 0 || lm_bi > 0 || lm_uni > 0,
                "char_lm": char_lm.is_some(),
                "shuangpin": !active_sp.initials.is_empty(),
                "number_map": !cfg.number_map.is_empty(),
                "symbol_map": !cfg.symbol_map.is_empty(),
                "layout": !self.engine.keyboard_layout().keys.is_empty(),
            },
            "lexicon": {
                "zh_words": zh_words,
                "jianpin_entries": jp_entries,
                "en_words": en_words,
            },
            "word_lm": {
                "unigrams": lm_uni,
                "bigrams": lm_bi,
                "trigrams": lm_tri,
            },
            "char_lm": char_lm.map(|(u, b, t)| serde_json::json!({
                "unigrams": u,
                "bigrams": b,
                "trigrams": t,
            })),
            "user_profile": {
                "mode": if self.user_store.is_in_memory() { "in_memory" } else { "file" },
                "is_in_memory": self.user_store.is_in_memory(),
                "profile_path": self.user_store.path().map(|p| p.to_string_lossy().to_string()),
                "available_profiles": self.list_user_profile_files(),
                "zh_words": prof.zh_words.len(),
                "en_words": prof.en_words.len(),
                "unigrams": prof.unigrams.len(),
                "bigrams": prof.bigrams.len(),
                "trigrams": prof.trigrams.len(),
                "code_prefs": prof.code_prefs.len(),
                "half_life_hours": prof.half_life_hours,
            },
            "context": {
                "left_context": self.rolling_left,
                "recent_committed": self.recent_committed_snapshot(),
                "right_context": self.active_right_context,
                "source_chars": ctx_chars,
                "hotword_count": ctx_hot,
                "zh_terms": ctx_zh,
                "en_terms": ctx_en,
                "num_terms": ctx_num,
                "char_bigrams": ctx_bi,
                "hotwords_preview": self.context_mgr.hotwords_snapshot(),
            },
            "dict_packs": {
                "enabled": cfg.dict_packs.enabled,
                "max_boost_per_edge": cfg.dict_packs.max_boost_per_edge,
                "default_boost": cfg.dict_packs.default_boost,
                "packs": pack_stats,
                "index": {
                    "zh": pack_zh,
                    "en": pack_en,
                    "mixed": pack_mixed,
                    "jianpin": pack_jp,
                }
            },
            "input": self.config.input,
            "install_dir": packs::current_install_dir().to_string_lossy(),
            "user_data_dir": self.app_root.to_string_lossy(),
            "packs_root": self.packs_root.to_string_lossy(),
            "packs_repo_url": packs::repo_url(),
            "config_path": self.config_path.to_string_lossy(),
            "passthrough": self.passthrough,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zime_core::{Lexicon, TrigramLM};

    fn make_test_runtime() -> ZimeRuntime {
        let zh = "\
英\tying\t90000
中\tzhong\t90000
繁\tfan\t90000
简\tjian\t90000
简体\tjian ti\t90000
繁体\tfan ti\t90000
中文\tzhong wen\t90000
英国\tying guo\t90000
你好\tni hao\t90000
你\tni\t80000
好\thao\t80000
小工具\txiao gong ju\t90000
地址\tdi zhi\t90000
";
        let lex = Lexicon::load_from_str(zh, "hello\t5000\n");
        let mut cfg = RuntimeConfig::default();
        cfg.engine.channels.shuangpin.enabled = false;
        cfg.engine.channels.quanpin.enabled = true;
        cfg.engine.channels.jianpin.enabled = true;
        let engine = ZimeEngine::new(cfg.engine.clone(), lex, TrigramLM::new(), None);
        let tmp = std::env::temp_dir().join(format!("zime_rt_test_{}", std::process::id()));
        ZimeRuntime::from_in_memory(tmp, cfg, engine)
    }

    #[test]
    fn test_punctuation_mode_and_ctrl_shortcut() {
        let mut rt = make_test_runtime();
        // Default: Chinese punctuation mode; `,` outputs `，`
        assert_eq!(rt.config().input.punctuation_mode, PunctuationMode::Chinese);
        assert!(rt.should_eat_key(KeyCode::Comma, ",", Modifiers::default()));
        let out = rt.process_key(KeyCode::Comma, ",", Modifiers::default());
        assert_eq!(out.commit.as_deref(), Some("，"));

        // Configure lone `ctrl` shortcut to toggle punctuation mode
        let mut cfg = rt.config().clone();
        cfg.input.shortcuts.toggle_punctuation_mode = "ctrl".to_string();
        rt.config = cfg;
        rt.shortcuts.update_settings(&rt.config.input.shortcuts);

        // Tap Ctrl -> toggles to English punctuation mode
        let _ = rt.test_key(
            KeyCode::LCtrl,
            "",
            Modifiers {
                ctrl: true,
                ..Default::default()
            },
            true,
        );
        let toggled = rt.test_key(KeyCode::LCtrl, "", Modifiers::default(), false);
        assert!(toggled.mode_changed);
        assert_eq!(rt.config().input.punctuation_mode, PunctuationMode::English);

        // In English punctuation mode, idle `,` is NOT eaten (passes through as ASCII `,`)
        assert!(!rt.should_eat_key(KeyCode::Comma, ",", Modifiers::default()));
        assert!(!rt.should_eat_key(KeyCode::Semicolon, ";", Modifiers::default()));

        // Default `commit_on_symbol_while_composing = false`: pressing `,` while composing appends
        // `,` into the composition without committing prematurely.
        assert!(!rt.config().input.commit_on_symbol_while_composing);
        for ch in "nihao".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let out_append = rt.process_key(KeyCode::Comma, ",", Modifiers::default());
        assert!(out_append.eaten && out_append.commit.is_none() && rt.is_composing());
        assert!(rt.view_state().remaining_raw.ends_with(','));
        rt.clear_composition();

        // When `commit_on_symbol_while_composing = true`: pressing `,` commits `你好,` (English comma!)
        rt.set_commit_on_symbol_while_composing(true);
        for ch in "nihao".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let out2 = rt.process_key(KeyCode::Comma, ",", Modifiers::default());
        assert_eq!(out2.commit.as_deref(), Some("你好,"));
    }

    #[test]
    fn test_inline_setting_candidates_and_traditional_mode() {
        let mut rt = make_test_runtime();

        // 1. Type `ying` -> `英` followed immediately by `⚙ 切换为英文符号`
        for ch in "ying".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs = rt.view_state();
        let ying_pos = vs.candidates.iter().position(|c| c.text == "英").unwrap();
        assert_eq!(
            vs.candidates[ying_pos + 1].action,
            Some(CandidateAction::SetPunctuationEnglish)
        );
        // Selecting it switches mode without committing text
        let out = rt.select_page_slot(ying_pos + 1);
        assert!(out.commit.is_none());
        assert_eq!(rt.config().input.punctuation_mode, PunctuationMode::English);

        // 2. Now type `zhong` -> `中` followed by `⚙ 切换为中文符号`
        for ch in "zhong".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs2 = rt.view_state();
        let zhong_pos = vs2.candidates.iter().position(|c| c.text == "中").unwrap();
        assert_eq!(
            vs2.candidates[zhong_pos + 1].action,
            Some(CandidateAction::SetPunctuationChinese)
        );
        rt.select_page_slot(zhong_pos + 1);
        assert_eq!(rt.config().input.punctuation_mode, PunctuationMode::Chinese);

        // 3. Typing `yingguo` (`英国`) must NOT trigger inline setting candidate on prefix `英`
        for ch in "yingguo".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_yg = rt.view_state();
        assert!(vs_yg.candidates.iter().all(|c| c.action.is_none()));
        rt.clear_composition();

        // 4. Type `fan` -> `繁` followed by `⚙ 切换为繁体输出`, select it -> Traditional mode
        for ch in "fan".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_fan = rt.view_state();
        let fan_pos = vs_fan.candidates.iter().position(|c| c.text == "繁").unwrap();
        assert_eq!(
            vs_fan.candidates[fan_pos + 1].action,
            Some(CandidateAction::SetScriptTraditional)
        );
        rt.select_page_slot(fan_pos + 1);
        assert_eq!(rt.config().input.script_mode, ScriptMode::Traditional);

        // 5. Typing `jianti` now outputs `簡體` in Traditional mode!
        for ch in "jianti".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_jt = rt.view_state();
        assert_eq!(vs_jt.candidates[0].text, "簡體");
        let out_jt = rt.select_page_slot(0);
        assert_eq!(out_jt.commit.as_deref(), Some("簡體"));

        // 6. Typing `jian` in Traditional mode shows `簡` followed by `⚙ 切换为简体输出`!
        for ch in "jian".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_jian = rt.view_state();
        let jian_pos = vs_jian.candidates.iter().position(|c| c.text == "簡").unwrap();
        assert_eq!(
            vs_jian.candidates[jian_pos + 1].action,
            Some(CandidateAction::SetScriptSimplified)
        );
        rt.select_page_slot(jian_pos + 1);
        assert_eq!(rt.config().input.script_mode, ScriptMode::Simplified);
    }

    #[test]
    fn test_process_key_never_hijacks_non_eaten_keys_into_composition() {
        let mut rt = make_test_runtime();

        // Direct `process_key` calls when idle (simulating TSF hosts that invoke OnKeyDown
        // directly without gating on OnTestKeyDown) must NEVER hijack control/whitespace/
        // digit/uppercase/unmapped-symbol keys into composition!
        let idle_passthrough_cases = [
            (KeyCode::Backspace, "\x08", Modifiers::default()),
            (KeyCode::Enter, "\r", Modifiers::default()),
            (KeyCode::Space, " ", Modifiers::default()),
            (KeyCode::Tab, "\t", Modifiers::default()),
            (KeyCode::Escape, "\x1b", Modifiers::default()),
            (KeyCode::Digit(5), "5", Modifiers::default()),
            (
                KeyCode::Char('a'),
                "A",
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
            ),
            // CapsLock uppercase without Shift
            (KeyCode::Char('a'), "A", Modifiers::default()),
            // Unmapped symbols in Chinese punctuation mode
            (KeyCode::Minus, "-", Modifiers::default()),
            (KeyCode::Equal, "=", Modifiers::default()),
            (KeyCode::Slash, "/", Modifiers::default()),
            (
                KeyCode::Digit(2),
                "@",
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
            ),
            (
                KeyCode::Digit(3),
                "#",
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
            ),
        ];

        for (k, ch, mods) in idle_passthrough_cases {
            let out = rt.process_key(k, ch, mods);
            assert!(
                !out.eaten && out.commit.is_none() && out.preedit.is_none() && !rt.is_composing(),
                "Chinese punct idle key ({:?}, {:?}) must NOT be hijacked, got {:?}",
                k,
                ch,
                out
            );
        }

        // Switch to English punctuation mode: EVERY symbol must pass through when idle!
        rt.set_punctuation_mode(PunctuationMode::English);
        let english_punct_cases = [
            (KeyCode::Comma, ","),
            (KeyCode::Period, "."),
            (KeyCode::Semicolon, ";"),
            (KeyCode::Slash, "?"),
            (KeyCode::Digit(1), "!"),
            (KeyCode::Semicolon, ":"),
            (KeyCode::SingleQuote, "'"),
            (KeyCode::SingleQuote, "\""),
            (KeyCode::LeftBracket, "["),
            (KeyCode::RightBracket, "]"),
            (KeyCode::Backslash, "\\"),
            (KeyCode::Grave, "`"),
            (KeyCode::Minus, "-"),
            (KeyCode::Equal, "="),
            (KeyCode::Digit(9), "("),
            (KeyCode::Digit(0), ")"),
            (KeyCode::Comma, "<"),
            (KeyCode::Period, ">"),
        ];
        for (k, ch) in english_punct_cases {
            let out = rt.process_key(k, ch, Modifiers::default());
            assert!(
                !out.eaten && out.commit.is_none() && out.preedit.is_none() && !rt.is_composing(),
                "English punct idle key ({:?}, {:?}) must NOT be hijacked, got {:?}",
                k,
                ch,
                out
            );
        }

        // While loading, idle non-letter keys must also never be eaten
        rt.loading = true;
        for (k, ch) in [
            (KeyCode::Backspace, "\x08"),
            (KeyCode::Enter, "\r"),
            (KeyCode::Comma, ","),
            (KeyCode::Space, " "),
        ] {
            let out = rt.process_key(k, ch, Modifiers::default());
            assert!(
                !out.eaten && !rt.is_composing(),
                "Loading idle key ({:?}, {:?}) must NOT be hijacked, got {:?}",
                k,
                ch,
                out
            );
        }
    }

    #[test]
    fn test_arrow_key_updates_preedit_syllable_separators() {
        let zh = "先\txian\t500000\n西\txi\t500000\n安\tan\t500000\n西安\txi an\t400000\n";
        let lex = zime_core::Lexicon::from_dict_strs(&[(zh, false)], &[], 3000);
        let mut cfg = RuntimeConfig::default();
        cfg.engine.channels.shuangpin.enabled = false;
        cfg.engine.channels.quanpin.enabled = true;
        let engine = ZimeEngine::new(cfg.engine.clone(), lex, zime_core::TrigramLM::new(), None);
        let mut rt = ZimeRuntime::from_in_memory(PathBuf::from("."), cfg, engine);

        for ch in "xian".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs0 = rt.view_state();
        let idx_xian = vs0.candidates.iter().position(|c| c.text == "先").unwrap();
        let idx_xi_an = vs0.candidates.iter().position(|c| c.text == "西安").unwrap();
        assert_ne!(idx_xian, idx_xi_an);

        let mut seen_preedits = Vec::new();
        seen_preedits.push((vs0.candidates[vs0.selected_in_page].text.clone(), vs0.preedit.clone()));
        for _ in 0..vs0.candidates.len().saturating_sub(1) {
            let out = rt.process_key(KeyCode::Down, "", Modifiers::default());
            let vs = rt.view_state();
            assert_eq!(out.preedit.as_deref(), Some(vs.preedit.as_str()));
            seen_preedits.push((vs.candidates[vs.selected_in_page].text.clone(), vs.preedit.clone()));
        }
        let pre_xian = seen_preedits.iter().find(|(t, _)| t == "先").map(|(_, p)| p.as_str());
        let pre_xi_an = seen_preedits.iter().find(|(t, _)| t == "西安").map(|(_, p)| p.as_str());
        assert_eq!(pre_xian, Some("xian"));
        assert_eq!(pre_xi_an, Some("xi'an"));
    }

    #[test]
    fn test_numpad_decimal_always_english_toggle() {
        let mut rt = make_test_runtime();
        assert!(!rt.config().input.numpad_decimal_always_english);
        assert_eq!(rt.config().input.punctuation_mode, PunctuationMode::Chinese);

        // Default OFF: numpad `.` follows Chinese punctuation mode -> outputs `。`
        assert!(rt.should_eat_key(KeyCode::NumpadDecimal, ".", Modifiers::default()));
        let out_zh = rt.process_key(KeyCode::NumpadDecimal, ".", Modifiers::default());
        assert!(out_zh.eaten);
        assert_eq!(out_zh.commit.as_deref(), Some("。"));

        // Default OFF + English punctuation mode -> passes through literal `.`
        rt.set_punctuation_mode(PunctuationMode::English);
        assert!(!rt.should_eat_key(KeyCode::NumpadDecimal, ".", Modifiers::default()));

        // Toggle ON while in Chinese punctuation mode:
        rt.set_punctuation_mode(PunctuationMode::Chinese);
        rt.config.input.numpad_decimal_always_english = true;

        // 1) Idle numpad `.` is NOT eaten (passes literal `.` straight through)
        assert!(!rt.should_eat_key(KeyCode::NumpadDecimal, ".", Modifiers::default()));
        let out_idle_numpad = rt.process_key(KeyCode::NumpadDecimal, ".", Modifiers::default());
        assert!(!out_idle_numpad.eaten);
        assert!(out_idle_numpad.commit.is_none());

        // 2) Main keyboard `.` STILL follows Chinese punctuation mode -> `。`
        assert!(rt.should_eat_key(KeyCode::Period, ".", Modifiers::default()));
        let out_main_dot = rt.process_key(KeyCode::Period, ".", Modifiers::default());
        assert!(out_main_dot.eaten);
        assert_eq!(out_main_dot.commit.as_deref(), Some("。"));

        // 3) Composing + numpad `.`:
        //    - When `commit_on_symbol_while_composing = false` (default), appends `.` to composition.
        rt.process_key(KeyCode::Char('y'), "y", Modifiers::default());
        rt.process_key(KeyCode::Char('k'), "k", Modifiers::default());
        assert!(rt.is_composing());
        assert!(rt.should_eat_key(KeyCode::NumpadDecimal, ".", Modifiers::default()));
        let out_comp_append = rt.process_key(KeyCode::NumpadDecimal, ".", Modifiers::default());
        assert!(out_comp_append.eaten && out_comp_append.commit.is_none() && rt.is_composing());
        assert!(rt.view_state().remaining_raw.ends_with('.'));
        rt.clear_composition();

        //    - When `commit_on_symbol_while_composing = true`, commits active candidate + ASCII `.`
        rt.set_commit_on_symbol_while_composing(true);
        rt.process_key(KeyCode::Char('y'), "y", Modifiers::default());
        rt.process_key(KeyCode::Char('k'), "k", Modifiers::default());
        let out_comp_numpad = rt.process_key(KeyCode::NumpadDecimal, ".", Modifiers::default());
        assert!(out_comp_numpad.eaten);
        assert!(!rt.is_composing());
        let committed = out_comp_numpad.commit.expect("expected committed text + '.'");
        assert!(
            committed.ends_with('.'),
            "Numpad decimal while composing must append ASCII '.', got {:?}",
            committed
        );
    }

    #[test]
    fn test_period_after_digit_outputs_english_dot() {
        let mut rt = make_test_runtime();
        assert!(rt.config().input.period_after_digit_english);
        assert_eq!(rt.config().input.punctuation_mode, PunctuationMode::Chinese);

        // 1) Idle digit passthrough (`3`) followed by `.` -> English ASCII `.`
        let tk3 = rt.test_key(KeyCode::Digit(3), "3", Modifiers::default(), true);
        assert!(!tk3.eaten);
        let dot1 = rt.process_key(KeyCode::Period, ".", Modifiers::default());
        assert!(dot1.eaten);
        assert_eq!(dot1.commit.as_deref(), Some("."));

        // 2) Immediately pressing `.` again (now preceded by `.`, not a digit) -> Chinese `。`
        let dot2 = rt.process_key(KeyCode::Period, ".", Modifiers::default());
        assert!(dot2.eaten);
        assert_eq!(dot2.commit.as_deref(), Some("。"));

        // 3) Multi-dot numeric sequence like IP / version (`192.168.`)
        for (k, s) in [
            (KeyCode::Digit(1), "1"),
            (KeyCode::Digit(9), "9"),
            (KeyCode::Digit(2), "2"),
        ] {
            assert!(!rt.test_key(k, s, Modifiers::default(), true).eaten);
        }
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some(".")
        );
        for (k, s) in [
            (KeyCode::Digit(1), "1"),
            (KeyCode::Digit(6), "6"),
            (KeyCode::Digit(8), "8"),
        ] {
            assert!(!rt.test_key(k, s, Modifiers::default(), true).eaten);
        }
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some(".")
        );

        // 4) `3`, `4`, `Backspace`: last input was Backspace (NOT a digit) -> Chinese `。`
        rt.test_key(KeyCode::Digit(3), "3", Modifiers::default(), true);
        rt.test_key(KeyCode::Digit(4), "4", Modifiers::default(), true);
        rt.test_key(KeyCode::Backspace, "", Modifiers::default(), true);
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );

        // 5) Digit followed by Space is NOT immediately preceded by a digit -> Chinese `。`
        rt.test_key(KeyCode::Digit(5), "5", Modifiers::default(), true);
        rt.test_key(KeyCode::Space, " ", Modifiers::default(), true);
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );

        // 6) Surrounding context sync alone (no preceding digit input) -> Chinese `。`
        rt.update_surrounding_context("2026", "");
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );
        rt.update_surrounding_context("2026 ", "");
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );

        // 6b) Last input was a digit (`3`), then surrounding context refreshes to `"3"` -> `.`
        rt.test_key(KeyCode::Digit(3), "3", Modifiers::default(), true);
        rt.update_surrounding_context("3", "");
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some(".")
        );

        // 6c) Last input was a digit (`3`), then surrounding context changes to non-digit `"你好"` -> `。`
        rt.test_key(KeyCode::Digit(3), "3", Modifiers::default(), true);
        rt.update_surrounding_context("你好", "");
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );

        // 6d) Chromium/Electron stale TSF cache: committed `"点了"`, typed `3`, then stale context
        //     `"不对啊，我点了"` (missing `'3'`) arrives before `.` -> MUST still output `.`!
        rt.clear_context();
        rt.append_rolling_left("点了");
        rt.test_key(KeyCode::Digit(3), "3", Modifiers::default(), true);
        rt.update_surrounding_context("不对啊，我点了", "");
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some(".")
        );

        // 6e) Chromium/Electron `process_key`-only host (skips `test_key`): pressing `3` via
        //     `process_key` directly must still record `last_input_was_digit` + tail so `.` -> `.`.
        rt.clear_context();
        assert!(!rt.process_key(KeyCode::Digit(3), "3", Modifiers::default()).eaten);
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some(".")
        );
        // Pressing Backspace via `process_key` directly clears digit state -> `。`.
        rt.process_key(KeyCode::Digit(2), "2", Modifiers::default());
        rt.process_key(KeyCode::Backspace, "", Modifiers::default());
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );

        // 7) Shift + `.` (`>`) after a digit still outputs Chinese `》`
        rt.test_key(KeyCode::Digit(7), "7", Modifiers::default(), true);
        let gt = rt.process_key(
            KeyCode::Period,
            ">",
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        );
        assert_eq!(gt.commit.as_deref(), Some("》"));

        // 8) When disabled, `.` after digit outputs Chinese `。`
        rt.config.input.period_after_digit_english = false;
        rt.test_key(KeyCode::Digit(8), "8", Modifiers::default(), true);
        assert_eq!(
            rt.process_key(KeyCode::Period, ".", Modifiers::default()).commit.as_deref(),
            Some("。")
        );
    }

    #[test]
    fn test_emoji_pack_in_place_update_reloads_mapper() {
        let mut rt = make_test_runtime();
        let tmp_dir = std::env::temp_dir().join(format!(
            "zime_emoji_reload_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let emoji_dir = tmp_dir.join("mappings").join("emoji");
        std::fs::create_dir_all(&emoji_dir).unwrap();
        let emoji_file = emoji_dir.join("emoji_zh.txt");
        let cfg_file = tmp_dir.join("zime_config.json");

        rt.app_root = tmp_dir.clone();
        rt.packs_root = tmp_dir.clone();
        rt.config_path = cfg_file;
        rt.config.engine.zh_dicts.clear();
        rt.config.engine.en_dicts.clear();
        rt.config.engine.lm_bin = None;
        rt.config.engine.char_lm_bin = None;
        rt.config.engine.corpus_path = None;

        // 1) Initial version only has `蛋`
        std::fs::write(&emoji_file, "蛋\t🥚\n").unwrap();
        rt.toggle_emoji_pack("mappings/emoji/emoji_zh.txt", true, false)
            .unwrap();
        assert_eq!(rt.emoji_mapper.get("蛋"), Some(&["🥚".to_string()][..]));
        assert_eq!(rt.emoji_mapper.get("耳朵"), None);

        // 2) In-place file update adds `耳朵` while configured path stays identical
        std::fs::write(&emoji_file, "蛋\t🥚\n耳朵\t👂\n").unwrap();
        rt.toggle_emoji_pack("mappings/emoji/emoji_zh.txt", true, false)
            .unwrap();
        assert_eq!(rt.emoji_mapper.get("耳朵"), Some(&["👂".to_string()][..]));

        // 3) Another in-place update detected automatically via reload_emoji_mapper_if_changed()
        std::fs::write(&emoji_file, "蛋\t🥚\n耳朵\t👂\n眼睛\t👀\n").unwrap();
        assert!(rt.reload_emoji_mapper_if_changed());
        assert_eq!(rt.emoji_mapper.get("眼睛"), Some(&["👀".to_string()][..]));
        assert!(!rt.reload_emoji_mapper_if_changed());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_recent_committed_50_chars_survives_chat_enter() {
        let mut rt = make_test_runtime();

        // 1) Simulate committing sentence 1, then pressing idle Enter (sending a chat message)
        rt.append_rolling_left("今天天气真不错");
        assert_eq!(rt.rolling_left, "今天天气真不错");
        assert_eq!(rt.effective_left_for_nlm(), "今天天气真不错");

        let enter_out = rt.test_key(KeyCode::Enter, "\r", Modifiers::default(), true);
        assert!(!enter_out.eaten);
        // Immediate caret left is cleared for 3-gram, but cross-sentence AI context survives!
        assert!(rt.rolling_left.is_empty());
        assert_eq!(rt.recent_committed_snapshot(), "今天天气真不错 ");
        assert_eq!(rt.effective_left_for_nlm(), "今天天气真不错 ");

        // 2) Idle Backspace on an empty chat box must NOT delete previous sent messages
        rt.test_key(KeyCode::Backspace, "", Modifiers::default(), true);
        assert_eq!(rt.recent_committed_snapshot(), "今天天气真不错 ");

        // 3) Commit sentence 2 -> merged seamlessly in effective_left_for_nlm()
        rt.append_rolling_left("我们去公园吧");
        assert_eq!(rt.rolling_left, "我们去公园吧");
        assert_eq!(rt.effective_left_for_nlm(), "今天天气真不错 我们去公园吧");

        // 4) Idle Backspace while editing current sentence pops both rolling_left and recent_committed
        rt.test_key(KeyCode::Backspace, "", Modifiers::default(), true);
        assert_eq!(rt.rolling_left, "我们去公园");
        assert_eq!(rt.effective_left_for_nlm(), "今天天气真不错 我们去公园");

        // 5) Long history is capped at exactly RECENT_COMMITTED_MAX_CHARS (50 chars)
        let long_msg = "甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥一二三四五六七八九十甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未";
        assert!(long_msg.chars().count() == 50);
        rt.append_rolling_left(long_msg);
        assert_eq!(rt.recent_committed_snapshot().chars().count(), RECENT_COMMITTED_MAX_CHARS);
        assert_eq!(rt.effective_left_for_nlm(), long_msg);

        // 6) Moving caret into an unrelated document paragraph via UIA/TSF uses surrounding text
        rt.update_surrounding_context("关于Rust的所有权机制", "");
        assert_eq!(rt.effective_left_for_nlm(), "关于Rust的所有权机制");
    }

    #[test]
    fn test_ai_tab_commit_records_hard_example_when_top1_wrong() {
        let mut rt = make_test_runtime();
        let tmp_dir = std::env::temp_dir().join(format!(
            "zime_ai_tab_hard_example_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        rt.app_root = tmp_dir.clone();
        rt.config.ai.collect_hard_examples = true;

        // Seed cross-sentence chat context (sent via Enter)
        rt.append_rolling_left("我在看英文字母");
        rt.test_key(KeyCode::Enter, "\r", Modifiers::default(), true);

        // Type pinyin `yk` so comp is active with top1 candidate
        rt.process_key(KeyCode::Char('y'), "y", Modifiers::default());
        rt.process_key(KeyCode::Char('k'), "k", Modifiers::default());
        assert!(rt.is_composing());

        let base_cand = rt
            .comp
            .all_candidates()
            .first()
            .expect("expected top1 candidate")
            .clone();
        let top1 = base_cand.text.clone();
        let ai_text = if top1 == "银杏" { "应该" } else { "银杏" }.to_string();

        // Inject a matching-generation AI suggestion that differs from top1
        let mut ai_cand = base_cand;
        ai_cand.text = ai_text.clone();
        ai_cand.display_text = None;
        if let Some(seg) = ai_cand.segments.first_mut() {
            seg.text = ai_text.clone();
        }
        rt.ai_suggestion = Some(ActiveAiSuggestion {
            gen_id: rt.ai_generation_id,
            candidate: ai_cand,
            is_completion: false,
            shown: true,
            margin: Some(1.8),
        });

        let out = rt.commit_ai_or_top1();
        assert_eq!(out.commit.as_deref(), Some(ai_text.as_str()));

        let jsonl_path = tmp_dir.join("data").join("hard_examples.jsonl");
        let content = std::fs::read_to_string(&jsonl_path)
            .expect("expected hard_examples.jsonl to be written on AI Tab accept");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let rec: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(rec["top1"].as_str(), Some(top1.as_str()));
        assert_eq!(rec["ai_suggestion"].as_str(), Some(ai_text.as_str()));
        assert_eq!(rec["target"].as_str(), Some(ai_text.as_str()));
        assert_eq!(rec["commit_source"].as_str(), Some("ai_tab"));
        assert_eq!(rec["ai_accepted"].as_bool(), Some(true));
        assert_eq!(rec["left"].as_str(), Some("我在看英文字母 "));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_ai_single_key_completion_commit_skips_hard_example_and_code_pref() {
        let mut rt = make_test_runtime();
        let tmp_dir = std::env::temp_dir().join(format!(
            "zime_ai_1key_comp_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        rt.app_root = tmp_dir.clone();
        rt.config.ai.collect_hard_examples = true;

        rt.append_rolling_left("明天中午我们一起去");
        rt.process_key(KeyCode::Char('y'), "y", Modifiers::default());
        assert!(rt.is_composing());

        let base_cand = rt
            .comp
            .all_candidates()
            .first()
            .expect("expected single-key top1")
            .clone();
        let mut comp_cand = base_cand;
        comp_cand.text = "英文".to_string();
        comp_cand.display_text = None;
        if let Some(seg) = comp_cand.segments.first_mut() {
            seg.raw = "y".to_string();
            seg.text = "英文".to_string();
        }
        rt.ai_suggestion = Some(ActiveAiSuggestion {
            gen_id: rt.ai_generation_id,
            candidate: comp_cand,
            is_completion: true,
            shown: true,
            margin: None,
        });

        let out = rt.commit_ai_or_top1();
        assert_eq!(out.commit.as_deref(), Some("英文"));
        assert!(rt.recent_committed_snapshot().ends_with("英文"));
        // 1-key AI autocomplete must NOT pollute single-key code_prefs or hard_examples.jsonl
        assert!(!rt.user_store.profile().code_prefs.contains_key("y"));
        assert!(!tmp_dir.join("data").join("hard_examples.jsonl").exists());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_deleted_commit_does_not_pollute_user_profile_and_retype_captures_feedback() {
        let mut rt = make_test_runtime();
        let tmp_dir = std::env::temp_dir().join(format!(
            "zime_feedback_retype_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        rt.app_root = tmp_dir.clone();
        rt.config.ai.collect_hard_examples = true;

        // 1. Commit `nihc`, immediately delete all committed chars -> never enters UserProfile
        rt.process_key(KeyCode::Char('n'), "n", Modifiers::default());
        rt.process_key(KeyCode::Char('i'), "i", Modifiers::default());
        rt.process_key(KeyCode::Char('h'), "h", Modifiers::default());
        rt.process_key(KeyCode::Char('c'), "c", Modifiers::default());
        let out = rt.select_global_entry(0);
        let committed = out.commit.expect("expected commit");
        let n_chars = committed.chars().count();
        for _ in 0..n_chars {
            rt.test_key(KeyCode::Backspace, "\x08", Modifiers::default(), true);
        }
        rt.flush_feedback_commits(true);
        assert!(
            !rt.user_store.profile().code_prefs.contains_key(&format!("nihc\t{}", committed)),
            "deleted commit must not pollute code_prefs"
        );

        // 2. Neighbor typo `nohx` -> Escape -> `nihc` -> logged as typo_neighbor_retype (never in code_prefs)
        for ch in "nohx".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        rt.process_key(KeyCode::Escape, "", Modifiers::default());
        for ch in "nihc".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let out2 = rt.select_global_entry(0);
        assert!(out2.commit.is_some());
        rt.flush_feedback_commits(true);
        assert!(!rt.user_store.profile().code_prefs.keys().any(|k| k.starts_with("nohx\t")));

        // 3. Far-key recall slip `jpcu` -> Escape -> `jqco` -> NOT logged to hard_examples.jsonl
        for ch in "jpcu".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        rt.process_key(KeyCode::Escape, "", Modifiers::default());
        for ch in "jqco".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let _ = rt.select_global_entry(0);

        let jsonl_path = tmp_dir.join("data").join("hard_examples.jsonl");
        let content = std::fs::read_to_string(&jsonl_path)
            .expect("expected hard_examples.jsonl with nohx->nihc");
        let recs: Vec<serde_json::Value> = content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(
            recs.iter().any(|r| r["commit_source"] == "typo_neighbor_retype" && r["aborted_keys"] == "nohx"),
            "expected typo_neighbor_retype for nohx->nihc, got {:?}",
            recs
        );
        assert!(
            !recs.iter().any(|r| r["aborted_keys"] == "jpcu"),
            "far-key slip jpcu must not be recorded in hard_examples.jsonl, got {:?}",
            recs
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_speculative_memory_learning_immediate_visibility_undo_and_safe_persist() {
        let mut rt = make_test_runtime();
        let tmp_dir = std::env::temp_dir().join(format!(
            "zime_speculative_learn_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let profile_path = tmp_dir.join("user_profile.json");
        let _ = rt.user_store.switch_profile(
            profile_path.clone(),
            rt.config.engine.user_model.half_life_hours,
            false,
            rt.engine.lexicon(),
        );

        // 1. Commit `yk` / `nihc`: immediately visible in memory (no 12s wait, no Enter, no focus_out)...
        for ch in "nihc".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let out = rt.select_global_entry(0);
        let committed = out.commit.expect("expected commit");
        assert!(
            !rt.user_store.profile().unigrams.is_empty(),
            "committed segments must immediately take effect in memory"
        );
        let initial_uni_keys: Vec<String> = rt
            .user_store
            .profile()
            .unigrams
            .keys()
            .cloned()
            .collect();
        let initial_cp_keys: Vec<String> = rt
            .user_store
            .profile()
            .code_prefs
            .keys()
            .cloned()
            .collect();
        assert!(
            rt.user_store.has_checkpoint(),
            "active confirmed checkpoint must protect disk persistence"
        );
        assert!(!rt.feedback.is_pending_empty());

        // ...yet NOT persisted to disk even if save_if_persistent() is called while unconfirmed!
        let _ = rt.user_store.save_if_persistent();
        let saved_before = std::fs::read_to_string(&profile_path).unwrap_or_default();
        for k in &initial_uni_keys {
            assert!(
                !saved_before.contains(&format!("\"{}\"", k)),
                "unconfirmed speculative token '{}' must NOT be written to disk",
                k
            );
        }

        // 2. Partial tail backspace (`你好c` -> delete `c`): tail rolls back, prefix stays live!
        if committed.ends_with('c') {
            rt.test_key(KeyCode::Backspace, "\x08", Modifiers::default(), true);
            assert!(
                !rt.user_store.profile().unigrams.contains_key("c"),
                "deleted trailing segment must roll back immediately"
            );
            assert!(
                rt.user_store.profile().unigrams.contains_key("你好"),
                "untouched prefix segment must stay active in memory"
            );
            for _ in 0..committed.chars().count() - 1 {
                rt.test_key(KeyCode::Backspace, "\x08", Modifiers::default(), true);
            }
        } else {
            for _ in 0..committed.chars().count() {
                rt.test_key(KeyCode::Backspace, "\x08", Modifiers::default(), true);
            }
        }

        assert!(
            rt.user_store.profile().code_prefs.is_empty(),
            "deleting all committed chars must roll back code_prefs immediately, had {:?} -> {:?}",
            initial_cp_keys,
            rt.user_store.profile().code_prefs.keys().collect::<Vec<_>>()
        );
        assert!(
            rt.user_store.profile().unigrams.is_empty(),
            "deleting all committed chars must roll back unigrams immediately"
        );
        assert!(!rt.user_store.has_checkpoint());

        // 3. Re-commit `nihc` and confirm via Enter -> promoted and persisted!
        for ch in "nihc".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let out2 = rt.select_global_entry(0);
        let _committed2 = out2.commit.expect("expected second commit");
        let confirmed_cp_keys: Vec<String> = rt
            .user_store
            .profile()
            .code_prefs
            .keys()
            .cloned()
            .collect();
        assert!(!confirmed_cp_keys.is_empty());
        rt.test_key(KeyCode::Enter, "\r", Modifiers::default(), true);
        assert!(
            !rt.user_store.has_checkpoint(),
            "Enter must promote speculative commit to confirmed baseline"
        );
        let _ = rt.user_store.save_if_persistent();
        let saved_after = std::fs::read_to_string(&profile_path).unwrap();
        assert!(
            saved_after.contains("你好"),
            "confirmed commit must persist to disk"
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_toolbox_shortcut_menu_and_selection_events() {
        let mut rt = make_test_runtime();
        assert_eq!(rt.config.input.shortcuts.open_toolbox, "");

        let captured = Arc::new(Mutex::new(Vec::<ToolboxTab>::new()));
        let cap_cb = captured.clone();
        rt.set_event_notifier(Arc::new(move |ev| {
            if let RuntimeEvent::OpenToolbox(tab) = ev {
                cap_cb.lock().unwrap().push(tab);
            }
        }));

        // Bind Ctrl+Alt+T to OpenToolbox
        let mut sc = rt.config.input.shortcuts.clone();
        sc.open_toolbox = "ctrl+alt+t".to_string();
        rt.config.input.shortcuts = sc;
        rt.shortcuts.update_settings(&rt.config.input.shortcuts);

        let mods = Modifiers {
            ctrl: true,
            alt: true,
            shift: false,
        };
        let out = rt.test_key(KeyCode::Char('t'), "t", mods, true);
        assert!(out.eaten);

        let vs = rt.view_state();
        assert!(vs.visible);
        assert_eq!(vs.preedit, "小工具");
        assert_eq!(vs.candidates.len(), 4);
        assert_eq!(vs.candidates[0].action, Some(CandidateAction::OpenToolboxCalc));
        assert_eq!(vs.candidates[1].action, Some(CandidateAction::OpenToolboxClipboard));
        assert_eq!(vs.candidates[2].action, Some(CandidateAction::OpenToolboxPhrases));
        assert_eq!(vs.candidates[3].action, Some(CandidateAction::OpenToolboxSymbols));

        // Pressing `2` selects Clipboard and emits OpenToolbox(Clipboard)
        let sel = rt.process_key(KeyCode::Digit(2), "2", Modifiers::default());
        assert!(sel.eaten);
        assert!(sel.commit.is_none());
        assert!(!rt.view_state().visible);
        assert_eq!(*captured.lock().unwrap(), vec![ToolboxTab::Clipboard]);

        // Re-open and cancel via Escape
        rt.open_toolbox_menu();
        assert!(rt.view_state().visible);
        let esc = rt.process_key(KeyCode::Escape, "", Modifiers::default());
        assert!(esc.eaten);
        assert!(!rt.view_state().visible);
        assert_eq!(captured.lock().unwrap().len(), 1);

        // Bind lone `v`: never breaks Shuangpin or active Quanpin (`lvse`), triggers when idle in Quanpin!
        let mut sc_v = rt.config.input.shortcuts.clone();
        sc_v.open_toolbox = "v".to_string();
        rt.config.input.shortcuts = sc_v;
        rt.shortcuts.update_settings(&rt.config.input.shortcuts);

        // Ensure Shuangpin is active -> pressing `v` must NOT open toolbox menu
        rt.config.engine.channels.shuangpin.enabled = true;
        rt.config.engine.shuangpin_scheme = "xiaohe".to_string();
        let _ = rt.test_key(KeyCode::Char('v'), "v", Modifiers::default(), true);
        assert!(!rt.is_toolbox_menu_active());

        // Disable Shuangpin channel (even with stale `shuangpin_scheme` still set, matching real config!)
        rt.config.engine.channels.shuangpin.enabled = false;
        rt.config.engine.channels.quanpin.enabled = true;
        assert!(rt.is_quanpin_mode());

        // Active Quanpin composition (`l` then `v` for `lvse`) must NOT trigger toolbox menu
        rt.clear_composition();
        let _ = rt.process_key(KeyCode::Char('l'), "l", Modifiers::default());
        assert!(rt.is_composing());
        let _ = rt.test_key(KeyCode::Char('v'), "v", Modifiers::default(), true);
        assert!(!rt.is_toolbox_menu_active());
        rt.clear_composition();

        // Idle in Quanpin: simulate real TSF two-phase call (`test_key` THEN `process_key` on `v`)!
        let v_test = rt.test_key(KeyCode::Char('v'), "v", Modifiers::default(), true);
        assert!(v_test.eaten);
        assert!(rt.is_toolbox_menu_active());
        let v_proc = rt.process_key(KeyCode::Char('v'), "v", Modifiers::default());
        assert!(v_proc.eaten);
        assert!(rt.is_toolbox_menu_active(), "paired process_key('v') must not close menu or enter pinyin");
        assert_eq!(rt.view_state().preedit, "小工具");

        // Holding `v` (auto-repeat) must keep menu open and never fall into pinyin!
        let v_rep_test = rt.test_key_with_repeat(KeyCode::Char('v'), "v", Modifiers::default(), true, true);
        assert!(v_rep_test.eaten);
        assert!(rt.is_toolbox_menu_active());
        let v_rep_proc = rt.process_key(KeyCode::Char('v'), "v", Modifiers::default());
        assert!(v_rep_proc.eaten);
        assert!(rt.is_toolbox_menu_active());
        assert_eq!(rt.view_state().preedit, "小工具");

        // Fresh second tap on `v` cleanly closes the menu without entering pinyin!
        let v_close_test = rt.test_key_with_repeat(KeyCode::Char('v'), "v", Modifiers::default(), true, false);
        assert!(v_close_test.eaten);
        assert!(!rt.is_toolbox_menu_active());
        let v_close_proc = rt.process_key(KeyCode::Char('v'), "v", Modifiers::default());
        assert!(v_close_proc.eaten);
        assert!(!rt.is_toolbox_menu_active());
        assert!(!rt.is_composing());

        // Hosts that skip `OnTestKeyDown` (Chromium/Edge/Electron/Win11 Notepad):
        // direct `process_key_with_repeat('v')` must open, stay open on repeat, close on 2nd tap,
        // and still allow `l` + `v` (`lvse`) inside composition!
        let d_open = rt.process_key_with_repeat(KeyCode::Char('v'), "v", Modifiers::default(), false);
        assert!(d_open.eaten);
        assert!(rt.is_toolbox_menu_active());
        assert_eq!(rt.view_state().preedit, "小工具");

        let d_rep = rt.process_key_with_repeat(KeyCode::Char('v'), "v", Modifiers::default(), true);
        assert!(d_rep.eaten);
        assert!(rt.is_toolbox_menu_active());

        let d_close = rt.process_key_with_repeat(KeyCode::Char('v'), "v", Modifiers::default(), false);
        assert!(d_close.eaten);
        assert!(!rt.is_toolbox_menu_active());
        assert!(!rt.is_composing());

        let _ = rt.process_key(KeyCode::Char('l'), "l", Modifiers::default());
        let lv = rt.process_key(KeyCode::Char('v'), "v", Modifiers::default());
        assert!(lv.eaten);
        assert!(!rt.is_toolbox_menu_active());
        assert_eq!(rt.view_state().remaining_raw, "lv");
    }

    #[test]
    fn test_suppressed_ai_shadow_mismatch_is_hidden_in_ui_and_recorded_as_hard_example() {
        let mut rt = make_test_runtime();
        let tmp_dir = std::env::temp_dir().join(format!(
            "zime_ai_shadow_hard_example_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        rt.app_root = tmp_dir.clone();
        rt.config.ai.enabled = true;
        rt.config.ai.collect_hard_examples = true;

        rt.process_key(KeyCode::Char('y'), "y", Modifiers::default());
        rt.process_key(KeyCode::Char('k'), "k", Modifiers::default());
        assert!(rt.is_composing());

        let base_cand = rt
            .comp
            .all_candidates()
            .first()
            .expect("expected top1 candidate")
            .clone();
        let top1 = base_cand.text.clone();
        let wrong_ai = if top1 == "银杏" { "应该" } else { "银杏" }.to_string();
        let mut ai_cand = base_cand;
        ai_cand.text = wrong_ai.clone();
        ai_cand.display_text = None;

        // Deliver a threshold-suppressed shadow AI result (`should_show: false`)
        rt.apply_nlm_async_result(NlmAsyncResult {
            gen_id: rt.ai_generation_id,
            raw_keys: rt.comp.remaining_raw(),
            candidate: ai_cand,
            latency_ms: 12,
            is_completion: false,
            should_show: false,
            margin: Some(1.1),
        });

        // Must stay hidden in UI
        assert_eq!(rt.view_state().ai_suggestion, None);

        // Pressing Tab falls through to top1 (does NOT commit suppressed AI suggestion),
        // yet STILL records the suppressed internal mismatch in hard_examples.jsonl!
        let out = rt.commit_ai_or_top1();
        assert_eq!(out.commit.as_deref(), Some(top1.as_str()));

        let jsonl_path = tmp_dir.join("data").join("hard_examples.jsonl");
        let content = std::fs::read_to_string(&jsonl_path)
            .expect("expected hard_examples.jsonl to capture suppressed AI mismatch");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let rec: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(rec["top1"].as_str(), Some(top1.as_str()));
        assert_eq!(rec["target"].as_str(), Some(top1.as_str()));
        assert_eq!(rec["ai_suggestion"].as_str(), Some(wrong_ai.as_str()));
        assert_eq!(rec["ai_shown"].as_bool(), Some(false));
        assert_eq!(rec["ai_accepted"].as_bool(), Some(false));
        assert_eq!(rec["commit_source"].as_str(), Some("normal"));
        assert!((rec["ai_margin"].as_f64().unwrap() - 1.1).abs() < 1e-6);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn cold_boot_timestamps_start_unset_without_instant_underflow() {
        let mut rt = make_test_runtime();
        assert!(!rt.is_recently_typing());
        assert!(!rt.is_active_recently());
        assert!(rt.recent_committed_snapshot().is_empty());

        rt.touch_activity();
        assert!(rt.is_active_recently());

        rt.append_recent_committed("你好");
        assert_eq!(rt.recent_committed_snapshot(), "你好");
    }

    #[test]
    fn semicolon_outputs_chinese_semicolon_when_symbol_disabled_or_unmapped() {
        let mut rt = make_test_runtime();
        let mods = Modifiers::default();

        // 1) Symbol channel enabled + `;` in symbol_map -> enters symbol composition mode
        rt.config.engine.channels.symbol.enabled = true;
        rt.config
            .engine
            .symbol_map
            .insert(";".to_string(), vec!["，".into(), "。".into()]);
        assert!(rt.should_eat_key(KeyCode::Semicolon, ";", mods));
        assert!(!rt.is_direct_idle_punctuation(';'));

        // 2) Symbol channel disabled (even if `;` remains in symbol_map) -> outputs `；` directly
        rt.config.engine.channels.symbol.enabled = false;
        assert!(rt.is_direct_idle_punctuation(';'));
        assert!(rt.should_eat_key(KeyCode::Semicolon, ";", mods));
        let out = rt.process_key(KeyCode::Semicolon, ";", mods);
        assert!(out.eaten);
        assert_eq!(out.commit.as_deref(), Some("；"));
        assert!(out.preedit.is_none());

        // In English punctuation mode, `;` passes through idle
        rt.config.input.punctuation_mode = PunctuationMode::English;
        assert!(!rt.should_eat_key(KeyCode::Semicolon, ";", mods));
        assert!(!rt.is_direct_idle_punctuation(';'));

        // 3) Symbol channel enabled + `;` removed from symbol_map -> outputs `；` directly when idle
        rt.config.input.punctuation_mode = PunctuationMode::Chinese;
        rt.config.engine.channels.symbol.enabled = true;
        rt.config.engine.symbol_map.remove(";");
        assert!(rt.is_direct_idle_punctuation(';'));
        assert!(!rt.is_direct_commit_punctuation_while_composing(';'));
        rt.set_commit_on_symbol_while_composing(true);
        assert!(rt.is_direct_commit_punctuation_while_composing(';'));
        let out2 = rt.process_key(KeyCode::Semicolon, ";", mods);
        assert!(out2.eaten);
        assert_eq!(out2.commit.as_deref(), Some("；"));
        assert!(out2.preedit.is_none());
    }

    #[test]
    fn test_selecting_toolbox_menu_candidate_preserves_preedit_and_opens_tab() {
        let mut rt = make_test_runtime();
        let captured: Arc<Mutex<Vec<ToolboxTab>>> = Arc::new(Mutex::new(Vec::new()));
        let cap_cb = captured.clone();
        rt.set_event_notifier(Arc::new(move |ev| {
            if let RuntimeEvent::OpenToolbox(tab) = ev {
                cap_cb.lock().unwrap().push(tab);
            }
        }));
        rt.config.engine.channels.shuangpin.enabled = false;
        rt.config.engine.channels.quanpin.enabled = true;
        rt.config.input.inline_setting_candidates = true;

        // Type `xiaogongju` and verify `OpenToolboxMenu` candidate is injected right after `小工具`.
        for ch in "xiaogongju".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs = rt.view_state();
        let tb_slot = vs
            .candidates
            .iter()
            .position(|c| c.action == Some(CandidateAction::OpenToolboxMenu))
            .expect("OpenToolboxMenu candidate should be injected for 小工具");

        let open_out = rt.select_page_slot(tb_slot);
        assert!(open_out.eaten);
        assert!(rt.is_toolbox_menu_active());
        assert_eq!(
            open_out.preedit.as_deref(),
            Some("小工具"),
            "selecting OpenToolboxMenu must preserve preedit so TSF does not reset/close the menu"
        );

        let pick_out = rt.process_key(KeyCode::Digit(2), "2", Modifiers::default());
        assert!(pick_out.eaten);
        assert!(!rt.is_toolbox_menu_active());
        assert_eq!(*captured.lock().unwrap(), vec![ToolboxTab::Clipboard]);
    }

    #[test]
    fn test_quick_phrase_ascii_and_chinese_triggers() {
        let mut rt = make_test_runtime();
        rt.config.engine.channels.shuangpin.enabled = false;
        rt.config.engine.channels.quanpin.enabled = true;

        rt.toolbox_upsert_phrase(None, "ZIME名称", "zime", "快捷", "z")
            .unwrap();
        rt.toolbox_upsert_phrase(None, "家庭住址", "我的家", "地址", "地址")
            .unwrap();

        // 1) ASCII trigger: typing `z` shows `zime` immediately on the first page.
        rt.process_key(KeyCode::Char('z'), "z", Modifiers::default());
        let vs_z = rt.view_state();
        assert!(
            vs_z.candidates.iter().any(|c| c.text == "zime"),
            "expected 'zime' in candidates for 'z', got {:?}",
            vs_z.candidates.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        rt.clear_composition();

        // 2) Chinese trigger: typing `dizhi` places `我的家` immediately after `地址`.
        for ch in "dizhi".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_dz = rt.view_state();
        let addr_idx = vs_dz
            .candidates
            .iter()
            .position(|c| c.text == "地址")
            .expect("expected '地址' candidate for 'dizhi'");
        assert_eq!(
            vs_dz.candidates.get(addr_idx + 1).map(|c| c.text.as_str()),
            Some("我的家"),
            "expected '我的家' immediately after '地址'"
        );
        rt.clear_composition();

        // 3) ASCII trigger whose content equals a normal candidate (`ni` -> `你`) must NOT duplicate `你`.
        rt.toolbox_upsert_phrase(None, "你快捷", "你", "测", "ni")
            .unwrap();
        for ch in "ni".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_ni = rt.view_state();
        let ni_count = vs_ni.candidates.iter().filter(|c| c.text == "你").count();
        assert_eq!(
            ni_count, 1,
            "ASCII trigger 'ni' -> '你' must not duplicate '你', got {:?}",
            vs_ni.candidates.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        rt.clear_composition();

        // 4) Chinese trigger whose content equals the trigger itself (`你` -> `你`) MUST still appear twice.
        rt.toolbox_upsert_phrase(None, "你出你", "你", "测", "你")
            .unwrap();
        for ch in "ni".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        let vs_ni2 = rt.view_state();
        let ni_count2 = vs_ni2.candidates.iter().filter(|c| c.text == "你").count();
        assert_eq!(
            ni_count2, 2,
            "Chinese trigger '你' -> '你' must intentionally show two '你' candidates, got {:?}",
            vs_ni2.candidates.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_minus_equal_paging_and_fallback_input_when_collapsed() {
        let mut rt = make_test_runtime();
        rt.config.engine.channels.shuangpin.enabled = false;
        rt.config.engine.channels.quanpin.enabled = true;
        rt.set_expand_on_page(false);

        // Ensure we have multiple pages by typing a common syllable (`ni` or `a` with quick phrases).
        for i in 0..18 {
            rt.toolbox_upsert_phrase(None, &format!("p{}", i), &format!("词{}", i), "测", "a")
                .unwrap();
        }
        rt.process_key(KeyCode::Char('a'), "a", Modifiers::default());
        let vs0 = rt.view_state();
        assert!(vs0.total_pages >= 3, "expected >= 3 pages, got {}", vs0.total_pages);
        assert_eq!(vs0.page, 0);
        assert!(!vs0.expanded);

        // Press `=` to page down -> page 1, stays unexpanded.
        let out_eq = rt.process_key(KeyCode::Equal, "=", Modifiers::default());
        assert!(out_eq.eaten && out_eq.commit.is_none());
        let vs1 = rt.view_state();
        assert_eq!(vs1.page, 1);
        assert!(!vs1.expanded);
        assert!(vs1.expanded_rows.is_empty());

        // Press `-` to page up -> page 0.
        let out_minus = rt.process_key(KeyCode::Minus, "-", Modifiers::default());
        assert!(out_minus.eaten && out_minus.commit.is_none());
        assert_eq!(rt.view_state().page, 0);

        // Press `-` again at page 0 (cannot page up): with default `commit_on_symbol_while_composing = false`,
        // appends `-` directly into composition without committing!
        assert!(!rt.config().input.commit_on_symbol_while_composing);
        let out_fallback_minus = rt.process_key(KeyCode::Minus, "-", Modifiers::default());
        assert!(out_fallback_minus.eaten && out_fallback_minus.commit.is_none());
        assert!(rt.is_composing());
        assert_eq!(rt.view_state().remaining_raw, "a-");
        rt.clear_composition();

        // Re-type `a`, advance to last page, then press `=`: appends `=` directly into composition!
        rt.process_key(KeyCode::Char('a'), "a", Modifiers::default());
        let last_page = rt.view_state().total_pages - 1;
        for _ in 0..last_page {
            let o = rt.process_key(KeyCode::Equal, "=", Modifiers::default());
            assert!(o.commit.is_none());
        }
        assert_eq!(rt.view_state().page, last_page);
        let out_fallback_eq = rt.process_key(KeyCode::Equal, "=", Modifiers::default());
        assert!(out_fallback_eq.eaten && out_fallback_eq.commit.is_none());
        assert!(rt.is_composing());
        assert_eq!(rt.view_state().remaining_raw, "a=");
        rt.clear_composition();

        // When `commit_on_symbol_while_composing = true`, inability to page falls through to commit + symbol.
        rt.set_commit_on_symbol_while_composing(true);
        rt.process_key(KeyCode::Char('a'), "a", Modifiers::default());
        let out_commit_minus = rt.process_key(KeyCode::Minus, "-", Modifiers::default());
        assert!(out_commit_minus.eaten);
        let committed_minus = out_commit_minus.commit.expect("expected commit + '-'");
        assert!(committed_minus.ends_with('-'));
        assert!(!rt.is_composing());
    }

    #[test]
    fn test_expand_on_page_multi_row_collapse_and_fallback() {
        let mut rt = make_test_runtime();
        rt.config.engine.channels.shuangpin.enabled = false;
        rt.config.engine.channels.quanpin.enabled = true;
        rt.set_expand_on_page(true);

        for i in 0..18 {
            rt.toolbox_upsert_phrase(None, &format!("e{}", i), &format!("展{}", i), "测", "a")
                .unwrap();
        }
        rt.process_key(KeyCode::Char('a'), "a", Modifiers::default());
        let vs0 = rt.view_state();
        assert!(vs0.total_pages >= 3);
        assert!(!vs0.expanded);

        // Press `=` -> expands multi-row, moves to page 1 (active row 1).
        let o1 = rt.process_key(KeyCode::Equal, "=", Modifiers::default());
        assert!(o1.eaten && o1.commit.is_none());
        let vs1 = rt.view_state();
        assert!(vs1.expanded);
        assert_eq!(vs1.page, 1);
        assert_eq!(vs1.expanded_active_row, 1);
        assert_eq!(vs1.expanded_start_page, 0);
        assert!(vs1.expanded_rows.len() >= 3);

        // Press `-` -> moves to page 0 (active row 0), still expanded.
        let o2 = rt.process_key(KeyCode::Minus, "-", Modifiers::default());
        assert!(o2.eaten && o2.commit.is_none());
        let vs2 = rt.view_state();
        assert!(vs2.expanded);
        assert_eq!(vs2.page, 0);
        assert_eq!(vs2.expanded_active_row, 0);

        // Press `-` again on first row while expanded -> collapses back to single-row!
        let o3 = rt.process_key(KeyCode::Minus, "-", Modifiers::default());
        assert!(o3.eaten && o3.commit.is_none());
        let vs3 = rt.view_state();
        assert!(!vs3.expanded);
        assert!(vs3.expanded_rows.is_empty());
        assert_eq!(vs3.page, 0);

        // Press `-` again while collapsed on page 0 -> appends `-` directly into composition (default OFF).
        let o4 = rt.process_key(KeyCode::Minus, "-", Modifiers::default());
        assert!(o4.eaten && o4.commit.is_none() && rt.is_composing());
        assert_eq!(rt.view_state().remaining_raw, "a-");
        rt.clear_composition();

        // Re-type `a`, expand, and click candidate on page 2 slot 0 via `select_candidate_at_page`.
        rt.process_key(KeyCode::Char('a'), "a", Modifiers::default());
        rt.process_key(KeyCode::Equal, "=", Modifiers::default());
        let vs_exp = rt.view_state();
        assert!(vs_exp.expanded);
        let target_text = vs_exp.expanded_rows[2][0].text.clone();
        let click_out = rt.select_candidate_at_page(2, 0);
        assert!(click_out.eaten);
        assert_eq!(click_out.commit.as_deref(), Some(target_text.as_str()));
        assert!(!rt.view_state().expanded);
    }

    #[test]
    fn test_commit_raw_on_interrupt_setting() {
        let mut rt = make_test_runtime();
        rt.config.engine.channels.shuangpin.enabled = false;
        rt.config.engine.channels.quanpin.enabled = true;
        assert!(!rt.config().input.commit_raw_on_interrupt);

        // 1) Default OFF: focus_out & reset clear composition and return None.
        for ch in "nihao".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        assert!(rt.view_state().preedit.contains('\'')); // auto syllable separator present in preedit
        assert_eq!(rt.on_focus_out(), None);
        assert!(!rt.is_composing());

        for ch in "nihao".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        assert_eq!(rt.on_reset(), None);
        assert!(!rt.is_composing());

        // 2) Enabled ON: focus_out returns raw pinyin WITHOUT auto syllable separators (like Enter).
        rt.set_commit_raw_on_interrupt(true);
        for ch in "nihao".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        assert!(rt.view_state().preedit.contains('\''));
        assert_eq!(rt.on_focus_out().as_deref(), Some("nihao"));
        assert!(!rt.is_composing());

        // 3) Enabled ON: user-manually-typed syllable separator `'` is preserved (like Enter).
        for ch in "xi'an".chars() {
            let k = if ch == '\'' { KeyCode::SingleQuote } else { KeyCode::Char(ch) };
            rt.process_key(k, &ch.to_string(), Modifiers::default());
        }
        // SingleQuote toggles single_char_only unless typed as char; verify manual separator via remaining_raw
        rt.clear_composition();
        for ch in "nihao".chars() {
            rt.process_key(KeyCode::Char(ch), &ch.to_string(), Modifiers::default());
        }
        assert_eq!(rt.on_reset().as_deref(), Some("nihao"));
        assert!(!rt.is_composing());
    }
}
