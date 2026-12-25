use crate::core::image_pipeline::ImagePipeline;
use crate::core::redactor::redact_text_localized;
use crate::core::state::AppState;
use crate::models::{
    is_english_language, AppLockStatus, ClipboardClearStatus, ClipboardItem, DataSecurityStatus,
    HotkeyStatus, PrivacyState, Settings, StorageHealth,
};
use crate::win32::foreground::ForegroundTarget;
use crate::{
    apply_window_mode_at, apply_window_vibrancy, compute_quick_position_for_window, refresh_tray,
    register_app_hotkeys,
};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartExt;

#[tauri::command]
pub fn get_settings(state: State<'_, Arc<AppState>>) -> Settings {
    state.get_settings()
}

#[tauri::command]
pub fn get_privacy_state(state: State<'_, Arc<AppState>>) -> PrivacyState {
    state.get_privacy_state()
}

#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub fn get_data_security_status(state: State<'_, Arc<AppState>>) -> DataSecurityStatus {
    state.get_data_security_status()
}

#[tauri::command]
pub fn get_storage_health(state: State<'_, Arc<AppState>>) -> StorageHealth {
    state.get_storage_health()
}

#[tauri::command]
pub fn get_hotkey_status(state: State<'_, Arc<AppState>>) -> HotkeyStatus {
    state.hotkey_status.read().clone()
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    patch: serde_json::Value,
) -> Result<Settings, String> {
    let old = state.get_settings();
    let (next, retention_changed) = state.update_settings(patch)?;
    state.bump_config_sync_if_changed(&old, &next);

    if old.hotkey != next.hotkey
        || old.search_hotkey != next.search_hotkey
        || old.clear_hotkey != next.clear_hotkey
        || old.redact_hotkey != next.redact_hotkey
        || old.plain_paste_hotkey != next.plain_paste_hotkey
        || old.pause_toggle_hotkey != next.pause_toggle_hotkey
        || old.capture_ocr_hotkey != next.capture_ocr_hotkey
    {
        let status = register_app_hotkeys(&app, &next);
        *state.hotkey_status.write() = status.clone();
        let _ = app.emit("hotkey-status-changed", &status);
    }

    if old.ocr_language != next.ocr_language {
        if let Some(worker) = state.ocr_worker.read().as_ref() {
            worker.set_language(&next.ocr_language);
        }
    }

    if old.text_expander_enabled != next.text_expander_enabled {
        crate::core::text_expander::set_text_expander_enabled(
            next.text_expander_enabled,
            state.inner().clone(),
            app.clone(),
        );
    }

    if old.auto_start != next.auto_start {
        let autolaunch = app.autolaunch();
        if next.auto_start {
            let _ = autolaunch.enable();
        } else {
            let _ = autolaunch.disable();
        }
    }

    if old.vibrancy_enabled != next.vibrancy_enabled || old.theme != next.theme {
        if let Some(win) = app.get_webview_window("main") {
            apply_window_vibrancy(&win, next.vibrancy_enabled, &next.theme);
        }
    }

    if (old.window_width != next.window_width || old.window_height != next.window_height)
        && *state.view_mode.read() == "quick"
    {
        let pos = app
            .get_webview_window("main")
            .and_then(|win| compute_quick_position_for_window(&win, &state));
        apply_window_mode_at(&app, &state, "quick", pos);
    }

    if old.language != next.language {
        refresh_tray(&app, &next.language);
    }

    let _ = app.emit("settings-updated", &next);
    if retention_changed {
        let delta = crate::models::HistoryDelta::reset(&state.get_public_history());
        let _ = app.emit("history-delta", &delta);
    }
    Ok(next)
}

#[tauri::command]
pub fn apply_hotkey_preset(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    preset: String,
) -> Result<(Settings, HotkeyStatus), String> {
    let patch = if preset == "standard" {
        serde_json::json!({
            "hotkey": "CommandOrControl+Shift+V",
            "searchHotkey": "CommandOrControl+Shift+F",
            "clearHotkey": "CommandOrControl+Shift+Delete"
        })
    } else {
        serde_json::json!({
            "hotkey": "Alt+Shift+V",
            "searchHotkey": "Alt+Shift+F",
            "clearHotkey": "Alt+Shift+Delete"
        })
    };
    let (next, _) = state.update_settings(patch)?;
    let status = register_app_hotkeys(&app, &next);
    *state.hotkey_status.write() = status.clone();
    let _ = app.emit("settings-updated", &next);
    let _ = app.emit("hotkey-status-changed", &status);
    Ok((next, status))
}

