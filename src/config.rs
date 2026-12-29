use crate::skin::SkinSettings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use zime_core::EngineConfig;

/// Direct punctuation key output mode when typing in Chinese input mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PunctuationMode {
    /// Output full-width / Chinese punctuation (e.g. `，。？！：“”【】《》`).
    #[default]
    Chinese,
    /// Output half-width / ASCII English punctuation (e.g. `, . ? ! : "" [] <>`).
    English,
}

/// Output Chinese script conversion mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScriptMode {
    /// Output Simplified Chinese.
    #[default]
    Simplified,
    /// Output Traditional Chinese (converted via `zime_core::s2t`).
    Traditional,
}

fn default_toggle_input_mode() -> String {
    "shift".to_string()
}

fn default_true() -> bool {
    true
}

/// User-configurable shortcut bindings.
///
/// Supported formats:
/// - Empty `""`: disabled
/// - Lone modifier tap: `"shift"`, `"lshift"`, `"rshift"`, `"ctrl"`, `"lctrl"`, `"rctrl"`, `"alt"`, `"lalt"`, `"ralt"`
/// - Key combo: `"ctrl+."`, `"ctrl+,"`, `"ctrl+shift+f"`, `"ctrl+shift+p"`, `"alt+."`, `"ctrl+space"`, etc.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutSettings {
    /// Toggle Chinese / English input mode (passthrough). Default: `"shift"`.
    #[serde(default = "default_toggle_input_mode")]
    pub toggle_input_mode: String,
    /// Toggle Chinese / English punctuation mode. Default: `""` (empty / disabled).
    #[serde(default)]
    pub toggle_punctuation_mode: String,
    /// Toggle Simplified / Traditional Chinese output mode. Default: `""` (empty / disabled).
    #[serde(default)]
    pub toggle_script_mode: String,
    /// Open candidate-bar Toolbox quick menu (`1 计算器 / 2 剪切板 / 3 常用语 / 4 符号`).
    /// Default: `""` (unbound / disabled).
    #[serde(default)]
    pub open_toolbox: String,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            toggle_input_mode: default_toggle_input_mode(),
            toggle_punctuation_mode: String::new(),
            toggle_script_mode: String::new(),
            open_toolbox: String::new(),
        }
    }
}

/// Runtime input behavior settings layered on top of `zime_core::EngineConfig`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputSettings {
    /// Chinese vs English direct punctuation key output.
    #[serde(default)]
    pub punctuation_mode: PunctuationMode,
    /// When enabled, the numpad decimal/period key (`VK_DECIMAL` / `NumPad .`) always outputs
    /// English ASCII `.` regardless of `punctuation_mode`. Default: `false` (follows
    /// `punctuation_mode`).
    #[serde(default)]
    pub numpad_decimal_always_english: bool,
    /// When enabled, pressing `.` immediately after an ASCII digit (`0`-`9`) outputs an English
    /// ASCII dot `.` even in Chinese punctuation mode (for decimals, version numbers, IP addresses,
    /// numbered lists like `1.`). Default: `true`.
    #[serde(default = "default_true")]
    pub period_after_digit_english: bool,
    /// Simplified vs Traditional Chinese output.
    #[serde(default)]
    pub script_mode: ScriptMode,
    /// Enable typing-to-change-settings inline command candidates (e.g. typing `英`/`中`/`繁`/`简`
    /// injects a toggle command candidate immediately after the matching character when different
    /// from the current mode).
    #[serde(default = "default_true")]
    pub inline_setting_candidates: bool,
    /// When typing in Shuangpin mode, display full decoded Mandarin pinyin (`ni'hao`) in the
    /// preedit instead of raw Shuangpin key letters (`ni'hc`). Default: `false`.
    #[serde(default)]
    pub shuangpin_show_full_pinyin: bool,
    /// When enabled, display typo/spatial-corrected pinyin or English in the preedit instead of
    /// raw pressed keys. Prefix completions (e.g. `w` -> `wo`) and non-typo fuzzy pinyin are never
    /// rewritten as corrections. Default: `true`.
    #[serde(default = "default_true")]
    pub show_corrected_preedit: bool,
    /// When enabled, paging expands the candidate window into a multi-row grid with the active
    /// row highlighted. Pressing page-up on the first expanded row collapses back to single-row.
    /// Default: `false`.
    #[serde(default)]
    pub expand_on_page: bool,
    /// When enabled, pressing an unmapped/direct punctuation symbol while composing immediately
    /// commits the active candidate followed by the symbol. When disabled (default), the symbol
    /// is appended directly into the active composition stream without committing.
    #[serde(default)]
    pub commit_on_symbol_while_composing: bool,
    /// When enabled, if an active composition is interrupted abnormally (e.g. switching windows or
    /// losing focus), keep the raw typed pinyin without auto-inserted syllable separators
    /// (preserving user-typed separators, equivalent to pressing Enter). When disabled (default),
    /// clear the interrupted composition cleanly.
    #[serde(default)]
    pub commit_raw_on_interrupt: bool,
    /// Configurable shortcuts for mode switching.
    #[serde(default)]
    pub shortcuts: ShortcutSettings,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            punctuation_mode: PunctuationMode::Chinese,
            numpad_decimal_always_english: false,
            period_after_digit_english: true,
            script_mode: ScriptMode::Simplified,
            inline_setting_candidates: true,
            shuangpin_show_full_pinyin: false,
            show_corrected_preedit: true,
            expand_on_page: false,
            commit_on_symbol_while_composing: false,
            commit_raw_on_interrupt: false,
            shortcuts: ShortcutSettings::default(),
        }
    }
}

