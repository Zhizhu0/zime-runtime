use std::io::Write;
use std::net::TcpStream;
use std::sync::Arc;

use crate::runtime::SharedRuntime;
use crate::settings_api::PlatformSettingsHooks;
use crate::skin::{SkinPackage, SkinSettings, WidgetPackage};

pub const SKIN_EDITOR_HTML: &str = include_str!("settings_ui/skin_editor.html");
pub const SKIN_EDITOR_CSS: &str = include_str!("settings_ui/skin_editor.css");
pub const SKIN_EDITOR_JS: &str = include_str!("settings_ui/skin_editor.js");

/// Build the shared JSON payload for `GET /api/skin/list` and SSE `skin_changed` pushes.
pub fn skin_list_snapshot(engine: &SharedRuntime) -> serde_json::Value {
    if let Ok(rt) = engine.lock() {
        let mgr = rt.skin_manager();
        let settings = rt.skin_settings();
        serde_json::json!({
            "ok": true,
            "settings": settings,
            "skins": mgr.list_skins(),
            "widgets": mgr.list_widgets(),
        })
    } else {
        serde_json::json!({ "ok": false, "error": "engine lock failed" })
    }
}

/// Handle `/skin-editor*` and `/api/skin/*` HTTP routes.
/// Returns `true` if the request was handled.
pub fn try_handle_skin_route(
    stream: &mut TcpStream,
    method: &str,
    path: &str,
    query: &str,
    body_bytes: &[u8],
    engine: &SharedRuntime,
    hooks: &Arc<dyn PlatformSettingsHooks>,
) -> bool {
    let body_str = || String::from_utf8_lossy(body_bytes);

    match (method, path) {
        ("GET", "/skin-editor") | ("GET", "/skin-editor.html") => {
            write_resp(stream, "200 OK", "text/html; charset=utf-8", SKIN_EDITOR_HTML.as_bytes());
            true
        }
        ("GET", "/assets/skin_editor.css") => {
            write_resp(stream, "200 OK", "text/css; charset=utf-8", SKIN_EDITOR_CSS.as_bytes());
            true
        }
        ("GET", "/assets/skin_editor.js") => {
            write_resp(stream, "200 OK", "application/javascript; charset=utf-8", SKIN_EDITOR_JS.as_bytes());
            true
        }
        ("GET", "/api/skin/list") => {
            let payload = skin_list_snapshot(engine);
            write_json(stream, "200 OK", &payload);
            true
        }
        ("GET", "/api/skin/get") => {
            let id = query_param(query, "id").unwrap_or_default();
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|rt| {
                    let mgr = rt.skin_manager();
                    let active_id = if id.is_empty() {
                        rt.skin_settings().active_skin_id
                    } else {
                        id.clone()
                    };
                    let (pkg, _) = mgr.load_skin(&active_id)?;
                    let assets = mgr.list_assets(&active_id);
                    Ok((pkg, assets))
                });
            match res {
                Ok((pkg, assets)) => write_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "skin": pkg, "assets": assets }),
                ),
                Err(e) => write_json(
                    stream,
                    "404 Not Found",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
            true
        }
        ("POST", "/api/skin/save") => {
            let parsed = serde_json::from_str::<serde_json::Value>(&body_str());
            let res = parsed
                .map_err(|e| format!("JSON 解析失败: {}", e))
                .and_then(|val| {
                    let activate = val
                        .get("activate")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    let skin_val = val.get("skin").cloned().unwrap_or(val);
                    let pkg: SkinPackage = serde_json::from_value(skin_val)
                        .map_err(|e| format!("皮肤结构无效: {}", e))?;
                    let mut rt = engine.lock().map_err(|_| "lock failed".to_string())?;
                    let mgr = rt.skin_manager();
                    let (_dir, report) = mgr.save_skin(&pkg)?;
                    if activate {
                        let mut st = rt.skin_settings();
                        st.active_skin_id = pkg.id.clone();
                        rt.update_skin_settings(st)?;
                    } else {
                        rt.notify_skin_updated();
                    }
                    Ok((pkg.id, report))
                });
            match res {
                Ok((id, report)) => write_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "ok": true, "id": id, "report": report }),
                ),
                Err(e) => write_json(
                    stream,
                    "400 Bad Request",
                    &serde_json::json!({ "ok": false, "error": e }),
                ),
            }
            true
        }
        ("POST", "/api/skin/validate") => {
            match serde_json::from_str::<SkinPackage>(&body_str()) {
                Ok(pkg) => {
                    let report = pkg.validate();
                    write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "report": report }));
                }
                Err(e) => {
                    write_json(
                        stream,
                        "200 OK",
                        &serde_json::json!({
                            "ok": true,
                            "report": { "valid": false, "errors": [format!("JSON 解析失败: {}", e)], "warnings": [] }
                        }),
                    );
                }
            }
            true
        }
        ("POST", "/api/skin/duplicate") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let src = parsed.get("source_id").and_then(|v| v.as_str()).unwrap_or("");
            let new_id = parsed.get("new_id").and_then(|v| v.as_str()).unwrap_or("");
            let new_name = parsed.get("new_name").and_then(|v| v.as_str()).unwrap_or("");
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|rt| {
                    let pkg = rt.skin_manager().duplicate_skin(src, new_id, new_name)?;
                    rt.notify_skin_updated();
                    Ok(pkg)
                });
            match res {
                Ok(pkg) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "skin": pkg })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/delete") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|mut rt| {
                    rt.skin_manager().delete_skin(id)?;
                    let mut st = rt.skin_settings();
                    if st.active_skin_id == id {
                        st.active_skin_id = crate::skin::DEFAULT_SKIN_ID.to_string();
                        rt.update_skin_settings(st)?;
                    } else {
                        rt.notify_skin_updated();
                    }
                    Ok(())
                });
            match res {
                Ok(()) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/reset_default") => {
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|rt| {
                    rt.skin_manager().reset_default_skin()?;
                    rt.notify_skin_updated();
                    Ok(())
                });
            match res {
                Ok(()) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/settings") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|mut rt| {
                    let mut st: SkinSettings = rt.skin_settings();
                    if let Some(id) = parsed.get("active_skin_id").and_then(|v| v.as_str()) {
                        st.active_skin_id = id.to_string();
                    }
                    if let Some(m) = parsed.get("theme_mode").and_then(|v| v.as_str()) {
                        st.theme_mode = m.to_string();
                    }
                    if let Some(en) = parsed.get("status_bar_enabled").and_then(|v| v.as_bool()) {
                        st.status_bar_enabled = en;
                    }
                    if let Some(fps) = parsed.get("max_animation_fps").and_then(|v| v.as_u64()) {
                        st.max_animation_fps = (fps as u32).clamp(1, 60);
                    }
                    rt.update_skin_settings(st.clone())?;
                    Ok(st)
                });
            match res {
                Ok(st) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "settings": st })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("GET", "/api/skin/asset") => {
            let skin_id = query_param(query, "id").unwrap_or_default();
            let rel = query_param(query, "path").unwrap_or_default();
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|rt| rt.skin_manager().read_asset(&skin_id, &rel));
            match res {
                Ok((bytes, mime)) => write_resp(stream, "200 OK", &mime, &bytes),
                Err(e) => write_resp(stream, "404 Not Found", "text/plain; charset=utf-8", e.as_bytes()),
            }
            true
        }
        ("POST", "/api/skin/upload_asset") => {
            let skin_id = query_param(query, "id").unwrap_or_default();
            let filename = query_param(query, "name").unwrap_or_default();
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|rt| {
                    let info = rt.skin_manager().save_asset_bytes(&skin_id, &filename, body_bytes)?;
                    rt.notify_skin_updated();
                    Ok(info)
                });
            match res {
                Ok(info) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "asset": info })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/widget/save") => {
            let parsed = serde_json::from_str::<WidgetPackage>(&body_str());
            let res = parsed
                .map_err(|e| format!("组件 JSON 无效: {}", e))
                .and_then(|w| {
                    let rt = engine.lock().map_err(|_| "lock failed".to_string())?;
                    rt.skin_manager().save_widget(&w)?;
                    rt.notify_skin_updated();
                    Ok(w)
                });
            match res {
                Ok(w) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "widget": w })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/preview") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let surface = parsed.get("surface").and_then(|v| v.as_str()).unwrap_or("candidate");
            let dark = parsed.get("dark").and_then(|v| v.as_bool()).unwrap_or(false);
            let skin_id = parsed.get("skin_id").and_then(|v| v.as_str()).unwrap_or(crate::skin::DEFAULT_SKIN_ID);
            let skin_json = parsed
                .get("skin")
                .and_then(|v| serde_json::to_string(v).ok())
                .unwrap_or_default();
            let skin_dir = engine
                .lock()
                .ok()
                .and_then(|rt| rt.skin_manager().skin_dir(skin_id));
            match hooks.render_skin_preview(&skin_json, skin_dir.as_deref(), surface, dark) {
                Ok(png_bytes) => write_resp(stream, "200 OK", "image/png", &png_bytes),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/import_zskin") => {
            let res = hooks
                .pick_file("选择皮肤包 (.zskin)", "", "zskin")
                .and_then(|opt| match opt {
                    None => Ok(None),
                    Some(path) => {
                        let skins_root = engine
                            .lock()
                            .map_err(|_| "lock failed".to_string())?
                            .skin_manager()
                            .skins_root()
                            .to_path_buf();
                        let imported_id = hooks.import_skin_package(&path, &skins_root)?;
                        if let Ok(rt) = engine.lock() {
                            rt.notify_skin_updated();
                        }
                        Ok(Some(imported_id))
                    }
                });
            match res {
                Ok(Some(id)) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "id": id })),
                Ok(None) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "cancelled": true })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/export_zskin") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let skin_id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let res = hooks.pick_folder("选择导出目录", "").and_then(|opt| match opt {
                None => Ok(None),
                Some(folder) => {
                    let out_path = format!("{}/{}.zskin", folder.trim_end_matches(&['\\', '/'][..]), skin_id);
                    let rt = engine.lock().map_err(|_| "lock failed".to_string())?;
                    let mgr = rt.skin_manager();
                    let (pkg, src_dir) = mgr.load_skin(skin_id)?;
                    hooks.export_skin_package(&pkg, src_dir.as_deref(), &out_path)?;
                    Ok(Some(out_path))
                }
            });
            match res {
                Ok(Some(path)) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "path": path })),
                Ok(None) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "cancelled": true })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("POST", "/api/skin/open_editor") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let skin_id = parsed
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            hooks.open_skin_editor(skin_id);
            write_json(stream, "200 OK", &serde_json::json!({ "ok": true }));
            true
        }
        ("POST", "/api/skin/download_cloud") => {
            let parsed: serde_json::Value = serde_json::from_str(&body_str()).unwrap_or_default();
            let skin_id = parsed.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let res = engine
                .lock()
                .map_err(|_| "lock failed".to_string())
                .and_then(|rt| {
                    let skins_root = rt.skin_manager().skins_root().to_path_buf();
                    let target_path = if rel_path.is_empty() {
                        format!("skins/{}.zskin", skin_id)
                    } else {
                        rel_path.clone()
                    };
                    let url = format!("{}/{}", crate::packs::DEFAULT_RAW_BASE_URL, target_path);
                    let tmp_zip = skins_root.join(format!("._tmp_{}.zskin", skin_id));
                    std::fs::create_dir_all(&skins_root).map_err(|e| e.to_string())?;
                    crate::packs::download_url_to_file(&url, &tmp_zip)?;
                    let imported = hooks.import_skin_package(
                        tmp_zip.to_str().unwrap_or(""),
                        &skins_root,
                    );
                    let _ = std::fs::remove_file(&tmp_zip);
                    let id = imported?;
                    rt.notify_skin_updated();
                    Ok(id)
                });
            match res {
                Ok(id) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "id": id })),
                Err(e) => write_json(stream, "400 Bad Request", &serde_json::json!({ "ok": false, "error": e })),
            }
            true
        }
        ("GET", "/api/skin/cloud_catalog") => {
            let res = crate::packs::fetch_cloud_skins_manifest();
            match res {
                Ok(list) => write_json(stream, "200 OK", &serde_json::json!({ "ok": true, "skins": list })),
                Err(e) => write_json(stream, "200 OK", &serde_json::json!({ "ok": false, "skins": [], "error": e })),
            }
            true
        }
        _ => false,
    }
}

