use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
#[cfg(windows)]
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowTextW, GetWindowThreadProcessId,
    TranslateMessage, EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundTarget {
    pub hwnd: String,
    pub process_id: u32,
    pub process_name: String,
    pub application_key: String,
    pub workspace: String,
    pub captured_at: i64,
    #[serde(default)]
    pub is_elevated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_title: Option<String>,
}

fn friendly_workspace_name(app_key: &str, raw_name: &str) -> String {
    match app_key {
        "code" => "VS Code".to_string(),
        "cursor" => "Cursor".to_string(),
        "devenv" => "Visual Studio".to_string(),
        "idea64" => "IntelliJ IDEA".to_string(),
        "rustrover64" => "RustRover".to_string(),
        "chrome" => "Chrome".to_string(),
        "msedge" => "Microsoft Edge".to_string(),
        "firefox" => "Firefox".to_string(),
        "arc" => "Arc".to_string(),
        "brave" => "Brave".to_string(),
        "wechat" | "weixin" => "WeChat".to_string(),
        "qq" => "QQ".to_string(),
        "feishu" | "lark" => "Feishu".to_string(),
        "dingtalk" => "DingTalk".to_string(),
        "slack" => "Slack".to_string(),
        "discord" => "Discord".to_string(),
        "telegram" => "Telegram".to_string(),
        "notion" => "Notion".to_string(),
        "obsidian" => "Obsidian".to_string(),
        "windowsterminal" | "wt" => "Windows Terminal".to_string(),
        "powershell" | "pwsh" => "PowerShell".to_string(),
        "explorer" => "Explorer".to_string(),
        "notepad" => "Notepad".to_string(),
        "winword" => "Word".to_string(),
        "excel" => "Excel".to_string(),
        "powerpnt" => "PowerPoint".to_string(),
        "wps" => "WPS Office".to_string(),
        _ => {
            let cleaned: String = raw_name
                .chars()
                .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
                .collect();
            let trimmed = cleaned.trim();
            if trimmed.is_empty() {
                app_key.to_string()
            } else {
                trimmed.chars().take(64).collect()
            }
        }
    }
}

pub fn normalize_source_application(value: &str) -> Option<String> {
    let cleaned: String = value
        .chars()
        .filter(|&c| (c as u32) >= 0x20)
        .collect::<String>()
        .trim()
        .to_string();
    let stripped = cleaned
        .strip_suffix(".exe")
        .or_else(|| cleaned.strip_suffix(".EXE"))
        .unwrap_or(&cleaned)
        .trim();
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.chars().take(120).collect())
    }
}

#[cfg(windows)]
pub fn is_own_process(pid: u32) -> bool {
    unsafe { pid == GetCurrentProcessId() }
}

#[cfg(not(windows))]
pub fn is_own_process(_pid: u32) -> bool {
    false
}

pub fn is_clipmaster_target(target: &ForegroundTarget) -> bool {
    if is_own_process(target.process_id) {
        return true;
    }
    target.application_key.contains("clipmaster-rust")
        || target.application_key == "clipmaster_rust"
}

#[cfg(windows)]
unsafe fn is_token_elevated(process: HANDLE) -> bool {
    let mut token = HANDLE(std::ptr::null_mut());
    if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut ret_len = 0u32;
    let ok = GetTokenInformation(
        token,
        TokenElevation,
        Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
        std::mem::size_of::<TOKEN_ELEVATION>() as u32,
        &mut ret_len,
    )
    .is_ok();
    let _ = CloseHandle(token);
    ok && elevation.TokenIsElevated != 0
}

#[cfg(windows)]
pub fn is_current_process_elevated() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| unsafe { is_token_elevated(GetCurrentProcess()) })
}

#[cfg(not(windows))]
pub fn is_current_process_elevated() -> bool {
    false
}

#[cfg(windows)]
fn query_process_info(pid: u32) -> Option<(String, bool)> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let elevated = is_token_elevated(handle);
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let file_name = std::path::Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&full);
        normalize_source_application(file_name).map(|name| (name, elevated))
    }
}

pub fn sanitize_window_title(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

#[cfg(windows)]
fn query_window_title(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return None;
        }
        let raw = String::from_utf16_lossy(&buf[..len as usize]);
        sanitize_window_title(&raw)
    }
}

