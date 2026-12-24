use crate::models::{ClipboardItem, MAX_HISTORY_TEXT_BYTES};
use regex::Regex;
use std::sync::OnceLock;

fn re_url() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^https?://\S+$").unwrap())
}

fn re_email() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[\w.-]+@[\w.-]+\.\w{2,}$").unwrap())
}

fn re_color() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})|rgba?\(\s*\d+\s*,\s*\d+\s*,\s*\d+(?:\s*,\s*[\d.]+)?\s*\)|hsla?\(\s*\d+\s*,\s*\d+%\s*,\s*\d+%(?:\s*,\s*[\d.]+)?\s*\))$").unwrap()
    })
}

fn re_file_path() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^(?:[a-zA-Z]:\\|\\\\|/)[^<>:*?"|\r\n]+$"#).unwrap())
}

fn re_phone() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\+?\d[\d\s-]{6,}\d$").unwrap())
}

fn re_number() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[\d.,\s+*/()-]+$").unwrap())
}

fn re_markdown() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?m)^#{1,6}\s|^\s*[-*]\s|```|\[[^\]]+\]\([^)]+\)").unwrap())
}

pub fn classify_content(text: &str) -> &'static str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "text";
    }
    if re_url().is_match(trimmed) {
        return "link";
    }
    if re_email().is_match(trimmed) {
        return "email";
    }
    if re_color().is_match(trimmed) {
        return "color";
    }
    if re_file_path().is_match(trimmed) {
        return "file-path";
    }
    if re_phone().is_match(trimmed) {
        let digits = trimmed.chars().filter(|c| c.is_ascii_digit()).count();
        if (7..=18).contains(&digits) {
            return "phone";
        }
    }
    if trimmed.len() < 50
        && re_number().is_match(trimmed)
        && trimmed.chars().any(|c| c.is_ascii_digit())
    {
        return "number";
    }
    if ((trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']')))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    {
        return "json";
    }
    if re_markdown().is_match(trimmed) {
        return "markdown";
    }
    let has_code_punct = trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains('(')
        || trimmed.contains(')')
        || trimmed.contains(';')
        || trimmed.contains("=>")
        || trimmed.contains("::");
    let has_code_kw = trimmed.contains("function ")
        || trimmed.contains("=>")
        || trimmed.contains("class ")
        || trimmed.contains("import ")
        || trimmed.contains("const ")
        || trimmed.contains("let ")
        || trimmed.contains("var ")
        || trimmed.contains("fn ")
        || trimmed.contains("pub ")
        || trimmed.contains("def ")
        || trimmed.contains("SELECT ")
        || trimmed.contains("CREATE TABLE")
        || trimmed.contains("export ");
    if has_code_punct && has_code_kw {
        return "code";
    }
    if trimmed.chars().count() > 100 {
        return "long-text";
    }
    "text"
}

fn is_sequential_digits(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let mut asc = true;
    let mut desc = true;
    for i in 1..bytes.len() {
        let diff = bytes[i] as i16 - bytes[i - 1] as i16;
        if diff != 1 {
            asc = false;
        }
        if diff != -1 {
            desc = false;
        }
    }
    asc || desc
}

/// Smart SMS/Email verification code detector matching ClipMaster's false-positive guards:
/// excludes 4-digit years (1900-2099), repeated digits (1111/8888), and sequences (1234/4321).
pub fn is_verification_code(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() < 4 || trimmed.len() > 8 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if trimmed.len() == 4 {
        if let Ok(num) = trimmed.parse::<u32>() {
            if (1900..=2099).contains(&num) {
                return false;
            }
        }
        let first = trimmed.as_bytes()[0];
        if trimmed.bytes().all(|b| b == first) {
            return false;
        }
        if is_sequential_digits(trimmed) {
            return false;
        }
    }
    true
}