pub fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{:02X}", b);
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(v) = u8::from_str_radix(hex, 16) {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn write_json(stream: &mut TcpStream, status: &str, value: &serde_json::Value) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_resp(stream, status, "application/json; charset=utf-8", &body);
}

fn write_resp(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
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

    #[test]
    fn test_url_encode_decode_roundtrip() {
        for raw in ["shorekeeper-01", "zime-default-glass", "我的 皮肤&1=2"] {
            let enc = url_encode(raw);
            let q = format!("id={}", enc);
            assert_eq!(query_param(&q, "id").as_deref(), Some(raw));
        }
    }

    #[test]
    fn test_skin_changed_sse_push_updates_settings_snapshot() {
        use crate::config::RuntimeConfig;
        use crate::runtime::ZimeRuntime;
        use crate::settings_api::{handle_http, NoopSettingsHooks};
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;
        use std::sync::Mutex;
        use std::time::Duration;
        use zime_core::{Lexicon, TrigramLM, ZimeEngine};

        let lex = Lexicon::from_dict_strs(&[("中\tzhong\t10000\n", false)], &[], 3000);
        let cfg = RuntimeConfig::default();
        let eng = ZimeEngine::new(cfg.engine.clone(), lex, TrigramLM::new(), None);
        let tmp = std::env::temp_dir().join(format!("zime_skin_sse_test_{}", std::process::id()));
        let rt = ZimeRuntime::from_in_memory(tmp, cfg, eng);
        let shared: SharedRuntime = Arc::new(Mutex::new(rt));

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let eng_srv = shared.clone();
        std::thread::spawn(move || {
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
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" || line == "\n" {
                break;
            }
        }
        // Drain initial `input_state` event
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\n" || line == "\r\n" {
                break;
            }
        }

        {
            let mut rt = shared.lock().unwrap();
            let mut st = rt.skin_settings();
            st.active_skin_id = "custom-live-skin".to_string();
            rt.update_skin_settings(st).unwrap();
        }

        let mut event_name = String::new();
        let mut data_line = String::new();
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if let Some(ev) = line.strip_prefix("event: ") {
                event_name = ev.trim().to_string();
            } else if let Some(d) = line.strip_prefix("data: ") {
                data_line = d.trim().to_string();
            } else if line == "\n" || line == "\r\n" {
                if event_name == "skin_changed" {
                    break;
                }
                event_name.clear();
                data_line.clear();
            }
        }
        let parsed: serde_json::Value = serde_json::from_str(&data_line).unwrap();
        assert_eq!(parsed["ok"], serde_json::json!(true));
        assert_eq!(
            parsed["settings"]["active_skin_id"],
            serde_json::json!("custom-live-skin")
        );
    }
}
