#![cfg(windows)]

//! Windows-native end-to-end tests for the pieces the jsdom smoke test
//! (`e2e/app.smoke.test.tsx`) cannot reach because they live below the Tauri
//! IPC boundary: the real Win32 clipboard and the DPAPI encryption helpers.
//!
//! These run in the existing `rust` CI job on `windows-latest` (no display
//! server needed — the Win32 clipboard and DPAPI work headlessly), so they do
//! not require the separate tauri-driver / WebView2 E2E harness.
//!
//! What is covered here (native, no mocks):
//!   * `clipboard_monitor::read_clipboard_snapshot` reads text that was written
//!     to the clipboard by an *external* Win32 writer (OpenClipboard /
//!     SetClipboardData) — proves the app's read helper parses what the OS
//!     clipboard actually holds.
//!   * `clipboard_monitor::write_clipboard_text` writes text that an *external*
//!     Win32 reader (GetClipboardData) can read back — proves the app's write
//!     helper publishes a well-formed CF_UNICODETEXT payload.
//!   * UTF-16 surrogate pairs (CJK + emoji) survive both directions.
//!   * `dpapi::dpapi_protect` / `dpapi_unprotect` round-trip and reject
//!     malformed ciphertext — proves the real CryptProtectData path is wired,
//!     not the non-Windows passthrough.
//!
//! Deliberately NOT covered here (documented coverage limits — see the PR):
//!   * Global hotkey registration (`RegisterHotKey` via the global-shortcut
//!     plugin) and the clipboard change *notification* (`AddClipboardFormatListener`)
//!     both need a live message pump on a real interactive desktop session; they
//!     remain manual / are exercised only in a running app.
//!   * Window show/hide, tray menu and the WebView2 UI flow need an interactive
//!     desktop + WebView2 runtime and belong to a full tauri-driver E2E, which
//!     this change intentionally does not add (heavy, flaky, and it would require
//!     enabling the `test` build feature in production).
//!   * Image clipboard round-trip and paste injection into other applications
//!     stay manual.
//!
//! Clipboard cases self-skip (loudly) if the runner cannot open the clipboard,
//! so the suite reports real desktop capability without becoming a flaky CI
//! blocker. DPAPI cases always run — they have no desktop dependency.

use std::sync::Mutex;
use std::time::Duration;

use clipmaster_rust_lib::win32::clipboard_monitor::{
    read_clipboard_snapshot, write_clipboard_files, write_clipboard_text,
};
use clipmaster_rust_lib::win32::dpapi::{dpapi_protect, dpapi_unprotect};

use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Serializes the clipboard tests. The Win32 clipboard is a single global OS
/// resource, and `cargo test` runs `#[test]` functions in parallel threads by
/// default; concurrent `OpenClipboard(NULL)` / `EmptyClipboard` /
/// `SetClipboardData` across two threads race on it, which makes
/// `SetClipboardData` fail with `ERROR_CLIPBOARD_NOT_OPEN` (0x8007058A). Each
/// clipboard test holds this lock for its whole body so only one thread drives
/// the clipboard at a time. (The DPAPI tests do not touch the clipboard and run
/// lock-free.)
static CLIPBOARD_LOCK: Mutex<()> = Mutex::new(());

/// RAII wrapper around the Win32 clipboard. `OpenClipboard` is retried because
/// another process may briefly hold the clipboard (the same reason the
/// production read/write helpers retry).
struct ClipboardGuard;

