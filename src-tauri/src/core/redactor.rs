use crate::core::privacy::{is_valid_chinese_id, passes_luhn_check};
use crate::models::{RedactionResult, RedactionSpan, RedactorRules};
use regex::Regex;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

struct RawSpan {
    start: usize,
    end: usize,
    priority: u8,
    kind: Cow<'static, str>,
    label: Cow<'static, str>,
    replacement: Cow<'static, str>,
}

fn re_pem_block() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|$)",
        )
        .unwrap()
    })
}

fn re_jwt() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\beyJ[a-zA-Z0-9_-]{6,}\.[a-zA-Z0-9_-]{6,}\.[a-zA-Z0-9_-]{6,}\b").unwrap()
    })
}

fn re_api_key() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:sk-(?:proj|ant|live|test)?-?[a-zA-Z0-9_-]{16,}|(?:pk|rk|ghp|gho|ghu|ghs|github_pat|glpat|xox[baprs]|hf)[-_][a-zA-Z0-9_-]{16,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35})\b",
        )
        .unwrap()
    })
}

fn re_bearer_token() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bBearer\s+([a-zA-Z0-9._~+/=-]{16,})").unwrap())
}

fn re_conn_password() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:postgres(?:ql)?|mysql|mongodb(?:\+srv)?|redis|rediss|amqp|amqps|https?)://[^:\s/@]+:([^@\s/]{3,})@").unwrap()
    })
}

fn re_kv_secret() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)\b(?:password|passwd|pwd|secret|api[_-]?key|access[_-]?token|auth[_-]?token|refresh[_-]?token|client[_-]?secret|private[_-]?key|app[_-]?secret|db[_-]?pass(?:word)?)\b\s*[:=]\s*['"]?([^\s'",;}\]\r\n]{4,})['"]?"#,
        )
        .unwrap()
    })
}

fn re_email() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").unwrap())
}

fn re_cn_phone() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:\+?86[- ]?)?\b1[3-9]\d[- ]?\d{4}[- ]?\d{4}\b").unwrap())
}

fn re_intl_phone() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\+\d{1,3}[- ]\d{2,4}[- ]\d{3,4}[- ]\d{3,4}\b").unwrap())
}

fn re_card_candidate() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(?:\d[ -]?){15,19}\b").unwrap())
}

fn re_cn_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b\d{17}[\dXx]\b").unwrap())
}

fn re_ipv4() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"\b(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\b",
        )
        .unwrap()
    })
}

fn re_win_user_path() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)[A-Za-z]:(?:\\|/)Users(?:\\|/)([^\\/:*?"<>|\s\r\n]+)"#).unwrap()
    })
}

