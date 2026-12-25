use crate::core::redactor::{redact_text, redact_text_localized};
use crate::core::template::{has_template_variables, render_template};
use crate::models::{ClipboardItem, RedactorRules, SmartActionPreview};
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const TRACKING_EXACT_KEYS: &[&str] = &[
    "fbclid",
    "gclid",
    "dclid",
    "msclkid",
    "yclid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "spm",
    "spm_id_from",
    "vd_source",
    "share_source",
    "share_medium",
    "share_plat",
    "share_session_id",
    "share_from",
    "share_tag",
    "from",
    "from_spmid",
    "ref",
    "ref_src",
    "ref_url",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "si",
    "feature",
    "source_type",
    "sourcetype",
    "suid",
    "ut_sk",
    "sp_tk",
    "bxsign",
    "share_crt_v",
    "buvid",
    "mid",
    "up_id",
    "unique_k",
    "bbid",
    "ts",
    "xsec_source",
];

fn is_tracking_param(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.starts_with("utm_")
        || lower.starts_with("ga_")
        || lower.starts_with("hsa_")
        || lower.starts_with("pk_")
        || lower.starts_with("mtm_")
        || TRACKING_EXACT_KEYS.contains(&lower.as_str())
}

/// Strip tracking query parameters from an HTTP(S) URL. Returns `Some(cleaned)` only if changed.
pub fn clean_tracking_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    if trimmed.contains(char::is_whitespace) {
        return None;
    }

    let (before_hash, hash) = match trimmed.find('#') {
        Some(idx) => (&trimmed[..idx], Some(&trimmed[idx..])),
        None => (trimmed, None),
    };
    let q_idx = before_hash.find('?')?;
    let base = &before_hash[..q_idx];
    let query = &before_hash[q_idx + 1..];
    if query.is_empty() {
        return None;
    }

    let mut kept: Vec<&str> = Vec::new();
    let mut removed_any = false;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let key = pair.split('=').next().unwrap_or("");
        if is_tracking_param(key) {
            removed_any = true;
        } else {
            kept.push(pair);
        }
    }
    if !removed_any {
        return None;
    }

    let mut out = String::from(base);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(h) = hash {
        out.push_str(h);
    }
    Some(out)
}

pub fn url_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut changed = false;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                changed = true;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    if !changed {
        return None;
    }
    String::from_utf8(out).ok()
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn parse_unix_timestamp(raw: &str) -> Option<(i64, bool)> {
    let trimmed = raw.trim();
    if trimmed.len() == 10 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let secs = trimmed.parse::<i64>().ok()?;
        if (946_684_800..=4_102_444_800).contains(&secs) {
            return Some((secs, false));
        }
    } else if trimmed.len() == 13 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let ms = trimmed.parse::<i64>().ok()?;
        if (946_684_800_000..=4_102_444_800_000).contains(&ms) {
            return Some((ms, true));
        }
    }
    None
}

pub fn format_timestamp_local(val: i64, is_ms: bool) -> Option<String> {
    let dt_utc = if is_ms {
        Utc.timestamp_millis_opt(val).single()?
    } else {
        Utc.timestamp_opt(val, 0).single()?
    };
    let local: DateTime<Local> = dt_utc.with_timezone(&Local);
    if is_ms && val % 1000 != 0 {
        Some(local.format("%Y-%m-%d %H:%M:%S%.3f").to_string())
    } else {
        Some(local.format("%Y-%m-%d %H:%M:%S").to_string())
    }
}

pub fn format_timestamp_iso(val: i64, is_ms: bool) -> Option<String> {
    let dt_utc = if is_ms {
        Utc.timestamp_millis_opt(val).single()?
    } else {
        Utc.timestamp_opt(val, 0).single()?
    };
    Some(dt_utc.to_rfc3339())
}

pub fn parse_datetime_to_unix(raw: &str) -> Option<(i64, i64)> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some((dt.timestamp(), dt.timestamp_millis()));
    }
    let formats = [
        "%Y-%m-%d %H:%M:%S",
        "%Y/%m/%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M:%S",
    ];
    for fmt in formats {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            if let Some(local) = Local.from_local_datetime(&naive).single() {
                return Some((local.timestamp(), local.timestamp_millis()));
            }
        }
    }
    None
}

fn decode_b64_segment(seg: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(seg)
        .or_else(|_| URL_SAFE.decode(seg))
        .or_else(|_| STANDARD.decode(seg))
        .ok()
}

pub struct DecodedJwt {
    pub header_pretty: String,
    pub payload_pretty: String,
    pub summary: String,
    pub full_report: String,
}

pub fn decode_jwt(raw: &str) -> Option<DecodedJwt> {
    decode_jwt_localized(raw, false)
}

