//! Cross-platform toolbox core: safe math calculator, in-memory clipboard history,
//! persistent quick phrases (`<data_dir>/data/quick_phrases.json`), and categorized symbols.
//! Zero platform UI dependencies; frontends supply clipboard listener & text commit hooks.

use crate::logger::current_unix_ts;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CALC_HISTORY: usize = 30;
const MAX_CLIPBOARD_ITEMS: usize = 50;
const MAX_CLIPBOARD_TEXT_BYTES: usize = 64 * 1024;

/// Available toolbox tabs matching the candidate-bar quick menu order (1..=4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolboxTab {
    Calc,
    Clipboard,
    Phrases,
    Symbols,
}

impl ToolboxTab {
    pub const ALL: [ToolboxTab; 4] = [
        ToolboxTab::Calc,
        ToolboxTab::Clipboard,
        ToolboxTab::Phrases,
        ToolboxTab::Symbols,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Calc => "calc",
            Self::Clipboard => "clipboard",
            Self::Phrases => "phrases",
            Self::Symbols => "symbols",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "clipboard" | "clip" | "剪切板" | "剪贴板" => Self::Clipboard,
            "phrases" | "phrase" | "常用语" => Self::Phrases,
            "symbols" | "symbol" | "符号" => Self::Symbols,
            _ => Self::Calc,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Calc => "🧮 计算器",
            Self::Clipboard => "📋 剪切板",
            Self::Phrases => "💬 常用语",
            Self::Symbols => "🔣 符号",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Calc => "计算器",
            Self::Clipboard => "剪切板",
            Self::Phrases => "常用语",
            Self::Symbols => "符号",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalcHistoryItem {
    pub expr: String,
    pub result: String,
    pub ts: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardKind {
    #[default]
    Text,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: u64,
    #[serde(default)]
    pub kind: ClipboardKind,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_w: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_h: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_hash: Option<String>,
    pub pinned: bool,
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ClipboardHistoryFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default = "default_next_id")]
    next_id: u64,
    #[serde(default)]
    items: Vec<ClipboardItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickPhrase {
    pub id: u64,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub updated_ts: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SymbolCategory {
    pub id: &'static str,
    pub name: &'static str,
    pub items: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct QuickPhrasesFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default = "default_next_id")]
    next_id: u64,
    #[serde(default)]
    items: Vec<QuickPhrase>,
}

fn default_version() -> u32 {
    1
}

fn default_next_id() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolboxSnapshot {
    pub calc_history: Vec<CalcHistoryItem>,
    pub clipboard: Vec<ClipboardItem>,
    pub phrases: Vec<QuickPhrase>,
    pub symbol_categories: Vec<SymbolCategory>,
}

/// Runtime owner for toolbox state (persistent clipboard + images + quick phrases + in-memory calc history).
pub struct ToolboxStore {
    phrases_path: PathBuf,
    clipboard_path: PathBuf,
    clipboard_images_dir: PathBuf,
    calc_history: VecDeque<CalcHistoryItem>,
    clipboard: Vec<ClipboardItem>,
    next_clip_id: u64,
    phrases_file: QuickPhrasesFile,
}

impl ToolboxStore {
    pub fn load_or_create(app_root: &Path) -> Self {
        let data_dir = app_root.join("data");
        let phrases_path = data_dir.join("quick_phrases.json");
        let clipboard_path = data_dir.join("clipboard_history.json");
        let clipboard_images_dir = data_dir.join("clipboard_images");
        let phrases_file = Self::load_phrases_file(&phrases_path);
        let clip_file = Self::load_clipboard_file(&clipboard_path, &clipboard_images_dir);
        Self {
            phrases_path,
            clipboard_path,
            clipboard_images_dir,
            calc_history: VecDeque::new(),
            clipboard: clip_file.items,
            next_clip_id: clip_file.next_id,
            phrases_file,
        }
    }

    pub fn rebind_data_dir(&mut self, app_root: &Path) {
        let data_dir = app_root.join("data");
        self.phrases_path = data_dir.join("quick_phrases.json");
        self.clipboard_path = data_dir.join("clipboard_history.json");
        self.clipboard_images_dir = data_dir.join("clipboard_images");
        self.phrases_file = Self::load_phrases_file(&self.phrases_path);
        let clip_file = Self::load_clipboard_file(&self.clipboard_path, &self.clipboard_images_dir);
        self.clipboard = clip_file.items;
        self.next_clip_id = clip_file.next_id;
    }