fn re_unix_user_path() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:/Users/|/home/)([^/\s\r\n:'\x22]+)").unwrap())
}

fn byte_to_utf16_offset(s: &str, byte_idx: usize) -> usize {
    s[..byte_idx].encode_utf16().count()
}

pub fn redact_text(input: &str, rules: &RedactorRules) -> RedactionResult {
    redact_text_localized(input, rules, false)
}

pub fn redact_text_localized(input: &str, rules: &RedactorRules, is_en: bool) -> RedactionResult {
    if input.is_empty() {
        return RedactionResult {
            original: String::new(),
            redacted: String::new(),
            spans: Vec::new(),
            total_redactions: 0,
            counts_by_kind: HashMap::new(),
        };
    }

    let mut raw: Vec<RawSpan> = Vec::new();

    if rules.private_keys {
        for m in re_pem_block().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 100,
                kind: Cow::Borrowed("private_key"),
                label: Cow::Borrowed(if is_en { "Private Key" } else { "私钥" }),
                replacement: Cow::Borrowed("[REDACTED_PRIVATE_KEY]"),
            });
        }
    }

    if rules.jwt {
        for m in re_jwt().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 95,
                kind: Cow::Borrowed("jwt"),
                label: Cow::Borrowed("JWT"),
                replacement: Cow::Borrowed("[REDACTED_JWT]"),
            });
        }
    }

    if rules.api_keys {
        for m in re_api_key().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 90,
                kind: Cow::Borrowed("api_key"),
                label: Cow::Borrowed("API Key"),
                replacement: Cow::Borrowed("[REDACTED_KEY]"),
            });
        }
        for cap in re_bearer_token().captures_iter(input) {
            if let Some(m) = cap.get(1) {
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 88,
                    kind: Cow::Borrowed("api_key"),
                    label: Cow::Borrowed("Bearer Token"),
                    replacement: Cow::Borrowed("[REDACTED_KEY]"),
                });
            }
        }
    }

    if rules.kv_secrets {
        for cap in re_conn_password().captures_iter(input) {
            if let Some(m) = cap.get(1) {
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 86,
                    kind: Cow::Borrowed("kv_secret"),
                    label: Cow::Borrowed(if is_en {
                        "Connection Password"
                    } else {
                        "连接串密码"
                    }),
                    replacement: Cow::Borrowed("[REDACTED_SECRET]"),
                });
            }
        }
        for cap in re_kv_secret().captures_iter(input) {
            if let Some(m) = cap.get(1) {
                let val = m.as_str();
                if val.starts_with("[REDACTED") || val.starts_with('<') {
                    continue;
                }
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 82,
                    kind: Cow::Borrowed("kv_secret"),
                    label: Cow::Borrowed(if is_en {
                        "Secret / Password"
                    } else {
                        "密钥/密码"
                    }),
                    replacement: Cow::Borrowed("[REDACTED_SECRET]"),
                });
            }
        }
    }

    if rules.id_numbers {
        for m in re_cn_id().find_iter(input) {
            if is_valid_chinese_id(m.as_str()) {
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 80,
                    kind: Cow::Borrowed("id_number"),
                    label: Cow::Borrowed(if is_en { "ID Number" } else { "身份证号" }),
                    replacement: Cow::Borrowed("[REDACTED_ID]"),
                });
            }
        }
    }

    if rules.payment_cards {
        for m in re_card_candidate().find_iter(input) {
            if passes_luhn_check(m.as_str()) {
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 78,
                    kind: Cow::Borrowed("payment_card"),
                    label: Cow::Borrowed(if is_en {
                        "Payment Card"
                    } else {
                        "银行卡号"
                    }),
                    replacement: Cow::Borrowed("[REDACTED_CARD]"),
                });
            }
        }
    }

    // User-defined custom regex rules (priority 75, skips invalid regexes & zero-width matches).
    for rule in &rules.custom_rules {
        if !rule.enabled || rule.pattern.trim().is_empty() {
            continue;
        }
        let Ok(re) = Regex::new(&rule.pattern) else {
            continue;
        };
        let replacement = if rule.replacement.trim().is_empty() {
            "[REDACTED]".to_string()
        } else {
            rule.replacement.clone()
        };
        for m in re.find_iter(input) {
            if m.start() == m.end() {
                continue;
            }
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 75,
                kind: Cow::Owned(format!("custom:{}", rule.id)),
                label: Cow::Owned(rule.name.clone()),
                replacement: Cow::Owned(replacement.clone()),
            });
        }
    }

    if rules.emails {
        for m in re_email().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 70,
                kind: Cow::Borrowed("email"),
                label: Cow::Borrowed(if is_en { "Email" } else { "邮箱" }),
                replacement: Cow::Borrowed("<EMAIL>"),
            });
        }
    }

    if rules.phones {
        for m in re_cn_phone().find_iter(input) {
            // Avoid matching inside longer digit sequences
            let before_digit = m
                .start()
                .checked_sub(1)
                .and_then(|i| input.as_bytes().get(i))
                .map(|b| b.is_ascii_digit())
                .unwrap_or(false);
            let after_digit = input
                .as_bytes()
                .get(m.end())
                .map(|b| b.is_ascii_digit())
                .unwrap_or(false);
            if !before_digit && !after_digit {
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 65,
                    kind: Cow::Borrowed("phone"),
                    label: Cow::Borrowed(if is_en { "Phone" } else { "手机号" }),
                    replacement: Cow::Borrowed("<PHONE>"),
                });
            }
        }
        for m in re_intl_phone().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 64,
                kind: Cow::Borrowed("phone"),
                label: Cow::Borrowed(if is_en { "Phone" } else { "电话号码" }),
                replacement: Cow::Borrowed("<PHONE>"),
            });
        }
    }

    if rules.ip_addresses {
        for m in re_ipv4().find_iter(input) {
            // Skip version prefixes like v1.2.3.4
            let prev = input[..m.start()].chars().last();
            if matches!(prev, Some('v' | 'V')) {
                continue;
            }
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 55,
                kind: Cow::Borrowed("ip_address"),
                label: Cow::Borrowed(if is_en { "IP Address" } else { "IP 地址" }),
                replacement: Cow::Borrowed("<IP>"),
            });
        }
    }

    if rules.user_paths {
        for cap in re_win_user_path().captures_iter(input) {
            if let Some(m) = cap.get(1) {
                let user = m.as_str();
                if !user.eq_ignore_ascii_case("Public")
                    && !user.eq_ignore_ascii_case("Default")
                    && user != "<USER>"
                {
                    raw.push(RawSpan {
                        start: m.start(),
                        end: m.end(),
                        priority: 50,
                        kind: Cow::Borrowed("user_path"),
                        label: Cow::Borrowed(if is_en {
                            "User Path"
                        } else {
                            "路径用户名"
                        }),
                        replacement: Cow::Borrowed("<USER>"),
                    });
                }
            }
        }
        for cap in re_unix_user_path().captures_iter(input) {
            if let Some(m) = cap.get(1) {
                let user = m.as_str();
                if user != "Shared" && user != "<USER>" {
                    raw.push(RawSpan {
                        start: m.start(),
                        end: m.end(),
                        priority: 50,
                        kind: Cow::Borrowed("user_path"),
                        label: Cow::Borrowed(if is_en {
                            "User Path"
                        } else {
                            "路径用户名"
                        }),
                        replacement: Cow::Borrowed("<USER>"),
                    });
                }
            }
        }
    }

    // Sort by start ascending, then priority descending, then length descending
    raw.sort_by(|a, b| {
        a.start
            .cmp(&b.start)
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| (b.end - b.start).cmp(&(a.end - a.start)))
    });

    // Resolve overlaps deterministically
    let mut selected: Vec<RawSpan> = Vec::new();
    for cand in raw {
        if let Some(last) = selected.last() {
            if cand.start < last.end {
                // Keep the higher-priority one only if cand strictly dominates and covers at least as well
                if cand.priority > last.priority && cand.start == last.start {
                    selected.pop();
                    selected.push(cand);
                }
                continue;
            }
        }
        selected.push(cand);
    }

    let mut redacted = String::with_capacity(input.len());
    let mut spans = Vec::with_capacity(selected.len());
    let mut counts_by_kind: HashMap<String, usize> = HashMap::new();
    let mut cursor = 0usize;

    for s in selected {
        redacted.push_str(&input[cursor..s.start]);
        let redacted_byte_start = redacted.len();
        redacted.push_str(s.replacement.as_ref());
        let redacted_byte_end = redacted.len();

        let original_start = byte_to_utf16_offset(input, s.start);
        let original_end = byte_to_utf16_offset(input, s.end);
        let redacted_start = byte_to_utf16_offset(&redacted, redacted_byte_start);
        let redacted_end = byte_to_utf16_offset(&redacted, redacted_byte_end);

        *counts_by_kind
            .entry(s.kind.clone().into_owned())
            .or_insert(0) += 1;

        spans.push(RedactionSpan {
            kind: s.kind.into_owned(),
            label: s.label.into_owned(),
            original_start,
            original_end,
            redacted_start,
            redacted_end,
            original_text: input[s.start..s.end].to_string(),
            replacement: s.replacement.into_owned(),
        });
        cursor = s.end;
    }
    redacted.push_str(&input[cursor..]);

    let total_redactions = spans.len();
    RedactionResult {
        original: input.to_string(),
        redacted,
        spans,
        total_redactions,
        counts_by_kind,
    }
}