pub fn decode_jwt_localized(raw: &str, is_en: bool) -> Option<DecodedJwt> {
    let trimmed = raw.trim().strip_prefix("Bearer ").unwrap_or(raw.trim());
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 || !parts[0].starts_with("eyJ") {
        return None;
    }
    let h_bytes = decode_b64_segment(parts[0])?;
    let p_bytes = decode_b64_segment(parts[1])?;
    let header: Value = serde_json::from_slice(&h_bytes).ok()?;
    let payload: Value = serde_json::from_slice(&p_bytes).ok()?;
    if !header.is_object() || !payload.is_object() {
        return None;
    }
    let header_pretty = serde_json::to_string_pretty(&header).ok()?;
    let payload_pretty = serde_json::to_string_pretty(&payload).ok()?;

    let mut notes = Vec::new();
    if let Some(alg) = header.get("alg").and_then(|v| v.as_str()) {
        notes.push(format!("alg={alg}"));
    }
    if let Some(sub) = payload.get("sub").and_then(|v| v.as_str()) {
        notes.push(format!("sub={sub}"));
    }
    if let Some(exp) = payload.get("exp").and_then(|v| v.as_i64()) {
        let now = Utc::now().timestamp();
        let status = match (exp < now, is_en) {
            (true, true) => "Expired",
            (true, false) => "已过期",
            (false, true) => "Valid",
            (false, false) => "有效",
        };
        if let Some(exp_str) = format_timestamp_local(exp, false) {
            notes.push(format!("exp={exp_str} ({status})"));
        }
    }
    let summary = if notes.is_empty() {
        if is_en {
            "JWT Payload decoded".to_string()
        } else {
            "JWT Payload 已解码".to_string()
        }
    } else {
        notes.join(" · ")
    };
    let full_report =
        format!("// JWT Header\n{header_pretty}\n\n// JWT Payload ({summary})\n{payload_pretty}");
    Some(DecodedJwt {
        header_pretty,
        payload_pretty,
        summary,
        full_report,
    })
}

pub fn try_decode_base64_utf8(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 8 || trimmed.len() > 200_000 || trimmed.contains(char::is_whitespace) {
        return None;
    }
    // Skip JWTs, URLs, and pure numbers/hex
    if trimmed.contains('.') || trimmed.contains("://") {
        return None;
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'-' | b'_'))
    {
        return None;
    }
    let decoded = STANDARD
        .decode(trimmed)
        .or_else(|_| URL_SAFE.decode(trimmed))
        .or_else(|_| URL_SAFE_NO_PAD.decode(trimmed))
        .ok()?;
    if decoded.is_empty() {
        return None;
    }
    let s = String::from_utf8(decoded).ok()?;
    let printable = s
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .count();
    let total = s.chars().count();
    if total == 0 || (printable * 100 / total) < 95 {
        return None;
    }
    if s == trimmed {
        return None;
    }
    Some(s)
}

fn to_pascal_case(key: &str) -> String {
    let mut out = String::new();
    let mut cap = true;
    for ch in key.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap {
                out.push(ch.to_ascii_uppercase());
                cap = false;
            } else {
                out.push(ch);
            }
        } else {
            cap = true;
        }
    }
    if out.is_empty()
        || out
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        format!("Item{out}")
    } else {
        out
    }
}

fn to_snake_case(key: &str) -> String {
    let mut out = String::new();
    let mut prev_lower_or_digit = false;
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            if prev_lower_or_digit && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_lower_or_digit = true;
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
            prev_lower_or_digit = false;
        }
    }
    let cleaned = out.trim_matches('_').to_string();
    let rust_kw = matches!(
        cleaned.as_str(),
        "type"
            | "match"
            | "ref"
            | "mod"
            | "fn"
            | "struct"
            | "enum"
            | "in"
            | "as"
            | "loop"
            | "move"
            | "use"
            | "self"
    );
    if cleaned.is_empty() {
        "field".to_string()
    } else if rust_kw {
        format!("r#{cleaned}")
    } else if cleaned
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        format!("f_{cleaned}")
    } else {
        cleaned
    }
}

fn ts_ident(key: &str) -> String {
    let valid = !key.is_empty()
        && key
            .chars()
            .next()
            .map(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            .unwrap_or(false)
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if valid {
        key.to_string()
    } else {
        serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""))
    }
}