#[tauri::command]
pub fn pause_monitoring(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mode: String,
    minutes: Option<i64>,
) -> PrivacyState {
    if state.is_full_app_locked() {
        return state.get_privacy_state();
    }
    let ps = state.pause_monitoring(&mode, minutes);
    let _ = app.emit("privacy-updated", &ps);
    ps
}

#[tauri::command]
pub fn resume_monitoring(app: AppHandle, state: State<'_, Arc<AppState>>) -> PrivacyState {
    if state.is_full_app_locked() {
        return state.get_privacy_state();
    }
    let ps = state.resume_monitoring();
    let _ = app.emit("privacy-updated", &ps);
    ps
}

#[tauri::command]
pub fn open_external_url(state: State<'_, Arc<AppState>>, url: String) -> bool {
    if state.is_full_app_locked() {
        return false;
    }
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 4096
        || trimmed.chars().any(|c| (c as u32) < 0x20 || c == '\x7f')
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:"))
    {
        return false;
    }
    #[cfg(windows)]
    {
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let ret = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        (ret.0 as isize) > 32
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Pure allowlist check for `show_file_in_folder`. Permits paths recorded in
/// clipboard history, files inside `images_dir`, or existing files inside the
/// app's `updates_dir` (canonicalized to block `..` traversal).
pub fn is_allowed_reveal_path(
    file_path: &str,
    history: &[ClipboardItem],
    images: &ImagePipeline,
    updates_dir: &std::path::Path,
) -> bool {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let candidate = trimmed.to_lowercase();
    if history.iter().any(|item| {
        item.files
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .any(|f| f.trim().to_lowercase() == candidate)
            || item.content.trim().to_lowercase() == candidate
    }) {
        return true;
    }
    if let Some(target) = images.resolve_safe_path(trimmed) {
        if history.iter().any(|item| {
            item.image_path
                .as_deref()
                .and_then(|p| images.resolve_safe_path(p))
                .is_some_and(|p| p == target)
        }) {
            return true;
        }
    }
    if let (Ok(canon_candidate), Ok(canon_updates)) = (
        std::fs::canonicalize(trimmed),
        std::fs::canonicalize(updates_dir),
    ) {
        if canon_candidate.starts_with(&canon_updates) {
            return true;
        }
    }
    false
}

#[tauri::command]
pub fn show_file_in_folder(state: State<'_, Arc<AppState>>, file_path: String) -> bool {
    if state.is_full_app_locked() {
        return false;
    }
    let trimmed = file_path.trim();
    let updates_dir = state.data_dir.join("updates");
    let allowed = if state.is_vault_accessible() {
        let owned = state.get_history();
        is_allowed_reveal_path(trimmed, &owned, &state.images, &updates_dir)
    } else {
        is_allowed_reveal_path(
            trimmed,
            &state.get_public_history(),
            &state.images,
            &updates_dir,
        )
    };
    if !allowed {
        return false;
    }

    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", trimmed))
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn resolve_log_dir(app: &AppHandle, state: &AppState) -> Result<std::path::PathBuf, String> {
    if state.portable_mode {
        Ok(state.data_dir.join("logs"))
    } else {
        app.path()
            .app_log_dir()
            .map_err(|e| format!("无法定位日志目录 / cannot resolve log directory: {e}"))
    }
}

pub(crate) fn apply_restored_settings_effects(app: &AppHandle, settings: &Settings) {
    if let Some(win) = app.get_webview_window("main") {
        apply_window_vibrancy(&win, settings.vibrancy_enabled, &settings.theme);
    }
    refresh_tray(app, &settings.language);
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        if let Some(worker) = state.ocr_worker.read().as_ref() {
            worker.set_language(&settings.ocr_language);
        }
        crate::core::text_expander::set_text_expander_enabled(
            settings.text_expander_enabled,
            state.inner().clone(),
            app.clone(),
        );
    }
}

/// Validate a Rust `regex` pattern from the settings UI so unsupported JS-only
/// syntax (e.g. lookaround, backreferences) or over-length patterns (>240 chars)
/// fail immediately instead of being truncated or dropped silently on save.
#[tauri::command]
pub fn validate_regex(pattern: String) -> Result<bool, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err("Pattern cannot be empty".to_string());
    }
    if trimmed.chars().count() > 240 {
        return Err("Pattern exceeds 240 character limit".to_string());
    }
    regex::Regex::new(trimmed)
        .map(|_| true)
        .map_err(|e| e.to_string())
}

/// Absolute path of the directory where ClipMaster writes its log files. This is
/// the same directory tauri-plugin-log resolves for its `LogDir` / portable `Folder` target.
#[tauri::command]
pub fn get_log_dir(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    resolve_log_dir(&app, &state).map(|p| p.to_string_lossy().into_owned())
}

