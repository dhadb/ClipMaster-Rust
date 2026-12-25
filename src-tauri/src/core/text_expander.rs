use crate::core::context_paste::resolve_paste_method;
use crate::core::privacy::matches_blocked_application;
use crate::core::state::AppState;
use crate::core::template::{extract_template_fields, render_template_full};
use crate::models::{is_english_language, PasteFeedbackNotice};
use crate::win32::clipboard_monitor::{
    current_sequence_number, read_clipboard_snapshot, write_clipboard_image, write_clipboard_text,
};
use crate::win32::keyboard_hook::{subscribe_expander, unsubscribe_expander, RawKeyEvent};
use crate::win32::quick_paste::{
    is_foreground_ime_composing, send_backspaces, send_left_arrows,
    send_targeted_paste_with_method, PasteOutcome,
};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use tauri::{AppHandle, Emitter};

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
                    let settings = state.get_settings();
                    if settings.text_expander_ime_guard && is_foreground_ime_composing() {
                        reset_expander_buffer();
                        continue;
                    }

                    // Delimiter-confirm mode: only expand on Space (0x20) or Tab (0x09)
                    let is_delim = ev.vk == 0x20 || ev.vk == 0x09;
                    let mut extra_backspace: usize = 0;

                    if matches!(ev.vk, 0x0D | 0x1B | 0x21..=0x28 | 0x2E) {
                        reset_expander_buffer();
                        continue;
                    }
                    if ev.vk == 0x08 {
                        buffer_slot().lock().pop();
                        continue;
                    }

                    let buf_str = if settings.text_expander_require_delimiter {
                        if is_delim {
                            extra_backspace = usize::from(is_delim);
                            buffer_slot().lock().as_string()
                        } else {
                            let Some(ch) = vk_to_ascii(ev.vk, ev.shift) else {
                                continue;
                            };
                            let mut b = buffer_slot().lock();
                            b.push(ch);
                            continue;
                        }
                    } else {
                        if ev.vk == 0x09 {
                            reset_expander_buffer();
                            continue;
                        }
                        let Some(ch) = vk_to_ascii(ev.vk, ev.shift) else {
                            continue;
                        };
                        let mut b = buffer_slot().lock();
                        b.push(ch);
                        b.as_string()
                    };

                    if buf_str.is_empty()
                        || state.is_full_app_locked()
                        || state.get_privacy_state().paused
                    {
                        if is_delim {
                            reset_expander_buffer();
                        }
                        continue;
                    }

                    let (triggers, snippet_ids): (Vec<(String, String)>, HashMap<String, String>) =
                        {
                            let guard = state.history.read();
                            let mut trigs = Vec::new();
                            let mut sids = HashMap::new();
                            for i in guard.iter() {
                                if i.item_type == "image" || i.vault {
                                    continue;
                                }
                                if let Some(ref k) = i.trigger_keyword {
                                    trigs.push((i.id.clone(), k.clone()));
                                    let bare = k.trim_start_matches([';', '/', ':']);
                                    sids.entry(k.clone()).or_insert_with(|| i.id.clone());
                                    if !bare.is_empty() {
                                        sids.entry(bare.to_string())
                                            .or_insert_with(|| i.id.clone());
                                    }
                                }
                            }
                            (trigs, sids)
                        };
                    if triggers.is_empty() {
                        if is_delim {
                            reset_expander_buffer();
                        }
                        continue;
                    }

                    let Some((item_id, matched_trig)) = match_trigger(&buf_str, &triggers) else {
                        if is_delim {
                            reset_expander_buffer();
                        }
                        continue;
                    };

                    if state.get_privacy_state().paused {
                        continue;
                    }
                    let target = state.foreground.current_external();
                    let Some(ref fg) = target else {
                        reset_expander_buffer();
                        continue;
                    };
                    if matches_blocked_application(
                        &settings.blocked_applications,
                        Some(&fg.process_name),
                    ) {
                        reset_expander_buffer();
                        continue;
                    }
                    if fg.is_elevated && !crate::win32::foreground::is_current_process_elevated() {
                        reset_expander_buffer();
                        continue;
                    }

                    let Some(item) = state.get_item_detail(&item_id) else {
                        continue;
                    };
                    reset_expander_buffer();

                    let is_en = is_english_language(&settings.language);
                    if !extract_template_fields(&item.content).is_empty() {
                        let _ = send_backspaces(matched_trig.chars().count() + extra_backspace);
                        crate::show_main_window(&app, &state, "quick");
                        let _ = app.emit("expander-prompt-template", item.id);
                        continue;
                    }

                    // Backup previous OS clipboard so expansion doesn't clobber copied items.
                    let prev_clip = if settings.text_expander_restore_clipboard {
                        read_clipboard_snapshot(true)
                            .ok()
                            .filter(|s| !s.excluded_from_history)
                    } else {
                        None
                    };

                    let live = state.read_live_clipboard_text(Some(&item.content));
                    let lookup = |key: &str| {
                        snippet_ids
                            .get(key)
                            .and_then(|sid| state.get_item_detail(sid))
                            .map(|it| it.content)
                    };
                    let render_res = render_template_full(
                        &item.content,
                        &live,
                        &settings.redactor_rules,
                        Some(fg.workspace.as_str()),
                        None,
                        Some(&lookup),
                    );
                    let rendered = render_res.rendered;

                    // Write clipboard BEFORE erasing the trigger so a clipboard failure never destroys user text.
                    if state.write_raw_text_silent(&rendered).is_err() {
                        continue;
                    }
                    let expanded_seq = current_sequence_number();
                    let _ = send_backspaces(matched_trig.chars().count() + extra_backspace);
                    let method = resolve_paste_method(Some(fg), &settings.context_paste);
                    let outcome = send_targeted_paste_with_method(fg, &method, Some(&rendered));

                    if outcome == PasteOutcome::Pasted {
                        if let Some(cursor_back) =
                            render_res.cursor_offset_from_end.filter(|&n| n > 0)
                        {
                            std::thread::sleep(std::time::Duration::from_millis(45));
                            let _ = send_left_arrows(cursor_back);
                        }
                    }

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
                    } else if outcome == PasteOutcome::Pasted {
                        if let Some(prev) = prev_clip {
                            let restore_state = state.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_millis(240));
                                if expanded_seq != 0 && current_sequence_number() != expanded_seq {
                                    return;
                                }
                                if let Some(png) = prev.image_png {
                                    if let Ok(seq) = write_clipboard_image(&png) {
                                        restore_state.mark_self_seq(seq);
                                    }
                                } else if !prev.text.is_empty() {
                                    if let Ok(seq) = write_clipboard_text(
                                        &prev.text,
                                        prev.html.as_deref(),
                                        prev.rtf.as_deref(),
                                    ) {
                                        restore_state.mark_self_seq(seq);
                                    }
                                }
                            });
                        }
                    }

                    let _ = app.emit(
                        "text-expanded",
                        PasteFeedbackNotice {
                            status: "expanded".to_string(),
                            target_app: fg.workspace.clone(),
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
