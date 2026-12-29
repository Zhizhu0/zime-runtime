use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use zime_core::ContextHint;

use crate::config::{PunctuationMode, RuntimeConfig, ScriptMode};
use crate::events::{self, BusEvent};
use crate::icon;
use crate::logger;
use crate::packs;
use crate::runtime::SharedRuntime;
use crate::settings_html::{SETTINGS_CSS, SETTINGS_HTML, SETTINGS_JS};

/// Platform-specific UI hooks injected by the host frontend (e.g. `zime4windows` supplies
/// Win32 soft-keyboard toggle and COM `IFileOpenDialog` file/folder pickers).
pub trait PlatformSettingsHooks: Send + Sync {
    fn toggle_soft_keyboard(&self) {}

    fn open_skin_editor(&self, _skin_id: Option<&str>) {}

    fn open_toolbox(&self, _tab: &str) {}

    fn copy_text(&self, _text: &str) -> Result<(), String> {
        Err("当前平台前端未提供剪切板写入能力".to_string())
    }

    fn copy_image_file(&self, _path: &std::path::Path) -> Result<(), String> {
        Err("当前平台前端未提供图片剪切板写入能力".to_string())
    }

    fn commit_text_to_target(&self, _text: &str) -> Result<(), String> {
        Err("当前平台前端未提供文本直接上屏能力".to_string())
    }

    fn render_skin_preview(
        &self,
        _skin_json: &str,
        _skin_dir: Option<&std::path::Path>,
        _surface: &str,
        _dark: bool,
    ) -> Result<Vec<u8>, String> {
        Err("当前平台前端未提供皮肤实时预览渲染器".to_string())
    }

    fn import_skin_package(
        &self,
        _zskin_path: &str,
        _skins_root: &std::path::Path,
    ) -> Result<String, String> {
        Err("当前平台前端未提供 .zskin 导入器".to_string())
    }

    fn export_skin_package(
        &self,
        _skin: &crate::skin::SkinPackage,
        _skin_dir: Option<&std::path::Path>,
        _out_path: &str,
    ) -> Result<(), String> {
        Err("当前平台前端未提供 .zskin 导出器".to_string())
    }

    fn pick_file(
        &self,
        _title: &str,
        _initial: &str,
        _filter: &str,
    ) -> Result<Option<String>, String> {
        Err("当前平台前端未提供本地文件选择器".to_string())
    }

    fn pick_folder(&self, _title: &str, _initial: &str) -> Result<Option<String>, String> {
        Err("当前平台前端未提供本地目录选择器".to_string())
    }
}

/// Default no-op platform hooks for headless/CLI/non-UI hosts.
pub struct NoopSettingsHooks;
impl PlatformSettingsHooks for NoopSettingsHooks {}

/// Preferred fixed localhost port so an open Settings window survives restarts cleanly.
pub const PREFERRED_SETTINGS_PORT: u16 = 28945;

/// Start lightweight localhost HTTP API server for the visual Settings UI.
/// Returns the bound TCP port on 127.0.0.1.
pub fn start_settings_http_server(
    engine: SharedRuntime,
    hooks: Arc<dyn PlatformSettingsHooks>,
) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", PREFERRED_SETTINGS_PORT))
        .or_else(|_| TcpListener::bind("127.0.0.1:0"))
        .map_err(|e| format!("无法绑定设置页面本地端口: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let eng = engine.clone();
            let h = hooks.clone();
            thread::spawn(move || {
                handle_http(stream, eng, h);
            });
        }
    });

    Ok(port)
}

