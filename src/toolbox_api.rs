//! HTTP routes for the standalone Toolbox UI (`/toolbox`, `/toolbox/image`, and `/api/toolbox/*`).

use std::fs;
use std::io::Write;
use std::net::TcpStream;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::runtime::SharedRuntime;
use crate::settings_api::PlatformSettingsHooks;
use crate::settings_html::{IMAGE_EDITOR_HTML, TOOLBOX_HTML};
use crate::toolbox::{ClipboardSettings, ClipboardSortMode, ToolboxTab};

fn write_resp(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
}

fn write_json(stream: &mut TcpStream, status: &str, val: &Value) {
    let body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    write_resp(stream, status, "application/json; charset=utf-8", &body);
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v);
            }
        }
    }
    None
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

/// Extract `(width, height)` from a PNG IHDR chunk header without extra dependencies.
fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[0..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return None;
    }
    Some((w, h))
}

/// Handle `/toolbox*` and `/api/toolbox*` HTTP routes.
/// Returns `true` if handled.
pub fn try_handle_toolbox_route(
    stream: &mut TcpStream,
    method: &str,
    path: &str,
    query: &str,
    body: &[u8],
    engine: &SharedRuntime,
    hooks: &Arc<dyn PlatformSettingsHooks>,
) -> bool {
    let body_str = String::from_utf8_lossy(body);

    match (method, path) {
        ("GET", "/toolbox") | ("GET", "/toolbox.html") => {
            write_resp(stream, "200 OK", "text/html; charset=utf-8", TOOLBOX_HTML.as_bytes());
            true
        }
        ("GET", "/toolbox/image") | ("GET", "/image_editor.html") => {
            write_resp(stream, "200 OK", "text/html; charset=utf-8", IMAGE_EDITOR_HTML.as_bytes());
            true
        }
        ("GET", "/api/toolbox") => {
            let resp = match engine.lock() {
                Ok(rt) => json!({ "ok": true, "toolbox": rt.toolbox_snapshot() }),
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/open") => {
            let tab = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("tab").and_then(|t| t.as_str()).map(String::from))
                .unwrap_or_else(|| "calc".to_string());
            let norm = ToolboxTab::from_str_lossy(&tab);
            hooks.open_toolbox(norm.as_str());
            write_json(stream, "200 OK", &json!({ "ok": true, "tab": norm.as_str() }));
            true
        }
        ("POST", "/api/toolbox/calc") => {
            let parsed: Value = serde_json::from_str(&body_str).unwrap_or_default();
            let expr = parsed.get("expr").and_then(|v| v.as_str()).unwrap_or("");
            let record = parsed.get("record").and_then(|v| v.as_bool()).unwrap_or(true);
            let resp = match engine.lock() {
                Ok(mut rt) => match rt.toolbox_eval_calc(expr, record) {
                    Ok(item) => json!({
                        "ok": true,
                        "item": item,
                        "toolbox": rt.toolbox_snapshot(),
                    }),
                    Err(e) => json!({ "ok": false, "error": e }),
                },
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/calc/clear") => {
            let resp = match engine.lock() {
                Ok(mut rt) => {
                    rt.toolbox_clear_calc_history();
                    json!({ "ok": true, "toolbox": rt.toolbox_snapshot() })
                }
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/clipboard/settings") => {
            let parsed: Value = serde_json::from_str(&body_str).unwrap_or_default();
            let resp = match engine.lock() {
                Ok(mut rt) => {
                    let mut settings: ClipboardSettings = rt.toolbox_clipboard_settings();
                    if let Some(m) = parsed.get("max_items").and_then(|v| v.as_u64()) {
                        settings.max_items = m as usize;
                    }
                    if let Some(sm) = parsed.get("sort_mode").and_then(|v| v.as_str()) {
                        settings.sort_mode = ClipboardSortMode::from_str_lossy(sm);
                    }
                    rt.toolbox_set_clipboard_settings(settings);
                    json!({ "ok": true, "toolbox": rt.toolbox_snapshot() })
                }
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/clipboard/use") => {
            let id = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("id").and_then(|x| x.as_u64()))
                .unwrap_or(0);
            let resp = match engine.lock() {
                Ok(mut rt) => {
                    rt.toolbox_record_clipboard_use(id);
                    json!({ "ok": true, "toolbox": rt.toolbox_snapshot() })
                }
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("GET", "/api/toolbox/clipboard/image") => {
            let id = query_param(query, "id")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let img_path = engine
                .lock()
                .ok()
                .and_then(|rt| rt.toolbox_clipboard_image_file_by_id(id));
            match img_path.and_then(|p| fs::read(p).ok()) {
                Some(bytes) => write_resp(stream, "200 OK", "image/png", &bytes),
                None => write_json(stream, "404 Not Found", &json!({ "ok": false, "error": "图片不存在" })),
            }
            true
        }
        ("POST", "/api/toolbox/clipboard/image/save") => {
            let id = query_param(query, "id")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let resp = match png_dimensions(body) {
                Some((w, h)) => {
                    let hash = fnv1a_hex(body);
                    match engine.lock() {
                        Ok(mut rt) => match rt.toolbox_update_clipboard_image_png(id, body, w, h, &hash) {
                            Ok(item) => json!({ "ok": true, "item": item }),
                            Err(e) => json!({ "ok": false, "error": e }),
                        },
                        Err(_) => json!({ "ok": false, "error": "lock error" }),
                    }
                }
                None => json!({ "ok": false, "error": "无效的 PNG 图片数据" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/clipboard/image/copy") => {
            let id = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("id").and_then(|x| x.as_u64()))
                .or_else(|| query_param(query, "id").and_then(|s| s.parse::<u64>().ok()))
                .unwrap_or(0);
            let img_path = engine
                .lock()
                .ok()
                .and_then(|rt| rt.toolbox_clipboard_image_file_by_id(id));
            let resp = match img_path {
                Some(p) => match hooks.copy_image_file(&p) {
                    Ok(()) => json!({ "ok": true }),
                    Err(e) => json!({ "ok": false, "error": e }),
                },
                None => json!({ "ok": false, "error": "图片不存在" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/clipboard/pin") => {
            let id = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("id").and_then(|x| x.as_u64()))
                .unwrap_or(0);
            let resp = match engine.lock() {
                Ok(mut rt) => {
                    rt.toolbox_toggle_clipboard_pin(id);
                    json!({ "ok": true, "toolbox": rt.toolbox_snapshot() })
                }
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/clipboard/delete") => {
            let id = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("id").and_then(|x| x.as_u64()))
                .unwrap_or(0);
            let resp = match engine.lock() {
                Ok(mut rt) => {
                    rt.toolbox_delete_clipboard_item(id);
                    json!({ "ok": true, "toolbox": rt.toolbox_snapshot() })
                }
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/clipboard/clear") => {
            let include_pinned = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("include_pinned").and_then(|x| x.as_bool()))
                .unwrap_or(false);
            let resp = match engine.lock() {
                Ok(mut rt) => {
                    rt.toolbox_clear_clipboard(include_pinned);
                    json!({ "ok": true, "toolbox": rt.toolbox_snapshot() })
                }
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/phrases/save") => {
            let parsed: Value = serde_json::from_str(&body_str).unwrap_or_default();
            let id = parsed.get("id").and_then(|v| v.as_u64());
            let title = parsed.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let content = parsed.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let category = parsed.get("category").and_then(|v| v.as_str()).unwrap_or("");
            let trigger = parsed.get("trigger").and_then(|v| v.as_str()).unwrap_or("");
            let resp = match engine.lock() {
                Ok(mut rt) => match rt.toolbox_upsert_phrase(id, title, content, category, trigger) {
                    Ok(item) => json!({
                        "ok": true,
                        "item": item,
                        "toolbox": rt.toolbox_snapshot(),
                    }),
                    Err(e) => json!({ "ok": false, "error": e }),
                },
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/phrases/delete") => {
            let id = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("id").and_then(|x| x.as_u64()))
                .unwrap_or(0);
            let resp = match engine.lock() {
                Ok(mut rt) => match rt.toolbox_delete_phrase(id) {
                    Ok(_) => json!({ "ok": true, "toolbox": rt.toolbox_snapshot() }),
                    Err(e) => json!({ "ok": false, "error": e }),
                },
                Err(_) => json!({ "ok": false, "error": "lock error" }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/copy") => {
            let text = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("text").and_then(|x| x.as_str()).map(String::from))
                .unwrap_or_default();
            let resp = match hooks.copy_text(&text) {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "ok": false, "error": e }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        ("POST", "/api/toolbox/commit") => {
            let text = serde_json::from_str::<Value>(&body_str)
                .ok()
                .and_then(|v| v.get("text").and_then(|x| x.as_str()).map(String::from))
                .unwrap_or_default();
            let resp = match hooks.commit_text_to_target(&text) {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "ok": false, "error": e }),
            };
            write_json(stream, "200 OK", &resp);
            true
        }
        _ => false,
    }
}
