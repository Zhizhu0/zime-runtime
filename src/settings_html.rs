/// Modular embedded Settings UI assets compiled into the binary via `include_str!`.
///
/// Keeping HTML, CSS, and JS in dedicated source files under `src/settings_ui/` preserves
/// single-file binary deployment while providing clean separation of concerns and IDE tooling.
pub const SETTINGS_HTML: &str = include_str!("settings_ui/index.html");
pub const SETTINGS_CSS: &str = include_str!("settings_ui/styles.css");
pub const SETTINGS_JS: &str = include_str!("settings_ui/app.js");
pub const TOOLBOX_HTML: &str = include_str!("settings_ui/toolbox.html");
pub const IMAGE_EDITOR_HTML: &str = include_str!("settings_ui/image_editor.html");