/// Return byte-offset spans `(start, end, kind, label, original_text)` for all
/// sensitive matches resolved with the same priority/overlap rules as
/// [`redact_text_localized`]. Useful for mapping OCR word boxes onto sensitive
/// regions inside screenshots without round-tripping through UTF-16 offsets.
pub fn find_redaction_byte_spans(
    input: &str,
    rules: &RedactorRules,
    is_en: bool,
) -> Vec<(usize, usize, String, String, String)> {
    let result = redact_text_localized(input, rules, is_en);
    if result.spans.is_empty() {
        return Vec::new();
    }
    // Build a UTF-16 code-unit -> UTF-8 byte-index table for exact conversion.
    let mut u16_to_byte = Vec::with_capacity(input.len() + 1);
    let mut u16_pos = 0usize;
    for (byte_idx, ch) in input.char_indices() {
        for _ in 0..ch.len_utf16() {
            u16_to_byte.push(byte_idx);
            u16_pos += 1;
        }
    }
    u16_to_byte.push(input.len());
    let _ = u16_pos;

    result
        .spans
        .into_iter()
        .filter_map(|sp| {
            let bs = *u16_to_byte.get(sp.original_start)?;
            let be = *u16_to_byte.get(sp.original_end)?;
            Some((bs, be, sp.kind, sp.label, sp.original_text))
        })
        .collect()
}

