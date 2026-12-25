use crate::win32::foreground::{
    is_clipmaster_target, is_current_process_elevated, ForegroundTarget,
};
use std::time::Duration;

#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_INSERT, VK_LCONTROL,
    VK_LEFT, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_SHIFT,
    VK_V,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, SendMessageTimeoutW,
    SetForegroundWindow, ShowWindowAsync, SMTO_ABORTIFHUNG, SW_RESTORE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteOutcome {
    Pasted,
    BlockedByUipi,
    NoValidTarget,
    SendFailed,
}

#[cfg(windows)]
fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn unicode_input(unit: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: if key_up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn release_stuck_modifiers() {
    let modifiers = [
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
    ];
    let mut releases = Vec::new();
    unsafe {
        for vk in modifiers {
            if (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 {
                releases.push(key_input(vk, true));
            }
        }
        if !releases.is_empty() {
            SendInput(&releases, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

/// Send `count` synthetic backspace keystrokes to erase a matched Text Expander trigger.
#[cfg(windows)]
pub fn send_backspaces(count: usize) -> bool {
    if count == 0 {
        return true;
    }
    let clamped = count.min(64);
    let mut inputs = Vec::with_capacity(clamped * 2);
    for _ in 0..clamped {
        inputs.push(key_input(VK_BACK, false));
        inputs.push(key_input(VK_BACK, true));
    }
    unsafe {
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        sent == inputs.len() as u32
    }
}

#[cfg(not(windows))]
pub fn send_backspaces(_count: usize) -> bool {
    false
}

/// Send `count` synthetic Left Arrow keystrokes to move the caret to `{{cursor}}`.
#[cfg(windows)]
pub fn send_left_arrows(count: usize) -> bool {
    if count == 0 {
        return true;
    }
    let clamped = count.min(500);
    let mut inputs = Vec::with_capacity(clamped * 2);
    for _ in 0..clamped {
        inputs.push(key_input(VK_LEFT, false));
        inputs.push(key_input(VK_LEFT, true));
    }
    unsafe {
        for chunk in inputs.chunks(64) {
            let sent = SendInput(chunk, std::mem::size_of::<INPUT>() as i32);
            if sent != chunk.len() as u32 {
                return false;
            }
            if inputs.len() > 64 {
                std::thread::sleep(Duration::from_millis(6));
            }
        }
    }
    true
}

#[cfg(not(windows))]
pub fn send_left_arrows(_count: usize) -> bool {
    false
}

/// Cross-process check for whether the foreground window currently has an IME
/// open in native CJK conversion mode (so Microsoft Pinyin in English mode still
/// allows instant Text Expander triggers).
#[cfg(windows)]
pub fn is_foreground_ime_composing() -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::Input::Ime::{ImmGetDefaultIMEWnd, IME_CMODE_NATIVE};
    const WM_IME_CONTROL_MSG: u32 = 0x0283;
    // Standard imm.h constants (not re-exported by windows 0.58)
    const IMC_GETCONVERSIONMODE: u32 = 0x0001;
    const IMC_GETOPENSTATUS: u32 = 0x0005;
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let ime_wnd = ImmGetDefaultIMEWnd(fg);
        if ime_wnd.0.is_null() {
            return false;
        }
        let mut open_status: usize = 0;
        let ok = SendMessageTimeoutW(
            ime_wnd,
            WM_IME_CONTROL_MSG,
            WPARAM(IMC_GETOPENSTATUS as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            25,
            Some(&mut open_status),
        );
        if ok.0 == 0 || open_status == 0 {
            return false;
        }
        let mut conv_mode: usize = 0;
        let ok_conv = SendMessageTimeoutW(
            ime_wnd,
            WM_IME_CONTROL_MSG,
            WPARAM(IMC_GETCONVERSIONMODE as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            25,
            Some(&mut conv_mode),
        );
        if ok_conv.0 == 0 {
            return false;
        }
        (conv_mode as u32 & IME_CMODE_NATIVE.0) != 0
    }
}

#[cfg(not(windows))]
pub fn is_foreground_ime_composing() -> bool {
    false
}

#[cfg(windows)]
fn send_type_as_keys(text: &str) -> bool {
    const MAX_TYPE_CHARS: usize = 4000;
    let mut inputs = Vec::new();
    for ch in text.chars().take(MAX_TYPE_CHARS) {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            inputs.push(key_input(VK_RETURN, false));
            inputs.push(key_input(VK_RETURN, true));
            continue;
        }
        let mut buf = [0u16; 2];
        for &mut unit in ch.encode_utf16(&mut buf) {
            inputs.push(unicode_input(unit, false));
            inputs.push(unicode_input(unit, true));
        }
    }
    if inputs.is_empty() {
        return true;
    }
    unsafe {
        for chunk in inputs.chunks(64) {
            let sent = SendInput(chunk, std::mem::size_of::<INPUT>() as i32);
            if sent != chunk.len() as u32 {
                return false;
            }
            if inputs.len() > 64 {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
    }
    true
}

#[cfg(windows)]
pub fn send_targeted_paste_with_method(
    target: &ForegroundTarget,
    method: &str,
    text_for_typing: Option<&str>,
) -> PasteOutcome {
    if is_clipmaster_target(target) {
        return PasteOutcome::NoValidTarget;
    }
    if target.is_elevated && !is_current_process_elevated() {
        return PasteOutcome::BlockedByUipi;
    }
    let Ok(raw_hwnd) = target.hwnd.parse::<isize>() else {
        return PasteOutcome::NoValidTarget;
    };
    if raw_hwnd == 0 {
        return PasteOutcome::NoValidTarget;
    }
    let hwnd = HWND(raw_hwnd as *mut _);

    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return PasteOutcome::NoValidTarget;
        }
        let mut actual_pid: u32 = 0;
        let target_thread = GetWindowThreadProcessId(hwnd, Some(&mut actual_pid));
        if actual_pid != target.process_id {
            return PasteOutcome::NoValidTarget;
        }

        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }

        let current_thread = GetCurrentThreadId();
        let fg_hwnd = GetForegroundWindow();
        let fg_thread = if !fg_hwnd.0.is_null() {
            GetWindowThreadProcessId(fg_hwnd, None)
        } else {
            0
        };

        let attached_fg = fg_thread != 0 && fg_thread != current_thread;
        let attached_target = target_thread != 0 && target_thread != current_thread;
        if attached_fg {
            let _ = AttachThreadInput(current_thread, fg_thread, true);
        }
        if attached_target {
            let _ = AttachThreadInput(current_thread, target_thread, true);
        }

        let focused = SetForegroundWindow(hwnd).as_bool();

        if attached_target {
            let _ = AttachThreadInput(current_thread, target_thread, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(current_thread, fg_thread, false);
        }

        if !focused && GetForegroundWindow() != hwnd {
            return PasteOutcome::SendFailed;
        }

        let mut active = false;
        for _ in 0..9 {
            if GetForegroundWindow() == hwnd {
                active = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !active {
            return PasteOutcome::SendFailed;
        }

        release_stuck_modifiers();
        std::thread::sleep(Duration::from_millis(15));

        if method == "type-as-keys" {
            if let Some(txt) = text_for_typing {
                return if send_type_as_keys(txt) {
                    PasteOutcome::Pasted
                } else {
                    PasteOutcome::SendFailed
                };
            }
        }

        let inputs: Vec<INPUT> = match method {
            "ctrl-shift-v" => vec![
                key_input(VK_CONTROL, false),
                key_input(VK_SHIFT, false),
                key_input(VK_V, false),
                key_input(VK_V, true),
                key_input(VK_SHIFT, true),
                key_input(VK_CONTROL, true),
            ],
            "shift-insert" => vec![
                key_input(VK_SHIFT, false),
                key_input(VK_INSERT, false),
                key_input(VK_INSERT, true),
                key_input(VK_SHIFT, true),
            ],
            _ => vec![
                key_input(VK_CONTROL, false),
                key_input(VK_V, false),
                key_input(VK_V, true),
                key_input(VK_CONTROL, true),
            ],
        };
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        if sent == inputs.len() as u32 {
            PasteOutcome::Pasted
        } else {
            PasteOutcome::SendFailed
        }
    }
}

pub fn send_targeted_paste(target: &ForegroundTarget) -> bool {
    send_targeted_paste_with_method(target, "ctrl-v", None) == PasteOutcome::Pasted
}

#[cfg(not(windows))]
pub fn send_targeted_paste_with_method(
    _target: &ForegroundTarget,
    _method: &str,
    _text_for_typing: Option<&str>,
) -> PasteOutcome {
    PasteOutcome::NoValidTarget
}
