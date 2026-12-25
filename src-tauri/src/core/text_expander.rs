use crate::core::context_paste::resolve_paste_method;
use crate::core::privacy::matches_blocked_application;
use crate::core::state::AppState;
use crate::core::template::{extract_template_fields, render_template};
use crate::models::{is_english_language, PasteFeedbackNotice};
use crate::win32::keyboard_hook::{subscribe_expander, unsubscribe_expander, RawKeyEvent};
use crate::win32::quick_paste::{send_backspaces, send_targeted_paste_with_method, PasteOutcome};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use tauri::{AppHandle, Emitter, Manager};

const MAX_BUFFER_CHARS: usize = 64;

#[derive(Debug, Default)]
pub struct ExpanderBuffer {
    chars: Vec<char>,
}

impl ExpanderBuffer {
    pub fn push(&mut self, ch: char) {
        self.chars.push(ch);
        if self.chars.len() > MAX_BUFFER_CHARS {
            let drop_n = self.chars.len() - MAX_BUFFER_CHARS;
            self.chars.drain(0..drop_n);
        }
    }

    pub fn pop(&mut self) {
        self.chars.pop();
    }

    pub fn clear(&mut self) {
        self.chars.clear();
    }

    pub fn as_string(&self) -> String {
        self.chars.iter().collect()
    }
}

/// Pure VK-to-ASCII mapping for Text Expander matching (avoids calling
/// `ToUnicodeEx` inside or near the keyboard hook, preserving OS dead-key state).
pub fn vk_to_ascii(vk: u32, shift: bool) -> Option<char> {
    match vk {
        0x41..=0x5A => {
            let base = (vk as u8 - 0x41 + b'a') as char;
            Some(if shift {
                base.to_ascii_uppercase()
            } else {
                base
            })
        }
        0x30..=0x39 => {
            let unshifted = b"0123456789"[(vk - 0x30) as usize] as char;
            let shifted = b")!@#$%^&*("[(vk - 0x30) as usize] as char;
            Some(if shift { shifted } else { unshifted })
        }
        0x20 => Some(' '),
        0xBA => Some(if shift { ':' } else { ';' }),
        0xBB => Some(if shift { '+' } else { '=' }),
        0xBC => Some(if shift { '<' } else { ',' }),
        0xBD => Some(if shift { '_' } else { '-' }),
        0xBE => Some(if shift { '>' } else { '.' }),
        0xBF => Some(if shift { '?' } else { '/' }),
        0xC0 => Some(if shift { '~' } else { '`' }),
        0xDB => Some(if shift { '{' } else { '[' }),
        0xDC => Some(if shift { '|' } else { '\\' }),
        0xDD => Some(if shift { '}' } else { ']' }),
        0xDE => Some(if shift { '"' } else { '\'' }),
        _ => None,
    }
}

fn is_punct_prefix(trigger: &str) -> bool {
    trigger.chars().next().is_some_and(|c| !c.is_alphanumeric())
}

/// Find the longest matching trigger suffix in `buffer`.
/// Punctuation-prefixed triggers (e.g. `;email`, `/sig`) fire immediately;
/// alphanumeric triggers require start-of-buffer or a whitespace/punctuation boundary.
pub fn match_trigger(buffer: &str, triggers: &[(String, String)]) -> Option<(String, String)> {
    let mut best: Option<(String, String)> = None;
    for (id, trig) in triggers {
        if trig.len() < 2 || !buffer.ends_with(trig.as_str()) {
            continue;
        }
        let prefix = &buffer[..buffer.len() - trig.len()];
        let boundary_ok = is_punct_prefix(trig)
            || prefix
                .chars()
                .next_back()
                .is_none_or(|c| c.is_whitespace() || c.is_ascii_punctuation());
        if !boundary_ok {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(_, bt)| trig.chars().count() > bt.chars().count())
        {
            best = Some((id.clone(), trig.clone()));
        }
    }
    best
}

static EXPANDER_ACTIVE: AtomicBool = AtomicBool::new(false);
static EXPANDER_BUF: OnceLock<Mutex<ExpanderBuffer>> = OnceLock::new();

fn buffer_slot() -> &'static Mutex<ExpanderBuffer> {
    EXPANDER_BUF.get_or_init(|| Mutex::new(ExpanderBuffer::default()))
}

pub fn reset_expander_buffer() {
    buffer_slot().lock().clear();
}

