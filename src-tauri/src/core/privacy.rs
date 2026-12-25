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

pub fn extract_url_host(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if host_port.starts_with('[') {
        host_port.split(']').next()?.trim_start_matches('[')
    } else {
        host_port.split(':').next()?
    };
    let clean = host.trim_matches('.');
    (!clean.is_empty()).then(|| clean.to_string())
}

pub fn domain_matches_pattern(url_or_host: &str, pattern: &str) -> bool {
    let pat = pattern
        .trim()
        .to_ascii_lowercase()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("*.")
        .trim_matches('.')
        .to_string();
    if pat.is_empty() {
        return false;
    }
    let host = extract_url_host(url_or_host)
        .unwrap_or_else(|| url_or_host.trim().to_ascii_lowercase())
        .trim_matches('.')
        .to_string();
    host == pat || host.ends_with(&format!(".{pat}"))
}

pub fn matches_blocked_domain(blocked: &[String], source_url: Option<&str>) -> bool {
    let Some(url) = source_url else {
        return false;
    };
    blocked
        .iter()
        .any(|entry| domain_matches_pattern(url, entry))
}

pub fn matches_blocked_window_title(blocked: &[String], window_title: Option<&str>) -> bool {
    let Some(title) = window_title else {
        return false;
    };
    let title_l = title.to_lowercase();
    blocked.iter().any(|entry| {
        let key = entry.trim().to_lowercase();
        !key.is_empty() && title_l.contains(&key)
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

    #[test]
    fn matches_domains_and_window_titles_safely() {
        let blocked = vec!["bank.com".to_string(), "1password.com".to_string()];
        assert!(matches_blocked_domain(
            &blocked,
            Some("https://login.bank.com/auth")
        ));
        assert!(matches_blocked_domain(&blocked, Some("https://bank.com/")));
        assert!(!matches_blocked_domain(
            &blocked,
            Some("https://evilbank.com/login")
        ));
        let titles = vec!["Bitwarden".to_string(), "网银".to_string()];
        assert!(matches_blocked_window_title(
            &titles,
            Some("Vault — Bitwarden - Google Chrome")
        ));
        assert!(matches_blocked_window_title(
            &titles,
            Some("招商银行网银专业版")
        ));
        assert!(!matches_blocked_window_title(&titles, Some("GitHub PR")));
    }
}
