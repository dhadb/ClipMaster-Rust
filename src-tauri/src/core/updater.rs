//! GitHub Releases based update checking, downloading and checksum verification.
//!
//! Design notes:
//! - Everything here is blocking; callers run it on a worker thread
//!   (`tauri::async_runtime::spawn_blocking` or a dedicated thread) so the UI
//!   and the clipboard hot path never block on the network.
//! - Only the latest non-prerelease release from the public GitHub API is used.
//! - Downloads stream to disk while hashing, and the resulting SHA-256 is
//!   compared against the release's `checksums.sha256` asset. The installer is
//!   never executed here — launching it is a separate, user-initiated command.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const REPO: &str = "dhadb/ClipMaster-Rust";
pub const LATEST_URL: &str = "https://api.github.com/repos/dhadb/ClipMaster-Rust/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub published_at: Option<String>,
    pub notes_zh: Option<String>,
    pub notes_en: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub asset_url: Option<String>,
    pub checksums_url: Option<String>,
    pub html_url: Option<String>,
    #[serde(default)]
    pub is_portable_asset: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    /// downloading | verifying | ready | error
    pub phase: String,
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub verified: bool,
    pub asset_name: String,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .user_agent("ClipMaster-Rust-Updater/1.0 (+https://github.com/dhadb/ClipMaster-Rust)")
        // Return non-2xx responses as `Ok` so we can read the GitHub API error
        // body (rate-limit messages) instead of only seeing the status code.
        .http_status_as_error(false)
        .build()
        .into()
}

fn map_ureq_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        other => format!("network error: {other}"),
    }
}

/// Parse a leading `major.minor.patch` triple, ignoring a leading `v` and any
/// pre-release / build metadata suffix.
pub fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn percent(downloaded: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    }
}

/// Split a release body into (中文, English) notes by `## ...` headings.
/// Falls back to returning the whole body for both when no language headings
/// are present.
fn split_notes(body: &str) -> (Option<String>, Option<String>) {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut heading: Option<String> = None;
    let mut buffer = String::new();
    for line in body.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            if let Some(prev) = heading.take() {
                sections.push((prev, buffer.trim().to_string()));
            }
            buffer.clear();
            heading = Some(h.trim().to_string());
        } else if heading.is_some() {
            buffer.push_str(line);
            buffer.push('\n');
        }
    }
    if let Some(prev) = heading.take() {
        sections.push((prev, buffer.trim().to_string()));
    }

    let mut zh: Option<String> = None;
    let mut en: Option<String> = None;
    for (h, text) in sections {
        let hl = h.to_lowercase();
        let is_zh = hl.contains("中文") || hl.contains("chinese");
        let is_en = hl.contains("english") || hl.contains("英文");
        if zh.is_none() && is_zh && !text.is_empty() {
            zh = Some(text);
        } else if en.is_none() && is_en && !text.is_empty() {
            en = Some(text);
        }
    }

    if zh.is_none() && en.is_none() {
        let whole = body.trim().to_string();
        return (Some(whole.clone()), Some(whole));
    }
    (zh, en)
}

/// Find the expected SHA-256 for `asset` inside a `checksums.sha256` file.
/// Accepts the common `hash  name` and `hash *name` forms.
pub fn expected_hash(text: &str, asset: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let hash = match parts.next() {
            Some(h) => h,
            None => continue,
        };
        let name = match parts.next() {
            Some(n) => n.trim().trim_start_matches('*').trim(),
            None => continue,
        };
        if name.eq_ignore_ascii_case(asset) {
            return Some(hash.to_lowercase());
        }
    }
    None
}

fn current_arch_tag() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

fn asset_matches_arch(name_lower: &str, arch_tag: &str) -> bool {
    name_lower.contains(arch_tag)
}