pub(crate) fn handle_http(
    mut stream: TcpStream,
    engine: SharedRuntime,
    hooks: Arc<dyn PlatformSettingsHooks>,
) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let (path, query) = match parts[1].split_once('?') {
        Some((p, q)) => (p, q),
        None => (parts[1], ""),
    };

    let mut content_len: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body = vec![0u8; content_len.min(16 * 1024 * 1024)];
    if !body.is_empty() {
        let _ = reader.read_exact(&mut body);
    }
    if crate::skin_api::try_handle_skin_route(&mut stream, method, path, query, &body, &engine, &hooks) {
        return;
    }
    if crate::toolbox_api::try_handle_toolbox_route(&mut stream, method, path, query, &body, &engine, &hooks) {
        return;
    }
    let body_str = String::from_utf8_lossy(&body);

    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => {
            write_response(&mut stream, "200 OK", "text/html; charset=utf-8", SETTINGS_HTML.as_bytes());
        }
        ("GET", "/assets/styles.css") => {
            write_response(&mut stream, "200 OK", "text/css; charset=utf-8", SETTINGS_CSS.as_bytes());
        }
        ("GET", "/assets/app.js") => {
            write_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", SETTINGS_JS.as_bytes());
        }
        ("GET", "/favicon.ico") => {
            static FAVICON_ICO: OnceLock<Vec<u8>> = OnceLock::new();
            let bytes = FAVICON_ICO.get_or_init(|| icon::render_zime_ico_bytes(false));
            write_response(&mut stream, "200 OK", "image/x-icon", bytes);
        }
        ("GET", "/favicon.svg") => {
            write_response(
                &mut stream,
                "200 OK",
                "image/svg+xml; charset=utf-8",
                icon::render_zime_svg(false).as_bytes(),
            );
        }
        ("GET", "/api/events") => {
            handle_sse_stream(stream, engine);
        }
        ("GET", "/api/config") => {
            let json = if let Ok(mgr) = engine.lock() {
                serde_json::json!({
                    "config": mgr.config(),
                    "stats": mgr.engine_stats(),
                    "presets": mgr.packs_presets(),
                    "catalog": mgr.packs_catalog(),
                    "ai_status": mgr.ai_status(),
                    "typing_stats": mgr.typing_stats_snapshot(),
                    "ui_hash": settings_ui_hash(),
                })
            } else {
                serde_json::json!({ "error": "engine lock failed" })
            };
            write_json(&mut stream, "200 OK", &json);
        }
        ("GET", "/api/typing_stats") => {
            let json = if let Ok(mgr) = engine.lock() {
                serde_json::json!({
                    "ok": true,
                    "typing_stats": mgr.typing_stats_snapshot(),
                })
            } else {
                serde_json::json!({ "ok": false, "error": "engine lock failed" })
            };
            write_json(&mut stream, "200 OK", &json);
        }
        ("GET", "/api/ai") => {
            let json = if let Ok(mgr) = engine.lock() {
                serde_json::json!({
                    "ok": true,
                    "ai": mgr.ai_settings(),
                    "status": mgr.ai_status(),
                })
            } else {
                serde_json::json!({ "ok": false, "error": "engine lock failed" })
            };
            write_json(&mut stream, "200 OK", &json);
        }
        ("POST", "/api/ai") => {
            match serde_json::from_str::<crate::config::Phase3AiSettings>(&body_str) {
                Ok(ai_cfg) => {
                    let res = engine
                        .lock()
                        .map_err(|_| "lock error".to_string())
                        .and_then(|mut mgr| {
                            mgr.set_ai_settings(ai_cfg)?;
                            Ok((mgr.ai_settings(), mgr.ai_status()))
                        });
                    match res {
                        Ok((saved, status)) => write_json(
                            &mut stream,
                            "200 OK",
                            &serde_json::json!({ "ok": true, "ai": saved, "status": status }),
                        ),
                        Err(e) => write_json(
                            &mut stream,
                            "400 Bad Request",
                            &serde_json::json!({ "ok": false, "error": e }),
                        ),
                    }
                }
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": format!("AI 配置解析失败: {}", e) }),
                ),
            }
        }
        ("POST", "/api/ai/download") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let auto_enable = parsed
                .get("enable")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let req_variant = parsed
                .get("variant")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            // Release engine lock BEFORE network I/O so typing never blocks.
            let packs_root_res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| {
                    let var = req_variant
                        .clone()
                        .unwrap_or_else(|| mgr.ai_settings().model_variant);
                    (mgr.packs_root(), var)
                });
            let res = packs_root_res.and_then(|(packs_root, variant)| {
                let norm_variant =
                    crate::phase3_ai::normalize_model_variant(&variant).to_string();
                let model_rel = crate::phase3_ai::nlm_model_rel_for_variant(&norm_variant);
                let model_path = packs::ensure_remote_file(&packs_root, model_rel, force)?;
                let vocab_path = packs::ensure_remote_file(
                    &packs_root,
                    crate::phase3_ai::DEFAULT_NLM_VOCAB_REL,
                    force,
                )?;
                let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                let cur_variant =
                    crate::phase3_ai::normalize_model_variant(&mgr.ai_settings().model_variant);
                let should_switch_variant = auto_enable && req_variant.is_some();
                let should_reload = auto_enable || cur_variant == norm_variant;
                if should_switch_variant {
                    let mut ai_cfg = mgr.ai_settings();
                    ai_cfg.model_variant = norm_variant.clone();
                    let _ = mgr.set_ai_settings(ai_cfg);
                }
                if should_reload {
                    packs::mark_download_applying(&packs_root, model_rel, "正在加载神经模型...");
                    let reload_res = mgr.reload_ai_model(auto_enable);
                    packs::finish_download_apply(
                        &packs_root,
                        model_rel,
                        reload_res.is_ok(),
                        if reload_res.is_ok() {
                            if auto_enable {
                                "下载并启用完成"
                            } else {
                                "更新并重载完成"
                            }
                        } else {
                            "模型加载失败"
                        },
                    );
                    reload_res?;
                }
                let catalog = packs::load_manifest_catalog(&packs_root);
                Ok((
                    model_path.to_string_lossy().to_string(),
                    vocab_path.to_string_lossy().to_string(),
                    mgr.ai_settings(),
                    mgr.ai_status(),
                    catalog,
                ))
            });
            match res {
                Ok((model_path, vocab_path, ai, status, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({
                        "ok": true,
                        "model_path": model_path,
                        "vocab_path": vocab_path,
                        "ai": ai,
                        "status": status,
                        "catalog": catalog,
                    }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/ai/delete") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let req_variant = parsed
                .get("variant")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    let packs_root = mgr.packs_root();
                    let cur_variant =
                        crate::phase3_ai::normalize_model_variant(&mgr.ai_settings().model_variant);
                    let variant = req_variant.unwrap_or_else(|| cur_variant.to_string());
                    let norm_variant = crate::phase3_ai::normalize_model_variant(&variant);
                    let model_rel = crate::phase3_ai::nlm_model_rel_for_variant(norm_variant);
                    let _ = packs::delete_local_file(&packs_root, model_rel)?;
                    if norm_variant == cur_variant {
                        mgr.reload_ai_model(false)?;
                    }
                    Ok((mgr.ai_settings(), mgr.ai_status(), mgr.packs_catalog()))
                });
            match res {
                Ok((ai, status, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "ai": ai, "status": status, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("GET", "/api/input_state") => {
            let json = input_state_snapshot(&engine);
            write_json(&mut stream, "200 OK", &json);
        }
        ("POST", "/api/input_state") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    if let Some(v) = parsed.get("punctuation_mode") {
                        let mode: PunctuationMode = serde_json::from_value(v.clone())
                            .map_err(|e| format!("无效的 punctuation_mode: {}", e))?;
                        mgr.set_punctuation_mode(mode);
                    }
                    if let Some(v) = parsed.get("script_mode") {
                        let mode: ScriptMode = serde_json::from_value(v.clone())
                            .map_err(|e| format!("无效的 script_mode: {}", e))?;
                        mgr.set_script_mode(mode);
                    }
                    if let Some(v) = parsed
                        .get("numpad_decimal_always_english")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_numpad_decimal_always_english(v);
                    }
                    if let Some(v) = parsed
                        .get("period_after_digit_english")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_period_after_digit_english(v);
                    }
                    if let Some(v) = parsed
                        .get("inline_setting_candidates")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_inline_setting_candidates(v);
                    }
                    if let Some(v) = parsed
                        .get("show_corrected_preedit")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_show_corrected_preedit(v);
                    }
                    if let Some(v) = parsed
                        .get("expand_on_page")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_expand_on_page(v);
                    }
                    if let Some(v) = parsed
                        .get("commit_on_symbol_while_composing")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_commit_on_symbol_while_composing(v);
                    }
                    if let Some(v) = parsed
                        .get("commit_raw_on_interrupt")
                        .and_then(|x| x.as_bool())
                    {
                        mgr.set_commit_raw_on_interrupt(v);
                    }
                    Ok(())
                });
            match res {
                Ok(()) => {
                    let json = input_state_snapshot(&engine);
                    write_json(&mut stream, "200 OK", &json);
                }
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/config") => {
            match serde_json::from_str::<RuntimeConfig>(&body_str) {
                Ok(cfg) => {
                    let res = engine
                        .lock()
                        .map_err(|_| "lock error".to_string())
                        .and_then(|mut mgr| {
                            mgr.apply_config(cfg)?;
                            Ok((mgr.config().clone(), mgr.engine_stats()))
                        });
                    match res {
                        Ok((saved_cfg, stats)) => write_json(
                            &mut stream,
                            "200 OK",
                            &serde_json::json!({ "ok": true, "config": saved_cfg, "stats": stats }),
                        ),
                        Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
                    }
                }
                Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": format!("JSON 解析失败: {}", e) })),
            }
        }
        ("POST", "/api/reload") => {
            match serde_json::from_str::<RuntimeConfig>(&body_str) {
                Ok(cfg) => {
                    let res = engine
                        .lock()
                        .map_err(|_| "lock error".to_string())
                        .and_then(|mut mgr| {
                            mgr.reload_engine(cfg)?;
                            Ok((mgr.config().clone(), mgr.engine_stats()))
                        });
                    match res {
                        Ok((saved_cfg, stats)) => write_json(
                            &mut stream,
                            "200 OK",
                            &serde_json::json!({ "ok": true, "config": saved_cfg, "stats": stats }),
                        ),
                        Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
                    }
                }
                Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e.to_string() })),
            }
        }
        ("POST", "/api/reset") => {
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    let cfg = mgr.reset_config_default()?;
                    Ok((cfg, mgr.engine_stats()))
                });
            match res {
                Ok((cfg, stats)) => write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "config": cfg, "stats": stats })),
                Err(e) => write_json(&mut stream, "500 Internal Server Error", &serde_json::json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/decode") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let input = parsed.get("input").and_then(|v| v.as_str()).unwrap_or("");
            let top_k = parsed.get("top_k").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
            let left = parsed.get("left_context").and_then(|v| v.as_str()).unwrap_or("");
            let right = parsed.get("right_context").and_then(|v| v.as_str()).unwrap_or("");
            let page_text = parsed.get("page_text").and_then(|v| v.as_str()).unwrap_or("");
            let hotwords: Vec<String> = parsed
                .get("hotwords")
                .and_then(|v| v.as_str())
                .map(|s| s.split_whitespace().map(|w| w.to_string()).collect())
                .unwrap_or_default();
            let ctx = if !left.is_empty() || !right.is_empty() || !page_text.is_empty() || !hotwords.is_empty() {
                Some(ContextHint {
                    left_context: left.to_string(),
                    right_context: right.to_string(),
                    page_hotwords: hotwords,
                    page_text: page_text.to_string(),
                })
            } else {
                None
            };
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mgr| mgr.sandbox_decode_with_context(input, top_k, ctx));
            match res {
                Ok(cands) => write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "candidates": cands })),
                Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/context") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let left = parsed.get("left_context").and_then(|v| v.as_str()).unwrap_or("");
            let right = parsed.get("right_context").and_then(|v| v.as_str()).unwrap_or("");
            let page_text = parsed.get("page_text").and_then(|v| v.as_str()).unwrap_or("");
            let hotwords: Vec<String> = parsed
                .get("hotwords")
                .and_then(|v| v.as_str())
                .map(|s| s.split_whitespace().map(|w| w.to_string()).collect())
                .unwrap_or_default();
            let stats = engine.lock().ok().map(|mut mgr| {
                mgr.set_manual_context(left, right, page_text, &hotwords);
                mgr.engine_stats()
            });
            events::publish(BusEvent::ConfigChanged);
            write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "stats": stats }));
        }
        ("POST", "/api/context/clear") => {
            let stats = engine.lock().ok().map(|mut mgr| {
                mgr.clear_context();
                mgr.engine_stats()
            });
            events::publish(BusEvent::ConfigChanged);
            write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "stats": stats }));
        }
        ("GET", "/api/logs") => {
            let stats = engine.lock().ok().map(|mgr| mgr.engine_stats());
            write_json(
                &mut stream,
                "200 OK",
                &serde_json::json!({
                    "ok": true,
                    "log_path": logger::log_path_string(),
                    "logs": logger::recent_logs(),
                    "stats": stats,
                }),
            );
        }
        ("POST", "/api/logs/clear") => {
            logger::clear_logs();
            write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true }));
        }
        ("GET", "/api/user") => {
            let json = engine
                .lock()
                .map(|mgr| mgr.list_user_words())
                .unwrap_or_else(|_| serde_json::json!({}));
            write_json(&mut stream, "200 OK", &json);
        }
        ("POST", "/api/user/zh") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let word = parsed.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
            let pinyin = parsed.get("pinyin").and_then(|v| v.as_str()).unwrap_or("").trim();
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| mgr.add_user_zh_word(word, pinyin));
            match res {
                Ok(()) => write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true })),
                Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/user/en") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let word = parsed.get("word").and_then(|v| v.as_str()).unwrap_or("").trim();
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| mgr.add_user_en_word(word));
            match res {
                Ok(()) => write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true })),
                Err(e) => write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/user/reset") => {
            let stats = engine.lock().ok().map(|mut mgr| {
                let _ = mgr.reset_user_profile();
                mgr.engine_stats()
            });
            write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "stats": stats }));
        }
        ("POST", "/api/user/profile/switch") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let raw_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let save_previous = parsed
                .get("save_previous")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    let resolved = mgr.switch_user_profile(raw_path, save_previous)?;
                    Ok((resolved, mgr.config().clone(), mgr.engine_stats()))
                });
            match res {
                Ok((resolved, cfg, stats)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "profile_path": resolved, "config": cfg, "stats": stats }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("GET", "/api/packs/progress") | ("GET", "/api/downloads") => {
            let mut snap = packs::download_progress_snapshot();
            if let Some(obj) = snap.as_object_mut() {
                obj.insert("ok".to_string(), serde_json::json!(true));
            }
            write_json(&mut stream, "200 OK", &snap);
        }
        ("POST", "/api/downloads/cancel") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let cancel_all = parsed.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let cancelled_count = if cancel_all {
                packs::cancel_all_downloads()
            } else {
                let target = parsed
                    .get("id")
                    .or_else(|| parsed.get("key"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                usize::from(packs::cancel_download(target))
            };
            let mut snap = packs::download_progress_snapshot();
            if let Some(obj) = snap.as_object_mut() {
                obj.insert("ok".to_string(), serde_json::json!(true));
                obj.insert("cancelled".to_string(), serde_json::json!(cancelled_count));
            }
            write_json(&mut stream, "200 OK", &snap);
        }
        ("POST", "/api/downloads/clear") => {
            let removed = packs::clear_finished_downloads();
            let mut snap = packs::download_progress_snapshot();
            if let Some(obj) = snap.as_object_mut() {
                obj.insert("ok".to_string(), serde_json::json!(true));
                obj.insert("removed".to_string(), serde_json::json!(removed));
            }
            write_json(&mut stream, "200 OK", &snap);
        }
        ("POST", "/api/downloads/remove") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let target = parsed
                .get("id")
                .or_else(|| parsed.get("key"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let removed = packs::remove_download_record(target);
            let mut snap = packs::download_progress_snapshot();
            if let Some(obj) = snap.as_object_mut() {
                obj.insert("ok".to_string(), serde_json::json!(true));
                obj.insert("removed".to_string(), serde_json::json!(removed));
            }
            write_json(&mut stream, "200 OK", &snap);
        }
        ("GET", "/api/mirror") => {
            let cfg = packs::get_mirror_config();
            write_json(
                &mut stream,
                "200 OK",
                &serde_json::json!({
                    "ok": true,
                    "mirror": cfg,
                    "presets": packs::mirror_presets_json(),
                    "raw_base_url": packs::raw_base_url(),
                    "release_base_url": packs::release_base_url(),
                }),
            );
        }
        ("POST", "/api/mirror") => {
            let parsed: Result<packs::MirrorConfig, _> = serde_json::from_str(&body_str);
            match parsed {
                Ok(new_cfg) => {
                    let dirs = engine
                        .lock()
                        .map_err(|_| "lock error".to_string())
                        .map(|mgr| (mgr.config_dir(), mgr.packs_root()));
                    let res = dirs.and_then(|(cfg_dir, packs_root)| {
                        let saved = packs::save_mirror_config_to_dir(&cfg_dir, new_cfg)?;
                        let catalog = packs::load_manifest_catalog(&packs_root);
                        Ok((saved, catalog))
                    });
                    match res {
                        Ok((saved, catalog)) => {
                            events::publish(BusEvent::ConfigChanged);
                            write_json(
                                &mut stream,
                                "200 OK",
                                &serde_json::json!({
                                    "ok": true,
                                    "mirror": saved,
                                    "raw_base_url": packs::raw_base_url(),
                                    "release_base_url": packs::release_base_url(),
                                    "catalog": catalog,
                                }),
                            );
                        }
                        Err(e) => write_json(
                            &mut stream,
                            "400 Bad Request",
                            &serde_json::json!({ "ok": false, "error": e }),
                        ),
                    }
                }
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": format!("镜像配置 JSON 无效: {}", e) }),
                ),
            }
        }
        ("POST", "/api/packs/sync") => {
            // Release engine lock BEFORE network I/O so typing, TSF focus, and WH_KEYBOARD_LL never freeze.
            let packs_root_res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root());
            let res = packs_root_res.and_then(|packs_root| {
                let catalog = packs::sync_manifest_only(&packs_root, true)?;
                let presets = packs::load_all_presets(&packs_root);
                let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                mgr.reload_emoji_mapper_if_changed();
                let stats = mgr.engine_stats();
                Ok((presets, catalog, stats))
            });
            match res {
                Ok((presets, catalog, stats)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "presets": presets, "catalog": catalog, "stats": stats }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/download") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let packs_root_res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root());
            let res = packs_root_res.and_then(|packs_root| {
                let local = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                let presets = packs::load_all_presets(&packs_root);
                let catalog = packs::load_manifest_catalog(&packs_root);
                let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                mgr.reload_emoji_mapper_if_changed();
                if rel_path.ends_with(".znlm") || rel_path.ends_with("zime_vocab_16k.json") {
                    let _ = mgr.reload_ai_model(false);
                }
                let stats = mgr.engine_stats();
                Ok((local.to_string_lossy().to_string(), presets, catalog, stats))
            });
            match res {
                Ok((local_path, presets, catalog, stats)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "local_path": local_path, "presets": presets, "catalog": catalog, "stats": stats }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/delete") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mgr| {
                    let deleted = mgr.delete_local_pack_asset(rel_path)?;
                    Ok((deleted, mgr.packs_presets(), mgr.packs_catalog(), mgr.engine_stats()))
                });
            match res {
                Ok((deleted, presets, catalog, stats)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "deleted": deleted, "presets": presets, "catalog": catalog, "stats": stats }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/apply_shuangpin") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if !rel_path.is_empty() {
                        let local = packs::join_rel(&packs_root, rel_path);
                        let has_local = local.is_file()
                            && std::fs::metadata(&local).map(|m| m.len() > 0).unwrap_or(false);
                        if force || !has_local {
                            let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                        }
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    mgr.apply_shuangpin_pack(id, rel_path, false)?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/apply_number_map") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if !rel_path.is_empty() {
                        let local = packs::join_rel(&packs_root, rel_path);
                        let has_local = local.is_file()
                            && std::fs::metadata(&local).map(|m| m.len() > 0).unwrap_or(false);
                        if force || !has_local {
                            let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                        }
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    mgr.apply_number_map_pack(rel_path, false)?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/apply_symbol_map") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if !rel_path.is_empty() {
                        let local = packs::join_rel(&packs_root, rel_path);
                        let has_local = local.is_file()
                            && std::fs::metadata(&local).map(|m| m.len() > 0).unwrap_or(false);
                        if force || !has_local {
                            let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                        }
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    mgr.apply_symbol_map_pack(rel_path, false)?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/apply_layout") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if !rel_path.is_empty() {
                        let local = packs::join_rel(&packs_root, rel_path);
                        let has_local = local.is_file()
                            && std::fs::metadata(&local).map(|m| m.len() > 0).unwrap_or(false);
                        if force || !has_local {
                            let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                        }
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    mgr.apply_layout_pack(id, rel_path, false)?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/clear_shuangpin") => {
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    mgr.clear_shuangpin_pack()?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/clear_layout") => {
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    mgr.clear_layout_pack()?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/clear_number_map") => {
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    mgr.clear_number_map_pack()?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/clear_symbol_map") => {
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    mgr.clear_symbol_map_pack()?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/emoji") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let enable = parsed.get("enable").and_then(|v| v.as_bool()).unwrap_or(true);
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if enable && !rel_path.is_empty() {
                        let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    mgr.toggle_emoji_pack(rel_path, enable, false)?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/base_dict") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let kind = parsed.get("kind").and_then(|v| v.as_str()).unwrap_or("zh").trim();
            let enable = parsed.get("enable").and_then(|v| v.as_bool()).unwrap_or(true);
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if enable && !rel_path.is_empty() {
                        let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                        packs::mark_download_applying(&packs_root, rel_path, "正在编译并重载词库...");
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    let res = mgr.toggle_base_dict_pack(rel_path, kind, enable, false);
                    if enable && !rel_path.is_empty() {
                        packs::finish_download_apply(
                            &packs_root,
                            rel_path,
                            res.is_ok(),
                            if res.is_ok() { "下载并生效完成" } else { "词库加载失败" },
                        );
                    }
                    res?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/ngram") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let slot = parsed.get("slot").and_then(|v| v.as_str()).unwrap_or("lm_bin").trim();
            let enable = parsed.get("enable").and_then(|v| v.as_bool()).unwrap_or(true);
            let force = parsed.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    if enable && !rel_path.is_empty() {
                        let _ = packs::ensure_remote_file(&packs_root, rel_path, force)?;
                        packs::mark_download_applying(&packs_root, rel_path, "正在加载语言模型...");
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    let res = mgr.configure_ngram_pack(rel_path, slot, enable, false);
                    if enable && !rel_path.is_empty() {
                        packs::finish_download_apply(
                            &packs_root,
                            rel_path,
                            res.is_ok(),
                            if res.is_ok() { "下载并加载完成" } else { "模型加载失败" },
                        );
                    }
                    res?;
                    Ok((mgr.config().clone(), mgr.engine_stats(), mgr.packs_presets(), mgr.packs_catalog()))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/add") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let boost = parsed.get("boost").and_then(|v| v.as_f64());
            let include_extends = parsed
                .get("include_extends")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| mgr.packs_root())
                .and_then(|packs_root| {
                    packs::predownload_pack_and_extends(&packs_root, id, path, include_extends)?;
                    if !path.is_empty() {
                        packs::mark_download_applying(&packs_root, path, "正在热挂载词典包...");
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    let res = mgr.load_dict_pack_with_extends(id, path, boost, include_extends);
                    if !path.is_empty() {
                        packs::finish_download_apply(
                            &packs_root,
                            path,
                            res.is_ok(),
                            if res.is_ok() { "下载并挂载完成" } else { "挂载失败" },
                        );
                    }
                    let packs = res?;
                    Ok((packs, mgr.config().clone(), mgr.engine_stats(), mgr.packs_catalog()))
                });
            match res {
                Ok((packs, cfg, stats, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "packs": packs, "config": cfg, "stats": stats, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/remove") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let res = engine.lock().map_err(|_| "lock error".to_string()).map(|mut mgr| {
                let removed = mgr.remove_dict_pack(id);
                (removed, mgr.config().clone(), mgr.engine_stats(), mgr.packs_catalog())
            });
            match res {
                Ok((removed, cfg, stats, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "removed": removed, "config": cfg, "stats": stats, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/toggle") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let enabled = parsed.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let res = engine.lock().map_err(|_| "lock error".to_string()).map(|mut mgr| {
                let updated = mgr.set_dict_pack_enabled(id, enabled);
                (updated, mgr.config().clone(), mgr.engine_stats(), mgr.packs_catalog())
            });
            match res {
                Ok((updated, cfg, stats, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": updated, "config": cfg, "stats": stats, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/boost") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let boost = parsed.get("boost").and_then(|v| v.as_f64()).unwrap_or(3.6);
            let res = engine.lock().map_err(|_| "lock error".to_string()).map(|mut mgr| {
                let updated = mgr.set_dict_pack_boost(id, boost);
                (updated, mgr.config().clone(), mgr.engine_stats(), mgr.packs_catalog())
            });
            match res {
                Ok((updated, cfg, stats, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": updated, "config": cfg, "stats": stats, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/packs/reload") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id_opt = parsed
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let refresh_remote = parsed
                .get("refresh_remote")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .map(|mgr| {
                    let rels = if refresh_remote {
                        mgr.remote_paths_for_pack_reload(id_opt)
                    } else {
                        Vec::new()
                    };
                    (mgr.packs_root(), rels)
                })
                .and_then(|(packs_root, rels)| {
                    for rel in rels {
                        let _ = packs::ensure_remote_file(&packs_root, &rel, true)?;
                    }
                    let mut mgr = engine.lock().map_err(|_| "lock error".to_string())?;
                    if let Some(id) = id_opt {
                        let _ = mgr.reload_dict_pack(id, false)?;
                    } else {
                        let _ = mgr.reload_all_dict_packs(false)?;
                    }
                    Ok((mgr.engine_stats(), mgr.packs_catalog()))
                });
            match res {
                Ok((stats, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "stats": stats, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/open_soft_keyboard") => {
            hooks.toggle_soft_keyboard();
            write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true }));
        }
        ("POST", "/api/data_dir") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let dir = parsed.get("dir").and_then(|v| v.as_str()).unwrap_or("").trim();
            let res = engine
                .lock()
                .map_err(|_| "lock error".to_string())
                .and_then(|mut mgr| {
                    mgr.change_user_data_dir(dir)?;
                    Ok((
                        mgr.config().clone(),
                        mgr.engine_stats(),
                        mgr.packs_presets(),
                        mgr.packs_catalog(),
                    ))
                });
            match res {
                Ok((cfg, stats, presets, catalog)) => write_json(
                    &mut stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "config": cfg, "stats": stats, "presets": presets, "catalog": catalog }),
                ),
                Err(e) => write_json(
                    &mut stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
        }
        ("POST", "/api/pick_file") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let title = parsed
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("选择本地文件");
            let filter = parsed
                .get("filter")
                .and_then(|v| v.as_str())
                .unwrap_or("all");
            let initial = parsed.get("initial").and_then(|v| v.as_str()).unwrap_or("");
            match hooks.pick_file(title, initial, filter) {
                Ok(Some(path)) => {
                    write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "path": path }));
                }
                Ok(None) => {
                    write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": false, "cancelled": true }));
                }
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e }));
                }
            }
        }
        ("POST", "/api/pick_folder") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str).unwrap_or_default();
            let title = parsed
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("选择本地目录");
            let initial = parsed.get("initial").and_then(|v| v.as_str()).unwrap_or("");
            match hooks.pick_folder(title, initial) {
                Ok(Some(path)) => {
                    write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": true, "path": path }));
                }
                Ok(None) => {
                    write_json(&mut stream, "200 OK", &serde_json::json!({ "ok": false, "cancelled": true }));
                }
                Err(e) => {
                    write_json(&mut stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e }));
                }
            }
        }
        _ => {
            write_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found");
        }
    }
}

