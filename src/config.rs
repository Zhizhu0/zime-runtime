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
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            toggle_input_mode: default_toggle_input_mode(),
            toggle_punctuation_mode: String::new(),
            toggle_script_mode: String::new(),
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
    /// Simplified vs Traditional Chinese output.
    #[serde(default)]
    pub script_mode: ScriptMode,
    /// Enable typing-to-change-settings inline command candidates (e.g. typing `英`/`中`/`繁`/`简`
    /// injects a toggle command candidate immediately after the matching character when different
    /// from the current mode).
    #[serde(default = "default_true")]
    pub inline_setting_candidates: bool,
    /// Configurable shortcuts for mode switching.
    #[serde(default)]
    pub shortcuts: ShortcutSettings,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            punctuation_mode: PunctuationMode::Chinese,
            numpad_decimal_always_english: false,
            script_mode: ScriptMode::Simplified,
            inline_setting_candidates: true,
            shortcuts: ShortcutSettings::default(),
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
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            engine: EngineConfig::default(),
            input: InputSettings::default(),
        }
    }
}

impl RuntimeConfig {
    pub fn empty() -> Self {
        Self {
            engine: EngineConfig::empty(),
            input: InputSettings::default(),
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