fn pick_setup_asset_for_arch<'a>(
    assets: &'a [serde_json::Value],
    arch_tag: &str,
) -> Option<&'a serde_json::Value> {
    assets
        .iter()
        .find(|a| {
            let name = a["name"].as_str().unwrap_or("").to_lowercase();
            name.ends_with(".exe") && name.contains("setup") && asset_matches_arch(&name, arch_tag)
        })
        .or_else(|| {
            if arch_tag == "x64" {
                assets.iter().find(|a| {
                    let name = a["name"].as_str().unwrap_or("").to_lowercase();
                    name.ends_with(".exe") && name.contains("setup") && !name.contains("arm64")
                })
            } else {
                None
            }
        })
}

fn pick_portable_asset_for_arch<'a>(
    assets: &'a [serde_json::Value],
    arch_tag: &str,
) -> Option<&'a serde_json::Value> {
    assets
        .iter()
        .find(|a| {
            let name = a["name"].as_str().unwrap_or("").to_lowercase();
            name.ends_with(".exe")
                && name.contains("portable")
                && asset_matches_arch(&name, arch_tag)
        })
        .or_else(|| {
            if arch_tag == "x64" {
                assets.iter().find(|a| {
                    let name = a["name"].as_str().unwrap_or("").to_lowercase();
                    name.ends_with(".exe") && name.contains("portable") && !name.contains("arm64")
                })
            } else {
                None
            }
        })
}

fn pick_setup_asset(assets: &[serde_json::Value]) -> Option<&serde_json::Value> {
    pick_setup_asset_for_arch(assets, current_arch_tag())
}

fn pick_portable_asset(assets: &[serde_json::Value]) -> Option<&serde_json::Value> {
    pick_portable_asset_for_arch(assets, current_arch_tag())
}

fn pick_checksums_asset(assets: &[serde_json::Value]) -> Option<&serde_json::Value> {
    assets.iter().find(|a| {
        a["name"]
            .as_str()
            .map(|n| n.eq_ignore_ascii_case("checksums.sha256"))
            .unwrap_or(false)
    })
}

/// Build an `UpdateInfo` from a GitHub "latest release" JSON payload.
pub fn parse_release(
    json: &serde_json::Value,
    current_version: &str,
    is_portable: bool,
) -> UpdateInfo {
    let tag = json["tag_name"].as_str().unwrap_or("");
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    let body = json["body"].as_str().unwrap_or("");
    let (notes_zh, notes_en) = split_notes(body);
    let assets = json["assets"].as_array().cloned().unwrap_or_default();

    let (chosen, is_portable_asset) = if is_portable {
        if let Some(p) = pick_portable_asset(&assets) {
            (Some(p), true)
        } else {
            (pick_setup_asset(&assets), false)
        }
    } else {
        (pick_setup_asset(&assets), false)
    };
    let checksums = pick_checksums_asset(&assets);

    let latest_opt = if latest.is_empty() {
        None
    } else {
        Some(latest.clone())
    };

    UpdateInfo {
        available: latest_opt
            .as_deref()
            .map(|l| is_newer(l, current_version))
            .unwrap_or(false),
        current_version: current_version.to_string(),
        latest_version: latest_opt,
        published_at: json["published_at"].as_str().map(|s| s.to_string()),
        notes_zh,
        notes_en,
        asset_name: chosen.and_then(|a| a["name"].as_str().map(|s| s.to_string())),
        asset_size: chosen.and_then(|a| a["size"].as_u64()),
        asset_url: chosen.and_then(|a| a["browser_download_url"].as_str().map(|s| s.to_string())),
        checksums_url: checksums
            .and_then(|a| a["browser_download_url"].as_str().map(|s| s.to_string())),
        html_url: json["html_url"].as_str().map(|s| s.to_string()),
        is_portable_asset,
    }
}

fn fetch_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut resp = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(map_ureq_err)?;
    let status = resp.status().as_u16();
    if status == 200 {
        return resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("failed to read response: {e}"));
    }
    // Read the error body so a GitHub API rate-limit message can be surfaced.
    let body = resp.body_mut().read_to_string().unwrap_or_default();
    let limited = body.to_lowercase().contains("rate limit");
    if (status == 403 || status == 429) && limited {
        Err(format!("GitHub API rate limit exceeded (HTTP {status})"))
    } else {
        Err(format!("HTTP {status}"))
    }
}

