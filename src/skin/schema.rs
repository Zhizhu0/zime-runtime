use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const SKIN_SCHEMA_VERSION: u32 = 1;

/// User-level skin preferences persisted inside `zime_config.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinSettings {
    /// Currently active skin package ID (e.g. `"zime-default-glass"`).
    pub active_skin_id: String,
    /// Preferred color variant: `"system"` | `"light"` | `"dark"`.
    pub theme_mode: String,
    /// Show the JSON-driven floating status bar on desktop frontends.
    pub status_bar_enabled: bool,
    /// Saved floating status bar position in physical screen pixels `[x, y]`, or `None` for auto anchor.
    pub status_bar_pos: Option<[i32; 2]>,
    /// Upper bound FPS for animated images / SVG animations (1..=60).
    pub max_animation_fps: u32,
}

impl Default for SkinSettings {
    fn default() -> Self {
        Self {
            active_skin_id: "zime-default-glass".to_string(),
            theme_mode: "system".to_string(),
            status_bar_enabled: false,
            status_bar_pos: None,
            max_animation_fps: 30,
        }
    }
}

/// Complete JSON-driven skin package manifest (`skin.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinPackage {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub preview: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Base design tokens (light/default).
    #[serde(default)]
    pub tokens: SkinTokens,
    /// Optional token overrides per variant (`"dark"`, `"light"`, etc.).
    #[serde(default)]
    pub variants: BTreeMap<String, SkinTokens>,
    /// Embedded custom fonts bundled under `assets/`.
    #[serde(default)]
    pub fonts: Vec<FontAssetDef>,
    /// Multi-surface definitions designed upfront for all IME surfaces.
    #[serde(default)]
    pub surfaces: SkinSurfaces,
    /// Optional reusable widget definitions embedded inside the skin itself.
    #[serde(default)]
    pub widgets: BTreeMap<String, SkinNode>,
}

fn default_schema_version() -> u32 {
    SKIN_SCHEMA_VERSION
}

fn default_version() -> String {
    "1.0.0".to_string()
}

/// Reusable external widget package (`widget.json` inside `.zwidget` or `widgets/`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetPackage {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Root node tree for this reusable widget.
    pub root: SkinNode,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinTokens {
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default)]
    pub fonts: BTreeMap<String, String>,
    #[serde(default)]
    pub numbers: BTreeMap<String, f64>,
}

impl SkinTokens {
    /// Merge `other` on top of `self`.
    pub fn merge_overlay(&mut self, other: &SkinTokens) {
        for (k, v) in &other.colors {
            self.colors.insert(k.clone(), v.clone());
        }
        for (k, v) in &other.fonts {
            self.fonts.insert(k.clone(), v.clone());
        }
        for (k, v) in &other.numbers {
            self.numbers.insert(k.clone(), *v);
        }
    }

    pub fn lookup_string(&self, key: &str) -> Option<&str> {
        if let Some(rest) = key.strip_prefix("colors.") {
            return self.colors.get(rest).map(|s| s.as_str());
        }
        if let Some(rest) = key.strip_prefix("fonts.") {
            return self.fonts.get(rest).map(|s| s.as_str());
        }
        self.colors
            .get(key)
            .or_else(|| self.fonts.get(key))
            .map(|s| s.as_str())
    }