fn settings_ui_hash() -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for chunk in [
        SETTINGS_HTML.as_bytes(),
        SETTINGS_CSS.as_bytes(),
        SETTINGS_JS.as_bytes(),
    ] {
        for &b in chunk {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    format!("{:016x}", h)
}

fn input_state_snapshot(engine: &SharedRuntime) -> serde_json::Value {
    if let Ok(mgr) = engine.lock() {
        let inp = &mgr.config().input;
        serde_json::json!({
            "ok": true,
            "punctuation_mode": inp.punctuation_mode,
            "numpad_decimal_always_english": inp.numpad_decimal_always_english,
            "period_after_digit_english": inp.period_after_digit_english,
            "script_mode": inp.script_mode,
            "inline_setting_candidates": inp.inline_setting_candidates,
            "show_corrected_preedit": inp.show_corrected_preedit,
            "expand_on_page": inp.expand_on_page,
            "commit_on_symbol_while_composing": inp.commit_on_symbol_while_composing,
            "commit_raw_on_interrupt": inp.commit_raw_on_interrupt,
            "passthrough": mgr.is_passthrough(),
            "mode_badge": mgr.active_mode_badge(),
            "loading": mgr.is_loading(),
            "ready": mgr.is_ready_for_input(),
            "ui_hash": settings_ui_hash(),
        })
    } else {
        serde_json::json!({ "ok": false, "error": "engine lock failed" })
    }
}

fn write_sse_event(stream: &mut TcpStream, event: &str, payload: &serde_json::Value) -> bool {
    let data = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let frame = format!("event: {}\ndata: {}\n\n", event, data);
    stream.write_all(frame.as_bytes()).is_ok() && stream.flush().is_ok()
}

/// Real-time Server-Sent Events stream (`GET /api/events`) pushing mode/config changes,
/// cold-boot completion, live log lines, and download progress with zero polling.
fn handle_sse_stream(mut stream: TcpStream, engine: SharedRuntime) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let header = concat!(
        "HTTP/1.1 200 OK\r\n",
        "Content-Type: text/event-stream; charset=utf-8\r\n",
        "Cache-Control: no-cache, no-transform\r\n",
        "Connection: keep-alive\r\n",
        "X-Accel-Buffering: no\r\n",
        "\r\n",
        "retry: 1500\n\n"
    );
    if stream.write_all(header.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    // Subscribe BEFORE sending initial snapshot so no transition is missed in between.
    let sub = events::subscribe();

    let init_state = input_state_snapshot(&engine);
    if !write_sse_event(&mut stream, "input_state", &init_state) {
        return;
    }
    let init_dl = packs::download_progress_snapshot();
    if init_dl["downloads"].as_array().map(|a| !a.is_empty()).unwrap_or(false) {
        if !write_sse_event(&mut stream, "download_progress", &init_dl) {
            return;
        }
    }

    let heartbeat = Duration::from_secs(25);
    loop {
        match sub.recv_timeout(heartbeat) {
            Ok(first_ev) => {
                // Coalesce bursty events already sitting in the subscriber queue so rapid
                // state changes send one crisp up-to-date frame without flooding the tab.
                let mut need_input = false;
                let mut need_config = false;
                let mut need_boot = false;
                let mut need_progress = false;
                let mut need_live_stats = false;
                let mut need_skin = false;
                let mut logs_cleared = false;
                let mut log_lines: Vec<String> = Vec::new();

                let mut absorb = |ev: BusEvent| match ev {
                    BusEvent::InputStateChanged => need_input = true,
                    BusEvent::ConfigChanged => need_config = true,
                    BusEvent::BootReady => need_boot = true,
                    BusEvent::LogLine(line) => log_lines.push(line),
                    BusEvent::LogsCleared => {
                        logs_cleared = true;
                        log_lines.clear();
                    }
                    BusEvent::DownloadProgress => need_progress = true,
                    BusEvent::LiveStatsUpdated => need_live_stats = true,
                    BusEvent::SkinChanged => need_skin = true,
                };
                absorb(first_ev);
                while let Ok(more) = sub.try_recv() {
                    absorb(more);
                }

                if need_boot {
                    let payload = if let Ok(mgr) = engine.lock() {
                        let inp = &mgr.config().input;
                        serde_json::json!({
                            "ok": true,
                            "config": mgr.config(),
                            "stats": mgr.engine_stats(),
                            "presets": mgr.packs_presets(),
                            "catalog": mgr.packs_catalog(),
                            "input_state": {
                                "punctuation_mode": inp.punctuation_mode,
                                "numpad_decimal_always_english": inp.numpad_decimal_always_english,
                                "period_after_digit_english": inp.period_after_digit_english,
                                "script_mode": inp.script_mode,
                                "inline_setting_candidates": inp.inline_setting_candidates,
                                "show_corrected_preedit": inp.show_corrected_preedit,
                                "expand_on_page": inp.expand_on_page,
                                "commit_on_symbol_while_composing": inp.commit_on_symbol_while_composing,
                                "commit_raw_on_interrupt": inp.commit_raw_on_interrupt,
                                "passthrough": mgr.is_passthrough(),
                                "mode_badge": mgr.active_mode_badge(),
                            }
                        })
                    } else {
                        serde_json::json!({ "ok": false })
                    };
                    if !write_sse_event(&mut stream, "boot_ready", &payload) {
                        break;
                    }
                } else if need_config {
                    let payload = if let Ok(mgr) = engine.lock() {
                        let inp = &mgr.config().input;
                        serde_json::json!({
                            "ok": true,
                            "config": mgr.config(),
                            "stats": mgr.engine_stats(),
                            "input_state": {
                                "punctuation_mode": inp.punctuation_mode,
                                "numpad_decimal_always_english": inp.numpad_decimal_always_english,
                                "period_after_digit_english": inp.period_after_digit_english,
                                "script_mode": inp.script_mode,
                                "inline_setting_candidates": inp.inline_setting_candidates,
                                "show_corrected_preedit": inp.show_corrected_preedit,
                                "expand_on_page": inp.expand_on_page,
                                "commit_on_symbol_while_composing": inp.commit_on_symbol_while_composing,
                                "commit_raw_on_interrupt": inp.commit_raw_on_interrupt,
                                "passthrough": mgr.is_passthrough(),
                                "mode_badge": mgr.active_mode_badge(),
                            }
                        })
                    } else {
                        serde_json::json!({ "ok": false })
                    };
                    if !write_sse_event(&mut stream, "config_changed", &payload) {
                        break;
                    }
                } else if need_input {
                    let payload = input_state_snapshot(&engine);
                    if !write_sse_event(&mut stream, "input_state", &payload) {
                        break;
                    }
                }

                if need_live_stats {
                    let payload = if let Ok(mgr) = engine.lock() {
                        serde_json::json!({
                            "ok": true,
                            "typing_stats": mgr.typing_stats_snapshot(),
                            "ai_status": mgr.ai_status(),
                        })
                    } else {
                        serde_json::json!({ "ok": false })
                    };
                    if !write_sse_event(&mut stream, "live_stats", &payload) {
                        break;
                    }
                }
                if logs_cleared {
                    if !write_sse_event(&mut stream, "logs_cleared", &serde_json::json!({})) {
                        break;
                    }
                }
                if !log_lines.is_empty() {
                    let has_ctx = log_lines
                        .iter()
                        .any(|l| l.contains("[CTX-UIA]") || l.contains("[CTX-TSF]"));
                    let stats = if has_ctx {
                        engine.lock().ok().map(|mgr| mgr.engine_stats())
                    } else {
                        None
                    };
                    let payload = serde_json::json!({
                        "lines": log_lines,
                        "stats": stats,
                    });
                    if !write_sse_event(&mut stream, "log", &payload) {
                        break;
                    }
                }
                if need_progress {
                    let payload = packs::download_progress_snapshot();
                    if !write_sse_event(&mut stream, "download_progress", &payload) {
                        break;
                    }
                }
                if need_skin {
                    let payload = crate::skin_api::skin_list_snapshot(&engine);
                    if !write_sse_event(&mut stream, "skin_changed", &payload) {
                        break;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if stream.write_all(b": ping\n\n").is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn write_json(stream: &mut TcpStream, status: &str, value: &serde_json::Value) {
    let bytes = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json; charset=utf-8", &bytes);
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PunctuationMode;
    use crate::runtime::ZimeRuntime;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use zime_core::{Lexicon, TrigramLM, ZimeEngine};

    #[test]
    fn test_sse_events_push_realtime_without_polling() {
        let lex = Lexicon::from_dict_strs(&[("英\tying\t10000\n", false)], &[], 3000);
        let cfg = RuntimeConfig::default();
        let eng = ZimeEngine::new(cfg.engine.clone(), lex, TrigramLM::new(), None);
        let rt = ZimeRuntime::from_in_memory(PathBuf::from("."), cfg, eng);
        let shared: SharedRuntime = Arc::new(Mutex::new(rt));

        // Bind ephemeral port for isolated test
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let eng_srv = shared.clone();
        thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handle_http(stream, eng_srv, Arc::new(NoopSettingsHooks));
            }
        });

        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect sse");
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        client
            .write_all(b"GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        client.flush().unwrap();

        let mut reader = BufReader::new(client);
        let mut header_block = String::new();
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).expect("read sse header");
            assert!(n > 0);
            header_block.push_str(&line);
            if line == "\r\n" || line == "\n" {
                break;
            }
        }
        assert!(
            header_block.contains("text/event-stream"),
            "Expected SSE Content-Type, got: {}",
            header_block
        );

        let read_sse_frame = |r: &mut BufReader<TcpStream>| -> (String, String) {
            let mut ev = String::new();
            let mut data = String::new();
            loop {
                let mut line = String::new();
                let n = r.read_line(&mut line).expect("read sse line");
                assert!(n > 0, "SSE stream closed unexpectedly");
                let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
                if trimmed.is_empty() {
                    if !ev.is_empty() || !data.is_empty() {
                        return (ev, data);
                    }
                    continue;
                }
                if let Some(rest) = trimmed.strip_prefix("event:") {
                    ev = rest.trim().to_string();
                } else if let Some(rest) = trimmed.strip_prefix("data:") {
                    data = rest.trim().to_string();
                }
            }
        };

        // 1. Initial input_state frame arrives immediately upon connect
        let (ev0, data0) = read_sse_frame(&mut reader);
        assert_eq!(ev0, "input_state");
        assert!(data0.contains("\"punctuation_mode\":\"chinese\""), "got {}", data0);
        assert!(
            data0.contains("\"numpad_decimal_always_english\":false"),
            "got {}",
            data0
        );
        assert!(
            data0.contains("\"period_after_digit_english\":true"),
            "got {}",
            data0
        );

        // 2. Toggling punctuation mode pushes an immediate real-time frame (no polling!)
        {
            let mut mgr = shared.lock().unwrap();
            mgr.set_punctuation_mode(PunctuationMode::English);
        }
        let mut saw_english = false;
        for _ in 0..4 {
            let (ev, data) = read_sse_frame(&mut reader);
            if (ev == "input_state" || ev == "config_changed")
                && data.contains("\"punctuation_mode\":\"english\"")
            {
                saw_english = true;
                break;
            }
        }
        assert!(saw_english, "Expected real-time SSE push for punctuation_mode=english");

        // 3. Log line pushes an immediate real-time `log` event
        logger::log_line("SSE_TEST", "realtime_log_ok");
        let mut saw_log = false;
        for _ in 0..4 {
            let (ev, data) = read_sse_frame(&mut reader);
            if ev == "log" && data.contains("realtime_log_ok") {
                saw_log = true;
                break;
            }
        }
        assert!(saw_log, "Expected real-time SSE push for log line");

        // 4. Toggling numpad_decimal_always_english pushes immediate real-time SSE update
        {
            let mut mgr = shared.lock().unwrap();
            mgr.set_numpad_decimal_always_english(true);
        }
        let mut saw_numpad = false;
        for _ in 0..4 {
            let (ev, data) = read_sse_frame(&mut reader);
            if (ev == "input_state" || ev == "config_changed")
                && data.contains("\"numpad_decimal_always_english\":true")
            {
                saw_numpad = true;
                break;
            }
        }
        assert!(
            saw_numpad,
            "Expected real-time SSE push for numpad_decimal_always_english=true"
        );
    }

    #[test]
    fn test_settings_favicon_routes() {
        assert!(SETTINGS_HTML.contains(r#"href="/favicon.ico""#));
        assert!(SETTINGS_HTML.contains(r#"href="/favicon.svg""#));
        assert!(SETTINGS_HTML.contains(r#"href="/assets/styles.css""#));
        assert!(SETTINGS_HTML.contains(r#"src="/assets/app.js""#));
        assert!(SETTINGS_HTML.contains("ZIME 输入法设置"));
        assert!(!SETTINGS_CSS.is_empty());
        assert!(!SETTINGS_JS.is_empty());

        let ico = icon::render_zime_ico_bytes(false);
        // ICO header: reserved=0, type=1 (icon), count=4 (16/32/48/64)
        assert!(ico.len() > 64);
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 4, 0]);

        let svg = icon::render_zime_svg(false);
        assert!(svg.starts_with("<svg ") && svg.contains("</svg>"));
    }
}