    pub fn clipboard_images_dir(&self) -> &Path {
        &self.clipboard_images_dir
    }

    pub fn clipboard_image_path(&self, file_name: &str) -> PathBuf {
        self.clipboard_images_dir.join(file_name)
    }

    fn load_clipboard_file(path: &Path, images_dir: &Path) -> ClipboardHistoryFile {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(mut parsed) = serde_json::from_str::<ClipboardHistoryFile>(&raw) {
                // Drop stale image entries whose PNG file was deleted externally.
                parsed.items.retain(|it| {
                    if it.kind == ClipboardKind::Image {
                        it.image_file
                            .as_deref()
                            .map(|f| images_dir.join(f).is_file())
                            .unwrap_or(false)
                    } else {
                        !it.text.trim().is_empty()
                    }
                });
                let max_id = parsed.items.iter().map(|c| c.id).max().unwrap_or(0);
                if parsed.next_id <= max_id {
                    parsed.next_id = max_id + 1;
                }
                return parsed;
            }
        }
        ClipboardHistoryFile {
            version: 1,
            next_id: 1,
            items: Vec::new(),
        }
    }

    fn save_clipboard(&self) {
        if let Some(parent) = self.clipboard_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let doc = ClipboardHistoryFile {
            version: 1,
            next_id: self.next_clip_id,
            items: self.clipboard.clone(),
        };
        if let Ok(json) = serde_json::to_string(&doc) {
            let tmp = self.clipboard_path.with_extension("json.tmp");
            if fs::write(&tmp, json.as_bytes()).is_ok() {
                if fs::rename(&tmp, &self.clipboard_path).is_err() {
                    let _ = fs::remove_file(&self.clipboard_path);
                    let _ = fs::rename(&tmp, &self.clipboard_path);
                }
            }
        }
    }

    fn remove_image_file(&self, file_opt: Option<&str>) {
        let Some(fname) = file_opt else {
            return;
        };
        let still_used = self
            .clipboard
            .iter()
            .any(|c| c.image_file.as_deref() == Some(fname));
        if !still_used {
            let _ = fs::remove_file(self.clipboard_images_dir.join(fname));
        }
    }