pub const ATOM_URL: &str = "https://github.com/dhadb/ClipMaster-Rust/releases.atom";

fn unescape_html(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Convert a GitHub release body HTML fragment into plain text where headings
/// become `## ...` lines so `split_notes` can find the language sections.
fn html_to_text(html: &str) -> String {
    let mut text = html.to_string();
    if let Ok(re) = regex::Regex::new(r"(?is)<h[1-6][^>]*>(.*?)</h[1-6]>") {
        text = re.replace_all(&text, "\n\n## $1\n\n").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)<br\s*/?>") {
        text = re.replace_all(&text, "\n").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)<li[^>]*>") {
        text = re.replace_all(&text, "\n- ").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?is)</(p|li|ul|ol|div|pre|tr)>") {
        text = re.replace_all(&text, "\n").to_string();
    }
    if let Ok(re) = regex::Regex::new(r"(?s)<[^>]+>") {
        text = re.replace_all(&text, "").to_string();
    }
    let mut out = String::new();
    let mut blank_run = 0;
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
            out.push('\n');
        } else {
            blank_run = 0;
            out.push_str(trimmed.trim_start());
            out.push('\n');
        }
    }
    out.trim().to_string()
}

fn atom_first_capture(re: &str, text: &str) -> Option<String> {
    let re = regex::Regex::new(re).ok()?;
    re.captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

/// Fallback for when the GitHub REST API is rate-limited/unavailable: parse the
/// public releases Atom feed and construct the conventional asset URLs.
fn parse_atom(atom: &str, current_version: &str, is_portable: bool) -> Result<UpdateInfo, String> {
    let entry = atom
        .split("<entry>")
        .nth(1)
        .ok_or("atom feed has no entry")?
        .split("</entry>")
        .next()
        .unwrap_or("");

    let id = atom_first_capture(r"(?s)<id>(.*?)</id>", entry).ok_or("atom entry missing id")?;
    let tag = id.rsplit('/').next().unwrap_or("").trim().to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if tag.is_empty() || version.is_empty() {
        return Err("atom entry has no version".to_string());
    }
    // Never offer a pre-release as an update.
    let is_prerelease = version.contains('-');

    let updated = atom_first_capture(r"(?s)<updated>(.*?)</updated>", entry);
    let html_url = atom_first_capture(r#"<link[^>]*rel="alternate"[^>]*href="([^"]+)""#, entry)
        .or_else(|| atom_first_capture(r#"<link[^>]*href="([^"]+)"[^>]*rel="alternate""#, entry));
    let raw_content =
        atom_first_capture(r"(?s)<content[^>]*>(.*?)</content>", entry).unwrap_or_default();
    let text = html_to_text(&unescape_html(&raw_content));
    let (notes_zh, notes_en) = split_notes(&text);

    let asset_name = if is_portable {
        format!("ClipMaster_{version}_x64-portable.exe")
    } else {
        format!("ClipMaster_{version}_x64-setup.exe")
    };
    // Use the real tag (which may or may not carry a leading `v`) in the URL.
    let base = format!("https://github.com/{REPO}/releases/download/{tag}/");

    Ok(UpdateInfo {
        available: !is_prerelease && is_newer(&version, current_version),
        current_version: current_version.to_string(),
        latest_version: Some(version),
        published_at: updated,
        notes_zh,
        notes_en,
        asset_name: Some(asset_name.clone()),
        asset_size: None,
        asset_url: Some(format!("{base}{asset_name}")),
        checksums_url: Some(format!("{base}checksums.sha256")),
        html_url,
        is_portable_asset: is_portable,
    })
}

/// Fetch and parse the latest GitHub release for the current version.
/// Uses the REST API first; if it is rate-limited or unreachable, falls back to
/// the public releases Atom feed so the check still works.
pub fn fetch_latest(current_version: &str, is_portable: bool) -> Result<UpdateInfo, String> {
    let agent = agent();
    let api_result = fetch_text(&agent, LATEST_URL)
        .and_then(|body| {
            serde_json::from_str::<serde_json::Value>(&body)
                .map_err(|e| format!("invalid release JSON: {e}"))
        })
        .map(|json| parse_release(&json, current_version, is_portable));

    match api_result {
        Ok(info) => Ok(info),
        Err(api_err) => {
            match fetch_text(&agent, ATOM_URL)
                .and_then(|body| parse_atom(&body, current_version, is_portable))
            {
                Ok(info) => Ok(info),
                Err(atom_err) => Err(format!("{api_err}; atom fallback failed: {atom_err}")),
            }
        }
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "update-installer.exe".to_string()
    } else {
        cleaned
    }
}

/// Stream the installer to `dir`, reporting progress, then verify its SHA-256
/// against the release's `checksums.sha256`. On mismatch the file is deleted.
pub fn run_download<F>(
    info: &UpdateInfo,
    dir: &Path,
    mut on_progress: F,
) -> Result<DownloadResult, String>
where
    F: FnMut(&DownloadProgress),
{
    if !info.available {
        return Err("no update available".to_string());
    }
    let url = info
        .asset_url
        .clone()
        .ok_or("release has no installer asset")?;
    let asset_name = info
        .asset_name
        .clone()
        .ok_or("release has no installer name")?;

    // Only trust asset URLs from this repository's own release downloads.
    const GH_RELEASES: &str = "https://github.com/dhadb/ClipMaster-Rust/releases/download/";
    if !url.starts_with(GH_RELEASES) {
        return Err("refusing to download from an untrusted URL".to_string());
    }

    fs::create_dir_all(dir).map_err(|e| format!("failed to create updates dir: {e}"))?;
    let path = dir.join(sanitize_filename(&asset_name));
    if path.exists() {
        let _ = fs::remove_file(&path);
    }

    let agent = agent();
    let resp = agent.get(url.as_str()).call().map_err(map_ureq_err)?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .or(info.asset_size)
        .unwrap_or(0);

    let mut reader = resp.into_body().into_reader();
    let mut file = File::create(&path).map_err(|e| format!("failed to create file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();

    loop {
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                let _ = fs::remove_file(&path);
                return Err(format!("download read error: {e}"));
            }
        };
        if n == 0 {
            break;
        }
        if let Err(e) = file.write_all(&buf[..n]) {
            let _ = fs::remove_file(&path);
            return Err(format!("download write error: {e}"));
        }
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = Instant::now();
            on_progress(&DownloadProgress {
                phase: "downloading".to_string(),
                downloaded,
                total,
                percent: percent(downloaded, total),
                message: None,
            });
        }
    }
    if let Err(e) = file.flush() {
        // A failed flush can leave the on-disk installer truncated even though the
        // in-memory digest verified; surface it so the corruption is diagnosable.
        log::error!("update download: failed to flush installer to disk: {e}");
    }
    drop(file);

    let digest = format!("{:x}", hasher.finalize());
    on_progress(&DownloadProgress {
        phase: "verifying".to_string(),
        downloaded,
        total,
        percent: percent(downloaded, total),
        message: None,
    });

    // Verification is mandatory: every release ships checksums.sha256.
    let checksums_url = match info.checksums_url.clone() {
        Some(u) => u,
        None => {
            let _ = fs::remove_file(&path);
            return Err("release has no checksums.sha256 asset".to_string());
        }
    };
    if !checksums_url.starts_with(GH_RELEASES) {
        let _ = fs::remove_file(&path);
        return Err("refusing to fetch checksums from an untrusted URL".to_string());
    }
    let text = match fetch_text(&agent, &checksums_url) {
        Ok(t) => t,
        Err(e) => {
            let _ = fs::remove_file(&path);
            return Err(format!("failed to fetch checksums: {e}"));
        }
    };
    let expected = match expected_hash(&text, &asset_name) {
        Some(h) => h,
        None => {
            let _ = fs::remove_file(&path);
            return Err("checksums.sha256 has no entry for the installer".to_string());
        }
    };
    if !expected.eq_ignore_ascii_case(&digest) {
        let _ = fs::remove_file(&path);
        let msg = format!("checksum mismatch (expected {expected}, got {digest})");
        on_progress(&DownloadProgress {
            phase: "error".to_string(),
            downloaded,
            total,
            percent: percent(downloaded, total),
            message: Some(msg.clone()),
        });
        return Err(msg);
    }
    let verified = true;

    on_progress(&DownloadProgress {
        phase: "ready".to_string(),
        downloaded,
        total,
        percent: 100.0,
        message: None,
    });

    Ok(DownloadResult {
        path: path.to_string_lossy().into_owned(),
        sha256: digest,
        size: downloaded,
        verified,
        asset_name,
    })
}

/// Remove any leftover `<current_exe>.old` binary from a prior portable self-update.
pub fn cleanup_stale_portable_old_exe() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = exe.with_extension(format!(
        "{}.old",
        exe.extension().and_then(|e| e.to_str()).unwrap_or("exe")
    ));
    if old.exists() {
        let _ = fs::remove_file(old);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct PortableUpdateArgs {
    parent_pid: u32,
    target_exe: std::path::PathBuf,
    relaunch_portable: bool,
}

fn parse_portable_update_args(args: &[String]) -> Option<PortableUpdateArgs> {
    let idx = args.iter().position(|a| a == "--apply-portable-update")?;
    let pid_str = args.get(idx + 1)?;
    let target_str = args.get(idx + 2)?;
    let parent_pid = pid_str.parse::<u32>().ok()?;
    let target_exe = std::path::PathBuf::from(target_str);
    if !target_str.to_lowercase().ends_with(".exe") {
        return None;
    }
    let relaunch_portable = args.iter().any(|a| a == "--relaunch-portable");
    Some(PortableUpdateArgs {
        parent_pid,
        target_exe,
        relaunch_portable,
    })
}

fn old_backup_path(target_exe: &Path) -> std::path::PathBuf {
    target_exe.with_extension(format!(
        "{}.old",
        target_exe
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("exe")
    ))
}

/// Atomically swap `target_exe` with `staged_exe` by renaming the running/old
/// binary to `.old`, copying the staged binary into place, and rolling back if
/// the copy fails.
pub fn apply_portable_binary_swap(staged_exe: &Path, target_exe: &Path) -> Result<(), String> {
    let old_exe = old_backup_path(target_exe);
    let mut last_err = String::new();
    for attempt in 0..10 {
        if old_exe.exists() {
            let _ = fs::remove_file(&old_exe);
        }
        let renamed = if target_exe.exists() {
            match fs::rename(target_exe, &old_exe) {
                Ok(()) => true,
                Err(e) => {
                    last_err = format!("rename old exe failed: {e}");
                    if attempt < 9 {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    continue;
                }
            }
        } else {
            false
        };
        match fs::copy(staged_exe, target_exe) {
            Ok(_) => return Ok(()),
            Err(e) => {
                last_err = format!("copy new exe failed: {e}");
                if renamed && old_exe.exists() {
                    let _ = fs::rename(&old_exe, target_exe);
                }
                if attempt < 9 {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
    Err(last_err)
}

#[cfg(windows)]
fn wait_for_parent_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(handle, 20_000);
            let _ = CloseHandle(handle);
        } else {
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

#[cfg(not(windows))]
fn wait_for_parent_exit(_pid: u32) {
    std::thread::sleep(Duration::from_millis(200));
}

/// Invoked at the very top of `main()` before Tauri single-instance init.
/// When launched as `--apply-portable-update <pid> <target_exe> [--relaunch-portable]`,
/// waits for the old portable process to exit, swaps the binary in place, and
/// relaunches the updated portable executable.
pub fn maybe_run_portable_updater_from_args() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some(parsed) = parse_portable_update_args(&args) else {
        return false;
    };
    let Ok(self_exe) = std::env::current_exe() else {
        return true;
    };
    if let (Ok(a), Ok(b)) = (self_exe.canonicalize(), parsed.target_exe.canonicalize()) {
        if a == b {
            return true;
        }
    }
    wait_for_parent_exit(parsed.parent_pid);
    if apply_portable_binary_swap(&self_exe, &parsed.target_exe).is_ok() {
        let mut cmd = std::process::Command::new(&parsed.target_exe);
        if parsed.relaunch_portable {
            cmd.arg("--portable");
        }
        let _ = cmd.spawn();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering() {
        assert!(is_newer("2.1.0", "2.0.0"));
        assert!(is_newer("v2.10.0", "2.9.9"));
        assert!(!is_newer("2.0.0", "2.0.0"));
        assert!(!is_newer("1.9.9", "2.0.0"));
        assert!(is_newer("2.0.1-beta.1", "2.0.0"));
        assert_eq!(parse_version("v2.10.3"), Some((2, 10, 3)));
        assert_eq!(parse_version("bad"), None);
    }

    #[test]
    fn split_notes_bilingual() {
        let body = "# ClipMaster 2.1.0\n\n## 中文\n\n性能优化。\n\n## English\n\nPerformance.\n";
        let (zh, en) = split_notes(body);
        assert!(zh.unwrap().contains("性能优化"));
        assert!(en.unwrap().contains("Performance"));
    }

    #[test]
    fn split_notes_fallback() {
        let (zh, en) = split_notes("plain notes");
        assert_eq!(zh.as_deref(), Some("plain notes"));
        assert_eq!(en.as_deref(), Some("plain notes"));
    }

    #[test]
    fn checksum_parsing() {
        let text = "8c51dfb69aaaca3654b87ce6a9a03cffeb26231997a44c149c038db4bc7ebd74 *ClipMaster_2.1.0_x64-setup.exe\nabc  other.exe\n";
        assert_eq!(
            expected_hash(text, "ClipMaster_2.1.0_x64-setup.exe").as_deref(),
            Some("8c51dfb69aaaca3654b87ce6a9a03cffeb26231997a44c149c038db4bc7ebd74")
        );
        assert_eq!(expected_hash(text, "missing.exe"), None);
    }

    #[test]
    fn parse_release_fixture() {
        let json: serde_json::Value = serde_json::from_str(
            r##"{
                "tag_name": "v2.1.0",
                "published_at": "2026-12-24T10:40:00Z",
                "html_url": "https://github.com/dhadb/ClipMaster-Rust/releases/tag/v2.1.0",
                "body": "# ClipMaster Rust 2.1.0\n\n## 中文\n\n性能优化。\n\n## English\n\nPerformance.\n",
                "assets": [
                    {"name":"ClipMaster_2.1.0_x64-setup.exe","size":3159127,"browser_download_url":"https://github.com/x/setup.exe"},
                    {"name":"ClipMaster_2.1.0_x64-portable.exe","size":2800000,"browser_download_url":"https://github.com/x/portable.exe"},
                    {"name":"checksums.sha256","size":197,"browser_download_url":"https://github.com/x/checksums.sha256"}
                ]
            }"##,
        )
        .unwrap();
        let info = parse_release(&json, "2.0.0", false);
        assert!(info.available);
        assert!(!info.is_portable_asset);
        assert_eq!(info.latest_version.as_deref(), Some("2.1.0"));
        assert_eq!(
            info.asset_name.as_deref(),
            Some("ClipMaster_2.1.0_x64-setup.exe")
        );

        let multi_assets: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
                {"name":"ClipMaster_2.4.0_arm64-setup.exe","size":3000000},
                {"name":"ClipMaster_2.4.0_x64-setup.exe","size":3100000},
                {"name":"ClipMaster_2.4.0_arm64-portable.exe","size":2500000},
                {"name":"ClipMaster_2.4.0_x64-portable.exe","size":2600000}
            ]"#,
        )
        .unwrap();
        assert_eq!(
            pick_setup_asset_for_arch(&multi_assets, "arm64").and_then(|v| v["name"].as_str()),
            Some("ClipMaster_2.4.0_arm64-setup.exe")
        );
        assert_eq!(
            pick_setup_asset_for_arch(&multi_assets, "x64").and_then(|v| v["name"].as_str()),
            Some("ClipMaster_2.4.0_x64-setup.exe")
        );
        assert_eq!(
            pick_portable_asset_for_arch(&multi_assets, "arm64").and_then(|v| v["name"].as_str()),
            Some("ClipMaster_2.4.0_arm64-portable.exe")
        );
        assert_eq!(info.asset_size, Some(3159127));
        assert!(info.checksums_url.is_some());
        assert!(info.notes_zh.as_deref().unwrap().contains("性能优化"));
        assert!(info.notes_en.as_deref().unwrap().contains("Performance"));

        let portable = parse_release(&json, "2.0.0", true);
        assert!(portable.is_portable_asset);
        assert_eq!(
            portable.asset_name.as_deref(),
            Some("ClipMaster_2.1.0_x64-portable.exe")
        );
        assert_eq!(portable.asset_size, Some(2800000));

        // Same version → not available
        let same = parse_release(&json, "2.1.0", false);
        assert!(!same.available);
    }

    #[test]
    fn parse_atom_fixture() {
        let atom = r#"<feed><entry><id>tag:github.com,2008:Repository/1/v2.1.0</id><updated>2026-12-24T02:41:57Z</updated><link rel="alternate" type="text/html" href="https://github.com/dhadb/ClipMaster-Rust/releases/tag/v2.1.0"/><title>ClipMaster Rust v2.1.0</title><content type="html">&lt;h2&gt;中文&lt;/h2&gt;&lt;p&gt;性能优化。&lt;/p&gt;&lt;h2&gt;English&lt;/h2&gt;&lt;p&gt;Performance.&lt;/p&gt;</content></entry></feed>"#;
        let info = parse_atom(atom, "2.0.0", false).expect("parse atom");
        assert!(info.available);
        assert!(!info.is_portable_asset);
        assert_eq!(info.latest_version.as_deref(), Some("2.1.0"));
        assert_eq!(
            info.asset_name.as_deref(),
            Some("ClipMaster_2.1.0_x64-setup.exe")
        );

        let multi_assets: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
                {"name":"ClipMaster_2.4.0_arm64-setup.exe","size":3000000},
                {"name":"ClipMaster_2.4.0_x64-setup.exe","size":3100000},
                {"name":"ClipMaster_2.4.0_arm64-portable.exe","size":2500000},
                {"name":"ClipMaster_2.4.0_x64-portable.exe","size":2600000}
            ]"#,
        )
        .unwrap();
        assert_eq!(
            pick_setup_asset_for_arch(&multi_assets, "arm64").and_then(|v| v["name"].as_str()),
            Some("ClipMaster_2.4.0_arm64-setup.exe")
        );
        assert_eq!(
            pick_setup_asset_for_arch(&multi_assets, "x64").and_then(|v| v["name"].as_str()),
            Some("ClipMaster_2.4.0_x64-setup.exe")
        );
        assert_eq!(
            pick_portable_asset_for_arch(&multi_assets, "arm64").and_then(|v| v["name"].as_str()),
            Some("ClipMaster_2.4.0_arm64-portable.exe")
        );
        assert!(info
            .asset_url
            .as_deref()
            .unwrap()
            .contains("/releases/download/v2.1.0/"));
        assert!(info
            .checksums_url
            .as_deref()
            .unwrap()
            .ends_with("checksums.sha256"));
        assert!(info.notes_zh.as_deref().unwrap().contains("性能优化"));
        assert!(info.notes_en.as_deref().unwrap().contains("Performance"));

        let portable_atom = parse_atom(atom, "2.0.0", true).expect("parse portable atom");
        assert!(portable_atom.is_portable_asset);
        assert_eq!(
            portable_atom.asset_name.as_deref(),
            Some("ClipMaster_2.1.0_x64-portable.exe")
        );
    }

    fn sample_update() -> UpdateInfo {
        UpdateInfo {
            available: true,
            current_version: "1.0.0".to_string(),
            latest_version: Some("2.0.0".to_string()),
            published_at: None,
            notes_zh: None,
            notes_en: None,
            asset_name: Some("ClipMaster_2.0.0_x64-setup.exe".to_string()),
            asset_size: None,
            asset_url: Some(
                "https://github.com/dhadb/ClipMaster-Rust/releases/download/v2.0.0/ClipMaster_2.0.0_x64-setup.exe"
                    .to_string(),
            ),
            checksums_url: Some(
                "https://github.com/dhadb/ClipMaster-Rust/releases/download/v2.0.0/checksums.sha256"
                    .to_string(),
            ),
            html_url: None,
            is_portable_asset: false,
        }
    }

    // Graceful error paths that must return an Err (never panic) and never touch
    // the network, so they are safe to run in CI without a real connection.
    #[test]
    fn run_download_rejects_when_no_update() {
        let mut info = sample_update();
        info.available = false;
        let dir = std::env::temp_dir().join("cm-dl-noupdate-test");
        let err = run_download(&info, &dir, |_| {}).unwrap_err();
        assert!(err.contains("no update available"));
    }

    #[test]
    fn run_download_rejects_untrusted_url_without_network() {
        let mut info = sample_update();
        info.asset_url = Some("https://evil.example.com/payload.exe".to_string());
        let dir = std::env::temp_dir().join("cm-dl-untrusted-test");
        let err = run_download(&info, &dir, |_| {}).unwrap_err();
        assert!(err.contains("untrusted URL"));
    }

    #[test]
    fn parses_portable_update_args_and_swaps_binary() {
        let args = vec![
            "new.exe".to_string(),
            "--apply-portable-update".to_string(),
            "4242".to_string(),
            r"D:\Portable\ClipMaster.exe".to_string(),
            "--relaunch-portable".to_string(),
        ];
        let parsed = parse_portable_update_args(&args).expect("parse portable args");
        assert_eq!(parsed.parent_pid, 4242);
        assert!(parsed.relaunch_portable);
        assert!(parse_portable_update_args(&["app.exe".to_string()]).is_none());

        let dir = std::env::temp_dir().join(format!("cm-portable-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let staged = dir.join("staged.exe");
        let target = dir.join("ClipMaster.exe");
        fs::write(&staged, b"new-binary-v2.3").unwrap();
        fs::write(&target, b"old-binary-v2.2").unwrap();
        apply_portable_binary_swap(&staged, &target).expect("swap binary");
        assert_eq!(fs::read(&target).unwrap(), b"new-binary-v2.3");
        assert_eq!(
            fs::read(old_backup_path(&target)).unwrap(),
            b"old-binary-v2.2"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    // Live network tests (run manually with `-- --ignored`).
    #[test]
    #[ignore]
    fn live_fetch_latest() {
        let info = fetch_latest("0.0.1", false).expect("fetch latest release");
        assert!(info.available);
        assert!(info.latest_version.is_some());
        assert!(info.asset_url.is_some(), "setup asset url missing");
        assert!(info.checksums_url.is_some(), "checksums asset url missing");
    }

    #[test]
    #[ignore]
    fn live_download_and_verify() {
        let info = fetch_latest("0.0.1", false).expect("fetch latest release");
        let dir = std::env::temp_dir().join("clipmaster-update-live-test");
        let result = run_download(&info, &dir, |_| {}).expect("download installer");
        assert!(
            result.verified,
            "checksum should verify against checksums.sha256"
        );
        assert!(Path::new(&result.path).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