pub fn set_text_expander_enabled(enabled: bool, state: Arc<AppState>, app: AppHandle) {
    let was_active = EXPANDER_ACTIVE.swap(enabled, Ordering::SeqCst);
    if enabled && !was_active {
        reset_expander_buffer();
        let (tx, rx) = mpsc::channel::<RawKeyEvent>();
        subscribe_expander(tx);
        std::thread::Builder::new()
            .name("clipmaster-text-expander".to_string())
            .spawn(move || {
                while let Ok(ev) = rx.recv() {
                    if !EXPANDER_ACTIVE.load(Ordering::SeqCst) {
                        break;
                    }
                    if ev.ctrl || ev.alt {
                        reset_expander_buffer();
                        continue;
                    }
                    // Reset on Enter, Escape, Tab, Arrow keys, Home/End, PageUp/Down, Delete
                    if matches!(
                        ev.vk,
                        0x0D | 0x1B | 0x09 | 0x21..=0x28 | 0x2E
                    ) {
                        reset_expander_buffer();
                        continue;
                    }
                    if ev.vk == 0x08 {
                        buffer_slot().lock().pop();
                        continue;
                    }
                    let Some(ch) = vk_to_ascii(ev.vk, ev.shift) else {
                        continue;
                    };

                    let buf_str = {
                        let mut b = buffer_slot().lock();
                        b.push(ch);
                        b.as_string()
                    };

                    if state.is_full_app_locked() || state.get_privacy_state().paused {
                        continue;
                    }
                    let triggers: Vec<(String, String)> = state
                        .history
                        .read()
                        .iter()
                        .filter_map(|i| {
                            if i.item_type == "image" || i.vault {
                                return None;
                            }
                            i.trigger_keyword
                                .as_ref()
                                .map(|k| (i.id.clone(), k.clone()))
                        })
                        .collect();
                    if triggers.is_empty() {
                        continue;
                    }

                    let Some((item_id, matched_trig)) = match_trigger(&buf_str, &triggers) else {
                        continue;
                    };

                    let settings = state.get_settings();
                    if state.get_privacy_state().paused {
                        continue;
                    }
                    let target = state.foreground.current_external();
                    if let Some(ref fg) = target {
                        if matches_blocked_application(
                            &settings.blocked_applications,
                            Some(&fg.process_name),
                        ) {
                            reset_expander_buffer();
                            continue;
                        }
                        if fg.is_elevated
                            && !crate::win32::foreground::is_current_process_elevated()
                        {
                            reset_expander_buffer();
                            continue;
                        }
                    }

                    let Some(item) = state.get_item_detail(&item_id) else {
                        continue;
                    };
                    reset_expander_buffer();

                    let is_en = is_english_language(&settings.language);
                    if !extract_template_fields(&item.content).is_empty() {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                        let _ = app.emit("expander-prompt-template", item.id);
                        continue;
                    }

                    let live = state.read_live_clipboard_text(Some(&item.content));
                    let rendered = render_template(
                        &item.content,
                        &live,
                        &settings.redactor_rules,
                        target.as_ref().map(|t| t.workspace.as_str()),
                    )
                    .rendered;

                    let _ = send_backspaces(matched_trig.chars().count());
                    if state.write_raw_text_silent(&rendered).is_err() {
                        continue;
                    }
                    if let Some(ref fg) = target {
                        let method = resolve_paste_method(Some(fg), &settings.context_paste);
                        let outcome =
                            send_targeted_paste_with_method(fg, &method, Some(&rendered));
                        if outcome == PasteOutcome::BlockedByUipi {
                            let _ = app.emit(
                                "paste-feedback",
                                PasteFeedbackNotice {
                                    status: "blocked-uipi".to_string(),
                                    target_app: fg.workspace.clone(),
                                    message: if is_en {
                                        "Target runs as Administrator; expanded text copied to clipboard — press Ctrl+V manually.".to_string()
                                    } else {
                                        "目标为管理员窗口，展开内容已写入剪贴板，请手动 Ctrl+V".to_string()
                                    },
                                },
                            );
                        }
                    }
                    let _ = app.emit(
                        "text-expanded",
                        PasteFeedbackNotice {
                            status: "expanded".to_string(),
                            target_app: target
                                .as_ref()
                                .map(|t| t.workspace.clone())
                                .unwrap_or_default(),
                            message: if is_en {
                                format!("Expanded {matched_trig}")
                            } else {
                                format!("已展开片段 {matched_trig}")
                            },
                        },
                    );
                }
            })
            .ok();
    } else if !enabled && was_active {
        reset_expander_buffer();
        unsubscribe_expander();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expander_matches_punct_and_boundary_triggers() {
        let triggers = vec![
            ("1".to_string(), ";email".to_string()),
            ("2".to_string(), ";em".to_string()),
            ("3".to_string(), "brb".to_string()),
        ];
        assert_eq!(
            match_trigger("hi ;email", &triggers),
            Some(("1".to_string(), ";email".to_string()))
        );
        assert_eq!(
            match_trigger("x;em", &triggers),
            Some(("2".to_string(), ";em".to_string()))
        );
        // Alphanumeric trigger requires boundary
        assert_eq!(match_trigger("abrb", &triggers), None);
        assert_eq!(
            match_trigger("brb", &triggers),
            Some(("3".to_string(), "brb".to_string()))
        );
        assert_eq!(
            match_trigger("ok brb", &triggers),
            Some(("3".to_string(), "brb".to_string()))
        );
    }

    #[test]
    fn vk_maps_symbols_and_letters() {
        assert_eq!(vk_to_ascii(0xBA, false), Some(';'));
        assert_eq!(vk_to_ascii(0xBA, true), Some(':'));
        assert_eq!(vk_to_ascii(0x41, false), Some('a'));
        assert_eq!(vk_to_ascii(0x41, true), Some('A'));
        assert_eq!(vk_to_ascii(0x32, true), Some('@'));
    }
}