/// Maximum number of characters retained from a redacted panic payload that is
/// written to the durable log. Anything beyond this is dropped and the string is
/// suffixed with a truncation marker.
pub const MAX_PANIC_PAYLOAD_CHARS: usize = 512;

/// Upper bound on how many characters of the *raw* panic payload are fed to the
/// redactor. Keeps regex work bounded even if a panic carries a pathological
/// multi-megabyte string. The final value is still truncated to
/// [`MAX_PANIC_PAYLOAD_CHARS`] afterwards.
const PANIC_REDACT_INPUT_CAP: usize = 8192;

fn re_panic_bearer() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}").unwrap())
}

fn re_panic_digits() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b\d{8,}\b").unwrap())
}

/// Truncate `s` to at most `max_chars` Unicode scalar values, appending a marker
/// when anything was dropped.
pub fn truncate_for_log(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (count, ch) in s.chars().enumerate() {
        if count >= max_chars {
            out.push_str("…[truncated]");
            return out;
        }
        out.push(ch);
    }
    out
}

/// Conservative, dependency-free redaction used when the app state (and therefore
/// the user's [`RedactorRules`]) is unavailable while a panic is being handled.
/// Covers the highest-risk classes only: emails, bearer tokens and long digit
/// runs (phones / IDs / card fragments).
fn conservative_redact(input: &str) -> String {
    let s = re_email().replace_all(input, "<EMAIL>").into_owned();
    let s = re_panic_bearer()
        .replace_all(&s, "Bearer [REDACTED]")
        .into_owned();
    re_panic_digits()
        .replace_all(&s, "<REDACTED_NUM>")
        .into_owned()
}