    fn load_phrases_file(path: &Path) -> QuickPhrasesFile {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(mut parsed) = serde_json::from_str::<QuickPhrasesFile>(&raw) {
                let max_id = parsed.items.iter().map(|p| p.id).max().unwrap_or(0);
                if parsed.next_id <= max_id {
                    parsed.next_id = max_id + 1;
                }
                return parsed;
            }
        }
        let ts = current_unix_ts();
        QuickPhrasesFile {
            version: 1,
            next_id: 5,
            items: vec![
                QuickPhrase {
                    id: 1,
                    title: "收到确认".to_string(),
                    content: "好的，收到，我马上处理。".to_string(),
                    category: "回复".to_string(),
                    updated_ts: ts,
                },
                QuickPhrase {
                    id: 2,
                    title: "稍后联系".to_string(),
                    content: "目前不太方便，稍后第一时间联系您。".to_string(),
                    category: "回复".to_string(),
                    updated_ts: ts,
                },
                QuickPhrase {
                    id: 3,
                    title: "感谢反馈".to_string(),
                    content: "感谢您的反馈，这边会尽快跟进！".to_string(),
                    category: "礼貌".to_string(),
                    updated_ts: ts,
                },
                QuickPhrase {
                    id: 4,
                    title: "会议链接提示".to_string(),
                    content: "请查收会议纪要，有问题随时沟通。".to_string(),
                    category: "办公".to_string(),
                    updated_ts: ts,
                },
            ],
        }
    }

    fn save_phrases(&self) -> Result<(), String> {
        if let Some(parent) = self.phrases_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("创建常用语目录失败: {}", e))?;
            }
        }
        let json = serde_json::to_string_pretty(&self.phrases_file)
            .map_err(|e| format!("序列化常用语失败: {}", e))?;
        let tmp = self.phrases_path.with_extension("json.tmp");
        fs::write(&tmp, json.as_bytes())
            .map_err(|e| format!("写入常用语临时文件失败: {}", e))?;
        if fs::rename(&tmp, &self.phrases_path).is_err() {
            let _ = fs::remove_file(&self.phrases_path);
            fs::rename(&tmp, &self.phrases_path)
                .map_err(|e| format!("替换常用语文件失败: {}", e))?;
        }
        Ok(())
    }

    // ---- Calculator ----

    pub fn eval_and_record(&mut self, expr: &str, record_history: bool) -> Result<CalcHistoryItem, String> {
        let trimmed = expr.trim();
        if trimmed.is_empty() {
            return Err("请输入算式".to_string());
        }
        let val = eval_math_expr(trimmed)?;
        let item = CalcHistoryItem {
            expr: trimmed.to_string(),
            result: format_calc_result(val),
            ts: current_unix_ts(),
        };
        if record_history {
            self.calc_history.retain(|h| h.expr != item.expr);
            self.calc_history.push_front(item.clone());
            while self.calc_history.len() > MAX_CALC_HISTORY {
                self.calc_history.pop_back();
            }
        }
        Ok(item)
    }

    pub fn clear_calc_history(&mut self) {
        self.calc_history.clear();
    }

    // ---- Clipboard ----

    pub fn push_clipboard(&mut self, text: &str) -> bool {
        if text.trim().is_empty() || text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return false;
        }
        // Preserve pinned flag when an existing entry is copied again.
        let mut was_pinned = false;
        if let Some(pos) = self
            .clipboard
            .iter()
            .position(|c| c.kind == ClipboardKind::Text && c.text == text)
        {
            if pos == 0 {
                return false;
            }
            let prev = self.clipboard.remove(pos);
            was_pinned = prev.pinned;
        }
        let item = ClipboardItem {
            id: self.next_clip_id,
            kind: ClipboardKind::Text,
            text: text.to_string(),
            image_file: None,
            image_w: None,
            image_h: None,
            image_hash: None,
            pinned: was_pinned,
            ts: current_unix_ts(),
        };
        self.next_clip_id += 1;
        self.clipboard.insert(0, item);
        self.sort_and_trim_clipboard();
        self.save_clipboard();
        true
    }

    pub fn push_clipboard_image(
        &mut self,
        png_bytes: &[u8],
        width: u32,
        height: u32,
        hash_hex: &str,
    ) -> bool {
        if png_bytes.is_empty() || width == 0 || height == 0 || png_bytes.len() > 16 * 1024 * 1024 {
            return false;
        }
        let mut was_pinned = false;
        if let Some(pos) = self
            .clipboard
            .iter()
            .position(|c| c.kind == ClipboardKind::Image && c.image_hash.as_deref() == Some(hash_hex))
        {
            if pos == 0 {
                return false;
            }
            let prev = self.clipboard.remove(pos);
            was_pinned = prev.pinned;
        }
        let file_name = format!("clip_{}.png", hash_hex);
        let target = self.clipboard_images_dir.join(&file_name);
        if !target.is_file() {
            if fs::create_dir_all(&self.clipboard_images_dir).is_err() {
                return false;
            }
            if fs::write(&target, png_bytes).is_err() {
                return false;
            }
        }
        let item = ClipboardItem {
            id: self.next_clip_id,
            kind: ClipboardKind::Image,
            text: format!("图片 {}×{}", width, height),
            image_file: Some(file_name),
            image_w: Some(width),
            image_h: Some(height),
            image_hash: Some(hash_hex.to_string()),
            pinned: was_pinned,
            ts: current_unix_ts(),
        };
        self.next_clip_id += 1;
        self.clipboard.insert(0, item);
        self.sort_and_trim_clipboard();
        self.save_clipboard();
        true
    }

    fn sort_and_trim_clipboard(&mut self) {
        self.clipboard.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.ts.cmp(&a.ts))
                .then_with(|| b.id.cmp(&a.id))
        });
        let mut unpinned_seen = 0usize;
        let mut removed_files = Vec::new();
        self.clipboard.retain(|c| {
            if c.pinned {
                true
            } else {
                unpinned_seen += 1;
                if unpinned_seen <= MAX_CLIPBOARD_ITEMS {
                    true
                } else {
                    if let Some(f) = &c.image_file {
                        removed_files.push(f.clone());
                    }
                    false
                }
            }
        });
        for f in removed_files {
            self.remove_image_file(Some(&f));
        }
    }

    pub fn toggle_clipboard_pin(&mut self, id: u64) -> bool {
        if let Some(item) = self.clipboard.iter_mut().find(|c| c.id == id) {
            item.pinned = !item.pinned;
            self.sort_and_trim_clipboard();
            self.save_clipboard();
            return true;
        }
        false
    }

    pub fn delete_clipboard_item(&mut self, id: u64) -> bool {
        if let Some(pos) = self.clipboard.iter().position(|c| c.id == id) {
            let removed = self.clipboard.remove(pos);
            self.remove_image_file(removed.image_file.as_deref());
            self.save_clipboard();
            return true;
        }
        false
    }

    pub fn clear_clipboard(&mut self, include_pinned: bool) {
        let mut removed_files = Vec::new();
        if include_pinned {
            for c in &self.clipboard {
                if let Some(f) = &c.image_file {
                    removed_files.push(f.clone());
                }
            }
            self.clipboard.clear();
        } else {
            self.clipboard.retain(|c| {
                if c.pinned {
                    true
                } else {
                    if let Some(f) = &c.image_file {
                        removed_files.push(f.clone());
                    }
                    false
                }
            });
        }
        for f in removed_files {
            self.remove_image_file(Some(&f));
        }
        self.save_clipboard();
    }

    // ---- Quick Phrases ----

    pub fn upsert_phrase(
        &mut self,
        id: Option<u64>,
        title: &str,
        content: &str,
        category: &str,
    ) -> Result<QuickPhrase, String> {
        let clean_content = content.trim();
        if clean_content.is_empty() {
            return Err("常用语内容不能为空".to_string());
        }
        let clean_title = if title.trim().is_empty() {
            let preview: String = clean_content.chars().take(12).collect();
            preview
        } else {
            title.trim().to_string()
        };
        let clean_cat = category.trim().to_string();
        let ts = current_unix_ts();

        let saved = if let Some(target_id) = id {
            if let Some(existing) = self.phrases_file.items.iter_mut().find(|p| p.id == target_id) {
                existing.title = clean_title;
                existing.content = clean_content.to_string();
                existing.category = clean_cat;
                existing.updated_ts = ts;
                existing.clone()
            } else {
                let item = QuickPhrase {
                    id: self.phrases_file.next_id,
                    title: clean_title,
                    content: clean_content.to_string(),
                    category: clean_cat,
                    updated_ts: ts,
                };
                self.phrases_file.next_id += 1;
                self.phrases_file.items.push(item.clone());
                item
            }
        } else {
            let item = QuickPhrase {
                id: self.phrases_file.next_id,
                title: clean_title,
                content: clean_content.to_string(),
                category: clean_cat,
                updated_ts: ts,
            };
            self.phrases_file.next_id += 1;
            self.phrases_file.items.push(item.clone());
            item
        };
        self.save_phrases()?;
        Ok(saved)
    }

    pub fn delete_phrase(&mut self, id: u64) -> Result<bool, String> {
        let before = self.phrases_file.items.len();
        self.phrases_file.items.retain(|p| p.id != id);
        if self.phrases_file.items.len() != before {
            self.save_phrases()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn snapshot(&self) -> ToolboxSnapshot {
        ToolboxSnapshot {
            calc_history: self.calc_history.iter().cloned().collect(),
            clipboard: self.clipboard.clone(),
            phrases: self.phrases_file.items.clone(),
            symbol_categories: builtin_symbol_categories(),
        }
    }
}

pub fn builtin_symbol_categories() -> Vec<SymbolCategory> {
    vec![
        SymbolCategory {
            id: "punct",
            name: "标点",
            items: vec![
                "，", "。", "、", "；", "：", "？", "！", "“", "”", "‘", "’", "（", "）", "【",
                "】", "《", "》", "「", "」", "『", "』", "……", "——", "·", "～", "｜", "〈",
                "〉", "〔", "〕", "〖", "〗", "‧", "‖", "※",
            ],
        },
        SymbolCategory {
            id: "pinyin",
            name: "拼音",
            items: vec![
                "ā", "á", "ǎ", "à", "ō", "ó", "ǒ", "ò", "ē", "é", "ě", "è",
                "ī", "í", "ǐ", "ì", "ū", "ú", "ǔ", "ù", "ǖ", "ǘ", "ǚ", "ǜ",
                "ü", "ɑ", "ɡ", "ń", "ň", "ǹ", "ḿ", "ê",
                "Ā", "Á", "Ǎ", "À", "Ō", "Ó", "Ǒ", "Ò", "Ē", "É", "Ě", "È",
                "Ī", "Í", "Ǐ", "Ì", "Ū", "Ú", "Ǔ", "Ù", "Ǖ", "Ǘ", "Ǚ", "Ǜ",
                "ˉ", "ˊ", "ˇ", "ˋ", "˙", "ㄅ", "ㄆ", "ㄇ", "ㄈ", "ㄉ", "ㄊ", "ㄋ",
                "ㄌ", "ㄍ", "ㄎ", "ㄏ", "ㄐ", "ㄑ", "ㄒ", "ㄓ", "ㄔ", "ㄕ", "ㄖ",
                "ㄗ", "ㄘ", "ㄙ", "ㄚ", "ㄛ", "ㄜ", "ㄝ", "ㄞ", "ㄟ", "ㄠ", "ㄡ",
                "ㄢ", "ㄣ", "ㄤ", "ㄥ", "ㄦ", "ㄧ", "ㄨ", "ㄩ",
            ],
        },
        SymbolCategory {
            id: "arrow",
            name: "箭头",
            items: vec![
                "→", "←", "↑", "↓", "↔", "↕", "↗", "↘", "↙", "↖", "⇒", "⇐", "⇔", "⇑", "⇓",
                "➜", "➤", "▸", "▾", "◂", "▴", "↩", "↪", "↺", "↻", "⇄", "⇅", "⟶", "⟵", "⟷",
            ],
        },
        SymbolCategory {
            id: "math",
            name: "数学",
            items: vec![
                "+", "−", "×", "÷", "=", "≠", "≈", "≡", "<", ">", "≤", "≥", "±", "∞", "√", "∛",
                "∑", "∏", "∫", "∬", "∂", "∇", "∈", "∉", "⊂", "⊃", "⊆", "⊇", "∪", "∩", "∅", "∀",
                "∃", "∧", "∨", "¬", "∴", "∵", "⊥", "∥", "∠", "△", "°", "‰", "‱", "％", "²", "³",
            ],
        },
        SymbolCategory {
            id: "unit",
            name: "单位",
            items: vec![
                "￥", "¥", "$", "€", "£", "₩", "¢", "฿", "℃", "℉", "㎡", "㎥", "㎞", "㎝", "㎜",
                "㎏", "㎎", "㎖", "㎗", "ℓ", "©", "®", "™", "§", "№", "℗", "¶", "†", "‡", "‰",
            ],
        },
        SymbolCategory {
            id: "num",
            name: "序号",
            items: vec![
                "①", "②", "③", "④", "⑤", "⑥", "⑦", "⑧", "⑨", "⑩", "⑪", "⑫", "⑬", "⑭", "⑮",
                "⑯", "⑰", "⑱", "⑲", "⑳", "⑴", "⑵", "⑶", "⑷", "⑸", "⑹", "⑺", "⑻", "⑼", "⑽",
                "Ⅰ", "Ⅱ", "Ⅲ", "Ⅳ", "Ⅴ", "Ⅵ", "Ⅶ", "Ⅷ", "Ⅸ", "Ⅹ", "Ⅺ", "Ⅻ", "㈠", "㈡", "㈢",
            ],
        },
        SymbolCategory {
            id: "mark",
            name: "图形",
            items: vec![
                "✓", "✔", "✕", "✖", "✗", "✘", "★", "☆", "♥", "♡", "♠", "♣", "♦", "◆", "◇",
                "●", "○", "◎", "■", "□", "▪", "▫", "▲", "△", "▼", "▽", "♪", "♫", "☀", "☁",
            ],
        },
        SymbolCategory {
            id: "greek",
            name: "希腊",
            items: vec![
                "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "ι", "κ", "λ", "μ", "ν", "ξ", "ο", "π",
                "ρ", "σ", "τ", "υ", "φ", "χ", "ψ", "ω", "Α", "Β", "Γ", "Δ", "Θ", "Λ", "Ξ", "Π",
                "Σ", "Φ", "Ψ", "Ω",
            ],
        },
        SymbolCategory {
            id: "kaomoji",
            name: "颜文字",
            items: vec![
                "(^▽^)", "(￣▽￣)", "(•‿•)", "(╯°□°）╯︵ ┻━┻", "¯\\_(ツ)_/¯", "(¬_¬)",
                "(╥﹏╥)", "(づ｡◕‿‿◕｡)づ", "(*≧ω≦)", "(ง •̀_•́)ง", "(=^･ω･^=)", "(*^▽^*)",
                "(｡･ω･｡)", "(*/ω＼*)", "(°ー°〃)", "(>_<)", "(T_T)", "(^o^)/",
            ],
        },
    ]
}

// ============================================================================
// Safe Recursive-Descent Math Expression Evaluator
// ============================================================================

pub fn format_calc_result(val: f64) -> String {
    if !val.is_finite() {
        return "无效结果".to_string();
    }
    let clean = if val.abs() < 1e-12 { 0.0 } else { val };
    if (clean - clean.round()).abs() < 1e-10 && clean.abs() < 1e15 {
        return format!("{:.0}", clean);
    }
    let s = format!("{:.10}", clean);
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    trimmed.to_string()
}

pub fn eval_math_expr(input: &str) -> Result<f64, String> {
    let mut norm = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '×' | '＊' => norm.push('*'),
            '÷' | '／' => norm.push('/'),
            '＋' => norm.push('+'),
            '－' | '−' | '—' => norm.push('-'),
            '（' => norm.push('('),
            '）' => norm.push(')'),
            '％' => norm.push('%'),
            '．' => norm.push('.'),
            ',' | '，' | ' ' | '\t' | '\n' | '\r' => {}
            '＝' | '=' => break,
            other => norm.push(other),
        }
    }
    let mut parser = MathParser {
        bytes: norm.as_bytes(),
        pos: 0,
    };
    if parser.bytes.is_empty() {
        return Err("算式为空".to_string());
    }
    let val = parser.parse_expr()?;
    if parser.pos != parser.bytes.len() {
        return Err(format!(
            "无法解析的字符: '{}'",
            &norm[parser.pos..]
        ));
    }
    if !val.is_finite() {
        return Err("结果超出数值范围或存在除零".to_string());
    }
    Ok(val)
}

