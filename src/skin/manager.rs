use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::schema::{SkinPackage, SkinValidationReport, WidgetPackage};

pub const DEFAULT_SKIN_ID: &str = "zime-default-glass";
pub const DEFAULT_SKIN_JSON: &str = include_str!("default_skin.json");

/// Lightweight summary returned to the Settings UI & Skin Editor list views.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub tags: Vec<String>,
    pub builtin: bool,
    pub has_dark_variant: bool,
    pub has_animation: bool,
    pub has_preview: bool,
    pub dir_path: Option<String>,
    pub asset_count: usize,
}

/// Asset metadata inside a skin's `assets/` folder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinAssetInfo {
    /// Relative path inside the skin directory, e.g. `"assets/cat.gif"`.
    pub rel_path: String,
    pub name: String,
    pub kind: String, // "image" | "animated_image" | "svg" | "font" | "other"
    pub size_bytes: u64,
}

pub struct SkinManager {
    skins_root: PathBuf,
    widgets_root: PathBuf,
}

impl SkinManager {
    pub fn new(app_root: &Path) -> Self {
        let skins_root = app_root.join("skins");
        let widgets_root = app_root.join("widgets");
        Self {
            skins_root,
            widgets_root,
        }
    }

    pub fn skins_root(&self) -> &Path {
        &self.skins_root
    }

    pub fn widgets_root(&self) -> &Path {
        &self.widgets_root
    }

    pub fn skin_dir(&self, skin_id: &str) -> Option<PathBuf> {
        if !is_safe_id(skin_id) {
            return None;
        }
        Some(self.skins_root.join(skin_id))
    }

    pub fn builtin_default_skin() -> SkinPackage {
        serde_json::from_str(DEFAULT_SKIN_JSON)
            .expect("built-in default_skin.json must always be valid")
    }

    /// List built-in default skin plus every valid user/cloud skin under `<app_root>/skins/`.
    pub fn list_skins(&self) -> Vec<SkinSummary> {
        let mut out = Vec::new();
        let default_skin = Self::builtin_default_skin();
        let mut seen_default_override = false;

        if let Ok(entries) = fs::read_dir(&self.skins_root) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for dir in dirs {
                let json_path = dir.join("skin.json");
                let Ok(text) = fs::read_to_string(&json_path) else {
                    continue;
                };
                let Ok(pkg) = serde_json::from_str::<SkinPackage>(&text) else {
                    continue;
                };
                let is_builtin = pkg.id == DEFAULT_SKIN_ID;
                if is_builtin {
                    seen_default_override = true;
                }
                let asset_count = count_files(&dir.join("assets"));
                let has_preview = pkg
                    .preview
                    .as_deref()
                    .map(|p| dir.join(p).is_file())
                    .unwrap_or_else(|| dir.join("preview.png").is_file());
                out.push(SkinSummary {
                    id: pkg.id.clone(),
                    name: pkg.name.clone(),
                    author: pkg.author.clone(),
                    version: pkg.version.clone(),
                    description: pkg.description.clone(),
                    tags: pkg.tags.clone(),
                    builtin: is_builtin,
                    has_dark_variant: pkg.variants.contains_key("dark"),
                    has_animation: pkg.has_live_animation(),
                    has_preview,
                    dir_path: Some(dir.to_string_lossy().to_string()),
                    asset_count,
                });
            }
        }

