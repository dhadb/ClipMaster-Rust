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

/// Zero-copy retention operating on `Vec<Arc<ClipboardItem>>` so untouched
/// items are never deep-cloned during hot-path clipboard/metadata mutations.
pub fn retain_history_arcs(
    items: Vec<std::sync::Arc<ClipboardItem>>,
    max_history: usize,
    auto_delete_days: u32,
    verification_code_ttl_minutes: u32,
    now_ms: i64,
) -> (
    Vec<std::sync::Arc<ClipboardItem>>,
    Vec<std::sync::Arc<ClipboardItem>>,
) {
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
        if item.pinned || item.favorited || item.vault {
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

    for item in protected {
        retained_bytes += item_text_bytes(&item);
        retained.push(item);
    }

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
    use crate::models::ClipboardItem;

    fn item(id: &str, content: &str, ts: i64) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            title: None,
            content: content.to_string(),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "text".to_string(),
            timestamp: ts,
            pinned: false,
            favorited: false,
            copy_count: 1,
            first_timestamp: ts,
            copy_timestamps: vec![ts],
            workspace: None,
            workspace_manual: false,
            source_application: None,
            image_path: None,
            files: None,
            tags: Vec::new(),
            ocr_text: None,
            trigger_keyword: None,
            vault: false,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            ..ClipboardItem::default()
        }
    }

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

    #[test]
    fn classifies_empty_and_long_text() {
        assert_eq!(classify_content("   "), "text");
        let long = "x".repeat(150);
        assert_eq!(classify_content(&long), "long-text");
    }

    #[test]
    fn retention_drops_items_past_auto_delete_window() {
        let day = 24 * 60 * 60 * 1000;
        let now = 100 * day;
        let items = vec![
            item("fresh", "recent text", now - day),
            item("stale", "old text", now - 40 * day),
        ];
        let (retained, removed) = retain_history_items(items, 1000, 30, 0, now);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].id, "fresh");
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, "stale");
    }

    #[test]
    fn retention_prunes_beyond_max_history_keeping_newest() {
        let items: Vec<ClipboardItem> = (1..=5)
            .map(|n| item(&format!("i{n}"), "text", n * 1000))
            .collect();
        let (retained, removed) = retain_history_items(items, 3, 0, 0, 10_000);
        let kept: Vec<&str> = retained.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(kept, vec!["i5", "i4", "i3"]);
        assert_eq!(removed.len(), 2);
    }

    #[test]
    fn retention_never_drops_pinned_or_favorited_items() {
        let day = 24 * 60 * 60 * 1000;
        let now = 200 * day;
        let mut pinned = item("pinned", "keep me", now - 100 * day);
        pinned.pinned = true;
        let mut fav = item("fav", "keep me too", now - 100 * day);
        fav.favorited = true;
        let mut items = vec![pinned, fav];
        items.extend([
            item("a", "a", now - day),
            item("b", "b", now - day),
            item("c", "c", now - day),
        ]);

        let (retained, removed) = retain_history_items(items, 2, 30, 0, now);
        let kept: Vec<&str> = retained.iter().map(|i| i.id.as_str()).collect();
        // Pinned and favorited items survive both the age and max-history limits;
        // the three normal items are pruned to fit the remaining budget of zero.
        assert!(kept.contains(&"pinned"));
        assert!(kept.contains(&"fav"));
        assert_eq!(retained.len(), 2);
        assert_eq!(removed.len(), 3);
    }

    #[test]
    fn retention_applies_shorter_ttl_to_verification_codes() {
        let min = 60 * 1000;
        let now = 10 * 24 * 60 * min;
        let items = vec![
            // 4-digit code older than the 10-minute TTL -> removed.
            item("code-stale", "4829", now - 20 * min),
            // 6-digit code within the TTL -> kept.
            item("code-fresh", "593817", now - 5 * min),
            // Plain text 20 minutes old, far younger than the 30-day window -> kept.
            item("text-stale", "hello world", now - 20 * min),
        ];
        let (retained, removed) = retain_history_items(items, 1000, 30, 10, now);
        let kept: Vec<&str> = retained.iter().map(|i| i.id.as_str()).collect();
        assert!(kept.contains(&"code-fresh"));
        assert!(kept.contains(&"text-stale"));
        assert!(!kept.contains(&"code-stale"));
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, "code-stale");
    }
}