fn infer_ts_type(val: &Value, hint_name: &str, interfaces: &mut Vec<(String, String)>) -> String {
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(_) => "boolean".to_string(),
        Value::Number(_) => "number".to_string(),
        Value::String(_) => "string".to_string(),
        Value::Array(arr) => {
            if arr.is_empty() {
                "unknown[]".to_string()
            } else if arr.iter().all(|v| v.is_object()) {
                let mut merged = serde_json::Map::new();
                for item in arr {
                    if let Some(obj) = item.as_object() {
                        for (k, v) in obj {
                            merged.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
                let item_name = to_pascal_case(hint_name);
                let inner = infer_ts_type(&Value::Object(merged), &item_name, interfaces);
                format!("{inner}[]")
            } else {
                let mut types: Vec<String> = Vec::new();
                for v in arr.iter().take(16) {
                    let t = infer_ts_type(v, hint_name, interfaces);
                    if !types.contains(&t) {
                        types.push(t);
                    }
                }
                if types.len() == 1 {
                    format!("{}[]", types[0])
                } else {
                    format!("({})[]", types.join(" | "))
                }
            }
        }
        Value::Object(map) => {
            let name = to_pascal_case(hint_name);
            let mut body = String::new();
            let ordered: BTreeMap<&String, &Value> = map.iter().collect();
            for (k, v) in ordered {
                let field_type = infer_ts_type(v, k, interfaces);
                body.push_str(&format!("  {}: {};\n", ts_ident(k), field_type));
            }
            let def = format!("export interface {name} {{\n{body}}}");
            if !interfaces.iter().any(|(n, _)| n == &name) {
                interfaces.push((name.clone(), def));
            }
            name
        }
    }
}

pub fn json_to_typescript(raw: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut interfaces = Vec::new();
    let root_type = infer_ts_type(&val, "Root", &mut interfaces);
    if interfaces.is_empty() {
        return Ok(format!("export type Root = {root_type};"));
    }
    interfaces.reverse();
    let mut out = interfaces
        .into_iter()
        .map(|(_, def)| def)
        .collect::<Vec<_>>()
        .join("\n\n");
    if !matches!(val, Value::Object(_)) {
        out.push_str(&format!("\n\nexport type RootPayload = {root_type};"));
    }
    Ok(out)
}

fn infer_rust_type(val: &Value, hint_name: &str, structs: &mut Vec<(String, String)>) -> String {
    match val {
        Value::Null => "Option<serde_json::Value>".to_string(),
        Value::Bool(_) => "bool".to_string(),
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "i64".to_string()
            } else {
                "f64".to_string()
            }
        }
        Value::String(_) => "String".to_string(),
        Value::Array(arr) => {
            if arr.is_empty() {
                "Vec<serde_json::Value>".to_string()
            } else if arr.iter().all(|v| v.is_object()) {
                let mut merged = serde_json::Map::new();
                for item in arr {
                    if let Some(obj) = item.as_object() {
                        for (k, v) in obj {
                            merged.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
                let item_name = to_pascal_case(hint_name);
                let inner = infer_rust_type(&Value::Object(merged), &item_name, structs);
                format!("Vec<{inner}>")
            } else {
                let first = infer_rust_type(&arr[0], hint_name, structs);
                format!("Vec<{first}>")
            }
        }
        Value::Object(map) => {
            let name = to_pascal_case(hint_name);
            let mut body = String::new();
            let ordered: BTreeMap<&String, &Value> = map.iter().collect();
            for (k, v) in ordered {
                let field_name = to_snake_case(k);
                let field_type = infer_rust_type(v, k, structs);
                if field_name.trim_start_matches("r#") != k {
                    body.push_str(&format!("    #[serde(rename = \"{k}\")]\n"));
                }
                body.push_str(&format!("    pub {field_name}: {field_type},\n"));
            }
            let def = format!(
                "#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]\npub struct {name} {{\n{body}}}"
            );
            if !structs.iter().any(|(n, _)| n == &name) {
                structs.push((name.clone(), def));
            }
            name
        }
    }
}

pub fn json_to_rust_struct(raw: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut structs = Vec::new();
    let root_type = infer_rust_type(&val, "Root", &mut structs);
    if structs.is_empty() {
        return Ok(format!("pub type Root = {root_type};"));
    }
    structs.reverse();
    let mut out = structs
        .into_iter()
        .map(|(_, def)| def)
        .collect::<Vec<_>>()
        .join("\n\n");
    if !matches!(val, Value::Object(_)) {
        out.push_str(&format!("\n\npub type RootPayload = {root_type};"));
    }
    Ok(out)
}

fn yaml_scalar(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let needs_quote = s.is_empty()
        || matches!(
            lower.as_str(),
            "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off"
        )
        || s.starts_with(' ')
        || s.ends_with(' ')
        || s.starts_with('-')
        || s.starts_with('?')
        || s.starts_with(':')
        || s.starts_with('#')
        || s.starts_with('&')
        || s.starts_with('*')
        || s.starts_with('!')
        || s.starts_with('%')
        || s.starts_with('@')
        || s.starts_with('`')
        || s.contains(": ")
        || s.contains(" #")
        || s.contains('\n')
        || s.contains('\r')
        || s.contains('"')
        || s.contains('\'')
        || s.contains('{')
        || s.contains('}')
        || s.contains('[')
        || s.contains(']')
        || s.parse::<f64>().is_ok();
    if needs_quote {
        serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
    } else {
        s.to_string()
    }
}

fn write_yaml(val: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => out.push_str(&yaml_scalar(s)),
        Value::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            for (idx, item) in arr.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                    out.push_str(&pad);
                }
                match item {
                    Value::Object(m) if !m.is_empty() => {
                        out.push_str("- ");
                        let mut first = true;
                        for (k, v) in m {
                            if !first {
                                out.push('\n');
                                out.push_str(&" ".repeat(indent + 2));
                            }
                            first = false;
                            out.push_str(&yaml_scalar(k));
                            match v {
                                Value::Object(sub) if !sub.is_empty() => {
                                    out.push_str(":\n");
                                    out.push_str(&" ".repeat(indent + 4));
                                    write_yaml(v, indent + 4, out);
                                }
                                Value::Array(sub) if !sub.is_empty() => {
                                    out.push_str(":\n");
                                    out.push_str(&" ".repeat(indent + 4));
                                    write_yaml(v, indent + 4, out);
                                }
                                _ => {
                                    out.push_str(": ");
                                    write_yaml(v, indent + 4, out);
                                }
                            }
                        }
                    }
                    Value::Array(sub) if !sub.is_empty() => {
                        out.push_str("-\n");
                        out.push_str(&" ".repeat(indent + 2));
                        write_yaml(item, indent + 2, out);
                    }
                    _ => {
                        out.push_str("- ");
                        write_yaml(item, indent + 2, out);
                    }
                }
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                    out.push_str(&pad);
                }
                out.push_str(&yaml_scalar(k));
                match v {
                    Value::Object(sub) if !sub.is_empty() => {
                        out.push_str(":\n");
                        out.push_str(&" ".repeat(indent + 2));
                        write_yaml(v, indent + 2, out);
                    }
                    Value::Array(sub) if !sub.is_empty() => {
                        out.push_str(":\n");
                        out.push_str(&" ".repeat(indent + 2));
                        write_yaml(v, indent + 2, out);
                    }
                    _ => {
                        out.push_str(": ");
                        write_yaml(v, indent + 2, out);
                    }
                }
            }
        }
    }
}

