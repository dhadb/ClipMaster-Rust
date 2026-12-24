use crate::core::privacy::{is_valid_chinese_id, passes_luhn_check};
use crate::models::{RedactionResult, RedactionSpan, RedactorRules};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

struct RawSpan {
    start: usize,
    end: usize,
    priority: u8,
    kind: &'static str,
    label: &'static str,
    replacement: &'static str,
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
                kind: "private_key",
                label: "私钥",
                replacement: "[REDACTED_PRIVATE_KEY]",
            });
        }
    }

    if rules.jwt {
        for m in re_jwt().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 95,
                kind: "jwt",
                label: "JWT",
                replacement: "[REDACTED_JWT]",
            });
        }
    }

    if rules.api_keys {
        for m in re_api_key().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 90,
                kind: "api_key",
                label: "API Key",
                replacement: "[REDACTED_KEY]",
            });
        }
        for cap in re_bearer_token().captures_iter(input) {
            if let Some(m) = cap.get(1) {
                raw.push(RawSpan {
                    start: m.start(),
                    end: m.end(),
                    priority: 88,
                    kind: "api_key",
                    label: "Bearer Token",
                    replacement: "[REDACTED_KEY]",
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
                    kind: "kv_secret",
                    label: "连接串密码",
                    replacement: "[REDACTED_SECRET]",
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
                    kind: "kv_secret",
                    label: "密钥/密码",
                    replacement: "[REDACTED_SECRET]",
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
                    kind: "id_number",
                    label: "身份证号",
                    replacement: "[REDACTED_ID]",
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
                    kind: "payment_card",
                    label: "银行卡号",
                    replacement: "[REDACTED_CARD]",
                });
            }
        }
    }

    if rules.emails {
        for m in re_email().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 70,
                kind: "email",
                label: "邮箱",
                replacement: "<EMAIL>",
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
                    kind: "phone",
                    label: "手机号",
                    replacement: "<PHONE>",
                });
            }
        }
        for m in re_intl_phone().find_iter(input) {
            raw.push(RawSpan {
                start: m.start(),
                end: m.end(),
                priority: 64,
                kind: "phone",
                label: "电话号码",
                replacement: "<PHONE>",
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
                kind: "ip_address",
                label: "IP 地址",
                replacement: "<IP>",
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
                        kind: "user_path",
                        label: "路径用户名",
                        replacement: "<USER>",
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
                        kind: "user_path",
                        label: "路径用户名",
                        replacement: "<USER>",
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
        redacted.push_str(s.replacement);
        let redacted_byte_end = redacted.len();

        let original_start = byte_to_utf16_offset(input, s.start);
        let original_end = byte_to_utf16_offset(input, s.end);
        let redacted_start = byte_to_utf16_offset(&redacted, redacted_byte_start);
        let redacted_end = byte_to_utf16_offset(&redacted, redacted_byte_end);

        *counts_by_kind.entry(s.kind.to_string()).or_insert(0) += 1;

        spans.push(RedactionSpan {
            kind: s.kind.to_string(),
            label: s.label.to_string(),
            original_start,
            original_end,
            redacted_start,
            redacted_end,
            original_text: input[s.start..s.end].to_string(),
            replacement: s.replacement.to_string(),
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
}