fn default_ai_threads() -> u32 {
    6
}

fn default_ai_debounce_ms() -> u64 {
    45
}

fn default_ai_model_variant() -> String {
    "14m".to_string()
}

/// Phase 3 local on-device AI candidate suggestion & correction settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phase3AiSettings {
    /// Enable local Phase 3 async AI candidate suggestion / correction.
    #[serde(default)]
    pub enabled: bool,
    /// Preferred built-in `.znlm` model variant: `"14m"` (default, fast) or `"28m"` (higher accuracy).
    #[serde(default = "default_ai_model_variant")]
    pub model_variant: String,
    /// Path to local quantized `.znlm` model (auto-discovered if empty).
    #[serde(default)]
    pub model_path: String,
    /// Path to local `llama-server` binary (auto-discovered if empty).
    #[serde(default)]
    pub server_bin_path: String,
    /// Optional external `llama-server` HTTP base URL (e.g. `http://127.0.0.1:18493`).
    /// When empty, `zime-runtime` manages a local `llama-server` sidecar automatically.
    #[serde(default)]
    pub endpoint_url: String,
    /// CPU threads for local `llama-server` inference. Default: `6`.
    #[serde(default = "default_ai_threads")]
    pub threads: u32,
    /// Debounce window (ms) before dispatching an async AI request on typing. Default: `45`.
    #[serde(default = "default_ai_debounce_ms")]
    pub debounce_ms: u64,
    /// Opt-in local anonymized hard-example logger (`data/hard_examples.jsonl`). Default: `false`.
    #[serde(default)]
    pub collect_hard_examples: bool,
}

impl Default for Phase3AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            model_variant: default_ai_model_variant(),
            model_path: String::new(),
            server_bin_path: String::new(),
            endpoint_url: String::new(),
            threads: default_ai_threads(),
            debounce_ms: default_ai_debounce_ms(),
            collect_hard_examples: false,
        }
    }
}

/// Complete persisted runtime configuration stored in `zime_config.json`.
///
/// Uses `#[serde(flatten)]` over `zime_core::EngineConfig` for 100% backward compatibility with
/// existing `zime_config.json` files while keeping runtime-only behavior cleanly separated from
/// `zime-core`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeConfig {
    #[serde(flatten)]
    pub engine: EngineConfig,
    #[serde(default)]
    pub input: InputSettings,
    #[serde(default)]
    pub ai: Phase3AiSettings,
    #[serde(default)]
    pub skin: SkinSettings,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            engine: EngineConfig::default(),
            input: InputSettings::default(),
            ai: Phase3AiSettings::default(),
            skin: SkinSettings::default(),
        }
    }
}

impl RuntimeConfig {
    pub fn empty() -> Self {
        Self {
            engine: EngineConfig::empty(),
            input: InputSettings::default(),
            ai: Phase3AiSettings::default(),
            skin: SkinSettings::default(),
        }
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("无法读取配置文件 {}: {}", path.display(), e))?;
        serde_json::from_str(&content)
            .map_err(|e| format!("解析配置文件 {} 失败: {}", path.display(), e))
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| format!("序列化配置失败: {}", e))?;
        fs::write(path, content)
            .map_err(|e| format!("写入配置文件 {} 失败: {}", path.display(), e))
    }
}

/// Helper to load a bare `EngineConfig` from disk (for installer/CLI/preset files).
pub fn load_engine_config_file(path: &Path) -> Result<EngineConfig, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("无法读取配置文件 {}: {}", path.display(), e))?;
    EngineConfig::from_json_str(&content)
        .map_err(|e| format!("解析配置文件 {} 失败: {}", path.display(), e))
}

/// Helper to save a bare `EngineConfig` to disk.
pub fn save_engine_config_file(cfg: &EngineConfig, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let content = cfg.to_json_pretty()?;
    fs::write(path, content)
        .map_err(|e| format!("写入配置文件 {} 失败: {}", path.display(), e))
}