pub fn json_to_yaml(raw: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut out = String::new();
    write_yaml(&val, 0, &mut out);
    Ok(out)
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

/// Insert a single space between CJK ideographs and ASCII alphanumeric characters (Pangu spacing).
pub fn pangu_spacing(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() < 2 {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len() + 16);
    for i in 0..chars.len() {
        let cur = chars[i];
        out.push(cur);
        if let Some(&next) = chars.get(i + 1) {
            let cur_han = is_han(cur);
            let next_han = is_han(next);
            let cur_an = cur.is_ascii_alphanumeric();
            let next_an = next.is_ascii_alphanumeric();
            if (cur_han && next_an) || (cur_an && next_han) {
                out.push(' ');
            }
        }
    }
    out
}

fn is_list_or_heading(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("• ")
        || t.starts_with("#")
        || t.starts_with("> ")
        || (t.len() >= 3
            && t.chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
            && (t.contains(". ") || t.contains(") ") || t.contains("、")))
}

/// Remove spurious PDF/web hard line wraps, collapse weird whitespace, and apply Pangu CJK-Latin spacing.
pub fn clean_pdf_and_web_text(input: &str) -> String {
    let normalized = input
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{3000}', " ");
    let raw_lines: Vec<&str> = normalized.split('\n').collect();
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();

    for raw in raw_lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            continue;
        }
        if is_list_or_heading(trimmed) {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            paragraphs.push(trimmed.to_string());
            continue;
        }
        if current.is_empty() {
            current.push_str(trimmed);
        } else if current.ends_with('-')
            && current
                .chars()
                .rev()
                .nth(1)
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
            && trimmed
                .chars()
                .next()
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
        {
            current.pop();
            current.push_str(trimmed);
        } else {
            let last_c = current.chars().last().unwrap_or(' ');
            let first_c = trimmed.chars().next().unwrap_or(' ');
            let both_cjk = is_han(last_c) && is_han(first_c);
            let ends_cjk_punct = matches!(
                last_c,
                '，' | '。' | '！' | '？' | '：' | '；' | '、' | '）' | '】' | '》'
            );
            if !both_cjk && !ends_cjk_punct && !current.ends_with(' ') {
                current.push(' ');
            }
            current.push_str(trimmed);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }

    static MULTI_SPACE: OnceLock<Regex> = OnceLock::new();
    let re_sp = MULTI_SPACE.get_or_init(|| Regex::new(r"[ \t]{2,}").unwrap());

    paragraphs
        .into_iter()
        .map(|p| {
            let collapsed = re_sp.replace_all(p.trim(), " ");
            pangu_spacing(&collapsed)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Normalize full-width ASCII punctuation/digits often pasted from PDFs/docs into code editors.
pub fn normalize_fullwidth_for_code(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '，' => ',',
            '。' => '.',
            '：' => ':',
            '；' => ';',
            '（' => '(',
            '）' => ')',
            '【' => '[',
            '】' => ']',
            '“' | '”' => '"',
            '‘' | '’' => '\'',
            '！' => '!',
            '？' => '?',
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32((c as u32) - 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect()
}

pub fn strip_blank_lines(input: &str) -> String {
    input
        .replace("\r\n", "\n")
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let single = s.replace('\r', "");
    let count = single.chars().count();
    if count <= max_chars {
        single
    } else {
        let head: String = single.chars().take(max_chars).collect();
        format!("{head}…")
    }
}

pub fn detect_smart_actions(
    item: Option<&ClipboardItem>,
    raw_text: &str,
    redactor_rules: &RedactorRules,
    live_clipboard: &str,
    active_app: Option<&str>,
    is_en: bool,
) -> Vec<SmartActionPreview> {
    let mut actions = Vec::new();
    let trimmed = raw_text.trim();
    let pick = |zh: &'static str, en: &'static str| if is_en { en } else { zh }.to_string();

    // 0. Image OCR action
    if let Some(it) = item {
        if it.item_type == "image" {
            if let Some(ref ocr) = it.ocr_text {
                if !ocr.trim().is_empty() {
                    let count = ocr.chars().count();
                    actions.push(SmartActionPreview {
                        id: "ocr_copy_text".to_string(),
                        category: "OCR".to_string(),
                        title: pick("一键复制图中文字", "Copy text from image"),
                        subtitle: if is_en {
                            format!("{count} characters extracted offline")
                        } else {
                            format!("已离线提取 {count} 个字符")
                        },
                        preview: truncate_preview(ocr, 260),
                        badge: Some("OCR".to_string()),
                    });
                }
            }
            return actions;
        }
    }

    if trimmed.is_empty() {
        return actions;
    }

    // 1. Dynamic template variables
    if has_template_variables(raw_text) {
        let rendered = render_template(raw_text, live_clipboard, redactor_rules, active_app);
        actions.push(SmartActionPreview {
            id: "template_render".to_string(),
            category: pick("模板", "Template"),
            title: pick("渲染动态模板并贴出", "Render dynamic template"),
            subtitle: if is_en {
                format!("Variables: {}", rendered.variables.join(", "))
            } else {
                format!("变量：{}", rendered.variables.join(", "))
            },
            preview: truncate_preview(&rendered.rendered, 280),
            badge: Some("Prompt".to_string()),
        });
    }

    // 2. Privacy Redactor preview (when sensitive entities exist)
    let red = redact_text(raw_text, redactor_rules);
    if red.total_redactions > 0 {
        let n = red.total_redactions;
        actions.push(SmartActionPreview {
            id: "redact_copy".to_string(),
            category: pick("脱敏", "Redact"),
            title: pick(
                "一键脱敏复制（发给 AI / 同事）",
                "Copy redacted (safe to share)",
            ),
            subtitle: if is_en {
                format!("Replaces {n} sensitive item(s)")
            } else {
                format!("自动替换 {n} 处敏感信息")
            },
            preview: truncate_preview(&red.redacted, 280),
            badge: Some(if is_en {
                format!("{n} found")
            } else {
                format!("{n} 处敏感")
            }),
        });
    }

    // 3. Timestamp <-> Date
    if let Some((val, is_ms)) = parse_unix_timestamp(trimmed) {
        if let Some(local) = format_timestamp_local(val, is_ms) {
            actions.push(SmartActionPreview {
                id: "ts_to_local".to_string(),
                category: pick("时间", "Time"),
                title: if is_en {
                    format!("To local time: {local}")
                } else {
                    format!("转为本地时间：{local}")
                },
                subtitle: if is_ms {
                    pick("13 位毫秒时间戳", "13-digit ms timestamp")
                } else {
                    pick("10 位秒级时间戳", "10-digit sec timestamp")
                },
                preview: local,
                badge: Some(pick("时间戳", "Epoch")),
            });
        }
        if let Some(iso) = format_timestamp_iso(val, is_ms) {
            actions.push(SmartActionPreview {
                id: "ts_to_iso".to_string(),
                category: pick("时间", "Time"),
                title: pick("转为 ISO 8601 (UTC)", "To ISO 8601 (UTC)"),
                subtitle: pick("标准 RFC3339 时间格式", "Standard RFC3339 format"),
                preview: iso,
                badge: Some("ISO".to_string()),
            });
        }
    } else if let Some((sec, ms)) = parse_datetime_to_unix(trimmed) {
        actions.push(SmartActionPreview {
            id: "date_to_ts_sec".to_string(),
            category: pick("时间", "Time"),
            title: if is_en {
                format!("To Unix seconds: {sec}")
            } else {
                format!("转为 Unix 秒级时间戳：{sec}")
            },
            subtitle: pick("10 位 Unix Epoch 秒", "10-digit Unix Epoch seconds"),
            preview: sec.to_string(),
            badge: Some("Unix".to_string()),
        });
        actions.push(SmartActionPreview {
            id: "date_to_ts_ms".to_string(),
            category: pick("时间", "Time"),
            title: if is_en {
                format!("To Unix milliseconds: {ms}")
            } else {
                format!("转为 Unix 毫秒时间戳：{ms}")
            },
            subtitle: pick("13 位 Unix Epoch 毫秒", "13-digit Unix Epoch ms"),
            preview: ms.to_string(),
            badge: Some("ms".to_string()),
        });
    }

    // 4. JWT auto-decode
    if let Some(jwt) = decode_jwt_localized(trimmed, is_en) {
        actions.push(SmartActionPreview {
            id: "jwt_decode_payload".to_string(),
            category: pick("解码", "Decode"),
            title: pick("解码 JWT Payload", "Decode JWT Payload"),
            subtitle: jwt.summary.clone(),
            preview: truncate_preview(&jwt.payload_pretty, 320),
            badge: Some("JWT".to_string()),
        });
        actions.push(SmartActionPreview {
            id: "jwt_decode_full".to_string(),
            category: pick("解码", "Decode"),
            title: pick(
                "复制完整 JWT Header + Payload",
                "Copy full JWT Header + Payload",
            ),
            subtitle: pick("含过期状态与签名头", "Includes expiry status and header"),
            preview: truncate_preview(&jwt.full_report, 320),
            badge: None,
        });
    }

    // 5. JSON transforms
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
            if let Ok(ts) = json_to_typescript(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_ts".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → TypeScript Interface".to_string(),
                    subtitle: pick(
                        "自动推导嵌套接口与数组类型",
                        "Infers nested interfaces and arrays",
                    ),
                    preview: truncate_preview(&ts, 320),
                    badge: Some("TS".to_string()),
                });
            }
            if let Ok(rs) = json_to_rust_struct(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_rust".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → Rust Struct (serde)".to_string(),
                    subtitle: pick(
                        "自动转 snake_case 并附 serde(rename)",
                        "Converts to snake_case with serde(rename)",
                    ),
                    preview: truncate_preview(&rs, 320),
                    badge: Some("Rust".to_string()),
                });
            }
            if let Ok(yml) = json_to_yaml(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_yaml".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → YAML".to_string(),
                    subtitle: pick("规范 2 空格缩进 YAML", "2-space indented YAML"),
                    preview: truncate_preview(&yml, 320),
                    badge: Some("YAML".to_string()),
                });
            }
            if let Ok(pretty) = serde_json::to_string_pretty(&parsed) {
                actions.push(SmartActionPreview {
                    id: "json_pretty".to_string(),
                    category: "JSON".to_string(),
                    title: pick("格式化 JSON（2 空格缩进）", "Format JSON (2-space indent)"),
                    subtitle: pick("美化可读性", "Pretty print"),
                    preview: truncate_preview(&pretty, 280),
                    badge: None,
                });
            }
            if let Ok(min) = serde_json::to_string(&parsed) {
                actions.push(SmartActionPreview {
                    id: "json_minify".to_string(),
                    category: "JSON".to_string(),
                    title: pick("压缩 JSON（单行紧凑）", "Minify JSON (single line)"),
                    subtitle: if is_en {
                        format!("{} bytes minified", min.len())
                    } else {
                        format!("压缩后 {} 字节", min.len())
                    },
                    preview: truncate_preview(&min, 240),
                    badge: None,
                });
            }
        }
    }

    // 6. URL tracking stripper & URL decode/encode
    if let Some(cleaned) = clean_tracking_url(trimmed) {
        actions.push(SmartActionPreview {
            id: "url_clean".to_string(),
            category: pick("链接", "Link"),
            title: pick(
                "净化链接（去除 utm/spm/vd_source 等追踪参数）",
                "Clean URL (strip utm/spm/tracking params)",
            ),
            subtitle: pick("保留核心路径与业务参数", "Preserves path and query params"),
            preview: truncate_preview(&cleaned, 240),
            badge: Some(pick("净化", "Clean")),
        });
    }
    if let Some(decoded) = url_decode(trimmed) {
        actions.push(SmartActionPreview {
            id: "url_decode".to_string(),
            category: pick("解码", "Decode"),
            title: pick("URL 解码 (Percent-Decode)", "URL Decode (Percent-Decode)"),
            subtitle: pick("还原中文与特殊字符", "Restore UTF-8 and special characters"),
            preview: truncate_preview(&decoded, 240),
            badge: Some("URL".to_string()),
        });
    }

    // 7. Base64 auto-decode
    if let Some(decoded) = try_decode_base64_utf8(trimmed) {
        actions.push(SmartActionPreview {
            id: "base64_decode".to_string(),
            category: pick("解码", "Decode"),
            title: pick("Base64 解码", "Base64 Decode"),
            subtitle: pick("已识别为有效 Base64 文本", "Valid UTF-8 Base64 detected"),
            preview: truncate_preview(&decoded, 260),
            badge: Some("Base64".to_string()),
        });
    }

    // 8. Windows File Path helpers
    if item.map(|i| i.item_type == "file-path").unwrap_or(false)
        || (trimmed.len() >= 3 && trimmed.as_bytes()[1] == b':' && trimmed.contains('\\'))
    {
        let posix = trimmed.replace('\\', "/");
        actions.push(SmartActionPreview {
            id: "path_posix".to_string(),
            category: pick("路径", "Path"),
            title: pick(
                "Windows 路径转为正斜杠 (/)",
                "Convert path to forward slashes (/)",
            ),
            subtitle: pick(
                "适用于 Git Bash / WSL / 代码配置",
                "Useful for Git Bash / WSL / configs",
            ),
            preview: posix,
            badge: Some("Path".to_string()),
        });
        let quoted = format!("\"{}\"", trimmed.trim_matches('"'));
        actions.push(SmartActionPreview {
            id: "path_quote".to_string(),
            category: pick("路径", "Path"),
            title: pick("路径加双引号", "Wrap path in double quotes"),
            subtitle: pick("防止终端空格路径截断", "Prevents splitting on spaces"),
            preview: quoted,
            badge: None,
        });
    }

    // 9. PDF / Messy text cleanup + Pangu spacing
    let has_newlines = raw_text.contains('\n');
    let has_cjk = raw_text.chars().any(is_han);
    let has_ascii_an = raw_text.chars().any(|c| c.is_ascii_alphanumeric());
    if has_newlines || (has_cjk && has_ascii_an) {
        let cleaned_pdf = clean_pdf_and_web_text(raw_text);
        if cleaned_pdf != raw_text {
            actions.push(SmartActionPreview {
                id: "clean_pdf_text".to_string(),
                category: pick("排版", "Format"),
                title: pick(
                    "去除多余换行 + 中英文自动加空格",
                    "Reflow line breaks + CJK/Latin spacing",
                ),
                subtitle: pick(
                    "一键整理 PDF / 网页复制的乱排版文本",
                    "Clean messy wraps from PDFs and web pages",
                ),
                preview: truncate_preview(&cleaned_pdf, 260),
                badge: Some(pick("排版", "Format")),
            });
        }
    }
    if has_cjk && has_ascii_an {
        let spaced = pangu_spacing(raw_text);
        if spaced != raw_text {
            actions.push(SmartActionPreview {
                id: "pangu_spacing".to_string(),
                category: pick("排版", "Format"),
                title: pick(
                    "盘古之白（仅在中英文间加空格）",
                    "Pangu spacing (CJK / Latin gaps)",
                ),
                subtitle: pick("保留原有段落与换行结构", "Preserves existing line breaks"),
                preview: truncate_preview(&spaced, 260),
                badge: None,
            });
        }
    }
    if has_newlines {
        let no_blank = strip_blank_lines(raw_text);
        if no_blank != raw_text {
            actions.push(SmartActionPreview {
                id: "strip_blank_lines".to_string(),
                category: pick("排版", "Format"),
                title: pick("去除空行与行尾空格", "Strip blank lines & trailing spaces"),
                subtitle: pick("紧凑化多行文本", "Compact multi-line text"),
                preview: truncate_preview(&no_blank, 240),
                badge: None,
            });
        }
    }

    // 10. Secondary universal encoders
    if trimmed.len() <= 8192 {
        actions.push(SmartActionPreview {
            id: "base64_encode".to_string(),
            category: pick("编码", "Encode"),
            title: pick("Base64 编码", "Base64 Encode"),
            subtitle: pick("将当前文本编码为 Base64", "Encode current text as Base64"),
            preview: truncate_preview(&STANDARD.encode(raw_text.as_bytes()), 180),
            badge: None,
        });
        if trimmed.len() <= 2048 && !trimmed.contains('\n') {
            actions.push(SmartActionPreview {
                id: "url_encode".to_string(),
                category: pick("编码", "Encode"),
                title: pick("URL 编码 (Percent-Encode)", "URL Encode (Percent-Encode)"),
                subtitle: pick("编码为安全查询参数", "Encode for safe query strings"),
                preview: truncate_preview(&url_encode(trimmed), 180),
                badge: None,
            });
        }
    }

    actions
}