    pub fn lookup_number(&self, key: &str) -> Option<f64> {
        let k = key.strip_prefix("numbers.").unwrap_or(key);
        self.numbers.get(k).copied()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontAssetDef {
    pub family: String,
    pub src: String,
}

/// All IME surfaces declared in a single skin package.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinSurfaces {
    #[serde(default)]
    pub candidate: SurfaceDef,
    #[serde(default)]
    pub soft_keyboard: SurfaceDef,
    #[serde(default)]
    pub status_bar: SurfaceDef,
    #[serde(default)]
    pub toast: SurfaceDef,
    #[serde(default)]
    pub panel: SurfaceDef,
}

impl SkinSurfaces {
    pub fn get(&self, name: &str) -> Option<&SurfaceDef> {
        match name {
            "candidate" => Some(&self.candidate),
            "soft_keyboard" => Some(&self.soft_keyboard),
            "status_bar" => Some(&self.status_bar),
            "toast" => Some(&self.toast),
            "panel" => Some(&self.panel),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut SurfaceDef> {
        match name {
            "candidate" => Some(&mut self.candidate),
            "soft_keyboard" => Some(&mut self.soft_keyboard),
            "status_bar" => Some(&mut self.status_bar),
            "toast" => Some(&mut self.toast),
            "panel" => Some(&mut self.panel),
            _ => None,
        }
    }
}

/// One top-level window/surface (`candidate`, `soft_keyboard`, `status_bar`, `toast`, `panel`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SurfaceDef {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Padding reserved outside the main card for drop shadows and "out-of-bounds" decorations.
    #[serde(default = "default_shadow_pad")]
    pub window_padding: f32,
    /// Optional fixed/minimum card width in DIPs.
    #[serde(default)]
    pub width: Option<f32>,
    /// Optional fixed/minimum card height in DIPs.
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub min_width: Option<f32>,
    #[serde(default)]
    pub min_height: Option<f32>,
    /// Default anchor for floating surfaces like `status_bar` (`"bottom_right"`, `"top_left"`, etc.).
    #[serde(default)]
    pub anchor: Option<String>,
    /// Offset from caret (`[dx, dy]`) in DIPs for `candidate`.
    #[serde(default)]
    pub caret_offset: Option<[f32; 2]>,
    /// Channel accent colors used by `segment_bar` (`shuangpin`, `quanpin`, `jianpin`, etc.).
    #[serde(default)]
    pub channel_colors: BTreeMap<String, String>,
    /// Root node of the component tree.
    #[serde(default)]
    pub root: Option<SkinNode>,
    /// Candidate item template (used by `candidate_list` / `kb_candidate_strip`).
    #[serde(default)]
    pub candidate_item_template: Option<Box<SkinNode>>,
    /// Soft-keyboard key state styling overrides.
    #[serde(default)]
    pub keyboard_theme: Option<KeyboardTheme>,
}

fn default_true() -> bool {
    true
}

fn default_shadow_pad() -> f32 {
    14.0
}

/// Key styling template used by `kb_canvas` for every key style/state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeyboardTheme {
    #[serde(default)]
    pub canvas_bg: Option<String>,
    #[serde(default)]
    pub canvas_radius: Option<f32>,
    #[serde(default)]
    pub key_radius: Option<f32>,
    #[serde(default)]
    pub key_gap: Option<f32>,
    #[serde(default)]
    pub letter_bg: Option<String>,
    #[serde(default)]
    pub letter_fg: Option<String>,
    #[serde(default)]
    pub letter_border: Option<String>,
    #[serde(default)]
    pub letter_border_width: Option<f32>,
    #[serde(default)]
    pub func_bg: Option<String>,
    #[serde(default)]
    pub func_fg: Option<String>,
    #[serde(default)]
    pub active_bg: Option<String>,
    #[serde(default)]
    pub active_fg: Option<String>,
    #[serde(default)]
    pub hover_bg: Option<String>,
    #[serde(default)]
    pub pressed_bg: Option<String>,
    #[serde(default)]
    pub sub_fg: Option<String>,
    #[serde(default)]
    pub shadow_color: Option<String>,
    #[serde(default)]
    pub key_font: Option<FontStyle>,
    #[serde(default)]
    pub sub_font: Option<FontStyle>,
    #[serde(default)]
    pub action_font: Option<FontStyle>,
}

/// Universal component node for JSON-driven UI rendering.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    /// `true`/`false` or a boolean expression string (e.g. `"$state.total_pages > 1"`).
    #[serde(default = "default_visible")]
    pub visible: VisibleValue,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub layout: LayoutProps,
    #[serde(default)]
    pub style: NodeStyle,
    #[serde(default)]
    pub font: FontStyle,
    /// Media/text/action/component-specific properties.
    #[serde(default)]
    pub props: NodeProps,
    /// Optional state style overrides (`"hover"`, `"selected"`, `"pressed"`, `"active"`, `"action"`).
    #[serde(default)]
    pub states: BTreeMap<String, NodeStyleOverride>,
    /// Declarative animations (continuous or state-driven).
    #[serde(default)]
    pub animations: Vec<AnimationDef>,
    /// Optional expression bindings mapping property path -> expression string.
    /// Supported keys: `"opacity"`, `"rotate"`, `"scale"`, `"offset_x"`, `"offset_y"`,
    /// `"text"`, `"fill"`, `"stroke"`, `"svg_vars.<name>"`.
    #[serde(default)]
    pub bindings: BTreeMap<String, String>,
    /// Child nodes (for containers).
    #[serde(default)]
    pub children: Vec<SkinNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    // Containers & structure
    #[default]
    Box,
    Row,
    Column,
    Stack,
    Divider,
    // Media & vector graphics
    Image,
    AnimatedImage,
    Svg,
    Shape,
    // Text & dynamic displays
    Text,
    Badge,
    Clock,
    Stat,
    // Candidate window built-in components
    SchemeBadge,
    SingleCharBadge,
    CommittedPrefix,
    Preedit,
    SegmentBar,
    AiSuggestion,
    PageControls,
    CandidateList,
    CandidateItem,
    // Soft keyboard built-in components
    KbHeader,
    KbCandidateStrip,
    KbCanvas,
    KbActionBar,
    // Status bar & interactive
    StatusToggle,
    Button,
    WidgetRef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VisibleValue {
    Bool(bool),
    Expr(String),
}

impl Default for VisibleValue {
    fn default() -> Self {
        Self::Bool(true)
    }
}

fn default_visible() -> VisibleValue {
    VisibleValue::Bool(true)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LayoutProps {
    /// `"flow"` (default inside row/column) or `"absolute"` (free placement with anchor/offset).
    #[serde(default)]
    pub position: PositionMode,
    /// Anchor relative to parent (`"top_left"`, `"top_center"`, `"top_right"`, `"center_left"`,
    /// `"center"`, `"center_right"`, `"bottom_left"`, `"bottom_center"`, `"bottom_right"`).
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub min_width: Option<f32>,
    #[serde(default)]
    pub min_height: Option<f32>,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub max_height: Option<f32>,
    /// Flex grow factor inside `row` / `column`.
    #[serde(default)]
    pub flex: Option<f32>,
    /// Spacing between children inside `row` / `column`.
    #[serde(default)]
    pub gap: Option<f32>,
    /// `[top, right, bottom, left]` in DIPs.
    #[serde(default)]
    pub padding: Option<[f32; 4]>,
    /// `[top, right, bottom, left]` in DIPs.
    #[serde(default)]
    pub margin: Option<[f32; 4]>,
    /// Cross-axis alignment (`"start"`, `"center"`, `"end"`, `"stretch"`).
    #[serde(default)]
    pub align: Option<String>,
    /// Main-axis justification (`"start"`, `"center"`, `"end"`, `"space_between"`).
    #[serde(default)]
    pub justify: Option<String>,
    /// Candidate orientation (`"horizontal"` or `"vertical"`).
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub z_index: i32,
    /// Hit-testing behavior: `"auto"` or `"none"` (click-through).
    #[serde(default)]
    pub pointer_events: Option<String>,
    /// Clip children to rounded rect bounds.
    #[serde(default)]
    pub clip: bool,
    /// Transform helpers.
    #[serde(default)]
    pub rotate: Option<f32>,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub pivot: Option<[f32; 2]>,
    /// Allow this node to drag its owning window (e.g. `kb_header`, `status_bar` handle).
    #[serde(default)]
    pub drag_window: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PositionMode {
    #[default]
    Flow,
    Absolute,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeStyle {
    #[serde(default)]
    pub background: Option<BackgroundDef>,
    #[serde(default)]
    pub border: Option<BorderDef>,
    /// Either uniform radius or `[tl, tr, br, bl]`.
    #[serde(default)]
    pub radius: Option<RadiusDef>,
    #[serde(default)]
    pub shadows: Vec<ShadowDef>,
    #[serde(default)]
    pub opacity: Option<f32>,
    /// Foreground / text / SVG default color.
    #[serde(default)]
    pub color: Option<String>,
    /// Optional line thickness for `divider` or `shape`.
    #[serde(default)]
    pub stroke_width: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeStyleOverride {
    #[serde(default)]
    pub background: Option<BackgroundDef>,
    #[serde(default)]
    pub border: Option<BorderDef>,
    #[serde(default)]
    pub radius: Option<RadiusDef>,
    #[serde(default)]
    pub shadows: Option<Vec<ShadowDef>>,
    #[serde(default)]
    pub opacity: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub font: Option<FontStyle>,
    #[serde(default)]
    pub scale: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BackgroundDef {
    /// Solid color string (`"#RRGGBB"`, `"#RRGGBBAA"`, `"rgba(...)"`, `"$colors.bg"`).
    Solid(String),
    Gradient(GradientDef),
    Image(BgImageDef),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientDef {
    #[serde(rename = "type")]
    pub kind: String, // "linear" | "radial"
    #[serde(default)]
    pub angle: f32, // degrees (0 = left->right, 90 = top->bottom, 135 = diag)
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientStop {
    pub offset: f32, // 0.0..=1.0
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BgImageDef {
    pub image: String,
    #[serde(default)]
    pub fit: Option<String>, // "cover" | "contain" | "stretch" | "tile" | "nine_slice"
    #[serde(default)]
    pub slice: Option<[f32; 4]>, // [top, right, bottom, left] for 9-slice
    #[serde(default)]
    pub opacity: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BorderDef {
    pub width: f32,
    pub color: String,
    #[serde(default)]
    pub style: Option<String>, // "solid" | "dashed"
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RadiusDef {
    Uniform(f32),
    Corners([f32; 4]), // [tl, tr, br, bl]
}

impl RadiusDef {
    pub fn as_corners(self) -> [f32; 4] {
        match self {
            Self::Uniform(r) => [r, r, r, r],
            Self::Corners(c) => c,
        }
    }

    pub fn max_radius(self) -> f32 {
        match self {
            Self::Uniform(r) => r,
            Self::Corners(c) => c.into_iter().fold(0.0f32, f32::max),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowDef {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub blur: f32,
    #[serde(default)]
    pub spread: f32,
    pub color: String,
    /// Optional layered soft shadow count (used by default card style).
    #[serde(default)]
    pub layers: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FontStyle {
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub size: Option<f32>,
    #[serde(default)]
    pub weight: Option<u32>, // 100..=900
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub align: Option<String>, // "left" | "center" | "right"
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub line_height: Option<f32>,
    #[serde(default)]
    pub letter_spacing: Option<f32>,
    #[serde(default)]
    pub enable_color_emoji: Option<bool>,
}

/// Component-specific properties bag.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeProps {
    /// Text template (`"Tab ✦ {{state.ai_suggestion}}"` or static text).
    #[serde(default)]
    pub text: Option<String>,
    /// Asset path relative to skin dir (e.g. `"assets/deco.svg"` or `"assets/pet.gif"`).
    #[serde(default)]
    pub src: Option<String>,
    /// Inline SVG markup (great for dynamic variable-bound SVGs without extra files).
    #[serde(default)]
    pub svg: Option<String>,
    /// Key-value variables substituted into `{{name}}` placeholders inside SVG markup.
    #[serde(default)]
    pub svg_vars: BTreeMap<String, String>,
    /// Image fit mode: `"contain"` | `"cover"` | `"stretch"` | `"tile"` | `"nine_slice"`.
    #[serde(default)]
    pub fit: Option<String>,
    #[serde(default)]
    pub slice: Option<[f32; 4]>,
    /// Shape primitive: `"rect"` | `"ellipse"` | `"pill"` | `"line"`.
    #[serde(default)]
    pub shape: Option<String>,
    /// Clock format: e.g. `"HH:mm"` or `"HH:mm:ss"`.
    #[serde(default)]
    pub format: Option<String>,
    /// Stat metric key: `"wpm"`, `"today_chars"`, `"total_chars"`.
    #[serde(default)]
    pub stat_key: Option<String>,
    /// Interactive action ID for `button` / `status_toggle`:
    /// `"toggle_input_mode"`, `"toggle_punctuation"`, `"toggle_script"`, `"toggle_single_char"`,
    /// `"toggle_soft_keyboard"`, `"open_settings"`, `"open_skin_editor"`, `"prev_page"`,
    /// `"next_page"`, `"commit_ai"`, `"kb_clear"`, `"kb_space"`, `"kb_backspace"`, `"kb_enter"`,
    /// `"kb_toggle_layout"`, `"kb_close"`.
    #[serde(default)]
    pub action: Option<String>,
    /// Reference ID into `skin.widgets` (for `widget_ref`).
    #[serde(default)]
    pub widget_id: Option<String>,
    /// Index / text / annotation sub-slot visibility for candidate items.
    #[serde(default)]
    pub show_index: Option<bool>,
    #[serde(default)]
    pub show_preview: Option<bool>,
    #[serde(default)]
    pub show_segments: Option<bool>,
    #[serde(default)]
    pub index_width: Option<f32>,
    #[serde(default)]
    pub divider_color: Option<String>,
    #[serde(default)]
    pub underline_height: Option<f32>,
    /// Display mode overrides for status toggle icons/labels.
    #[serde(default)]
    pub label_on: Option<String>,
    #[serde(default)]
    pub label_off: Option<String>,
    /// Multi-state image buttons for `status_toggle` (e.g. Sogou-style hand-drawn PNG toggles).
    #[serde(default)]
    pub src_on: Option<String>,
    #[serde(default)]
    pub src_off: Option<String>,
    #[serde(default)]
    pub src_on_hover: Option<String>,
    #[serde(default)]
    pub src_off_hover: Option<String>,
    /// Custom image buttons & text toggle for `page_controls`.
    #[serde(default)]
    pub prev_src: Option<String>,
    #[serde(default)]
    pub prev_hover_src: Option<String>,
    #[serde(default)]
    pub prev_disabled_src: Option<String>,
    #[serde(default)]
    pub next_src: Option<String>,
    #[serde(default)]
    pub next_hover_src: Option<String>,
    #[serde(default)]
    pub next_disabled_src: Option<String>,
    #[serde(default)]
    pub show_page_text: Option<bool>,
    /// Free-form extra metadata preserved across editor round-trips.
    #[serde(default)]
    pub extra: HashMap<String, serde_json::Value>,
}

/// Declarative animation attached to any node (including SVGs and images).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationDef {
    /// Target property: `"rotate"`, `"scale"`, `"opacity"`, `"offset_x"`, `"offset_y"`, `"pulse"`.
    pub prop: String,
    /// Animation curve kind: `"linear"`, `"sine"`, `"ease_in_out"`, `"bounce"`, `"keyframes"`.
    #[serde(default = "default_anim_kind")]
    pub kind: String,
    #[serde(default)]
    pub from: f32,
    #[serde(default = "default_one")]
    pub to: f32,
    /// Duration of one cycle in milliseconds.
    #[serde(default = "default_duration")]
    pub duration_ms: u32,
    #[serde(default)]
    pub delay_ms: u32,
    /// `true` for continuous looping, `false` for one-shot.
    #[serde(default = "default_true")]
    pub repeat: bool,
    /// `true` for ping-pong (alternate direction).
    #[serde(default)]
    pub alternate: bool,
    /// Optional explicit keyframes (`[t_0_to_1, value]`).
    #[serde(default)]
    pub keyframes: Vec<[f32; 2]>,
}

fn default_anim_kind() -> String {
    "sine".to_string()
}
fn default_one() -> f32 {
    1.0
}
fn default_duration() -> u32 {
    2000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Resolved skin with active variant tokens merged in.
impl SkinPackage {
    pub fn resolved_tokens(&self, is_dark: bool) -> SkinTokens {
        let mut out = self.tokens.clone();
        let variant_key = if is_dark { "dark" } else { "light" };
        if let Some(overlay) = self.variants.get(variant_key) {
            out.merge_overlay(overlay);
        }
        out
    }

    pub fn validate(&self) -> SkinValidationReport {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        if self.id.trim().is_empty() {
            errors.push("皮肤 id 不能为空".to_string());
        } else if !self
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            errors.push(format!(
                "皮肤 id '{}' 只能包含字母、数字、连字符(-)与下划线(_)",
                self.id
            ));
        }

        if self.name.trim().is_empty() {
            errors.push("皮肤 name 不能为空".to_string());
        }

        if self.schema_version > SKIN_SCHEMA_VERSION {
            warnings.push(format!(
                "皮肤 schema_version ({}) 高于当前版本 ({})",
                self.schema_version, SKIN_SCHEMA_VERSION
            ));
        }

        if self.surfaces.candidate.root.is_none() {
            warnings.push("candidate（候选窗）缺少 root 节点".to_string());
        }
        if self.surfaces.soft_keyboard.root.is_none() {
            warnings.push("soft_keyboard（软键盘）缺少 root 节点".to_string());
        }

        // Guard against excessively deep trees or missing widget refs
        for (sname, sdef) in [
            ("candidate", &self.surfaces.candidate),
            ("soft_keyboard", &self.surfaces.soft_keyboard),
            ("status_bar", &self.surfaces.status_bar),
            ("toast", &self.surfaces.toast),
            ("panel", &self.surfaces.panel),
        ] {
            if let Some(root) = &sdef.root {
                validate_node(root, sname, 0, &self.widgets, &mut errors, &mut warnings);
            }
            if let Some(tpl) = &sdef.candidate_item_template {
                validate_node(tpl, sname, 0, &self.widgets, &mut errors, &mut warnings);
            }
        }

        SkinValidationReport {
            valid: errors.is_empty(),
            errors,
            warnings,
        }
    }

    /// Recursively check whether any surface uses animations, animated images, clocks, or time bindings.
    pub fn has_live_animation(&self) -> bool {
        fn node_animated(n: &SkinNode) -> bool {
            if matches!(n.node_type, NodeType::AnimatedImage | NodeType::Clock) {
                return true;
            }
            if !n.animations.is_empty() {
                return true;
            }
            if n.bindings.values().any(|expr| expr.contains("$t")) {
                return true;
            }
            if n.props
                .src
                .as_deref()
                .map(|s| {
                    let low = s.to_ascii_lowercase();
                    low.ends_with(".gif") || low.ends_with(".apng") || low.ends_with(".webp")
                })
                .unwrap_or(false)
            {
                return true;
            }
            n.children.iter().any(node_animated)
        }

        for sdef in [
            &self.surfaces.candidate,
            &self.surfaces.soft_keyboard,
            &self.surfaces.status_bar,
            &self.surfaces.toast,
            &self.surfaces.panel,
        ] {
            if sdef.enabled {
                if sdef.root.as_ref().map(node_animated).unwrap_or(false) {
                    return true;
                }
            }
        }
        false
    }
}

fn validate_node(
    node: &SkinNode,
    surface: &str,
    depth: usize,
    widgets: &BTreeMap<String, SkinNode>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    if depth > 24 {
        errors.push(format!("表面 '{}' 的组件树嵌套超过 24 层", surface));
        return;
    }
    if node.node_type == NodeType::WidgetRef {
        if let Some(wid) = &node.props.widget_id {
            if !widgets.contains_key(wid) {
                warnings.push(format!(
                    "表面 '{}' 节点 '{}' 引用的 widget '{}' 未在 skin.widgets 中找到",
                    surface, node.id, wid
                ));
            }
        }
    }
    if let Some(src) = &node.props.src {
        if src.contains("..") {
            errors.push(format!(
                "表面 '{}' 节点 '{}' 的资源路径 '{}' 禁止包含 '..'",
                surface, node.id, src
            ));
        }
    }
    for anim in &node.animations {
        if anim.duration_ms == 0 {
            warnings.push(format!(
                "表面 '{}' 节点 '{}' 存在 duration_ms=0 的动画，已按静态处理",
                surface, node.id
            ));
        }
    }
    for child in &node.children {
        validate_node(child, surface, depth + 1, widgets, errors, warnings);
    }
}

/// Resolve a color/token string like `"$colors.accent"` or `"{{colors.accent}}"` against tokens.
pub fn resolve_token_str<'a>(raw: &'a str, tokens: &'a SkinTokens) -> String {
    let trimmed = raw.trim();
    if let Some(key) = trimmed.strip_prefix('$') {
        if let Some(val) = tokens.lookup_string(key) {
            return val.to_string();
        }
    }
    if let Some(inner) = trimmed.strip_prefix("{{").and_then(|s| s.strip_suffix("}}")) {
        let key = inner.trim();
        let key = key.strip_prefix("tokens.").unwrap_or(key);
        if let Some(val) = tokens.lookup_string(key) {
            return val.to_string();
        }
    }
    raw.to_string()
}

/// Parse `#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)`, `rgba(r,g,b,a)` into `[r, g, b, a]` (0..=1).
pub fn parse_color_rgba(input: &str) -> Option<[f32; 4]> {
    let s = input.trim();
    if s.eq_ignore_ascii_case("transparent") {
        return Some([0.0, 0.0, 0.0, 0.0]);
    }
    if let Some(hex) = s.strip_prefix('#') {
        let bytes = hex.as_bytes();
        return match bytes.len() {
            3 => {
                let r = hex_nibble(bytes[0])?;
                let g = hex_nibble(bytes[1])?;
                let b = hex_nibble(bytes[2])?;
                Some([(r * 17) as f32 / 255.0, (g * 17) as f32 / 255.0, (b * 17) as f32 / 255.0, 1.0])
            }
            6 => {
                let r = hex_byte(bytes[0], bytes[1])?;
                let g = hex_byte(bytes[2], bytes[3])?;
                let b = hex_byte(bytes[4], bytes[5])?;
                Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0])
            }
            8 => {
                let r = hex_byte(bytes[0], bytes[1])?;
                let g = hex_byte(bytes[2], bytes[3])?;
                let b = hex_byte(bytes[4], bytes[5])?;
                let a = hex_byte(bytes[6], bytes[7])?;
                Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0])
            }
            _ => None,
        };
    }
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("RGBA("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
        if parts.len() == 4 {
            let r = parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
            let g = parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
            let b = parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
            let a = parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0);
            return Some([r, g, b, a]);
        }
    }
    if let Some(inner) = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("RGB("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
        if parts.len() == 3 {
            let r = parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
            let g = parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
            let b = parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0) / 255.0;
            return Some([r, g, b, 1.0]);
        }
    }
    None
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}