impl ClipboardGuard {
    fn acquire() -> Option<Self> {
        for _ in 0..16 {
            if unsafe { OpenClipboard(HWND(std::ptr::null_mut())) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Probe whether this environment exposes a usable Win32 clipboard. Any real
/// desktop (including GitHub's `windows-latest` runner) does; a locked-down
/// session-0 environment may not.
fn clipboard_available() -> bool {
    ClipboardGuard::acquire().is_some()
}

/// Write `text` to the clipboard as CF_UNICODETEXT using raw Win32 — an
/// *external* writer that does not touch the app's code, so the app's read
/// helper is exercised against genuine OS clipboard state.
fn external_set_unicode_text(text: &str) -> Result<(), String> {
    let _guard = ClipboardGuard::acquire().ok_or("failed to open clipboard")?;
    unsafe {
        EmptyClipboard().map_err(|e| format!("EmptyClipboard: {e}"))?;
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let hglobal =
            GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| format!("GlobalAlloc: {e}"))?;
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return Err("GlobalLock returned null".to_string());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        let _ = GlobalUnlock(hglobal);
        // Ownership of `hglobal` transfers to the clipboard on success; on
        // failure we simply leak it (a test-only path).
        SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hglobal.0))
            .map_err(|e| format!("SetClipboardData: {e}"))?;
    }
    Ok(())
}

/// Read CF_UNICODETEXT straight out of the clipboard using raw Win32 — an
/// *external* reader that validates what the app's write helper published.
fn external_get_unicode_text() -> Option<String> {
    let _guard = ClipboardGuard::acquire()?;
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        if handle.0.is_null() {
            return None;
        }
        let hglobal = HGLOBAL(handle.0);
        let size = GlobalSize(hglobal);
        if size < 2 {
            return None;
        }
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return None;
        }
        let u16_len = size / 2;
        let slice = std::slice::from_raw_parts(ptr as *const u16, u16_len);
        let end = slice.iter().position(|&c| c == 0).unwrap_or(u16_len);
        let text = String::from_utf16_lossy(&slice[..end]);
        let _ = GlobalUnlock(hglobal);
        Some(text)
    }
}

#[test]
fn external_set_then_app_reads_text() {
    let _serial = CLIPBOARD_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !clipboard_available() {
        eprintln!("SKIP external_set_then_app_reads_text: Win32 clipboard unavailable");
        return;
    }
    // CJK + an emoji (surrogate pair) to prove UTF-16 handling end-to-end.
    let expected = "ClipMaster 原生剪贴板 E2E — 外部写入 ✅";
    external_set_unicode_text(expected).expect("external Win32 set unicode text");

    let snapshot = read_clipboard_snapshot(false).expect("app read_clipboard_snapshot");
    assert_eq!(
        snapshot.text, expected,
        "app read helper must return exactly what an external Win32 writer set"
    );
}

#[test]
fn app_write_then_external_reads_text() {
    let _serial = CLIPBOARD_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !clipboard_available() {
        eprintln!("SKIP app_write_then_external_reads_text: Win32 clipboard unavailable");
        return;
    }
    let expected = "ClipMaster native clipboard E2E — 应用写入 🚀";
    write_clipboard_text(expected, None, None).expect("app write_clipboard_text");

    let got = external_get_unicode_text().expect("external Win32 read unicode text");
    assert_eq!(
        got, expected,
        "an external Win32 reader must get back exactly what the app wrote"
    );
}

#[test]
fn dpapi_protect_unprotect_roundtrip() {
    let secret = b"ClipMaster DPAPI native E2E secret - 32 bytes!!";
    let protected = dpapi_protect(secret).expect("dpapi_protect");

    assert!(!protected.is_empty(), "DPAPI ciphertext must not be empty");
    assert_ne!(
        protected.as_slice(),
        secret.as_slice(),
        "DPAPI ciphertext must differ from the plaintext (not the non-Windows passthrough)"
    );

    let restored = dpapi_unprotect(&protected).expect("dpapi_unprotect");
    assert_eq!(
        restored.as_slice(),
        secret.as_slice(),
        "DPAPI round-trip must recover the exact plaintext"
    );
}