#[cfg(windows)]
pub fn sample_foreground_hwnd(hwnd: HWND) -> Option<ForegroundTarget> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let (process_name, is_elevated) = query_process_info(pid)?;
    let window_title = query_window_title(hwnd);
    let application_key = process_name.to_lowercase();
    let workspace = friendly_workspace_name(&application_key, &process_name);
    let now = chrono::Utc::now().timestamp_millis();
    Some(ForegroundTarget {
        hwnd: (hwnd.0 as isize).to_string(),
        process_id: pid,
        process_name,
        application_key,
        workspace,
        captured_at: now,
        is_elevated,
        window_title,
    })
}

#[cfg(windows)]
pub fn sample_foreground_now() -> Option<ForegroundTarget> {
    let hwnd = unsafe { GetForegroundWindow() };
    sample_foreground_hwnd(hwnd)
}

#[cfg(not(windows))]
pub fn sample_foreground_now() -> Option<ForegroundTarget> {
    None
}

#[derive(Default)]
struct ForegroundState {
    current: Option<ForegroundTarget>,
    last_external: Option<ForegroundTarget>,
    quick_paste_target: Option<ForegroundTarget>,
}

type ForegroundCallback = Arc<dyn Fn(&ForegroundTarget) + Send + Sync>;

static GLOBAL_TRACKER: OnceLock<(Arc<RwLock<ForegroundState>>, Option<ForegroundCallback>)> =
    OnceLock::new();

#[cfg(windows)]
unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if let Some((state, cb)) = GLOBAL_TRACKER.get() {
        if let Some(target) = sample_foreground_hwnd(hwnd) {
            {
                let mut guard = state.write();
                guard.current = Some(target.clone());
                if !is_clipmaster_target(&target) {
                    guard.last_external = Some(target.clone());
                }
            }
            if let Some(callback) = cb {
                callback(&target);
            }
        }
    }
}

#[derive(Clone)]
pub struct ForegroundTracker {
    state: Arc<RwLock<ForegroundState>>,
}

impl ForegroundTracker {
    pub fn start(on_change: Option<ForegroundCallback>) -> Self {
        let state = Arc::new(RwLock::new(ForegroundState::default()));
        if let Some(initial) = sample_foreground_now() {
            let mut guard = state.write();
            guard.current = Some(initial.clone());
            if !is_clipmaster_target(&initial) {
                guard.last_external = Some(initial);
            }
        }
        let _ = GLOBAL_TRACKER.set((state.clone(), on_change));

        #[cfg(windows)]
        {
            std::thread::Builder::new()
                .name("clipmaster-foreground-hook".to_string())
                .spawn(|| unsafe {
                    let hook = SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        None,
                        Some(win_event_proc),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    );
                    if hook.is_invalid() {
                        return;
                    }
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).into() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    let _ = UnhookWinEvent(hook);
                })
                .ok();
        }

        Self { state }
    }

    pub fn capture_quick_paste_target(&self) {
        if let Some(live) = sample_foreground_now() {
            if !is_clipmaster_target(&live) {
                let mut guard = self.state.write();
                guard.current = Some(live.clone());
                guard.last_external = Some(live.clone());
                guard.quick_paste_target = Some(live);
                return;
            }
        }
        let mut guard = self.state.write();
        guard.quick_paste_target = guard.last_external.clone();
    }

    pub fn peek_quick_paste_target(&self) -> Option<ForegroundTarget> {
        let guard = self.state.read();
        guard
            .quick_paste_target
            .clone()
            .or_else(|| guard.last_external.clone())
    }

    pub fn take_quick_paste_target(&self) -> Option<ForegroundTarget> {
        let mut guard = self.state.write();
        guard
            .quick_paste_target
            .take()
            .or_else(|| guard.last_external.clone())
    }

    pub fn clear_quick_paste_target(&self) {
        self.state.write().quick_paste_target = None;
    }

    pub fn get_pause_target(&self) -> Option<ForegroundTarget> {
        let guard = self.state.read();
        guard
            .quick_paste_target
            .clone()
            .or_else(|| guard.last_external.clone())
            .filter(|t| !is_clipmaster_target(t))
    }

    pub fn current_external(&self) -> Option<ForegroundTarget> {
        // Fresh instant syscall (<0.05ms) first for maximum accuracy when copying
        if let Some(live) = sample_foreground_now() {
            if !is_clipmaster_target(&live) {
                let mut guard = self.state.write();
                guard.current = Some(live.clone());
                guard.last_external = Some(live.clone());
                return Some(live);
            }
        }
        let guard = self.state.read();
        guard.last_external.clone()
    }
}