struct MathParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Result<f64, String> {
        let mut left = self.parse_term()?;
        while let Some(b) = self.peek() {
            match b {
                b'+' => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut left = self.parse_power()?;
        while let Some(b) = self.peek() {
            match b {
                b'*' => {
                    self.pos += 1;
                    left *= self.parse_power()?;
                }
                b'/' => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return Err("不能除以 0".to_string());
                    }
                    left /= right;
                }
                b'%' => {
                    self.pos += 1;
                    // Support both postfix percent (`50%` -> `0.5`) and modulo (`10%3` -> `1`)
                    if matches!(self.peek(), Some(b'0'..=b'9' | b'.' | b'(' | b'a'..=b'z' | b'A'..=b'Z')) {
                        let right = self.parse_power()?;
                        if right == 0.0 {
                            return Err("不能对 0 取余".to_string());
                        }
                        left %= right;
                    } else {
                        left /= 100.0;
                    }
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> Result<f64, String> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_power()?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if self.peek() != Some(b')') {
                    return Err("括号未闭合".to_string());
                }
                self.pos += 1;
                Ok(v)
            }
            Some(b'0'..=b'9' | b'.') => self.parse_number(),
            Some(b'a'..=b'z' | b'A'..=b'Z') => self.parse_ident(),
            Some(ch) => Err(format!("意外符号: '{}'", ch as char)),
            None => Err("算式不完整".to_string()),
        }
    }