#[test]
fn dpapi_rejects_invalid_ciphertext() {
    // Real DPAPI refuses blobs it did not produce; the non-Windows passthrough
    // would happily echo them back. This guards against that regression.
    let result = dpapi_unprotect(b"not-a-valid-dpapi-blob");
    assert!(
        result.is_err(),
        "dpapi_unprotect must reject ciphertext it cannot decrypt"
    );
}

fn external_set_text_with_marker(text: &str, marker_name: &str, dword_value: Option<u32>) {
    let _guard = ClipboardGuard::acquire().expect("open clipboard");
    unsafe {
        EmptyClipboard().expect("EmptyClipboard");
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let hglobal = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).expect("GlobalAlloc text");
        let ptr = GlobalLock(hglobal);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        let _ = GlobalUnlock(hglobal);
        SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hglobal.0))
            .expect("SetClipboardData text");

        let fmt = match marker_name {
            "exclude" => {
                RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))
            }
            "ignore" => RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
            "can_include" => RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            _ => panic!("unknown marker"),
        };
        let payload = dword_value
            .map(|v| v.to_le_bytes().to_vec())
            .unwrap_or_else(|| vec![1u8, 0, 0, 0]);
        let hm = GlobalAlloc(GMEM_MOVEABLE, payload.len()).expect("GlobalAlloc marker");
        let mp = GlobalLock(hm);
        std::ptr::copy_nonoverlapping(payload.as_ptr(), mp as *mut u8, payload.len());
        let _ = GlobalUnlock(hm);
        SetClipboardData(fmt, HANDLE(hm.0)).expect("SetClipboardData marker");
    }
}

#[test]
fn privacy_clipboard_markers_exclude_secrets_before_reading() {
    let _serial = CLIPBOARD_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !clipboard_available() {
        eprintln!(
            "SKIP privacy_clipboard_markers_exclude_secrets_before_reading: clipboard unavailable"
        );
        return;
    }

    external_set_text_with_marker("top-secret-password-1", "exclude", None);
    let snap1 = read_clipboard_snapshot(false).expect("read excluded");
    assert!(snap1.excluded_from_history);
    assert!(snap1.text.is_empty());

    external_set_text_with_marker("top-secret-password-2", "ignore", None);
    let snap2 = read_clipboard_snapshot(false).expect("read viewer ignore");
    assert!(snap2.excluded_from_history);
    assert!(snap2.text.is_empty());

    external_set_text_with_marker("top-secret-password-3", "can_include", Some(0));
    let snap3 = read_clipboard_snapshot(false).expect("read can_include=0");
    assert!(snap3.excluded_from_history);
    assert!(snap3.text.is_empty());

    external_set_text_with_marker("normal-allowed-text", "can_include", Some(1));
    let snap4 = read_clipboard_snapshot(false).expect("read can_include=1");
    assert!(!snap4.excluded_from_history);
    assert_eq!(snap4.text, "normal-allowed-text");
}

#[test]
fn write_clipboard_files_roundtrips_via_cf_hdrop() {
    let _serial = CLIPBOARD_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !clipboard_available() {
        eprintln!("SKIP write_clipboard_files_roundtrips_via_cf_hdrop: clipboard unavailable");
        return;
    }

    let dir = std::env::temp_dir().join(format!("cm-hdrop-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let f1 = dir.join("alpha.txt");
    let f2 = dir.join("beta 中文.txt");
    std::fs::write(&f1, b"a").expect("write f1");
    std::fs::write(&f2, b"b").expect("write f2");

    let paths = vec![
        f1.to_string_lossy().into_owned(),
        f2.to_string_lossy().into_owned(),
    ];
    write_clipboard_files(&paths).expect("write_clipboard_files");

    let snap = read_clipboard_snapshot(false).expect("read_clipboard_snapshot");
    assert_eq!(snap.files.len(), 2);
    assert_eq!(snap.files[0], paths[0]);
    assert_eq!(snap.files[1], paths[1]);

    let _ = std::fs::remove_dir_all(&dir);
}
