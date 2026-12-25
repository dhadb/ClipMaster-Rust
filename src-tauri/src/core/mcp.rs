//! Pure offline stdio MCP (Model Context Protocol) JSON-RPC 2.0 server core.
//!
//! Privacy invariants:
//! - Every read tool reloads fresh settings and refuses access when full-app
//!   lock is enabled (`app_lock_enabled && !app_lock_vault_only`).
//! - Vault items (`item.vault == true`) are unconditionally excluded.
//! - `clipboard_list`, `clipboard_search`, and `clipboard_get_redacted` always
//!   run the local redactor (`redact_text`) so secrets never reach AI clients.
//! - `template_render` feeds **redacted** live clipboard text into both
//!   `{{clipboard}}` and `{{clipboard_redacted}}` in MCP mode.

use crate::core::privacy::domain_matches_pattern;
use crate::core::redactor::redact_text;
use crate::core::template::render_template_with_inputs;
use crate::models::{ClipboardItem, RedactorRules, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const MAX_LIST_PREVIEW_CHARS: usize = 320;

pub trait McpBackend {
    /// Return non-vault items and fresh settings; return `Err` if locked or DB missing.
    fn load_public_items_and_settings(&self) -> Result<(Vec<ClipboardItem>, Settings), String>;
    /// Load fresh settings (best effort) for stateless tools like `redact`/`template_render`.
    fn load_settings_best_effort(&self) -> Settings;
    /// Read current OS clipboard text already scrubbed by `redactor_rules` (honoring exclusion markers).
    fn read_live_clipboard_redacted(&self, rules: &RedactorRules) -> String;
    /// Write text to the OS clipboard.
    fn write_clipboard(&self, text: &str) -> Result<(), String>;
}

pub fn ensure_mcp_unlocked(settings: &Settings) -> Result<(), String> {
    if settings.app_lock_enabled && !settings.app_lock_vault_only {
        return Err(
            "ClipMaster full-app lock is enabled; unlock or switch to vault-only mode to read history via MCP."
                .to_string(),
        );
    }
    Ok(())
}

fn rpc_ok(id: Value, result: Value) -> String {
    serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    }))
    .unwrap_or_default()
}

fn rpc_err(id: Value, code: i64, message: impl Into<String>) -> String {
    serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    }))
    .unwrap_or_default()
}

fn tool_text_ok(payload: Value) -> Value {
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false,
    })
}

fn tool_text_err(message: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": message.into() }],
        "isError": true,
    })
}

fn preview_redacted(text: &str, rules: &RedactorRules, max_chars: usize) -> (String, usize) {
    let res = redact_text(text, rules);
    let trimmed = res.redacted.trim();
    let count = trimmed.chars().count();
    let preview = if count > max_chars {
        let head: String = trimmed.chars().take(max_chars).collect();
        format!("{head}…")
    } else {
        trimmed.to_string()
    };
    (preview, res.total_redactions)
}

fn redact_url_query(url: &str, rules: &RedactorRules) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    redact_text(base, rules).redacted
}

fn item_summary_json(item: &ClipboardItem, rules: &RedactorRules) -> Value {
    let (redacted_preview, redaction_count) =
        preview_redacted(&item.content, rules, MAX_LIST_PREVIEW_CHARS);
    let safe_title = item
        .title
        .as_deref()
        .map(|t| redact_text(t, rules).redacted);
    let safe_url = item
        .source_url
        .as_deref()
        .map(|u| redact_url_query(u, rules));
    let safe_win = item
        .source_window_title
        .as_deref()
        .map(|w| redact_text(w, rules).redacted);
    json!({
        "id": item.id,
        "type": item.item_type,
        "title": safe_title,
        "preview": redacted_preview,
        "redactionCount": redaction_count,
        "sourceApplication": item.source_application,
        "sourceUrl": safe_url,
        "sourceWindowTitle": safe_win,
        "tags": item.tags,
        "pinned": item.pinned,
        "favorited": item.favorited,
        "timestamp": item.timestamp,
    })
}