    fn parse_number(&mut self) -> Result<f64, String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || b == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let save = self.pos;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let d_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == d_start {
                self.pos = save;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "无效数字")?;
        s.parse::<f64>().map_err(|_| format!("无效数字: {}", s))
    }

    fn parse_ident(&mut self) -> Result<f64, String> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z')) {
            self.pos += 1;
        }
        let name = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "无效函数名")?
            .to_ascii_lowercase();
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let arg = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(format!("函数 {} 括号未闭合", name));
            }
            self.pos += 1;
            let res = match name.as_str() {
                "sqrt" => arg.sqrt(),
                "abs" => arg.abs(),
                "round" => arg.round(),
                "floor" => arg.floor(),
                "ceil" => arg.ceil(),
                "sin" => arg.sin(),
                "cos" => arg.cos(),
                "tan" => arg.tan(),
                "ln" => arg.ln(),
                "log" | "log10" => arg.log10(),
                _ => return Err(format!("不支持的函数: {}", name)),
            };
            return Ok(res);
        }
        match name.as_str() {
            "pi" => Ok(std::f64::consts::PI),
            "e" => Ok(std::f64::consts::E),
            _ => Err(format!("未知标识: {}", name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_math_eval_and_formatting() {
        assert_eq!(format_calc_result(eval_math_expr("1 + 2 * 3").unwrap()), "7");
        assert_eq!(format_calc_result(eval_math_expr("(1+2)×(4÷2)").unwrap()), "6");
        assert_eq!(format_calc_result(eval_math_expr("0.1 + 0.2").unwrap()), "0.3");
        assert_eq!(format_calc_result(eval_math_expr("2^10").unwrap()), "1024");
        assert_eq!(format_calc_result(eval_math_expr("sqrt(144)").unwrap()), "12");
        assert_eq!(format_calc_result(eval_math_expr("200 * 50%").unwrap()), "100");
        assert_eq!(format_calc_result(eval_math_expr("10 % 3").unwrap()), "1");
        assert!(eval_math_expr("5 / 0").is_err());
        assert!(eval_math_expr("(1 + 2").is_err());
    }

    #[test]
    fn test_toolbox_clipboard_and_phrases_persistence() {
        let dir = std::env::temp_dir().join(format!(
            "zime_toolbox_store_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let mut store = ToolboxStore::load_or_create(&dir);

        assert!(store.push_clipboard("第一条"));
        assert!(store.push_clipboard("第二条"));
        assert!(!store.push_clipboard("第二条"));
        let first_id = store.clipboard.last().unwrap().id;
        assert!(store.toggle_clipboard_pin(first_id));
        assert_eq!(store.clipboard[0].text, "第一条");
        store.clear_clipboard(false);
        assert_eq!(store.clipboard.len(), 1);
        assert_eq!(store.clipboard[0].text, "第一条");

        let created = store.upsert_phrase(None, "邮箱", "hi@example.com", "联系").unwrap();
        let store2 = ToolboxStore::load_or_create(&dir);
        assert!(store2.phrases_file.items.iter().any(|p| p.id == created.id && p.content == "hi@example.com"));
        // Clipboard survives restart
        assert_eq!(store2.clipboard.len(), 1);
        assert_eq!(store2.clipboard[0].text, "第一条");

        // Image persistence + orphan PNG cleanup on delete
        let mut store3 = ToolboxStore::load_or_create(&dir);
        assert!(store3.push_clipboard_image(&[137, 80, 78, 71], 10, 10, "deadbeef"));
        let img_id = store3
            .clipboard
            .iter()
            .find(|c| c.kind == ClipboardKind::Image)
            .unwrap()
            .id;
        let img_path = store3.clipboard_image_path("clip_deadbeef.png");
        assert!(img_path.is_file());
        assert!(store3.delete_clipboard_item(img_id));
        assert!(!img_path.is_file());

        // Pinyin category is included in built-in symbols
        assert!(builtin_symbol_categories().iter().any(|c| c.id == "pinyin" && c.items.contains(&"ā")));

        let _ = fs::remove_dir_all(&dir);
    }
}
