use crate::models::SensitiveContentRules;
use chrono::Local;
use regex::Regex;
use std::sync::OnceLock;

fn secret_patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        vec![
            Regex::new(r"-----BEGIN [A-Z ]*PRIVATE KEY-----").unwrap(),
            Regex::new(r"\beyJ[a-zA-Z0-9_-]+\.[a-zA-Z0-9_-]+\.[a-zA-Z0-9_-]+\b").unwrap(),
            Regex::new(r"(?i)\b(?:sk|pk|rk|ghp|github_pat|xox[baprs])-?[a-zA-Z0-9_-]{20,}\b")
                .unwrap(),
            Regex::new(r"\bAKIA[0-9A-Z]{16}\b").unwrap(),
            Regex::new(r"(?i)\b(?:password|passwd|pwd|token|secret|api[_-]?key)\s*[:=]\s*\S+")
                .unwrap(),
        ]
    })
}

fn re_cn_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b\d{17}[\dXx]\b").unwrap())
}

fn re_card_candidate() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(?:\d[ -]?){15,19}\b").unwrap())
}

pub fn passes_luhn_check(value: &str) -> bool {
    let digits: Vec<u32> = value.chars().filter_map(|c| c.to_digit(10)).collect();
    if digits.len() < 15 || digits.len() > 19 {
        return false;
    }
    let mut sum = 0u32;
    let mut double_digit = false;
    for &d in digits.iter().rev() {
        let mut n = d;
        if double_digit {
            n *= 2;
            if n > 9 {
                n -= 9;
            }
        }
        sum += n;
        double_digit = !double_digit;
    }
    sum.is_multiple_of(10)
}

pub fn is_valid_chinese_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 18 {
        return false;
    }
    let Ok(year) = value[6..10].parse::<i32>() else {
        return false;
    };
    let Ok(month) = value[10..12].parse::<u32>() else {
        return false;
    };
    let Ok(day) = value[12..14].parse::<u32>() else {
        return false;
    };
    if !(1900..=2100).contains(&year) || chrono::NaiveDate::from_ymd_opt(year, month, day).is_none()
    {
        return false;
    }
    const WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    const CHECKS: [u8; 11] = [
        b'1', b'0', b'X', b'9', b'8', b'7', b'6', b'5', b'4', b'3', b'2',
    ];
    let mut sum = 0u32;
    for i in 0..17 {
        let Some(d) = (bytes[i] as char).to_digit(10) else {
            return false;
        };
        sum += d * WEIGHTS[i];
    }
    let expected = CHECKS[(sum % 11) as usize];
    bytes[17].to_ascii_uppercase() == expected
}

pub fn is_sensitive_content(text: &str, rules: &SensitiveContentRules) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if rules.credentials && secret_patterns().iter().any(|re| re.is_match(trimmed)) {
        return true;
    }
    if rules.identity_numbers
        && re_cn_id()
            .find_iter(trimmed)
            .any(|m| is_valid_chinese_id(m.as_str()))
    {
        return true;
    }
    if rules.payment_cards
        && re_card_candidate()
            .find_iter(trimmed)
            .any(|m| passes_luhn_check(m.as_str()))
    {
        return true;
    }
    false
}

pub fn matches_blocked_application(blocked: &[String], app_name: Option<&str>) -> bool {
    let Some(app) = app_name else {
        return false;
    };
    let normalized = app
        .trim()
        .to_lowercase()
        .trim_end_matches(".exe")
        .to_string();
    if normalized.is_empty() {
        return false;
    }
    blocked.iter().any(|entry| {
        let key = entry
            .trim()
            .to_lowercase()
            .trim_end_matches(".exe")
            .to_string();
        !key.is_empty() && (normalized == key || normalized.contains(&key))
    })
}

pub fn compile_ignored_regexes(patterns: &[String]) -> Vec<Regex> {
    patterns.iter().filter_map(|p| Regex::new(p).ok()).collect()
}

pub fn local_date_key() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_credentials_cards_and_cn_id() {
        let rules = SensitiveContentRules::default();
        assert!(is_sensitive_content("password=SuperSecretValue123", &rules));
        assert!(is_sensitive_content(
            "-----BEGIN RSA PRIVATE KEY-----\nabc",
            &rules
        ));
        assert!(is_sensitive_content("4532 0151 1283 0366", &rules));
        assert!(is_sensitive_content("11010519491231002X", &rules));
        assert!(!is_sensitive_content("110105194912310021", &rules));
        assert!(!is_sensitive_content("Hello Rust ClipMaster", &rules));
    }
}