/// Reveal the log directory in Windows Explorer. The directory is created on
/// demand so the button works even before the first log line is written.
/// (`show_file_in_folder` is intentionally not reused: it is allowlist-scoped to
/// history/image paths and uses `/select,`, whereas here we open a folder.)
#[tauri::command]
pub fn open_log_dir(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let dir = resolve_log_dir(&app, &state)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建日志目录 / cannot create log directory: {e}"))?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map(|_| true)
            .map_err(|e| format!("无法打开日志目录 / failed to open log directory: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err("opening the log directory is only supported on Windows".to_string())
    }
}

/// Write a redacted diagnostics bundle (plain text) to the user's Downloads
/// folder (falling back to Desktop, then the app data dir) and return its path.
///
/// The bundle contains: app version, OS info, encryption/hotkey status, DB
/// stats, a settings snapshot with credential fields removed, and the last
/// ~200 KB of logs. Every section is finally scrubbed with the user's
/// `RedactorRules`, so secrets, emails, phone numbers and home-directory user
/// names never leave the machine verbatim.
#[tauri::command]
pub fn export_diagnostics(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let settings = state.get_settings();
    let rules = settings.redactor_rules.clone();
    let now = chrono::Local::now();

    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().desktop_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("无法定位导出目录 / cannot resolve export directory: {e}"))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建导出目录 / cannot create export directory: {e}"))?;
    let filename = format!("clipmaster-diagnostics-{}.txt", now.format("%Y%m%d-%H%M%S"));
    let path = dir.join(filename);

    let mut raw = String::new();
    raw.push_str("ClipMaster diagnostics / 诊断包\n");
    raw.push_str(&format!("generated / 生成时间: {}\n", now.to_rfc3339()));
    raw.push_str(&format!(
        "app version / 应用版本: {}\n",
        app.package_info().version
    ));
    raw.push_str(&format!(
        "os / 系统: {} / {} / {} ({} {})\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::consts::FAMILY,
        std::env::var("OS").unwrap_or_default(),
        std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_default(),
    ));

    let sec = state.get_data_security_status();
    raw.push_str(&format!(
        "encryption / 加密: available={} active={} migrating={}\n",
        sec.available, sec.active, sec.migrating
    ));

    let hk = state.hotkey_status.read().clone();
    raw.push_str("hotkeys / 快捷键:\n");
    raw.push_str(&format!(
        "  main={} active={} coexistence={}\n",
        hk.hotkey, hk.hotkey_active, hk.is_coexistence_mode
    ));
    raw.push_str(&format!(
        "  search={} active={}\n",
        hk.search_hotkey, hk.search_hotkey_active
    ));
    raw.push_str(&format!(
        "  clear={} active={}\n",
        hk.clear_hotkey, hk.clear_hotkey_active
    ));
    raw.push_str(&format!(
        "  redact={} active={}\n",
        hk.redact_hotkey, hk.redact_hotkey_active
    ));
    raw.push_str(&format!(
        "  plain_paste={} active={}\n",
        hk.plain_paste_hotkey, hk.plain_paste_hotkey_active
    ));
    raw.push_str(&format!(
        "  pause_toggle={} active={}\n",
        hk.pause_toggle_hotkey, hk.pause_toggle_hotkey_active
    ));
    raw.push_str(&format!(
        "  capture_ocr={} active={}\n",
        hk.capture_ocr_hotkey, hk.capture_ocr_hotkey_active
    ));
    if let Some(msg) = &hk.conflict_message {
        raw.push_str(&format!("  conflict={msg}\n"));
    }

    let health = state.get_storage_health();
    let items = if state.is_vault_accessible() {
        state.get_history().len()
    } else {
        state.get_public_history().len()
    };
    raw.push_str("db stats / 数据库统计:\n");
    raw.push_str(&format!("  portable_mode={}\n", health.portable_mode));
    raw.push_str(&format!("  db_path={}\n", health.db_path));
    raw.push_str(&format!("  db_size_bytes={}\n", health.db_size_bytes));
    raw.push_str(&format!(
        "  items={} images={} images_size_bytes={}\n",
        items, health.images_count, health.images_size_bytes
    ));
    raw.push_str(&format!("  encryption={}\n", health.encryption));

    let mut settings_json = serde_json::to_value(&settings).unwrap_or(serde_json::Value::Null);
    crate::core::diagnostics::scrub_settings_secrets(&mut settings_json);
    raw.push_str("\n== settings (secrets removed) / 设置快照（已移除敏感项） ==\n");
    raw.push_str(&serde_json::to_string_pretty(&settings_json).unwrap_or_default());
    raw.push('\n');

    raw.push_str("\n== log tail (last ~200KB) / 日志尾部（约 200KB） ==\n");
    match resolve_log_dir(&app, &state) {
        Ok(log_dir) => raw.push_str(&crate::core::diagnostics::collect_log_tail(
            &log_dir,
            200 * 1024,
        )),
        Err(_) => raw.push_str("(log directory unavailable / 日志目录不可用)\n"),
    }

    // Defense in depth: redact the entire bundle with the user's rules so that
    // any secret/path that slipped into a scalar field is also scrubbed.
    let final_text =
        redact_text_localized(&raw, &rules, is_english_language(&settings.language)).redacted;
    // Also scrub the machine-specific home directory regardless of whether the
    // user enabled the `user_paths` rule, so paths like
    // `C:\Users\<name>\AppData\...` never appear in the bundle.
    let final_text = crate::core::diagnostics::scrub_user_profile(&final_text);
    std::fs::write(&path, final_text.as_bytes())
        .map_err(|e| format!("无法写入诊断包 / cannot write diagnostics bundle: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn set_window_mode(app: AppHandle, state: State<'_, Arc<AppState>>, mode: String) {
    let pos = if mode == "quick" {
        app.get_webview_window("main")
            .and_then(|win| compute_quick_position_for_window(&win, &state))
    } else {
        None
    };
    apply_window_mode_at(&app, &state, &mode, pos);
}

#[tauri::command]
pub fn minimize_window(app: AppHandle, state: State<'_, Arc<AppState>>) {
    if let Some(win) = app.get_webview_window("main") {
        if state.get_settings().minimize_to_tray {
            let _ = win.hide();
        } else {
            let _ = win.minimize();
        }
    }
}

#[tauri::command]
pub fn close_window(app: AppHandle, state: State<'_, Arc<AppState>>) {
    if let Some(win) = app.get_webview_window("main") {
        if state.get_settings().minimize_to_tray {
            let _ = win.hide();
        } else {
            app.exit(0);
        }
    }
}

#[tauri::command]
pub fn toggle_maximize(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_maximized().unwrap_or(false) {
            let _ = win.unmaximize();
        } else {
            let _ = win.maximize();
        }
    }
}

// ============================================================================
// Feature 1: Offline Windows.Media.Ocr
// ============================================================================

#[tauri::command]
pub fn get_active_target(state: State<'_, Arc<AppState>>) -> Option<ForegroundTarget> {
    state.foreground.peek_quick_paste_target()
}

#[tauri::command]
pub fn get_clipboard_clear_status(state: State<'_, Arc<AppState>>) -> ClipboardClearStatus {
    state.get_clipboard_clear_status()
}

#[tauri::command]
pub fn clear_system_clipboard_now(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<bool, String> {
    let cleared = state.clear_system_clipboard_now()?;
    let _ = app.emit("clipboard-auto-cleared", cleared);
    Ok(cleared)
}

#[tauri::command]
pub async fn get_app_lock_status(state: State<'_, Arc<AppState>>) -> Result<AppLockStatus, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || st.get_app_lock_status())
        .await
        .map_err(|e| format!("Failed to read app lock status: {e}"))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn configure_app_lock(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
    pin: Option<String>,
    use_windows_hello: bool,
    idle_minutes: u32,
    lock_on_session_lock: bool,
    vault_only: bool,
    vault_allow_windows_hello: Option<bool>,
) -> Result<AppLockStatus, String> {
    let status = state.configure_app_lock(
        enabled,
        pin,
        use_windows_hello,
        idle_minutes,
        lock_on_session_lock,
        vault_only,
        vault_allow_windows_hello.unwrap_or(false),
    )?;
    let _ = app.emit("app-lock-changed", &status);
    let _ = app.emit("settings-updated", &state.get_settings());
    Ok(status)
}

#[tauri::command]
pub fn lock_app_now(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppLockStatus {
    let status = state.lock_app_now();
    crate::emit_lock_side_effects(&app, &state, &status);
    status
}

#[tauri::command]
pub async fn unlock_app(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    method: String,
    pin: Option<String>,
) -> Result<AppLockStatus, String> {
    let st = state.inner().clone();
    let status = tauri::async_runtime::spawn_blocking(move || st.unlock_app(&method, pin))
        .await
        .map_err(|e| format!("Unlock task failed: {e}"))??;
    let _ = app.emit("app-lock-changed", &status);
    if !status.locked {
        let public = state.get_public_history();
        let _ = app.emit(
            "history-delta",
            &crate::models::HistoryDelta::reset(&public),
        );
    }
    Ok(status)
}

// ============================================================================
// Feature 4: Smart Actions & Pipelines
// ============================================================================
