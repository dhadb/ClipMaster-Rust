//! Windows Hello verification, PBKDF2 PIN fallback, and session lock listener.

use crate::storage::encrypted_backup::pbkdf2_hmac_sha256;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::RngCore;
use std::sync::{Arc, OnceLock};

const PIN_PBKDF2_ITERS: u32 = 200_000;
const PIN_MIN_LEN: usize = 4;
const PIN_MAX_LEN: usize = 32;

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Hash a user PIN using PBKDF2-HMAC-SHA256 with a random 16-byte salt.
/// Encoded as `pbkdf2$<iters>$<salt_b64>$<hash_b64>`.
pub fn hash_pin(pin: &str) -> Result<String, String> {
    let trimmed = pin.trim();
    let len = trimmed.chars().count();
    if !(PIN_MIN_LEN..=PIN_MAX_LEN).contains(&len) {
        return Err(format!(
            "PIN must be between {PIN_MIN_LEN} and {PIN_MAX_LEN} characters"
        ));
    }
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let dk = pbkdf2_hmac_sha256(trimmed.as_bytes(), &salt, PIN_PBKDF2_ITERS, 32);
    Ok(format!(
        "pbkdf2${PIN_PBKDF2_ITERS}${}${}",
        B64.encode(salt),
        B64.encode(&dk[..])
    ))
}

pub fn verify_pin(pin: &str, stored: &str) -> bool {
    let mut parts = stored.split('$');
    let Some("pbkdf2") = parts.next() else {
        return false;
    };
    let Some(iters_str) = parts.next() else {
        return false;
    };
    let Some(salt_b64) = parts.next() else {
        return false;
    };
    let Some(hash_b64) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    let Ok(iters) = iters_str.parse::<u32>() else {
        return false;
    };
    if !(10_000..=1_000_000).contains(&iters) {
        return false;
    }
    let Ok(salt) = B64.decode(salt_b64) else {
        return false;
    };
    let Ok(expected) = B64.decode(hash_b64) else {
        return false;
    };
    if salt.len() < 8 || expected.len() != 32 {
        return false;
    }
    let dk = pbkdf2_hmac_sha256(pin.trim().as_bytes(), &salt, iters, 32);
    constant_time_eq(&dk[..], &expected)
}

#[cfg(windows)]
pub fn check_windows_hello_available() -> bool {
    use windows::Security::Credentials::UI::{
        UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    UserConsentVerifier::CheckAvailabilityAsync()
        .and_then(|op| op.get())
        .map(|avail| avail == UserConsentVerifierAvailability::Available)
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn check_windows_hello_available() -> bool {
    false
}

#[cfg(windows)]
pub fn verify_windows_hello(message: &str) -> Result<bool, String> {
    use windows::core::HSTRING;
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let msg = HSTRING::from(message);
    let result = UserConsentVerifier::RequestVerificationAsync(&msg)
        .map_err(|e| format!("Windows Hello request failed: {e}"))?
        .get()
        .map_err(|e| format!("Windows Hello verification error: {e}"))?;
    Ok(result == UserConsentVerificationResult::Verified)
}

#[cfg(not(windows))]
pub fn verify_windows_hello(_message: &str) -> Result<bool, String> {
    Err("Windows Hello is only available on Windows".to_string())
}

static SESSION_LOCK_CB: OnceLock<Arc<dyn Fn() + Send + Sync>> = OnceLock::new();

#[cfg(windows)]
const WM_WTSSESSION_CHANGE_MSG: u32 = 0x02B1;
#[cfg(windows)]
const WTS_SESSION_LOCK_CODE: usize = 0x7;

#[cfg(windows)]
unsafe extern "system" fn session_wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    if msg == WM_WTSSESSION_CHANGE_MSG && wparam.0 == WTS_SESSION_LOCK_CODE {
        if let Some(cb) = SESSION_LOCK_CB.get() {
            cb();
        }
        return windows::Win32::Foundation::LRESULT(0);
    }
    windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Listen for Windows lock-screen (`Win+L` / `WTS_SESSION_LOCK`) events.
/// Uses a hidden top-level `WS_OVERLAPPED` window (NOT `HWND_MESSAGE`, which
/// does not receive `WM_WTSSESSION_CHANGE`).
pub fn start_session_lock_listener(on_lock: Arc<dyn Fn() + Send + Sync>) {
    let _ = SESSION_LOCK_CB.set(on_lock);
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::System::RemoteDesktop::{
            WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
            NOTIFY_FOR_THIS_SESSION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, RegisterClassW,
            TranslateMessage, MSG, WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPED,
        };

        std::thread::Builder::new()
            .name("clipmaster-session-lock".to_string())
            .spawn(|| unsafe {
                let Ok(hinstance) = GetModuleHandleW(None) else {
                    return;
                };
                let class_name = w!("ClipMasterRustSessionLock");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(session_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                RegisterClassW(&wc);

                let Ok(hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class_name,
                    w!("ClipMasterSessionLock"),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    hinstance,
                    None,
                ) else {
                    return;
                };

                let registered =
                    WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok();
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).into() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if registered {
                    let _ = WTSUnRegisterSessionNotification(hwnd);
                }
                let _ = DestroyWindow(hwnd);
            })
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_hash_verifies_and_rejects_wrong_or_short_pin() {
        assert!(hash_pin("12").is_err());
        let h1 = hash_pin("2468").unwrap();
        let h2 = hash_pin("2468").unwrap();
        assert_ne!(h1, h2); // random salt per hash
        assert!(verify_pin("2468", &h1));
        assert!(!verify_pin("2469", &h1));
        assert!(!verify_pin("2468", "invalid-format"));
    }
}
