use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

#[cfg(windows)]
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_V,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

static CTRL_V_ARMED: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static PASTE_EVENT_TX: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();

fn event_tx_slot() -> &'static Mutex<Option<Sender<()>>> {
    PASTE_EVENT_TX.get_or_init(|| Mutex::new(None))
}

#[cfg(windows)]
fn is_foreground_own_app() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid != 0 && pid == GetCurrentProcessId()
    }
}

#[cfg(windows)]
unsafe extern "system" fn ll_keyboard_proc(
    n_code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if n_code >= 0 && lparam.0 != 0 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let injected = (kb.flags.0 & LLKHF_INJECTED.0) != 0;
        if !injected && kb.vkCode == VK_V.0 as u32 {
            let msg = wparam.0 as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let alt_down = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                if ctrl_down && !alt_down && !is_foreground_own_app() {
                    CTRL_V_ARMED.store(true, Ordering::SeqCst);
                }
            } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                if CTRL_V_ARMED.swap(false, Ordering::SeqCst) {
                    if let Some(tx) = event_tx_slot().lock().as_ref() {
                        let _ = tx.send(());
                    }
                }
            }
        }
    }
    CallNextHookEx(None, n_code, wparam, lparam)
}

/// Install the low-level keyboard hook ONLY while Auto-Advance Paste Queue is active.
pub fn install_ctrl_v_hook(tx: Sender<()>) {
    uninstall_ctrl_v_hook();
    CTRL_V_ARMED.store(false, Ordering::SeqCst);
    *event_tx_slot().lock() = Some(tx);

    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("clipmaster-paste-queue-hook".to_string())
            .spawn(|| unsafe {
                let tid = GetCurrentThreadId();
                HOOK_THREAD_ID.store(tid, Ordering::SeqCst);

                let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0)
                else {
                    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                    return;
                };

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).into() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = UnhookWindowsHookEx(hook);
                CTRL_V_ARMED.store(false, Ordering::SeqCst);
                let _ = HOOK_THREAD_ID.compare_exchange(tid, 0, Ordering::SeqCst, Ordering::SeqCst);
            })
            .ok();
    }
}

/// Cleanly tear down the low-level keyboard hook so zero hook runs when idle.
pub fn uninstall_ctrl_v_hook() {
    CTRL_V_ARMED.store(false, Ordering::SeqCst);
    *event_tx_slot().lock() = None;

    #[cfg(windows)]
    {
        let tid = HOOK_THREAD_ID.swap(0, Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}
