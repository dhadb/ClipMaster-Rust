use super::datetime::format_timestamp_local;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use serde_json::Value;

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
