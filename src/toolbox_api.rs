//! HTTP routes for the standalone Toolbox UI (`/toolbox` and `/api/toolbox/*`).

use std::io::Write;
use std::net::TcpStream;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::runtime::SharedRuntime;
use crate::settings_api::PlatformSettingsHooks;
use crate::settings_html::TOOLBOX_HTML;
use crate::toolbox::ToolboxTab;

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

/// Handle `/toolbox*` and `/api/toolbox*` HTTP routes.
/// Returns `true` if handled.
pub fn try_handle_toolbox_route(
    stream: &mut TcpStream,
    method: &str,
    path: &str,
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
            let resp = match engine.lock() {
                Ok(mut rt) => match rt.toolbox_upsert_phrase(id, title, content, category) {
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