/// Match queries strictly against REDACTED text/metadata so an AI client cannot
/// brute-force secret tokens character-by-character via oracle search queries.
fn matches_mcp_query(item: &ClipboardItem, query: &str, rules: &RedactorRules) -> bool {
    let tokens: Vec<&str> = query.split_whitespace().filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return true;
    }
    let content_l = redact_text(&item.content, rules).redacted.to_lowercase();
    let title_l = item
        .title
        .as_deref()
        .map(|t| redact_text(t, rules).redacted.to_lowercase())
        .unwrap_or_default();
    let ocr_l = item
        .ocr_text
        .as_deref()
        .map(|o| redact_text(o, rules).redacted.to_lowercase())
        .unwrap_or_default();
    let app_l = item
        .source_application
        .as_deref()
        .unwrap_or("")
        .to_lowercase();
    let url_l = item
        .source_url
        .as_deref()
        .map(|u| redact_url_query(u, rules).to_lowercase())
        .unwrap_or_default();
    let win_l = item
        .source_window_title
        .as_deref()
        .map(|w| redact_text(w, rules).redacted.to_lowercase())
        .unwrap_or_default();
    let tags_l: Vec<String> = item.tags.iter().map(|t| t.to_lowercase()).collect();

    tokens.iter().all(|raw| {
        let (negate, tok_raw) = match raw.strip_prefix('-') {
            Some(rest) if !rest.is_empty() => (true, rest),
            _ => (false, *raw),
        };
        let tok = tok_raw.to_lowercase();
        let matched = if let Some(tag) = tok.strip_prefix('#') {
            !tag.is_empty() && tags_l.iter().any(|t| t.contains(tag))
        } else if let Some(tp) = tok.strip_prefix("type:") {
            item.item_type.eq_ignore_ascii_case(tp)
        } else if let Some(app) = tok.strip_prefix("app:") {
            app_l.contains(app)
        } else if let Some(dom) = tok.strip_prefix("domain:") {
            item.source_url
                .as_deref()
                .is_some_and(|u| domain_matches_pattern(u, dom))
        } else {
            content_l.contains(&tok)
                || title_l.contains(&tok)
                || ocr_l.contains(&tok)
                || app_l.contains(&tok)
                || url_l.contains(&tok)
                || win_l.contains(&tok)
                || tags_l.iter().any(|t| t.contains(&tok))
        };
        if negate {
            !matched
        } else {
            matched
        }
    })
}

pub fn find_public_item_by_id_or_prefix<'a>(
    items: &'a [ClipboardItem],
    id_query: &str,
) -> Result<&'a ClipboardItem, String> {
    let q = id_query.trim();
    if q.is_empty() {
        return Err("Item id is required".to_string());
    }
    if let Some(exact) = items.iter().find(|it| !it.vault && it.id == q) {
        return Ok(exact);
    }
    if q.len() < 6 {
        return Err("Item id prefix must be at least 6 characters".to_string());
    }
    let matches: Vec<&ClipboardItem> = items
        .iter()
        .filter(|it| !it.vault && it.id.starts_with(q))
        .collect();
    match matches.len() {
        0 => Err(format!("No accessible clipboard item found for id '{q}'")),
        1 => Ok(matches[0]),
        _ => Err(format!(
            "Ambiguous item id prefix '{q}'; provide more chars"
        )),
    }
}

fn tools_schema() -> Value {
    json!({
        "tools": [
            {
                "name": "clipboard_list",
                "description": "List recent non-vault ClipMaster clipboard items with secrets automatically redacted. Refuses when full-app lock is enabled.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 20 },
                        "item_type": { "type": "string", "description": "Optional type filter (e.g. text, code, json, link, image)" }
                    }
                }
            },
            {
                "name": "clipboard_search",
                "description": "Search non-vault clipboard items with automatic secret redaction. Supports #tag, type:, app:, domain:, and -negation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 20 }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "clipboard_get_redacted",
                "description": "Fetch a single non-vault clipboard item by exact ID or unique prefix (>=6 chars). Content is ALWAYS redacted before returning.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "clipboard_copy",
                "description": "Write text to the Windows clipboard (optionally running the local redactor first).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "redact": { "type": "boolean", "default": false }
                    },
                    "required": ["text"]
                }
            },
            {
                "name": "template_render",
                "description": "Render a ClipMaster dynamic template offline. In MCP mode, live clipboard input is always redacted before substitution.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "template": { "type": "string" },
                        "vars": { "type": "object", "additionalProperties": { "type": "string" } },
                        "use_live_clipboard": { "type": "boolean", "default": false }
                    },
                    "required": ["template"]
                }
            }
        ]
    })
}