pub fn execute_smart_action(
    item: Option<&ClipboardItem>,
    raw_text: &str,
    action_id: &str,
    redactor_rules: &RedactorRules,
    live_clipboard: &str,
    active_app: Option<&str>,
    is_en: bool,
) -> Result<(String, String), String> {
    let trimmed = raw_text.trim();
    let pick = |zh: &'static str, en: &'static str| if is_en { en } else { zh }.to_string();
    match action_id {
        "ocr_copy_text" => {
            let text = item
                .and_then(|i| i.ocr_text.clone())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| pick("当前图片暂无 OCR 文字", "No OCR text for this image"))?;
            Ok((pick("已复制图中文字", "Copied OCR text"), text))
        }
        "template_render" => {
            let r = render_template(raw_text, live_clipboard, redactor_rules, active_app);
            Ok((pick("已渲染动态模板", "Rendered template"), r.rendered))
        }
        "redact_copy" => {
            let r = redact_text_localized(raw_text, redactor_rules, is_en);
            let msg = if is_en {
                format!("Redacted {} sensitive item(s)", r.total_redactions)
            } else {
                format!("已脱敏 {} 处敏感信息", r.total_redactions)
            };
            Ok((msg, r.redacted))
        }
        "ts_to_local" => {
            let (v, is_ms) = parse_unix_timestamp(trimmed)
                .ok_or_else(|| pick("不是有效的时间戳", "Invalid Unix timestamp"))?;
            let out = format_timestamp_local(v, is_ms)
                .ok_or_else(|| pick("时间戳超出范围", "Timestamp out of range"))?;
            Ok((pick("已转为本地时间", "Converted to local time"), out))
        }
        "ts_to_iso" => {
            let (v, is_ms) = parse_unix_timestamp(trimmed)
                .ok_or_else(|| pick("不是有效的时间戳", "Invalid Unix timestamp"))?;
            let out = format_timestamp_iso(v, is_ms)
                .ok_or_else(|| pick("时间戳超出范围", "Timestamp out of range"))?;
            Ok((pick("已转为 ISO 8601", "Converted to ISO 8601"), out))
        }
        "date_to_ts_sec" => {
            let (sec, _) = parse_datetime_to_unix(trimmed)
                .ok_or_else(|| pick("无法解析日期时间", "Could not parse date/time"))?;
            Ok((
                pick("已转为秒级时间戳", "Converted to Unix seconds"),
                sec.to_string(),
            ))
        }
        "date_to_ts_ms" => {
            let (_, ms) = parse_datetime_to_unix(trimmed)
                .ok_or_else(|| pick("无法解析日期时间", "Could not parse date/time"))?;
            Ok((
                pick("已转为毫秒时间戳", "Converted to Unix ms"),
                ms.to_string(),
            ))
        }
        "jwt_decode_payload" => {
            let jwt = decode_jwt_localized(trimmed, is_en)
                .ok_or_else(|| pick("不是有效的 JWT", "Invalid JWT"))?;
            Ok((
                pick("已解码 JWT Payload", "Decoded JWT Payload"),
                jwt.payload_pretty,
            ))
        }
        "jwt_decode_full" => {
            let jwt = decode_jwt_localized(trimmed, is_en)
                .ok_or_else(|| pick("不是有效的 JWT", "Invalid JWT"))?;
            Ok((pick("已解码完整 JWT", "Decoded full JWT"), jwt.full_report))
        }
        "json_to_ts" => Ok((
            "JSON → TypeScript".to_string(),
            json_to_typescript(trimmed)?,
        )),
        "json_to_rust" => Ok((
            "JSON → Rust Struct".to_string(),
            json_to_rust_struct(trimmed)?,
        )),
        "json_to_yaml" => Ok(("JSON → YAML".to_string(), json_to_yaml(trimmed)?)),
        "json_pretty" => {
            let v: Value =
                serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
            let out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            Ok((pick("已格式化 JSON", "Formatted JSON"), out))
        }
        "json_minify" => {
            let v: Value =
                serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
            let out = serde_json::to_string(&v).map_err(|e| e.to_string())?;
            Ok((pick("已压缩 JSON", "Minified JSON"), out))
        }
        "url_clean" => {
            let out = clean_tracking_url(trimmed).unwrap_or_else(|| trimmed.to_string());
            Ok((pick("已净化链接追踪参数", "Cleaned URL"), out))
        }
        "url_decode" => {
            let out = url_decode(trimmed).unwrap_or_else(|| trimmed.to_string());
            Ok((pick("已执行 URL 解码", "URL decoded"), out))
        }
        "url_encode" => Ok((pick("已执行 URL 编码", "URL encoded"), url_encode(trimmed))),
        "base64_decode" => {
            let out = try_decode_base64_utf8(trimmed)
                .ok_or_else(|| pick("无法解码为 UTF-8 文本", "Cannot decode as UTF-8"))?;
            Ok((pick("已执行 Base64 解码", "Base64 decoded"), out))
        }
        "base64_encode" => Ok((
            pick("已执行 Base64 编码", "Base64 encoded"),
            STANDARD.encode(raw_text.as_bytes()),
        )),
        "path_posix" => Ok((
            pick("路径已转为 /", "Converted path to /"),
            trimmed.replace('\\', "/"),
        )),
        "path_quote" => Ok((
            pick("路径已加双引号", "Quoted path"),
            format!("\"{}\"", trimmed.trim_matches('"')),
        )),
        "clean_pdf_text" => Ok((
            pick(
                "已清理断行并添加中英文空格",
                "Reflowed wraps & added spacing",
            ),
            clean_pdf_and_web_text(raw_text),
        )),
        "pangu_spacing" => Ok((
            pick("已添加中英文空格", "Applied Pangu spacing"),
            pangu_spacing(raw_text),
        )),
        "strip_blank_lines" => Ok((
            pick("已去除多余空行", "Stripped blank lines"),
            strip_blank_lines(raw_text),
        )),
        _ => Err(format!("Unknown smart action: {action_id}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_tracking_urls_preserving_business_params() {
        let dirty = "https://www.bilibili.com/video/BV1xx?p=2&utm_source=copy&vd_source=abc123&spm_id_from=333.999#t=10";
        assert_eq!(
            clean_tracking_url(dirty).as_deref(),
            Some("https://www.bilibili.com/video/BV1xx?p=2#t=10")
        );
        assert_eq!(clean_tracking_url("https://example.com/page?id=7"), None);
    }

    #[test]
    fn parses_timestamps_and_dates() {
        let (v, is_ms) = parse_unix_timestamp("1733456000").unwrap();
        assert_eq!(v, 1733456000);
        assert!(!is_ms);
        assert!(format_timestamp_local(v, is_ms)
            .unwrap()
            .starts_with("2024-"));

        let (v_ms, is_ms2) = parse_unix_timestamp("1733456000123").unwrap();
        assert_eq!(v_ms, 1733456000123);
        assert!(is_ms2);
        assert!(format_timestamp_local(v_ms, is_ms2)
            .unwrap()
            .ends_with(".123"));
    }

    #[test]
    fn converts_json_to_ts_rust_and_yaml() {
        let sample =
            r#"{"userId": 42, "displayName": "ClipMaster", "active": true, "tags": ["a", "b"]}"#;
        let ts = json_to_typescript(sample).unwrap();
        assert!(ts.contains("export interface Root"));
        assert!(ts.contains("userId: number;"));
        assert!(ts.contains("tags: string[];"));

        let rs = json_to_rust_struct(sample).unwrap();
        assert!(rs.contains("pub struct Root"));
        assert!(rs.contains("#[serde(rename = \"userId\")]"));
        assert!(rs.contains("pub user_id: i64,"));

        let yml = json_to_yaml(sample).unwrap();
        assert!(yml.contains("userId: 42"));
        assert!(yml.contains("displayName: ClipMaster"));
        assert!(yml.contains("- a"));
    }

    #[test]
    fn decodes_jwt_and_base64() {
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1c2VyXzEiLCJleHAiOjE5MDAwMDAwMDB9.signature123";
        let dec = decode_jwt(jwt).unwrap();
        assert!(dec.payload_pretty.contains("\"sub\": \"user_1\""));
        assert!(dec.summary.contains("alg=HS256"));

        let b64 = STANDARD.encode("Hello ClipMaster Rust!");
        assert_eq!(
            try_decode_base64_utf8(&b64).as_deref(),
            Some("Hello ClipMaster Rust!")
        );
    }

    #[test]
    fn cleans_pdf_breaks_and_adds_pangu_spacing() {
        let messy =
            "使用Rust编写的\nClipMaster支持Windows11原生\nOCR识别。\n\n第二段English与中文混排。";
        let cleaned = clean_pdf_and_web_text(messy);
        assert_eq!(
            cleaned,
            "使用 Rust 编写的 ClipMaster 支持 Windows11 原生 OCR 识别。\n\n第二段 English 与中文混排。"
        );
    }

    #[test]
    fn emits_english_smart_action_labels_when_requested() {
        let actions = detect_smart_actions(
            None,
            "https://example.com/?utm_source=x&id=1",
            &RedactorRules::default(),
            "",
            None,
            true,
        );
        let url_clean = actions.iter().find(|a| a.id == "url_clean").unwrap();
        assert_eq!(url_clean.category, "Link");
        assert!(url_clean.title.contains("Clean URL"));
        let (title, out) = execute_smart_action(
            None,
            "https://example.com/?utm_source=x&id=1",
            "url_clean",
            &RedactorRules::default(),
            "",
            None,
            true,
        )
        .unwrap();
        assert_eq!(title, "Cleaned URL");
        assert_eq!(out, "https://example.com/?id=1");
    }
}