pub fn item_text_bytes(item: &ClipboardItem) -> usize {
    let mut total = item.content.len();
    if let Some(h) = &item.html {
        total += h.len();
    }
    if let Some(r) = &item.rtf {
        total += r.len();
    }
    if let Some(files) = &item.files {
        for f in files {
            total += f.len();
        }
    }
    if let Some(ocr) = &item.ocr_text {
        total += ocr.len();
    }
    total
}

/// Apply age, verification-code TTL, maxHistory, and text-byte budget retention rules.
/// Returns `(retained, removed_items)`.
pub fn retain_history_items(
    items: Vec<ClipboardItem>,
    max_history: usize,
    auto_delete_days: u32,
    verification_code_ttl_minutes: u32,
    now_ms: i64,
) -> (Vec<ClipboardItem>, Vec<ClipboardItem>) {
    let normal_max_age: Option<i64> = if auto_delete_days > 0 {
        Some((auto_delete_days as i64) * 24 * 60 * 60 * 1000)
    } else {
        None
    };
    let code_max_age: Option<i64> = if verification_code_ttl_minutes > 0 {
        Some((verification_code_ttl_minutes as i64) * 60 * 1000)
    } else {
        None
    };

    let mut protected = Vec::new();
    let mut normal = Vec::new();
    let mut removed = Vec::new();

    for item in items {
        if item.pinned || item.favorited {
            protected.push(item);
            continue;
        }
        let age = now_ms.saturating_sub(item.timestamp);
        let max_age = if is_verification_code(&item.content) {
            code_max_age
        } else {
            normal_max_age
        };
        if let Some(limit) = max_age {
            if age > limit {
                removed.push(item);
                continue;
            }
        }
        normal.push(item);
    }

    protected.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.favorited.cmp(&a.favorited))
            .then_with(|| b.timestamp.cmp(&a.timestamp))
    });
    normal.sort_by_key(|b| std::cmp::Reverse(b.timestamp));

    let max_normal = max_history.saturating_sub(protected.len());
    if normal.len() > max_normal {
        removed.extend(normal.drain(max_normal..));
    }

    let mut retained = Vec::with_capacity(protected.len() + normal.len());
    let mut retained_bytes = 0usize;

    // Pass 1: protected items (pinned / favorited) are never dropped by byte budget
    for item in protected {
        retained_bytes += item_text_bytes(&item);
        retained.push(item);
    }

    // Pass 2: normal items kept strictly newest-first until budget is reached
    let mut budget_hit = false;
    for item in normal {
        let bytes = item_text_bytes(&item);
        if budget_hit || retained_bytes + bytes > MAX_HISTORY_TEXT_BYTES {
            budget_hit = true;
            removed.push(item);
            continue;
        }
        retained_bytes += bytes;
        retained.push(item);
    }

    (retained, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_types_accurately() {
        assert_eq!(
            classify_content("https://github.com/dhadb/ClipMaster"),
            "link"
        );
        assert_eq!(classify_content("dev@clipmaster.io"), "email");
        assert_eq!(classify_content("#6d5dfc"), "color");
        assert_eq!(classify_content("rgb(109, 93, 252)"), "color");
        assert_eq!(classify_content("hsl(240, 80%, 60%)"), "color");
        assert_eq!(
            classify_content(r"C:\Users\DELL\Desktop\demo.txt"),
            "file-path"
        );
        assert_eq!(classify_content("+86 138-0013-8000"), "phone");
        assert_eq!(classify_content("42,000.50"), "number");
        assert_eq!(classify_content(r#"{"name":"clipmaster","v":6}"#), "json");
        assert_eq!(classify_content("# Heading\n- bullet"), "markdown");
        assert_eq!(
            classify_content("pub fn main() { println!(\"hi\"); }"),
            "code"
        );
        assert_eq!(classify_content("hello world"), "text");
    }

    #[test]
    fn verification_code_guards_against_false_positives() {
        assert!(!is_verification_code("2026"));
        assert!(!is_verification_code("1999"));
        assert!(!is_verification_code("8888"));
        assert!(!is_verification_code("1234"));
        assert!(!is_verification_code("4321"));
        assert!(is_verification_code("4829"));
        assert!(is_verification_code("839201"));
    }
}