/// Redact a panic payload and truncate it for the durable log. Uses the caller's
/// [`RedactorRules`] when available, otherwise a conservative built-in fallback.
///
/// Redaction runs *before* the final truncation so a secret that would straddle
/// the truncation boundary is still scrubbed in full.
pub fn redact_panic_payload(payload: &str, rules: Option<&RedactorRules>) -> String {
    let bounded = if payload.chars().count() > PANIC_REDACT_INPUT_CAP {
        truncate_for_log(payload, PANIC_REDACT_INPUT_CAP)
    } else {
        payload.to_string()
    };
    let redacted = match rules {
        Some(r) => redact_text(&bounded, r).redacted,
        None => conservative_redact(&bounded),
    };
    truncate_for_log(&redacted, MAX_PANIC_PAYLOAD_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_keys_jwt_phone_email_ip_and_user_path() {
        let sample = concat!(
            "OPENAI_API_KEY=sk-proj-1234567890abcdefghij123456\n",
            "token: eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U\n",
            "联系我: alice.dev@example.com 手机 13800138000\n",
            "内网地址 192.168.1.42 路径 C:\\Users\\Alice\\Desktop\\app.log\n",
            "版本 v1.2.3.4 保留"
        );
        let res = redact_text(sample, &RedactorRules::default());
        assert!(res.redacted.contains("[REDACTED_KEY]"));
        assert!(res.redacted.contains("[REDACTED_JWT]"));
        assert!(res.redacted.contains("<EMAIL>"));
        assert!(res.redacted.contains("<PHONE>"));
        assert!(res.redacted.contains("<IP>"));
        assert!(res.redacted.contains(r"C:\Users\<USER>\Desktop\app.log"));
        assert!(res.redacted.contains("v1.2.3.4"));
        assert!(!res.redacted.contains("Alice"));
        assert!(!res.redacted.contains("13800138000"));
        assert!(res.total_redactions >= 6);

        // Verify UTF-16 span offsets round-trip cleanly even with CJK characters
        let orig_u16: Vec<u16> = res.original.encode_utf16().collect();
        let red_u16: Vec<u16> = res.redacted.encode_utf16().collect();
        for sp in &res.spans {
            let orig_slice =
                String::from_utf16(&orig_u16[sp.original_start..sp.original_end]).unwrap();
            let red_slice =
                String::from_utf16(&red_u16[sp.redacted_start..sp.redacted_end]).unwrap();
            assert_eq!(orig_slice, sp.original_text);
            assert_eq!(red_slice, sp.replacement);
        }
    }

    #[test]
    fn respects_disabled_rule_toggles() {
        let rules = RedactorRules {
            ip_addresses: false,
            ..Default::default()
        };
        let res = redact_text("ip=10.0.0.5 email=a@b.com", &rules);
        assert!(res.redacted.contains("10.0.0.5"));
        assert!(res.redacted.contains("<EMAIL>"));
    }

    #[test]
    fn truncate_for_log_keeps_short_and_marks_long() {
        assert_eq!(truncate_for_log("hello", 10), "hello");
        assert_eq!(truncate_for_log("hello", 5), "hello");
        let long = "x".repeat(20);
        let out = truncate_for_log(&long, 5);
        assert!(out.starts_with("xxxxx"));
        assert!(out.ends_with("…[truncated]"));
        // Character-aware: multibyte content must not be split mid-codepoint.
        let cjk = "剪贴板".repeat(10);
        let out = truncate_for_log(&cjk, 3);
        assert!(out.starts_with("剪贴板"));
        assert!(out.ends_with("…[truncated]"));
    }

    #[test]
    fn panic_payload_redacts_with_rules_and_truncates() {
        // The secret + email sit near the FRONT so they land inside the
        // 512-char output window; the long padding AFTER them still forces
        // truncation. (Placing the secret past 512 chars would let truncation
        // hide it, which proves nothing about redaction.)
        let sample = format!(
            "thread panicked while holding sk-proj-1234567890abcdefghij123456 \
             and email alice.dev@example.com: {}",
            "A".repeat(2000)
        );
        let out = redact_panic_payload(&sample, Some(&RedactorRules::default()));
        // Redaction happened before truncation and is observable in the window.
        assert!(!out.contains("sk-proj-1234567890abcdefghij123456"));
        assert!(!out.contains("alice.dev@example.com"));
        assert!(out.contains("[REDACTED_KEY]"));
        assert!(out.contains("<EMAIL>"));
        // Truncated to the cap (plus marker) — far shorter than the 2000+ char input.
        assert!(out.chars().count() <= MAX_PANIC_PAYLOAD_CHARS + "…[truncated]".chars().count());
        assert!(out.ends_with("…[truncated]"));
    }

    #[test]
    fn panic_payload_falls_back_conservatively_without_state() {
        let sample = "Bearer abcdefghijklmnop1234567890 mail bob@example.org phone 13800138000";
        let out = redact_panic_payload(sample, None);
        assert!(!out.contains("abcdefghijklmnop1234567890"));
        assert!(!out.contains("bob@example.org"));
        assert!(!out.contains("13800138000"));
        assert!(out.contains("<EMAIL>"));
        assert!(out.contains("Bearer [REDACTED]"));
        assert!(out.contains("<REDACTED_NUM>"));
    }

    #[test]
    fn panic_payload_does_not_split_secret_at_boundary() {
        // Secret sits near the 512-char boundary; redaction happens before truncation.
        let pad = "a".repeat(500);
        let sample = format!("{pad} sk-proj-1234567890abcdefghij123456");
        let out = redact_panic_payload(&sample, Some(&RedactorRules::default()));
        assert!(!out.contains("sk-proj-1234567890abcdefghij123456"));
    }

    #[test]
    fn applies_custom_rules_and_skips_invalid_or_zero_width_patterns() {
        use crate::models::CustomRedactorRule;
        let rules = RedactorRules {
            custom_rules: vec![
                CustomRedactorRule {
                    id: "emp".to_string(),
                    name: "Employee ID".to_string(),
                    pattern: r"EMP-\d{5}".to_string(),
                    replacement: "<EMP>".to_string(),
                    enabled: true,
                },
                CustomRedactorRule {
                    id: "disabled".to_string(),
                    name: "Disabled".to_string(),
                    pattern: r"SECRET_XYZ".to_string(),
                    replacement: "<NO>".to_string(),
                    enabled: false,
                },
                CustomRedactorRule {
                    id: "zero".to_string(),
                    name: "Zero width".to_string(),
                    pattern: r"^".to_string(),
                    replacement: "<ZERO>".to_string(),
                    enabled: true,
                },
                CustomRedactorRule {
                    id: "bad".to_string(),
                    name: "Invalid".to_string(),
                    pattern: r"[unclosed".to_string(),
                    replacement: "<BAD>".to_string(),
                    enabled: true,
                },
            ],
            ..Default::default()
        };
        let res = redact_text_localized("Owner EMP-12345 and SECRET_XYZ", &rules, true);
        assert_eq!(res.redacted, "Owner <EMP> and SECRET_XYZ");
        assert_eq!(res.total_redactions, 1);
        assert_eq!(res.spans[0].kind, "custom:emp");
        assert_eq!(res.spans[0].label, "Employee ID");
    }
}
