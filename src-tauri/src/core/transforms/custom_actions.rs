//! In-process custom transform chains (safe regex + built-in pipelines) and
//! opt-in user-initiated local script actions (stdin -> stdout, CREATE_NO_WINDOW,
//! strict timeout + 2 MiB output cap, never invoked via shell).

use super::decode::try_decode_base64_utf8;
use super::text_format::{clean_pdf_and_web_text, pangu_spacing, strip_blank_lines};
use super::url::{clean_tracking_url, url_decode, url_encode};
use crate::core::redactor::redact_text;
use crate::models::{CustomTransformChain, LocalScriptAction, RedactorRules};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use regex::Regex;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAX_SCRIPT_OUTPUT_BYTES: usize = 2 * 1024 * 1024;

pub fn run_custom_chain(
    input: &str,
    chain: &CustomTransformChain,
    redactor_rules: &RedactorRules,
) -> Result<String, String> {
    let mut cur = input.to_string();
    for step in &chain.steps {
        if step.kind == "regex" {
            let re =
                Regex::new(&step.pattern).map_err(|e| format!("Invalid regex in chain: {e}"))?;
            cur = re.replace_all(&cur, step.replacement.as_str()).into_owned();
        } else if step.kind == "builtin" {
            cur = match step.builtin_id.as_str() {
                "url_clean" => clean_tracking_url(&cur).unwrap_or(cur),
                "redact" => redact_text(&cur, redactor_rules).redacted,
                "pdf_clean" => clean_pdf_and_web_text(&cur),
                "pangu" => pangu_spacing(&cur),
                "trim_lines" => strip_blank_lines(&cur),
                "json_pretty" => {
                    let v: serde_json::Value = serde_json::from_str(cur.trim())
                        .map_err(|e| format!("Invalid JSON: {e}"))?;
                    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
                }
                "json_minify" => {
                    let v: serde_json::Value = serde_json::from_str(cur.trim())
                        .map_err(|e| format!("Invalid JSON: {e}"))?;
                    serde_json::to_string(&v).map_err(|e| e.to_string())?
                }
                "url_encode" => url_encode(&cur),
                "url_decode" => url_decode(&cur).unwrap_or(cur),
                "base64_encode" => STANDARD.encode(cur.as_bytes()),
                "base64_decode" => try_decode_base64_utf8(cur.trim())
                    .ok_or_else(|| "Base64 decode failed".to_string())?,
                "path_posix" => cur.trim().replace('\\', "/"),
                "path_quote" => format!("\"{}\"", cur.trim().trim_matches('"')),
                other => return Err(format!("Unsupported chain step: {other}")),
            };
        }
    }
    Ok(cur)
}

fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = child.id().to_string();
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Execute a user-configured local script directly (`Command::new` without any
/// shell wrapper), piping `input` on stdin and capturing up to 2 MiB of stdout
/// within `script.timeout_ms`.
pub fn run_local_script(script: &LocalScriptAction, input: &str) -> Result<String, String> {
    let mut cmd = Command::new(&script.command);
    cmd.args(&script.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {e}", script.command))?;

    if let Some(mut stdin) = child.stdin.take() {
        let data = input.as_bytes().to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture script stdout".to_string())?;
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut limited = stdout.take((MAX_SCRIPT_OUTPUT_BYTES + 1) as u64);
        let _ = limited.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });

    let deadline =
        Instant::now() + Duration::from_millis(script.timeout_ms.clamp(500, 15_000) as u64);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_process_tree(&mut child);
                    return Err(format!("Script '{}' timed out", script.name));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                kill_process_tree(&mut child);
                return Err(format!("Failed waiting for '{}': {e}", script.name));
            }
        }
    };

    let bytes = rx
        .recv_timeout(Duration::from_millis(500))
        .map_err(|_| format!("Script '{}' stdout did not close in time", script.name))?;
    if bytes.len() > MAX_SCRIPT_OUTPUT_BYTES {
        return Err(format!(
            "Script '{}' exceeded 2 MiB output limit",
            script.name
        ));
    }
    if !status.success() {
        return Err(format!(
            "Script '{}' exited with status {status}",
            script.name
        ));
    }
    String::from_utf8(bytes).map_err(|e| format!("Script output is not valid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CustomTransformStep;

    #[test]
    fn runs_multi_step_custom_chain_in_process() {
        let chain = CustomTransformChain {
            id: "c1".to_string(),
            name: "Strip prefix & clean URL".to_string(),
            enabled: true,
            steps: vec![
                CustomTransformStep {
                    kind: "regex".to_string(),
                    pattern: "^LINK:\\s*".to_string(),
                    replacement: String::new(),
                    builtin_id: String::new(),
                },
                CustomTransformStep {
                    kind: "builtin".to_string(),
                    pattern: String::new(),
                    replacement: String::new(),
                    builtin_id: "url_clean".to_string(),
                },
            ],
        };
        let out = run_custom_chain(
            "LINK: https://example.com/?id=9&utm_source=ads",
            &chain,
            &RedactorRules::default(),
        )
        .unwrap();
        assert_eq!(out, "https://example.com/?id=9");
    }
}
