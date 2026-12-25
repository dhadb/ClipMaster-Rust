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
    GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT, VK_V,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

#[derive(Debug, Clone, Copy)]
pub struct RawKeyEvent {
    pub vk: u32,
    pub is_keydown: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

static CTRL_V_ARMED: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static PASTE_EVENT_TX: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();
static EXPANDER_EVENT_TX: OnceLock<Mutex<Option<Sender<RawKeyEvent>>>> = OnceLock::new();
static HOOK_LIFECYCLE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn paste_tx_slot() -> &'static Mutex<Option<Sender<()>>> {
    PASTE_EVENT_TX.get_or_init(|| Mutex::new(None))
}

fn expander_tx_slot() -> &'static Mutex<Option<Sender<RawKeyEvent>>> {
    EXPANDER_EVENT_TX.get_or_init(|| Mutex::new(None))
}

fn lifecycle_lock() -> &'static Mutex<()> {
    HOOK_LIFECYCLE_LOCK.get_or_init(|| Mutex::new(()))
}

#[cfg(windows)]
pub fn is_foreground_own_app() -> bool {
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

#[cfg(not(windows))]
pub fn is_foreground_own_app() -> bool {
    false
}

#[cfg(windows)]
unsafe extern "system" fn shared_ll_keyboard_proc(
    n_code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if n_code >= 0 && lparam.0 != 0 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let injected = (kb.flags.0 & LLKHF_INJECTED.0) != 0;
        if !injected && !is_foreground_own_app() {
            let msg = wparam.0 as u32;
            let is_keydown = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_keyup = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if is_keydown || is_keyup {
                let ctrl = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let alt = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

                // Paste queue Ctrl+V detector
                if kb.vkCode == VK_V.0 as u32 {
                    if is_keydown && ctrl && !alt {
                        CTRL_V_ARMED.store(true, Ordering::SeqCst);
                    } else if is_keyup && CTRL_V_ARMED.swap(false, Ordering::SeqCst) {
                        if let Some(tx) = paste_tx_slot().try_lock().and_then(|g| g.clone()) {
                            let _ = tx.send(());
                        }
                    }
                }

                // Global text expander forwarder (strictly non-blocking, no ToUnicodeEx)
                if is_keydown {
                    if let Some(tx) = expander_tx_slot().try_lock().and_then(|g| g.clone()) {
                        let _ = tx.send(RawKeyEvent {
                            vk: kb.vkCode,
                            is_keydown: true,
                            shift,
                            ctrl,
                            alt,
                        });
                    }
                }
            }
        }
    }
    CallNextHookEx(None, n_code, wparam, lparam)
}

fn ensure_hook_state_locked() {
    let want_hook = paste_tx_slot().lock().is_some() || expander_tx_slot().lock().is_some();
    let active_tid = HOOK_THREAD_ID.load(Ordering::SeqCst);

    if want_hook && active_tid == 0 {
        #[cfg(windows)]
        {
            let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<u32>(1);
            let spawned = std::thread::Builder::new()
                .name("clipmaster-shared-kbd-hook".to_string())
                .spawn(move || unsafe {
                    // Force creation of the thread message queue before signalling ready
                    // so PostThreadMessageW(WM_QUIT) can never race with thread startup.
                    let mut msg = MSG::default();
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    let Ok(hook) =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(shared_ll_keyboard_proc), None, 0)
                    else {
                        let _ = ready_tx.send(0);
                        return;
                    };
                    HOOK_THREAD_ID.store(tid, Ordering::SeqCst);
                    let _ = ready_tx.send(tid);

                    while GetMessageW(&mut msg, None, 0, 0).into() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    let _ = UnhookWindowsHookEx(hook);
                    CTRL_V_ARMED.store(false, Ordering::SeqCst);
                    let _ =
                        HOOK_THREAD_ID.compare_exchange(tid, 0, Ordering::SeqCst, Ordering::SeqCst);
                });
            if spawned.is_ok() {
                let _ = ready_rx.recv_timeout(std::time::Duration::from_secs(2));
            }
        }
    } else if !want_hook && active_tid != 0 {
        CTRL_V_ARMED.store(false, Ordering::SeqCst);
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
}

pub fn subscribe_paste_queue(tx: Sender<()>) {
    let _guard = lifecycle_lock().lock();
    CTRL_V_ARMED.store(false, Ordering::SeqCst);
    *paste_tx_slot().lock() = Some(tx);
    ensure_hook_state_locked();
}

pub fn unsubscribe_paste_queue() {
    let _guard = lifecycle_lock().lock();
    CTRL_V_ARMED.store(false, Ordering::SeqCst);
    *paste_tx_slot().lock() = None;
    ensure_hook_state_locked();
}

pub fn subscribe_expander(tx: Sender<RawKeyEvent>) {
    let _guard = lifecycle_lock().lock();
    *expander_tx_slot().lock() = Some(tx);
    ensure_hook_state_locked();
}

pub fn unsubscribe_expander() {
    let _guard = lifecycle_lock().lock();
    *expander_tx_slot().lock() = None;
    ensure_hook_state_locked();
}
