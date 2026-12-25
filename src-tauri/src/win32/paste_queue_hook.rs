use crate::win32::keyboard_hook;
use std::sync::mpsc::Sender;

/// Install the shared low-level keyboard hook for Auto-Advance Paste Queue.
pub fn install_ctrl_v_hook(tx: Sender<()>) {
    keyboard_hook::subscribe_paste_queue(tx);
}

/// Release the paste-queue subscription; when Text Expander is also off,
/// the shared WH_KEYBOARD_LL hook is completely unhooked.
pub fn uninstall_ctrl_v_hook() {
    keyboard_hook::unsubscribe_paste_queue();
}
