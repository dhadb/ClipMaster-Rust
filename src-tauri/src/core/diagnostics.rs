//! Helpers for building a redacted diagnostics bundle: settings secret
//! scrubbing and bounded log-tail collection. Kept free of Tauri types so they
//! can be unit tested directly.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Names (case/separator insensitive) that indicate a secret-bearing settings
/// field. Any object entry with such a key is dropped from the diagnostics
/// snapshot so credentials can never leak into an exported bundle.
pub fn is_secret_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|c| !matches!(*c, '_' | '-' | ' '))
        .flat_map(|c| c.to_lowercase())
        .collect();
    // Exact credential field names.
    if matches!(
        normalized.as_str(),
        "key"
            | "apikey"
            | "token"
            | "bearer"
            | "pwd"
            | "passwd"
            | "password"
            | "secret"
            | "passphrase"
            | "credential"
            | "credentials"
    ) {
        return true;
    }
    // Prefixed credential fields such as `openaiApiKey`, `accessToken`,
    // `clientSecret`, `privateKey`, `syncPassphrase`. These stems never
    // terminate a hotkey field name (`hotkey`, `searchHotkey`, `redactHotkey`),
    // so suffix matching is safe and does not over-redact hotkeys or things
    // like `maxTokens`.
    const SECRET_SUFFIXES: &[&str] = &[
        "apikey",
        "token",
        "secret",
        "password",
        "passwd",
        "passphrase",
        "credential",
        "credentials",
        "privatekey",
    ];
    SECRET_SUFFIXES.iter().any(|s| normalized.ends_with(*s))
}

/// Recursively drop secret-bearing keys from a JSON value. Intentionally keeps
/// `hotkey`/`searchHotkey`/etc. — only credential-like names are removed.
pub fn scrub_settings_secrets(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.retain(|k, _| !is_secret_key(k));
            for v in map.values_mut() {
                scrub_settings_secrets(v);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr.iter_mut() {
                scrub_settings_secrets(v);
            }
        }
        _ => {}
    }
}

/// Replace the current user's home directory (`USERPROFILE` / `HOME`) with
/// `<USER>` so machine-specific paths never reach an exported bundle, even when
/// the user has disabled the `user_paths` redaction rule. Case-insensitive and
/// slash-direction-agnostic (Windows paths appear with both `\` and `/`).
pub fn scrub_user_profile(text: &str) -> String {
    let mut out = text.to_string();
    for var in ["USERPROFILE", "HOME"] {
        let Ok(home) = std::env::var(var) else {
            continue;
        };
        let home = home.trim();
        if home.len() < 4 {
            continue;
        }
        for variant in [
            home.to_string(),
            home.replace('\\', "/"),
            home.replace('/', "\\"),
        ] {
            let pattern = format!("(?i){}", regex::escape(&variant));
            if let Ok(re) = regex::Regex::new(&pattern) {
                out = re.replace_all(&out, "<USER>").into_owned();
            }
        }
    }
    out
}

/// Collect the tail of the `.log` files in `log_dir`, reading at most
/// `max_bytes` from the newest files backwards. The returned text is decoded
/// lossily (a tail may start mid-codepoint/mid-line). Non-`.log` files are
/// ignored.
pub fn collect_log_tail(log_dir: &Path, max_bytes: usize) -> String {
    let mut entries: Vec<(SystemTime, PathBuf)> = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(log_dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            let is_log = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("log"))
                .unwrap_or(false);
            if is_log {
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                entries.push((modified, path));
            }
        }
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.0)); // newest first

    let mut remaining = max_bytes;
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    for (_, path) in entries {
        if remaining == 0 {
            break;
        }
        let Ok(mut file) = std::fs::File::open(&path) else {
            continue;
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0) as usize;
        let take = len.min(remaining);
        if take == 0 {
            continue;
        }
        if file.seek(SeekFrom::Start((len - take) as u64)).is_err() {
            continue;
        }
        let mut buf = vec![0u8; take];
        if file.read_exact(&mut buf).is_ok() {
            chunks.push(buf);
            remaining -= take;
        }
    }
    chunks.reverse(); // chronological: oldest kept slice first
    let mut bytes = Vec::new();
    for chunk in chunks {
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_keys_detected_but_not_hotkeys() {
        assert!(is_secret_key("apiKey"));
        assert!(is_secret_key("api_key"));
        assert!(is_secret_key("OPENAI_API_KEY"));
        assert!(is_secret_key("accessToken"));
        assert!(is_secret_key("client-secret"));
        assert!(is_secret_key("password"));
        assert!(is_secret_key("privateKey"));
        assert!(is_secret_key("passphrase"));
        assert!(is_secret_key("syncPassphrase"));
        assert!(is_secret_key("backup_passphrase"));
        assert!(!is_secret_key("hotkey"));
        assert!(!is_secret_key("searchHotkey"));
        assert!(!is_secret_key("redactHotkey"));
        assert!(!is_secret_key("max_history"));
    }

    #[test]
    fn scrub_user_profile_removes_home() {
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_default();
        if home.len() < 4 {
            return; // no home dir in this environment
        }
        let text = format!("db at {home}\\AppData\\Roaming\\com.clipmaster\\history.db");
        let out = scrub_user_profile(&text);
        assert!(!out.contains(&home), "home path must be scrubbed: {out}");
        assert!(out.contains("<USER>"), "placeholder expected: {out}");
        // Forward-slash variant is also covered.
        let fwd = home.replace('\\', "/");
        assert!(!scrub_user_profile(&fwd).contains(&fwd));
    }

    #[test]
    fn scrub_removes_secrets_recursively() {
        let mut v = serde_json::json!({
            "hotkey": "Alt+Shift+V",
            "nested": { "apiKey": "sk-should-vanish", "theme": "dark" },
            "items": [{ "token": "abc-should-vanish", "name": "keep-me" }]
        });
        scrub_settings_secrets(&mut v);
        let s = serde_json::to_string(&v).unwrap();
        assert!(!s.contains("sk-should-vanish"));
        assert!(!s.contains("abc-should-vanish"));
        assert!(s.contains("Alt+Shift+V"));
        assert!(s.contains("dark"));
        assert!(s.contains("keep-me"));
    }

    #[test]
    fn log_tail_reads_newest_bytes_within_budget() {
        let dir = unique_temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let content = format!("HEADMARK{}TAILMARK", "Y".repeat(200));
        std::fs::write(dir.join("clipmaster.log"), &content).unwrap();

        let tail = collect_log_tail(&dir, 20);
        assert!(tail.contains("TAILMARK"));
        assert!(!tail.contains("HEADMARK"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn log_tail_collects_all_log_files_and_ignores_others() {
        let dir = unique_temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clipmaster.log"), "MARKER-OLD\n").unwrap();
        std::fs::write(dir.join("clipmaster.2.log"), "MARKER-MID\n").unwrap();
        std::fs::write(dir.join("clipmaster.1.log"), "MARKER-NEW\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "IGNORE-ME").unwrap();

        let tail = collect_log_tail(&dir, 10_000);
        assert!(tail.contains("MARKER-OLD"));
        assert!(tail.contains("MARKER-MID"));
        assert!(tail.contains("MARKER-NEW"));
        assert!(!tail.contains("IGNORE-ME"));

        std::fs::remove_dir_all(&dir).ok();
    }

    fn unique_temp_dir() -> PathBuf {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::env::temp_dir().join(format!("clipmaster-diag-test-{}-{}", std::process::id(), n))
    }
}
