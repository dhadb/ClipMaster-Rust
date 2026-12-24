use crate::core::redactor::redact_text;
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
        let status = if exp < now { "已过期" } else { "有效" };
        if let Some(exp_str) = format_timestamp_local(exp, false) {
            notes.push(format!("exp={exp_str} ({status})"));
        }
    }
    let summary = if notes.is_empty() {
        "JWT Payload 已解码".to_string()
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
) -> Vec<SmartActionPreview> {
    let mut actions = Vec::new();
    let trimmed = raw_text.trim();

    // 0. Image OCR action
    if let Some(it) = item {
        if it.item_type == "image" {
            if let Some(ref ocr) = it.ocr_text {
                if !ocr.trim().is_empty() {
                    actions.push(SmartActionPreview {
                        id: "ocr_copy_text".to_string(),
                        category: "OCR".to_string(),
                        title: "一键复制图中文字".to_string(),
                        subtitle: format!("已离线提取 {} 个字符", ocr.chars().count()),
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
            category: "模板".to_string(),
            title: "渲染动态模板并贴出".to_string(),
            subtitle: format!("变量：{}", rendered.variables.join(", ")),
            preview: truncate_preview(&rendered.rendered, 280),
            badge: Some("Prompt".to_string()),
        });
    }

    // 2. Privacy Redactor preview (when sensitive entities exist)
    let red = redact_text(raw_text, redactor_rules);
    if red.total_redactions > 0 {
        actions.push(SmartActionPreview {
            id: "redact_copy".to_string(),
            category: "脱敏".to_string(),
            title: "一键脱敏复制（发给 AI / 同事）".to_string(),
            subtitle: format!("自动替换 {} 处敏感信息", red.total_redactions),
            preview: truncate_preview(&red.redacted, 280),
            badge: Some(format!("{} 处敏感", red.total_redactions)),
        });
    }

    // 3. Timestamp <-> Date
    if let Some((val, is_ms)) = parse_unix_timestamp(trimmed) {
        if let Some(local) = format_timestamp_local(val, is_ms) {
            actions.push(SmartActionPreview {
                id: "ts_to_local".to_string(),
                category: "时间".to_string(),
                title: format!("转为本地时间：{local}"),
                subtitle: if is_ms {
                    "13 位毫秒时间戳"
                } else {
                    "10 位秒级时间戳"
                }
                .to_string(),
                preview: local,
                badge: Some("时间戳".to_string()),
            });
        }
        if let Some(iso) = format_timestamp_iso(val, is_ms) {
            actions.push(SmartActionPreview {
                id: "ts_to_iso".to_string(),
                category: "时间".to_string(),
                title: "转为 ISO 8601 (UTC)".to_string(),
                subtitle: "标准 RFC3339 时间格式".to_string(),
                preview: iso,
                badge: Some("ISO".to_string()),
            });
        }
    } else if let Some((sec, ms)) = parse_datetime_to_unix(trimmed) {
        actions.push(SmartActionPreview {
            id: "date_to_ts_sec".to_string(),
            category: "时间".to_string(),
            title: format!("转为 Unix 秒级时间戳：{sec}"),
            subtitle: "10 位 Unix Epoch 秒".to_string(),
            preview: sec.to_string(),
            badge: Some("Unix".to_string()),
        });
        actions.push(SmartActionPreview {
            id: "date_to_ts_ms".to_string(),
            category: "时间".to_string(),
            title: format!("转为 Unix 毫秒时间戳：{ms}"),
            subtitle: "13 位 Unix Epoch 毫秒".to_string(),
            preview: ms.to_string(),
            badge: Some("ms".to_string()),
        });
    }

    // 4. JWT auto-decode
    if let Some(jwt) = decode_jwt(trimmed) {
        actions.push(SmartActionPreview {
            id: "jwt_decode_payload".to_string(),
            category: "解码".to_string(),
            title: "解码 JWT Payload".to_string(),
            subtitle: jwt.summary.clone(),
            preview: truncate_preview(&jwt.payload_pretty, 320),
            badge: Some("JWT".to_string()),
        });
        actions.push(SmartActionPreview {
            id: "jwt_decode_full".to_string(),
            category: "解码".to_string(),
            title: "复制完整 JWT Header + Payload".to_string(),
            subtitle: "含过期状态与签名头".to_string(),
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
                    subtitle: "自动推导嵌套接口与数组类型".to_string(),
                    preview: truncate_preview(&ts, 320),
                    badge: Some("TS".to_string()),
                });
            }
            if let Ok(rs) = json_to_rust_struct(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_rust".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → Rust Struct (serde)".to_string(),
                    subtitle: "自动转 snake_case 并附 serde(rename)".to_string(),
                    preview: truncate_preview(&rs, 320),
                    badge: Some("Rust".to_string()),
                });
            }
            if let Ok(yml) = json_to_yaml(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_yaml".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → YAML".to_string(),
                    subtitle: "规范 2 空格缩进 YAML".to_string(),
                    preview: truncate_preview(&yml, 320),
                    badge: Some("YAML".to_string()),
                });
            }
            if let Ok(pretty) = serde_json::to_string_pretty(&parsed) {
                actions.push(SmartActionPreview {
                    id: "json_pretty".to_string(),
                    category: "JSON".to_string(),
                    title: "格式化 JSON（2 空格缩进）".to_string(),
                    subtitle: "美化可读性".to_string(),
                    preview: truncate_preview(&pretty, 280),
                    badge: None,
                });
            }
            if let Ok(min) = serde_json::to_string(&parsed) {
                actions.push(SmartActionPreview {
                    id: "json_minify".to_string(),
                    category: "JSON".to_string(),
                    title: "压缩 JSON（单行紧凑）".to_string(),
                    subtitle: format!("压缩后 {} 字节", min.len()),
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
            category: "链接".to_string(),
            title: "净化链接（去除 utm/spm/vd_source 等追踪参数）".to_string(),
            subtitle: "保留核心路径与业务参数".to_string(),
            preview: truncate_preview(&cleaned, 240),
            badge: Some("净化".to_string()),
        });
    }
    if let Some(decoded) = url_decode(trimmed) {
        actions.push(SmartActionPreview {
            id: "url_decode".to_string(),
            category: "解码".to_string(),
            title: "URL 解码 (Percent-Decode)".to_string(),
            subtitle: "还原中文与特殊字符".to_string(),
            preview: truncate_preview(&decoded, 240),
            badge: Some("URL".to_string()),
        });
    }

    // 7. Base64 auto-decode
    if let Some(decoded) = try_decode_base64_utf8(trimmed) {
        actions.push(SmartActionPreview {
            id: "base64_decode".to_string(),
            category: "解码".to_string(),
            title: "Base64 解码".to_string(),
            subtitle: "已识别为有效 Base64 文本".to_string(),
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
            category: "路径".to_string(),
            title: "Windows 路径转为正斜杠 (/)".to_string(),
            subtitle: "适用于 Git Bash / WSL / 代码配置".to_string(),
            preview: posix,
            badge: Some("Path".to_string()),
        });
        let quoted = format!("\"{}\"", trimmed.trim_matches('"'));
        actions.push(SmartActionPreview {
            id: "path_quote".to_string(),
            category: "路径".to_string(),
            title: "路径加双引号".to_string(),
            subtitle: "防止终端空格路径截断".to_string(),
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
                category: "排版".to_string(),
                title: "去除多余换行 + 中英文自动加空格".to_string(),
                subtitle: "一键整理 PDF / 网页复制的乱排版文本".to_string(),
                preview: truncate_preview(&cleaned_pdf, 260),
                badge: Some("排版".to_string()),
            });
        }
    }
    if has_cjk && has_ascii_an {
        let spaced = pangu_spacing(raw_text);
        if spaced != raw_text {
            actions.push(SmartActionPreview {
                id: "pangu_spacing".to_string(),
                category: "排版".to_string(),
                title: "盘古之白（仅在中英文间加空格）".to_string(),
                subtitle: "保留原有段落与换行结构".to_string(),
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
                category: "排版".to_string(),
                title: "去除空行与行尾空格".to_string(),
                subtitle: "紧凑化多行文本".to_string(),
                preview: truncate_preview(&no_blank, 240),
                badge: None,
            });
        }
    }

    // 10. Secondary universal encoders
    if trimmed.len() <= 8192 {
        actions.push(SmartActionPreview {
            id: "base64_encode".to_string(),
            category: "编码".to_string(),
            title: "Base64 编码".to_string(),
            subtitle: "将当前文本编码为 Base64".to_string(),
            preview: truncate_preview(&STANDARD.encode(raw_text.as_bytes()), 180),
            badge: None,
        });
        if trimmed.len() <= 2048 && !trimmed.contains('\n') {
            actions.push(SmartActionPreview {
                id: "url_encode".to_string(),
                category: "编码".to_string(),
                title: "URL 编码 (Percent-Encode)".to_string(),
                subtitle: "编码为安全查询参数".to_string(),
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
) -> Result<(String, String), String> {
    let trimmed = raw_text.trim();
    match action_id {
        "ocr_copy_text" => {
            let text = item
                .and_then(|i| i.ocr_text.clone())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "当前图片暂无 OCR 文字".to_string())?;
            Ok(("已复制图中文字".to_string(), text))
        }
        "template_render" => {
            let r = render_template(raw_text, live_clipboard, redactor_rules, active_app);
            Ok(("已渲染动态模板".to_string(), r.rendered))
        }
        "redact_copy" => {
            let r = redact_text(raw_text, redactor_rules);
            Ok((
                format!("已脱敏 {} 处敏感信息", r.total_redactions),
                r.redacted,
            ))
        }
        "ts_to_local" => {
            let (v, is_ms) =
                parse_unix_timestamp(trimmed).ok_or_else(|| "不是有效的时间戳".to_string())?;
            let out =
                format_timestamp_local(v, is_ms).ok_or_else(|| "时间戳超出范围".to_string())?;
            Ok(("已转为本地时间".to_string(), out))
        }
        "ts_to_iso" => {
            let (v, is_ms) =
                parse_unix_timestamp(trimmed).ok_or_else(|| "不是有效的时间戳".to_string())?;
            let out = format_timestamp_iso(v, is_ms).ok_or_else(|| "时间戳超出范围".to_string())?;
            Ok(("已转为 ISO 8601".to_string(), out))
        }
        "date_to_ts_sec" => {
            let (sec, _) =
                parse_datetime_to_unix(trimmed).ok_or_else(|| "无法解析日期时间".to_string())?;
            Ok(("已转为秒级时间戳".to_string(), sec.to_string()))
        }
        "date_to_ts_ms" => {
            let (_, ms) =
                parse_datetime_to_unix(trimmed).ok_or_else(|| "无法解析日期时间".to_string())?;
            Ok(("已转为毫秒时间戳".to_string(), ms.to_string()))
        }
        "jwt_decode_payload" => {
            let jwt = decode_jwt(trimmed).ok_or_else(|| "不是有效的 JWT".to_string())?;
            Ok(("已解码 JWT Payload".to_string(), jwt.payload_pretty))
        }
        "jwt_decode_full" => {
            let jwt = decode_jwt(trimmed).ok_or_else(|| "不是有效的 JWT".to_string())?;
            Ok(("已解码完整 JWT".to_string(), jwt.full_report))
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
            Ok(("已格式化 JSON".to_string(), out))
        }
        "json_minify" => {
            let v: Value =
                serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
            let out = serde_json::to_string(&v).map_err(|e| e.to_string())?;
            Ok(("已压缩 JSON".to_string(), out))
        }
        "url_clean" => {
            let out = clean_tracking_url(trimmed).unwrap_or_else(|| trimmed.to_string());
            Ok(("已净化链接追踪参数".to_string(), out))
        }
        "url_decode" => {
            let out = url_decode(trimmed).unwrap_or_else(|| trimmed.to_string());
            Ok(("已执行 URL 解码".to_string(), out))
        }
        "url_encode" => Ok(("已执行 URL 编码".to_string(), url_encode(trimmed))),
        "base64_decode" => {
            let out = try_decode_base64_utf8(trimmed)
                .ok_or_else(|| "无法解码为 UTF-8 文本".to_string())?;
            Ok(("已执行 Base64 解码".to_string(), out))
        }
        "base64_encode" => Ok((
            "已执行 Base64 编码".to_string(),
            STANDARD.encode(raw_text.as_bytes()),
        )),
        "path_posix" => Ok(("路径已转为 /".to_string(), trimmed.replace('\\', "/"))),
        "path_quote" => Ok((
            "路径已加双引号".to_string(),
            format!("\"{}\"", trimmed.trim_matches('"')),
        )),
        "clean_pdf_text" => Ok((
            "已清理断行并添加中英文空格".to_string(),
            clean_pdf_and_web_text(raw_text),
        )),
        "pangu_spacing" => Ok(("已添加中英文空格".to_string(), pangu_spacing(raw_text))),
        "strip_blank_lines" => Ok(("已去除多余空行".to_string(), strip_blank_lines(raw_text))),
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
}