fn handle_tool_call(name: &str, args: &Value, backend: &dyn McpBackend) -> Value {
    match name {
        "clipboard_list" => {
            let (items, settings) = match backend.load_public_items_and_settings() {
                Ok(v) => v,
                Err(e) => return tool_text_err(e),
            };
            if let Err(e) = ensure_mcp_unlocked(&settings) {
                return tool_text_err(e);
            }
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 100) as usize;
            let type_filter = args
                .get("item_type")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let out: Vec<Value> = items
                .iter()
                .filter(|it| {
                    !it.vault && type_filter.is_none_or(|tp| it.item_type.eq_ignore_ascii_case(tp))
                })
                .take(limit)
                .map(|it| item_summary_json(it, &settings.redactor_rules))
                .collect();
            tool_text_ok(json!({ "items": out, "count": out.len() }))
        }
        "clipboard_search" => {
            let Some(query) = args.get("query").and_then(Value::as_str) else {
                return tool_text_err("Missing required string argument: query");
            };
            let (items, settings) = match backend.load_public_items_and_settings() {
                Ok(v) => v,
                Err(e) => return tool_text_err(e),
            };
            if let Err(e) = ensure_mcp_unlocked(&settings) {
                return tool_text_err(e);
            }
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20)
                .clamp(1, 100) as usize;
            let out: Vec<Value> = items
                .iter()
                .filter(|it| !it.vault && matches_mcp_query(it, query, &settings.redactor_rules))
                .take(limit)
                .map(|it| item_summary_json(it, &settings.redactor_rules))
                .collect();
            tool_text_ok(json!({ "items": out, "count": out.len() }))
        }
        "clipboard_get_redacted" => {
            let Some(id) = args.get("id").and_then(Value::as_str) else {
                return tool_text_err("Missing required string argument: id");
            };
            let (items, settings) = match backend.load_public_items_and_settings() {
                Ok(v) => v,
                Err(e) => return tool_text_err(e),
            };
            if let Err(e) = ensure_mcp_unlocked(&settings) {
                return tool_text_err(e);
            }
            let item = match find_public_item_by_id_or_prefix(&items, id) {
                Ok(it) => it,
                Err(e) => return tool_text_err(e),
            };
            let red = redact_text(&item.content, &settings.redactor_rules);
            let ocr_redacted = item
                .ocr_text
                .as_deref()
                .map(|o| redact_text(o, &settings.redactor_rules).redacted);
            let safe_title = item
                .title
                .as_deref()
                .map(|t| redact_text(t, &settings.redactor_rules).redacted);
            let safe_url = item
                .source_url
                .as_deref()
                .map(|u| redact_url_query(u, &settings.redactor_rules));
            let safe_win = item
                .source_window_title
                .as_deref()
                .map(|w| redact_text(w, &settings.redactor_rules).redacted);
            tool_text_ok(json!({
                "id": item.id,
                "type": item.item_type,
                "title": safe_title,
                "sourceApplication": item.source_application,
                "sourceUrl": safe_url,
                "sourceWindowTitle": safe_win,
                "tags": item.tags,
                "redactedContent": red.redacted,
                "redactedOcrText": ocr_redacted,
                "redactionCount": red.total_redactions,
                "timestamp": item.timestamp,
            }))
        }
        "clipboard_copy" => {
            let Some(text) = args.get("text").and_then(Value::as_str) else {
                return tool_text_err("Missing required string argument: text");
            };
            let use_redact = args.get("redact").and_then(Value::as_bool).unwrap_or(false);
            let final_text = if use_redact {
                let settings = backend.load_settings_best_effort();
                redact_text(text, &settings.redactor_rules).redacted
            } else {
                text.to_string()
            };
            match backend.write_clipboard(&final_text) {
                Ok(()) => tool_text_ok(json!({ "copied": true, "length": final_text.len() })),
                Err(e) => tool_text_err(e),
            }
        }
        "template_render" => {
            let Some(tpl) = args.get("template").and_then(Value::as_str) else {
                return tool_text_err("Missing required string argument: template");
            };
            let settings = backend.load_settings_best_effort();
            let use_live = args
                .get("use_live_clipboard")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            // Always enforce full-app lock and feed redacted clipboard text in MCP mode.
            let live = if use_live {
                if let Err(e) = ensure_mcp_unlocked(&settings) {
                    return tool_text_err(e);
                }
                backend.read_live_clipboard_redacted(&settings.redactor_rules)
            } else {
                String::new()
            };
            let mut vars = HashMap::new();
            if let Some(obj) = args.get("vars").and_then(Value::as_object) {
                for (k, v) in obj {
                    if let Some(s) = v.as_str() {
                        vars.insert(k.clone(), s.to_string());
                        vars.insert(format!("input:{k}"), s.to_string());
                    }
                }
            }
            let rendered = render_template_with_inputs(
                tpl,
                &live,
                &settings.redactor_rules,
                Some("clipmaster-mcp"),
                (!vars.is_empty()).then_some(&vars),
            );
            tool_text_ok(json!({
                "rendered": rendered.rendered,
                "isTemplate": rendered.is_template,
                "variables": rendered.variables,
            }))
        }
        other => tool_text_err(format!("Unknown tool: {other}")),
    }
}