        if !seen_default_override {
            out.insert(
                0,
                SkinSummary {
                    id: default_skin.id.clone(),
                    name: default_skin.name.clone(),
                    author: default_skin.author.clone(),
                    version: default_skin.version.clone(),
                    description: default_skin.description.clone(),
                    tags: default_skin.tags.clone(),
                    builtin: true,
                    has_dark_variant: default_skin.variants.contains_key("dark"),
                    has_animation: default_skin.has_live_animation(),
                    has_preview: false,
                    dir_path: None,
                    asset_count: 0,
                },
            );
        } else {
            // Keep default skin first
            if let Some(idx) = out.iter().position(|s| s.id == DEFAULT_SKIN_ID) {
                let def = out.remove(idx);
                out.insert(0, def);
            }
        }
        out
    }

    /// Load a skin package and its directory (None when using the embedded fallback).
    pub fn load_skin(&self, skin_id: &str) -> Result<(SkinPackage, Option<PathBuf>), String> {
        if let Some(dir) = self.skin_dir(skin_id) {
            let p = dir.join("skin.json");
            if p.is_file() {
                let text = fs::read_to_string(&p)
                    .map_err(|e| format!("读取皮肤 '{}' 失败: {}", skin_id, e))?;
                let pkg: SkinPackage = serde_json::from_str(&text)
                    .map_err(|e| format!("解析皮肤 '{}' JSON 失败: {}", skin_id, e))?;
                return Ok((pkg, Some(dir)));
            }
        }
        if skin_id == DEFAULT_SKIN_ID || skin_id.trim().is_empty() {
            return Ok((Self::builtin_default_skin(), None));
        }
        Err(format!("未找到皮肤 '{}'", skin_id))
    }

    /// Load active skin with graceful fallback to built-in default skin.
    pub fn load_active_or_default(&self, active_id: &str) -> (SkinPackage, Option<PathBuf>, u64) {
        if let Ok((pkg, dir)) = self.load_skin(active_id) {
            let stamp = dir
                .as_deref()
                .map(|d| file_mtime_stamp(&d.join("skin.json")))
                .unwrap_or(0);
            return (pkg, dir, stamp);
        }
        (Self::builtin_default_skin(), None, 0)
    }

    /// Persist a skin package JSON into `<app_root>/skins/<id>/skin.json` after validating.
    pub fn save_skin(&self, pkg: &SkinPackage) -> Result<(PathBuf, SkinValidationReport), String> {
        let report = pkg.validate();
        if !report.valid {
            return Err(format!("皮肤校验失败: {}", report.errors.join("；")));
        }
        let dir = self
            .skin_dir(&pkg.id)
            .ok_or_else(|| format!("非法的皮肤 ID: {}", pkg.id))?;
        fs::create_dir_all(dir.join("assets"))
            .map_err(|e| format!("创建皮肤目录失败: {}", e))?;
        let text = serde_json::to_string_pretty(pkg)
            .map_err(|e| format!("序列化皮肤失败: {}", e))?;
        fs::write(dir.join("skin.json"), text)
            .map_err(|e| format!("写入 skin.json 失败: {}", e))?;
        Ok((dir, report))
    }

    /// Duplicate an existing skin under a new id and name, copying all assets.
    pub fn duplicate_skin(
        &self,
        source_id: &str,
        new_id: &str,
        new_name: &str,
    ) -> Result<SkinPackage, String> {
        if !is_safe_id(new_id) {
            return Err("新皮肤 ID 只能包含字母、数字、连字符(-)和下划线(_)".to_string());
        }
        let target_dir = self
            .skin_dir(new_id)
            .ok_or_else(|| "非法的新皮肤 ID".to_string())?;
        if target_dir.join("skin.json").is_file() {
            return Err(format!("皮肤 '{}' 已存在", new_id));
        }
        let (mut pkg, src_dir) = self.load_skin(source_id)?;
        pkg.id = new_id.to_string();
        pkg.name = if new_name.trim().is_empty() {
            format!("{} (副本)", pkg.name)
        } else {
            new_name.trim().to_string()
        };
        let (dst, _) = self.save_skin(&pkg)?;
        if let Some(sdir) = src_dir {
            let s_assets = sdir.join("assets");
            if s_assets.is_dir() {
                copy_dir_all(&s_assets, &dst.join("assets"))?;
            }
            let s_widgets = sdir.join("widgets");
            if s_widgets.is_dir() {
                copy_dir_all(&s_widgets, &dst.join("widgets"))?;
            }
        }
        Ok(pkg)
    }

    /// Delete a user/cloud skin directory (cannot delete the embedded fallback id).
    pub fn delete_skin(&self, skin_id: &str) -> Result<(), String> {
        if skin_id == DEFAULT_SKIN_ID {
            return Err("不能删除默认内置皮肤".to_string());
        }
        let dir = self
            .skin_dir(skin_id)
            .ok_or_else(|| format!("非法的皮肤 ID: {}", skin_id))?;
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(|e| format!("删除皮肤失败: {}", e))?;
        }
        Ok(())
    }

    /// Reset an overridden default skin back to the embedded original.
    pub fn reset_default_skin(&self) -> Result<(), String> {
        let dir = self
            .skin_dir(DEFAULT_SKIN_ID)
            .ok_or_else(|| "非法路径".to_string())?;
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(|e| format!("重置默认皮肤失败: {}", e))?;
        }
        Ok(())
    }

    /// List all asset files under `<skin_id>/assets/`.
    pub fn list_assets(&self, skin_id: &str) -> Vec<SkinAssetInfo> {
        let Some(dir) = self.skin_dir(skin_id) else {
            return Vec::new();
        };
        let assets_dir = dir.join("assets");
        let Ok(entries) = fs::read_dir(&assets_dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let kind = classify_asset_kind(&name).to_string();
            out.push(SkinAssetInfo {
                rel_path: format!("assets/{}", name),
                name,
                kind,
                size_bytes,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Save raw bytes as an asset inside `<skin_id>/assets/<sanitized_name>`.
    pub fn save_asset_bytes(
        &self,
        skin_id: &str,
        filename: &str,
        bytes: &[u8],
    ) -> Result<SkinAssetInfo, String> {
        let dir = self
            .skin_dir(skin_id)
            .ok_or_else(|| format!("非法的皮肤 ID: {}", skin_id))?;
        if !dir.join("skin.json").is_file() && skin_id == DEFAULT_SKIN_ID {
            let _ = self.save_skin(&Self::builtin_default_skin())?;
        }
        let clean = sanitize_filename(filename)?;
        let assets_dir = dir.join("assets");
        fs::create_dir_all(&assets_dir).map_err(|e| format!("创建 assets 目录失败: {}", e))?;
        let target = assets_dir.join(&clean);
        fs::write(&target, bytes).map_err(|e| format!("写入资产失败: {}", e))?;
        Ok(SkinAssetInfo {
            rel_path: format!("assets/{}", clean),
            kind: classify_asset_kind(&clean).to_string(),
            name: clean,
            size_bytes: bytes.len() as u64,
        })
    }

    /// Read a skin asset safely (preventing path traversal).
    pub fn read_asset(&self, skin_id: &str, rel_path: &str) -> Result<(Vec<u8>, String), String> {
        if rel_path.contains("..") || rel_path.starts_with('/') || rel_path.starts_with('\\') {
            return Err("非法的资产路径".to_string());
        }
        let dir = self
            .skin_dir(skin_id)
            .ok_or_else(|| format!("非法的皮肤 ID: {}", skin_id))?;
        let full = dir.join(rel_path);
        let bytes = fs::read(&full).map_err(|e| format!("读取资产失败: {}", e))?;
        let mime = asset_mime_type(rel_path).to_string();
        Ok((bytes, mime))
    }

    /// Save a reusable widget package into `<app_root>/widgets/<id>.json`.
    pub fn save_widget(&self, widget: &WidgetPackage) -> Result<PathBuf, String> {
        if !is_safe_id(&widget.id) {
            return Err("组件 ID 只能包含字母、数字、连字符(-)与下划线(_)".to_string());
        }
        fs::create_dir_all(&self.widgets_root)
            .map_err(|e| format!("创建 widgets 目录失败: {}", e))?;
        let path = self.widgets_root.join(format!("{}.json", widget.id));
        let text = serde_json::to_string_pretty(widget)
            .map_err(|e| format!("序列化组件失败: {}", e))?;
        fs::write(&path, text).map_err(|e| format!("保存组件失败: {}", e))?;
        Ok(path)
    }

    /// List saved external widgets in `<app_root>/widgets/`.
    pub fn list_widgets(&self) -> Vec<WidgetPackage> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.widgets_root) else {
            return out;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(text) = fs::read_to_string(&p) {
                    if let Ok(w) = serde_json::from_str::<WidgetPackage>(&text) {
                        out.push(w);
                    }
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Current mtime stamp for hot-reload polling.
    pub fn active_skin_stamp(&self, skin_id: &str) -> u64 {
        self.skin_dir(skin_id)
            .map(|d| file_mtime_stamp(&d.join("skin.json")))
            .unwrap_or(0)
    }
}

pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn sanitize_filename(name: &str) -> Result<String, String> {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无效文件名".to_string())?;
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return Err("无效文件名".to_string());
    }
    Ok(cleaned)
}

pub fn classify_asset_kind(filename: &str) -> &'static str {
    let low = filename.to_ascii_lowercase();
    if low.ends_with(".svg") {
        "svg"
    } else if low.ends_with(".gif") || low.ends_with(".apng") || low.ends_with(".webp") {
        "animated_image"
    } else if low.ends_with(".png")
        || low.ends_with(".jpg")
        || low.ends_with(".jpeg")
        || low.ends_with(".bmp")
    {
        "image"
    } else if low.ends_with(".ttf") || low.ends_with(".otf") {
        "font"
    } else {
        "other"
    }
}

pub fn asset_mime_type(path: &str) -> &'static str {
    let low = path.to_ascii_lowercase();
    if low.ends_with(".svg") {
        "image/svg+xml; charset=utf-8"
    } else if low.ends_with(".png") || low.ends_with(".apng") {
        "image/png"
    } else if low.ends_with(".jpg") || low.ends_with(".jpeg") {
        "image/jpeg"
    } else if low.ends_with(".gif") {
        "image/gif"
    } else if low.ends_with(".webp") {
        "image/webp"
    } else if low.ends_with(".bmp") {
        "image/bmp"
    } else if low.ends_with(".ttf") {
        "font/ttf"
    } else if low.ends_with(".otf") {
        "font/otf"
    } else if low.ends_with(".json") {
        "application/json; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|rd| rd.flatten().filter(|e| e.path().is_file()).count())
        .unwrap_or(0)
}

fn file_mtime_stamp(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), dst.join(entry.file_name())).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
