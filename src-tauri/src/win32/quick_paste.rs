use crate::win32::foreground::{is_clipmaster_target, ForegroundTarget};
use std::time::Duration;

#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SHIFT, VK_V,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, SetForegroundWindow,
    ShowWindowAsync, SW_RESTORE,
};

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

#[cfg(windows)]
pub fn send_targeted_paste(target: &ForegroundTarget) -> bool {
    if is_clipmaster_target(target) {
        return false;
    }
    let Ok(raw_hwnd) = target.hwnd.parse::<isize>() else {
        return false;
    };
    if raw_hwnd == 0 {
        return false;
    }
    let hwnd = HWND(raw_hwnd as *mut _);

    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return false;
        }
        let mut actual_pid: u32 = 0;
        let target_thread = GetWindowThreadProcessId(hwnd, Some(&mut actual_pid));
        if actual_pid != target.process_id {
            return false;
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
            return false;
        }

        // Wait up to 90ms for target window to become active
        let mut active = false;
        for _ in 0..9 {
            if GetForegroundWindow() == hwnd {
                active = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !active {
            return false;
        }

        release_stuck_modifiers();
        std::thread::sleep(Duration::from_millis(15));

        let inputs = [
            key_input(VK_CONTROL, false),
            key_input(VK_V, false),
            key_input(VK_V, true),
            key_input(VK_CONTROL, true),
        ];
        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        sent == inputs.len() as u32
    }
}

#[cfg(not(windows))]
pub fn send_targeted_paste(_target: &ForegroundTarget) -> bool {
    false
}