/// Process a single newline-delimited JSON-RPC 2.0 MCP message.
/// Returns `None` for notifications (no `id` field or `notifications/*`).
pub fn handle_mcp_request(line: &str, backend: &dyn McpBackend) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => return Some(rpc_err(Value::Null, -32700, format!("Parse error: {e}"))),
    };
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    match method {
        "initialize" => Some(rpc_ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "clipmaster-mcp",
                    "version": env!("CARGO_PKG_VERSION"),
                },
            }),
        )),
        "ping" => Some(rpc_ok(id, json!({}))),
        "tools/list" => Some(rpc_ok(id, tools_schema())),
        "tools/call" => {
            let params = req.get("params").unwrap_or(&Value::Null);
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(rpc_err(id, -32602, "Missing tool name"));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            Some(rpc_ok(id, handle_tool_call(name, &args, backend)))
        }
        other => Some(rpc_err(id, -32601, format!("Method not found: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeBackend {
        items: Vec<ClipboardItem>,
        settings: Settings,
        live_clip: String,
        copied: RefCell<Option<String>>,
    }

    impl McpBackend for FakeBackend {
        fn load_public_items_and_settings(&self) -> Result<(Vec<ClipboardItem>, Settings), String> {
            Ok((self.items.clone(), self.settings.clone()))
        }

        fn load_settings_best_effort(&self) -> Settings {
            self.settings.clone()
        }

        fn read_live_clipboard_redacted(&self, rules: &RedactorRules) -> String {
            redact_text(&self.live_clip, rules).redacted
        }

        fn write_clipboard(&self, text: &str) -> Result<(), String> {
            *self.copied.borrow_mut() = Some(text.to_string());
            Ok(())
        }
    }

    fn mk_item(id: &str, content: &str, vault: bool, domain: Option<&str>) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            content: content.to_string(),
            item_type: "text".to_string(),
            timestamp: 1000,
            first_timestamp: 1000,
            copy_count: 1,
            copy_timestamps: vec![1000],
            vault,
            source_url: domain.map(String::from),
            tags: vec!["dev".to_string()],
            ..ClipboardItem::default()
        }
    }

    #[test]
    fn mcp_lifecycle_redacts_secrets_blocks_vault_and_honors_app_lock() {
        let backend = FakeBackend {
            items: vec![
                mk_item(
                    "abcdef12-3456-7890-aaaa-bbbbbbbbbbbb",
                    "const k = 'sk-proj-1234567890abcdefghijklmnop';",
                    false,
                    Some("https://github.com/org/repo"),
                ),
                mk_item(
                    "vault123-0000-0000-0000-000000000000",
                    "secret-vault",
                    true,
                    None,
                ),
            ],
            settings: Settings::default(),
            live_clip: "token=sk-proj-9999999999abcdefghijklmnop".to_string(),
            copied: RefCell::new(None),
        };

        // Initialize + notification
        let init = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            &backend,
        )
        .unwrap();
        assert!(init.contains("clipmaster-mcp"));
        assert!(handle_mcp_request(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &backend
        )
        .is_none());

        // tools/list exposes all 5 tools
        let list_tools = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            &backend,
        )
        .unwrap();
        assert!(list_tools.contains("clipboard_get_redacted"));
        assert!(list_tools.contains("template_render"));

        // clipboard_list hides vault & redacts secrets
        let listed = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"clipboard_list","arguments":{}}}"#,
            &backend,
        )
        .unwrap();
        assert!(!listed.contains("secret-vault"));
        assert!(!listed.contains("sk-proj-"));
        assert!(listed.contains("[REDACTED_KEY]"));

        // clipboard_get_redacted works by prefix, redacts, and refuses vault IDs
        let got = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"clipboard_get_redacted","arguments":{"id":"abcdef12"}}}"#,
            &backend,
        )
        .unwrap();
        assert!(got.contains("[REDACTED_KEY]"));
        assert!(!got.contains("sk-proj-"));

        let vault_err = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"clipboard_get_redacted","arguments":{"id":"vault123"}}}"#,
            &backend,
        )
        .unwrap();
        assert!(vault_err.contains("\"isError\":true"));

        // clipboard_search supports domain: and -negation
        let found = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"clipboard_search","arguments":{"query":"domain:github.com -#nope"}}}"#,
            &backend,
        )
        .unwrap();
        assert!(found.contains("abcdef12"));

        // template_render always feeds redacted live clipboard
        let tpl = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"template_render","arguments":{"template":"Hi {{input:name}}: {{clipboard}}","vars":{"name":"AI"},"use_live_clipboard":true}}}"#,
            &backend,
        )
        .unwrap();
        assert!(tpl.contains("Hi AI:"));
        assert!(!tpl.contains("sk-proj-"));
        assert!(tpl.contains("[REDACTED_KEY]"));

        // clipboard_copy with redact=true
        let _ = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"clipboard_copy","arguments":{"text":"sk-proj-1234567890abcdefghijklmnop","redact":true}}}"#,
            &backend,
        )
        .unwrap();
        assert_eq!(backend.copied.borrow().as_deref(), Some("[REDACTED_KEY]"));

        // Full-app lock denies read tools
        let locked = FakeBackend {
            items: backend.items.clone(),
            settings: Settings {
                app_lock_enabled: true,
                app_lock_vault_only: false,
                ..Settings::default()
            },
            live_clip: String::new(),
            copied: RefCell::new(None),
        };
        let denied = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"clipboard_list","arguments":{}}}"#,
            &locked,
        )
        .unwrap();
        assert!(denied.contains("\"isError\":true"));
        assert!(denied.contains("full-app lock"));

        // template_render with use_live_clipboard=true must also be denied while locked
        let tpl_denied = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"template_render","arguments":{"template":"{{clipboard}}","use_live_clipboard":true}}}"#,
            &locked,
        )
        .unwrap();
        assert!(tpl_denied.contains("\"isError\":true"));
        assert!(tpl_denied.contains("full-app lock"));

        // Oracle blind-probe protection: searching for a redacted secret substring must return 0 items
        let probe = handle_mcp_request(
            r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"clipboard_search","arguments":{"query":"sk-proj-"}}}"#,
            &backend,
        )
        .unwrap();
        let probe_json: Value = serde_json::from_str(&probe).unwrap();
        let probe_text = probe_json["result"]["content"][0]["text"].as_str().unwrap();
        let probe_payload: Value = serde_json::from_str(probe_text).unwrap();
        assert_eq!(probe_payload["count"].as_u64(), Some(0));
    }
}
