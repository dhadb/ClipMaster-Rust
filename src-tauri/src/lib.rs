pub mod core;
pub mod models;
pub mod storage;
pub mod win32;

use crate::core::commands;
use crate::core::context_paste::resolve_paste_method;
use crate::core::redactor::{redact_panic_payload, redact_text_localized};
use crate::core::state::AppState;
use crate::core::updater;
use crate::models::{is_english_language, HotkeyStatus, PasteFeedbackNotice, Settings};
use crate::win32::clipboard_monitor::start_clipboard_listener;
use crate::win32::foreground::ForegroundTarget;
use crate::win32::ocr::OcrWorker;
use crate::win32::quick_paste::{send_targeted_paste_with_method, PasteOutcome};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

fn normalize_shortcut(raw: &str) -> String {
    raw.replace("CommandOrControl", "Control")
        .replace("CmdOrCtrl", "Control")
        .trim()
        .to_string()
}

pub(crate) fn spawn_paste_with_feedback(
    app: AppHandle,
    target: ForegroundTarget,
    method: String,
    text_for_typing: Option<String>,
    is_en: bool,
    delay_ms: u64,
) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        match send_targeted_paste_with_method(&target, &method, text_for_typing.as_deref()) {
            PasteOutcome::BlockedByUipi => {
                let _ = app.emit(
                    "paste-feedback",
                    PasteFeedbackNotice {
                        status: "blocked-uipi".to_string(),
                        target_app: target.workspace.clone(),
                        message: if is_en {
                            "Target runs as Administrator — content copied to clipboard, press Ctrl+V manually.".to_string()
                        } else {
                            "目标为管理员窗口，内容已写入剪贴板，请手动 Ctrl+V".to_string()
                        },
                    },
                );
            }
            PasteOutcome::SendFailed => {
                let _ = app.emit(
                    "paste-feedback",
                    PasteFeedbackNotice {
                        status: "send-failed".to_string(),
                        target_app: target.workspace.clone(),
                        message: if is_en {
                            "Auto-paste failed — content is ready in the clipboard.".to_string()
                        } else {
                            "自动粘贴失败，内容已写入剪贴板，请手动粘贴".to_string()
                        },
                    },
                );
            }
            PasteOutcome::Pasted | PasteOutcome::NoValidTarget => {}
        }
    });
}

pub fn apply_window_vibrancy(window: &WebviewWindow, enabled: bool, theme: &str) {
    #[cfg(windows)]
    {
        let _ = window_vibrancy::clear_mica(window);
        let _ = window_vibrancy::clear_acrylic(window);
        if !enabled {
            return;
        }
        let is_light = theme == "light";
        // Prefer Win11 Mica; gracefully fallback to subtle Acrylic on Win10
        if window_vibrancy::apply_mica(window, Some(!is_light)).is_err() {
            let tint = if is_light {
                Some((248, 250, 252, 215))
            } else {
                Some((18, 20, 26, 200))
            };
            let _ = window_vibrancy::apply_acrylic(window, tint);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, enabled, theme);
    }
}

struct SuppressMoveGuard<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for SuppressMoveGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

pub fn compute_quick_position_for_window(
    win: &tauri::WebviewWindow,
    state: &AppState,
) -> Option<(i32, i32)> {
    let settings = state.get_settings();
    let saved =
        (*state.last_quick_pos.lock()).or_else(|| settings.last_quick_x.zip(settings.last_quick_y));
    // Resolve DPI from the target monitor rather than the hidden window's previous monitor.
    let target_anchor =
        crate::win32::window_position::anchor_point_for_mode(&settings.quick_paste_position, saved);
    let scale = target_anchor
        .and_then(|(ax, ay)| {
            win.available_monitors().ok().and_then(|monitors| {
                monitors.into_iter().find_map(|m| {
                    let mp = m.position();
                    let ms = m.size();
                    let in_x = ax >= mp.x && ax < mp.x + ms.width as i32;
                    let in_y = ay >= mp.y && ay < mp.y + ms.height as i32;
                    (in_x && in_y).then(|| m.scale_factor())
                })
            })
        })
        .unwrap_or_else(|| win.scale_factor().unwrap_or(1.0));
    let phys_w = ((settings.window_width.max(480)) as f64 * scale).round() as i32;
    let phys_h = ((settings.window_height.max(640)) as f64 * scale).round() as i32;
    crate::win32::window_position::compute_quick_paste_position(
        &settings.quick_paste_position,
        phys_w,
        phys_h,
        saved,
    )
}

pub fn apply_window_mode(app: &AppHandle, state: &Arc<AppState>, mode: &str) {
    apply_window_mode_at(app, state, mode, None);
}

pub fn apply_window_mode_at(
    app: &AppHandle,
    state: &Arc<AppState>,
    mode: &str,
    phys_pos: Option<(i32, i32)>,
) {
    let normalized = if mode == "quick" { "quick" } else { "library" };
    *state.view_mode.write() = normalized.to_string();

    if let Some(win) = app.get_webview_window("main") {
        // Ignore OS move notifications emitted by programmatic repositioning/centering
        // so switching modes never clobbers the user's saved `remember-last` coordinates.
        state
            .suppress_move_record
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let _move_guard = SuppressMoveGuard(&state.suppress_move_record);

        if win.is_maximized().unwrap_or(false) {
            let _ = win.unmaximize();
        }
        let settings = state.get_settings();
        let (target_w, target_h, min_w, min_h, on_top) = if normalized == "quick" {
            (
                (settings.window_width.max(480)) as f64,
                (settings.window_height.max(640)) as f64,
                420.0,
                480.0,
                true,
            )
        } else {
            (1100.0, 720.0, 860.0, 580.0, false)
        };
        let _ = win.set_min_size(Some(LogicalSize::new(min_w, min_h)));
        // Move to the target monitor first so subsequent logical sizing uses the target DPI,
        // then re-apply position in case WM_DPICHANGED shifted the frame during resize.
        if let Some((x, y)) = phys_pos {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        }
        let _ = win.set_size(LogicalSize::new(target_w, target_h));
        let _ = win.set_always_on_top(on_top);
        if let Some((x, y)) = phys_pos {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        } else {
            let _ = win.center();
        }
        let _ = app.emit("window-mode", normalized);
    }
}

pub(crate) fn emit_lock_side_effects(
    app: &AppHandle,
    state: &AppState,
    status: &crate::models::AppLockStatus,
) {
    let _ = app.emit("app-lock-changed", status);
    if status.locked {
        let _ = app.emit("history-delta", &crate::models::HistoryDelta::reset(&[]));
    }
    let _ = app.emit("paste-queue-updated", &state.paste_queue.snapshot());
    *state.capture_snapshot.lock() = None;
    let _ = state
        .capture_restore_main
        .swap(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(cap) = app.get_webview_window("capture") {
        let _ = cap.close();
    }
    state.pinned_cards.write().clear();
    for (label, win) in app.webview_windows() {
        if label.starts_with("pin-") {
            let _ = win.close();
        }
    }
    state.lan_transfer.stop();
}

pub fn show_main_window(app: &AppHandle, state: &Arc<AppState>, mode: &str) {
    if !state.is_full_app_locked() {
        state.touch_activity();
    }
    if let Some(win) = app.get_webview_window("main") {
        let already_visible = win.is_visible().unwrap_or(false);
        if !already_visible {
            state.foreground.capture_quick_paste_target();
        }
        let pos = if mode == "quick" {
            compute_quick_position_for_window(&win, state)
        } else {
            None
        };
        let target = state.foreground.peek_quick_paste_target();
        let _ = app.emit("active-target-changed", &target);
        apply_window_mode_at(app, state, mode, pos);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn toggle_main_window(app: &AppHandle, state: &Arc<AppState>, mode: &str) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) {
            if *state.view_mode.read() == "quick" {
                state.flush_quick_window_position();
            }
            state.foreground.clear_quick_paste_target();
            let _ = win.hide();
        } else {
            show_main_window(app, state, mode);
        }
    }
}

pub fn register_app_hotkeys(app: &AppHandle, settings: &Settings) -> HotkeyStatus {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut conflicts = Vec::new();

    let main_hk = normalize_shortcut(&settings.hotkey);
    let search_hk = normalize_shortcut(&settings.search_hotkey);
    let clear_hk = normalize_shortcut(&settings.clear_hotkey);
    let redact_hk = normalize_shortcut(&settings.redact_hotkey);
    let plain_paste_hk = normalize_shortcut(&settings.plain_paste_hotkey);
    let pause_toggle_hk = normalize_shortcut(&settings.pause_toggle_hotkey);
    let capture_ocr_hk = normalize_shortcut(&settings.capture_ocr_hotkey);

    let is_en = is_english_language(&settings.language);
    let main_ok = {
        let app_handle = app.clone();
        gs.on_shortcut(main_hk.as_str(), move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                    toggle_main_window(&app_handle, &st, "quick");
                }
            }
        })
        .is_ok()
    };
    if !main_ok {
        conflicts.push(if is_en {
            format!("{} (may be in use by another app)", settings.hotkey)
        } else {
            format!("{} (可能被其他程序占用)", settings.hotkey)
        });
    }

    let search_ok = {
        let app_handle = app.clone();
        gs.on_shortcut(search_hk.as_str(), move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                    show_main_window(&app_handle, &st, "quick");
                    let _ = app_handle.emit("focus-search", ());
                }
            }
        })
        .is_ok()
    };
    if !search_ok {
        conflicts.push(settings.search_hotkey.clone());
    }

    let clear_ok = if clear_hk.is_empty() {
        false
    } else {
        let app_handle = app.clone();
        let ok = gs
            .on_shortcut(clear_hk.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                        if st.is_full_app_locked() {
                            return;
                        }
                        let delta = st.clear_history(false);
                        let _ = app_handle.emit("history-delta", &delta);
                    }
                }
            })
            .is_ok();
        if !ok {
            conflicts.push(settings.clear_hotkey.clone());
        }
        ok
    };

    let redact_ok = if redact_hk.is_empty() {
        false
    } else {
        let app_handle = app.clone();
        let ok = gs
            .on_shortcut(redact_hk.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                        if st.is_full_app_locked() {
                            return;
                        }
                        let target = st.foreground.current_external();
                        let live = st.read_live_clipboard_text(None);
                        if !live.trim().is_empty() {
                            let s = st.get_settings();
                            let result = redact_text_localized(
                                &live,
                                &s.redactor_rules,
                                is_english_language(&s.language),
                            );
                            if st.write_raw_text_silent(&result.redacted).is_ok() {
                                if s.auto_clear_redacted_seconds > 0 {
                                    if let Some(status) = st.schedule_clipboard_clear(
                                        crate::win32::clipboard_monitor::current_sequence_number(),
                                        s.auto_clear_redacted_seconds,
                                        "redacted",
                                    ) {
                                        let _ =
                                            app_handle.emit("clipboard-clear-scheduled", &status);
                                    }
                                }
                                let _ = app_handle.emit("redactor-pasted", &result);
                                if let Some(fg) = target {
                                    let method = resolve_paste_method(Some(&fg), &s.context_paste);
                                    let en = is_english_language(&s.language);
                                    spawn_paste_with_feedback(
                                        app_handle.clone(),
                                        fg,
                                        method,
                                        Some(result.redacted.clone()),
                                        en,
                                        60,
                                    );
                                }
                            }
                        }
                    }
                }
            })
            .is_ok();
        if !ok {
            conflicts.push(settings.redact_hotkey.clone());
        }
        ok
    };

    let plain_paste_ok = if plain_paste_hk.is_empty() {
        false
    } else {
        let app_handle = app.clone();
        let ok = gs
            .on_shortcut(plain_paste_hk.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                        if st.is_full_app_locked() {
                            return;
                        }
                        let target = st.foreground.current_external();
                        let live = st.read_live_clipboard_text(None);
                        if !live.trim().is_empty() && st.write_raw_text_silent(&live).is_ok() {
                            let _ = app_handle.emit("plain-pasted", ());
                            if let Some(fg) = target {
                                let s = st.get_settings();
                                let method = resolve_paste_method(Some(&fg), &s.context_paste);
                                let en = is_english_language(&s.language);
                                spawn_paste_with_feedback(
                                    app_handle.clone(),
                                    fg,
                                    method,
                                    Some(live.clone()),
                                    en,
                                    60,
                                );
                            }
                        }
                    }
                }
            })
            .is_ok();
        if !ok {
            conflicts.push(settings.plain_paste_hotkey.clone());
        }
        ok
    };

    let pause_toggle_ok = if pause_toggle_hk.is_empty() {
        false
    } else {
        let app_handle = app.clone();
        let ok = gs
            .on_shortcut(pause_toggle_hk.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some(st) = app_handle.try_state::<Arc<AppState>>() {
                        if st.is_full_app_locked() {
                            return;
                        }
                        let ps = if st.get_privacy_state().paused {
                            st.resume_monitoring()
                        } else {
                            st.pause_monitoring("until-resume", None)
                        };
                        let _ = app_handle.emit("privacy-updated", &ps);
                    }
                }
            })
            .is_ok();
        if !ok {
            conflicts.push(settings.pause_toggle_hotkey.clone());
        }
        ok
    };

    let capture_ocr_ok = if capture_ocr_hk.is_empty() {
        false
    } else {
        let app_handle = app.clone();
        let ok = gs
            .on_shortcut(capture_ocr_hk.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    let h = app_handle.clone();
                    std::thread::spawn(move || {
                        if let Some(st) = h.try_state::<Arc<AppState>>() {
                            let _ =
                                commands::images_ocr::start_screen_capture_inner(&h, &st, "ocr");
                        }
                    });
                }
            })
            .is_ok();
        if !ok {
            conflicts.push(settings.capture_ocr_hotkey.clone());
        }
        ok
    };

    HotkeyStatus {
        hotkey: settings.hotkey.clone(),
        hotkey_active: main_ok,
        search_hotkey: settings.search_hotkey.clone(),
        search_hotkey_active: search_ok,
        clear_hotkey: settings.clear_hotkey.clone(),
        clear_hotkey_active: clear_ok,
        redact_hotkey: settings.redact_hotkey.clone(),
        redact_hotkey_active: redact_ok,
        plain_paste_hotkey: settings.plain_paste_hotkey.clone(),
        plain_paste_hotkey_active: plain_paste_ok,
        pause_toggle_hotkey: settings.pause_toggle_hotkey.clone(),
        pause_toggle_hotkey_active: pause_toggle_ok,
        capture_ocr_hotkey: settings.capture_ocr_hotkey.clone(),
        capture_ocr_hotkey_active: capture_ocr_ok,
        is_coexistence_mode: settings.hotkey.to_lowercase().starts_with("alt+"),
        conflict_message: if conflicts.is_empty() {
            None
        } else {
            Some(conflicts.join(if is_en { ", " } else { "、" }))
        },
    }
}

/// Localized labels for the tray menu and tooltip.
struct TrayText {
    quick: &'static str,
    library: &'static str,
    pause5: &'static str,
    resume: &'static str,
    stop_queue: &'static str,
    settings: &'static str,
    quit: &'static str,
    tooltip: &'static str,
}

/// Resolve tray labels from the user's `settings.language`. `en-US`/`en*` maps
/// to English; `system` (the default) and any unrecognized value fall back to
/// Chinese, matching the app's Chinese-first default.
fn tray_text(language: &str) -> TrayText {
    if is_english_language(language) {
        TrayText {
            quick: "Quick Paste",
            library: "Open Library",
            pause5: "Pause monitoring 5 min",
            resume: "Resume clipboard monitoring",
            stop_queue: "Stop paste queue",
            settings: "Settings & data import",
            quit: "Quit ClipMaster",
            tooltip: "ClipMaster · Local privacy clipboard",
        }
    } else {
        TrayText {
            quick: "快速粘贴面板",
            library: "打开资料库",
            pause5: "暂停监控 5 分钟",
            resume: "恢复剪贴板监控",
            stop_queue: "停止连填队列",
            settings: "设置与数据导入",
            quit: "退出 ClipMaster",
            tooltip: "ClipMaster · 本地隐私剪贴板",
        }
    }
}

fn build_tray_menu(app: &AppHandle, language: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let t = tray_text(language);
    let quick_item = MenuItem::with_id(app, "tray-quick", t.quick, true, None::<&str>)?;
    let library_item = MenuItem::with_id(app, "tray-library", t.library, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let pause5_item = MenuItem::with_id(app, "tray-pause-5", t.pause5, true, None::<&str>)?;
    let resume_item = MenuItem::with_id(app, "tray-resume", t.resume, true, None::<&str>)?;
    let stop_queue_item =
        MenuItem::with_id(app, "tray-stop-queue", t.stop_queue, true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let settings_item = MenuItem::with_id(app, "tray-settings", t.settings, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", t.quit, true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &quick_item,
            &library_item,
            &sep1,
            &pause5_item,
            &resume_item,
            &stop_queue_item,
            &sep2,
            &settings_item,
            &quit_item,
        ],
    )
}

/// Rebuild the tray menu and tooltip after the UI language changes. Item ids are
/// stable, so the existing menu-event handler keeps working unchanged.
pub fn refresh_tray(app: &AppHandle, language: &str) {
    // The tray icon / menu own HWND-backed resources on Windows. `refresh_tray`
    // is called from `update_settings`, which runs on a worker thread, so the
    // rebuild must be dispatched onto the main thread. `setup_tray` (already on
    // the main thread) builds the initial menu directly and is unchanged.
    let handle = app.clone();
    let language = language.to_string();
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = handle.tray_by_id("clipmaster-rust-tray") else {
            return;
        };
        if let Ok(menu) = build_tray_menu(&handle, &language) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(tray_text(&language).tooltip));
    });
}

fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let language = app
        .try_state::<Arc<AppState>>()
        .map(|s| s.get_settings().language)
        .unwrap_or_else(|| "zh-CN".to_string());
    let menu = build_tray_menu(app.handle(), &language)?;
    let tooltip = tray_text(&language).tooltip;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("default window icon must be bundled");

    let _tray = TrayIconBuilder::with_id("clipmaster-rust-tray")
        .icon(icon)
        .tooltip(tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let Some(state) = app.try_state::<Arc<AppState>>() else {
                return;
            };
            match event.id.as_ref() {
                "tray-quick" => show_main_window(app, &state, "quick"),
                "tray-library" => show_main_window(app, &state, "library"),
                "tray-pause-5" => {
                    if state.is_full_app_locked() {
                        return;
                    }
                    let ps = state.pause_monitoring("timed", Some(5));
                    let _ = app.emit("privacy-updated", &ps);
                }
                "tray-resume" => {
                    if state.is_full_app_locked() {
                        return;
                    }
                    let ps = state.resume_monitoring();
                    let _ = app.emit("privacy-updated", &ps);
                }
                "tray-stop-queue" => {
                    if state.is_full_app_locked() {
                        return;
                    }
                    let qs = state.paste_queue.stop();
                    let _ = app.emit("paste-queue-updated", &qs);
                }
                "tray-settings" => {
                    show_main_window(app, &state, "library");
                    if !state.is_full_app_locked() {
                        let _ = app.emit("show-settings", ());
                    }
                }
                "tray-quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    toggle_main_window(app, &state, "quick");
                }
            }
        })
        .build(app)?;

    Ok(())
}

/// Install a panic hook that records the panic location and payload through the
/// logging backend before the process aborts (`panic = "abort"` in release).
/// The previously installed (default) hook is still invoked so the stderr output
/// and abort behaviour are preserved — this only adds a durable log entry.
///
/// The payload is redacted and truncated before it is written, so clipboard text
/// or secrets carried by a panic message never land on disk verbatim. The hook
/// runs mid-panic, so it only uses non-blocking accessors (`try_state` /
/// `try_read`): if the state or its lock is unavailable it falls back to a
/// conservative built-in redaction instead of risking a deadlock.
fn install_panic_hook(app: AppHandle) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown>".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "<non-string panic payload>".to_string()
        };
        let rules = app
            .try_state::<Arc<AppState>>()
            .and_then(|st| st.settings.try_read().map(|s| s.redactor_rules.clone()));
        let safe = redact_panic_payload(&payload, rules.as_ref());
        log::error!("panic at {location}: {safe}");
        previous(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    updater::cleanup_stale_portable_old_exe();
    let (boot_data_dir, boot_portable) = crate::core::state::resolve_data_dir();
    if boot_portable && std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
        let wv2_dir = boot_data_dir.join("webview2");
        let _ = std::fs::create_dir_all(&wv2_dir);
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", wv2_dir);
    }
    let log_target = if boot_portable {
        let log_dir = boot_data_dir.join("logs");
        let _ = std::fs::create_dir_all(&log_dir);
        tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Folder {
            path: log_dir,
            file_name: Some("clipmaster".to_string()),
        })
    } else {
        tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
            file_name: Some("clipmaster".to_string()),
        })
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(state) = app.try_state::<Arc<AppState>>() {
                show_main_window(app, &state, "library");
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    log_target,
                ])
                .level(log::LevelFilter::Info)
                // Cap log growth: roll the file at 5 MB and keep the 3 newest
                // rotated files, using local time for timestamps/filenames.
                .max_file_size(5 * 1024 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(3))
                .timezone_strategy(tauri_plugin_log::TimezoneStrategy::UseLocal)
                .build(),
        )
        .setup(|app| {
            // Logging backend is initialized by the plugin before setup runs, so a
            // panic from here on (including the state/db init below) is persisted.
            let handle = app.handle().clone();
            install_panic_hook(handle.clone());

            let fg_handle = handle.clone();
            let on_fg_change =
                Arc::new(move |target: &crate::win32::foreground::ForegroundTarget| {
                    crate::core::text_expander::reset_expander_buffer();
                    if let Some(state) = fg_handle.try_state::<Arc<AppState>>() {
                        if state.check_pause_auto_resume(Some(target)) {
                            let _ = fg_handle.emit("privacy-updated", state.get_privacy_state());
                        }
                    }
                });

            let state = Arc::new(
                AppState::initialize(Some(on_fg_change))
                    .expect("Failed to initialize ClipMaster Rust state"),
            );

            // Start zero-bloat WinRT offline OCR background worker
            let ocr_handle = handle.clone();
            let ocr_state = state.clone();
            let init_ocr_lang = state.get_settings().ocr_language;
            let ocr_worker = OcrWorker::start(
                init_ocr_lang,
                Arc::new(move |item_id, text| {
                    if let Some(delta) = ocr_state.set_item_ocr(&item_id, text) {
                        if !ocr_state.is_full_app_locked() {
                            let _ = ocr_handle.emit("history-delta", &delta);
                        }
                    }
                }),
            );
            state.attach_ocr_worker(ocr_worker);

            app.manage(state.clone());

            // Setup Tray
            setup_tray(app)?;

            // Register Hotkeys
            let settings = state.get_settings();
            let hk_status = register_app_hotkeys(&handle, &settings);
            *state.hotkey_status.write() = hk_status;

            if settings.text_expander_enabled {
                crate::core::text_expander::set_text_expander_enabled(
                    true,
                    state.clone(),
                    handle.clone(),
                );
            }

            // Configure main window vibrancy & close/blur behavior
            if let Some(win) = app.get_webview_window("main") {
                apply_window_vibrancy(&win, settings.vibrancy_enabled, &settings.theme);

                let win_handle = handle.clone();
                let win_state = state.clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. }
                        if win_state.get_settings().minimize_to_tray =>
                    {
                        api.prevent_close();
                        win_state.lan_transfer.stop();
                        if let Some(w) = win_handle.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                    WindowEvent::Moved(pos)
                        if *win_state.view_mode.read() == "quick"
                            && !win_state
                                .suppress_move_record
                                .load(std::sync::atomic::Ordering::SeqCst) =>
                    {
                        if let Some(w) = win_handle.get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                *win_state.last_quick_pos.lock() = Some((pos.x, pos.y));
                            }
                        }
                    }
                    WindowEvent::Focused(true) if !win_state.is_full_app_locked() => {
                        win_state.touch_activity();
                    }
                    WindowEvent::Focused(false) => {
                        // Auto-hide on blur ONLY in Quick Paste mode (keeps Library comfortable to work in!)
                        let in_quick = *win_state.view_mode.read() == "quick";
                        if in_quick && win_state.get_settings().minimize_to_tray {
                            win_state.flush_quick_window_position();
                            win_state.foreground.clear_quick_paste_target();
                            if let Some(w) = win_handle.get_webview_window("main") {
                                let _ = w.hide();
                            }
                        }
                    }
                    _ => {}
                });

                // Show window on initial launch unless started with --silent
                let silent = std::env::args().any(|a| a == "--silent");
                if !silent {
                    apply_window_mode(&handle, &state, "library");
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }

            // Start zero-polling Win32 clipboard event listener
            let clip_handle = handle.clone();
            let clip_state = state.clone();
            start_clipboard_listener(Arc::new(move || {
                let (hist_delta, priv_changed) = clip_state.handle_clipboard_update();
                if let Some(delta) = hist_delta {
                    if !clip_state.is_full_app_locked() {
                        let _ = clip_handle.emit("history-delta", &delta);
                    }
                }
                if priv_changed {
                    let _ = clip_handle.emit("privacy-updated", clip_state.get_privacy_state());
                }
                let clear_st = clip_state.get_clipboard_clear_status();
                if clear_st.active {
                    let _ = clip_handle.emit("clipboard-clear-scheduled", &clear_st);
                }
            }));

            // Listen for Windows session lock (Win+L) to auto-lock app/vault.
            let lock_handle = handle.clone();
            let lock_state = state.clone();
            crate::win32::auth::start_session_lock_listener(Arc::new(move || {
                let s = lock_state.get_settings();
                if s.app_lock_enabled && s.app_lock_on_session_lock {
                    let status = lock_state.lock_app_now();
                    emit_lock_side_effects(&lock_handle, &lock_state, &status);
                }
            }));

            // Lightweight background housekeeping timer (1s tick for clipboard auto-clear & idle lock;
            // every 3s for timed pause auto-resume, daily counter rollover, deferred image deletes, drag cleanup).
            let bg_handle = handle.clone();
            let bg_state = state.clone();
            std::thread::Builder::new()
                .name("clipmaster-housekeeping".to_string())
                .spawn(move || {
                    let mut tick: u64 = 0;
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        tick = tick.wrapping_add(1);
                        if bg_state.check_and_execute_clipboard_clear() {
                            let _ = bg_handle.emit("clipboard-auto-cleared", true);
                        }
                        if bg_state.check_idle_auto_lock() {
                            let status = bg_state.get_app_lock_status();
                            emit_lock_side_effects(&bg_handle, &bg_state, &status);
                        }
                        if tick.is_multiple_of(3) {
                            bg_state.flush_expired_image_deletes();
                            crate::win32::drag_drop::cleanup_expired_drag_temp_files();
                            let rolled = bg_state.refresh_daily_counter();
                            let resumed = bg_state.check_pause_auto_resume(None);
                            if rolled || resumed {
                                let _ =
                                    bg_handle.emit("privacy-updated", bg_state.get_privacy_state());
                            }
                            if bg_state.paste_queue.check_idle_timeout() {
                                let _ = bg_handle
                                    .emit("paste-queue-updated", bg_state.paste_queue.snapshot());
                            }
                        }
                    }
                })
                .ok();

            // Event-driven folder-sync watcher (ReadDirectoryChangesW + 500ms debounce)
            // backed by a low-frequency 15s fallback wake so SMB/cloud drives still converge.
            state.attach_folder_watcher();
            let sync_handle = handle.clone();
            let sync_state = state.clone();
            std::thread::Builder::new()
                .name("clipmaster-folder-sync".to_string())
                .spawn(move || {
                    let wake = sync_state.sync_wake.clone();
                    loop {
                        let (lock, cvar) = &*wake;
                        if let Ok(guard) = lock.lock() {
                            let (mut g, _) = cvar
                                .wait_timeout_while(
                                    guard,
                                    std::time::Duration::from_secs(15),
                                    |ready| !*ready,
                                )
                                .unwrap_or_else(|e| e.into_inner());
                            *g = false;
                        }
                        let (hist_delta, cfg_changed) = sync_state.run_folder_sync_if_due();
                        if cfg_changed {
                            let _ = sync_handle.emit("settings-updated", sync_state.get_settings());
                        }
                        if let Some(delta) = hist_delta {
                            if !sync_state.is_full_app_locked() {
                                let _ = sync_handle.emit("history-delta", &delta);
                            }
                        }
                    }
                })
                .ok();

            // Background update checker. Respects the user's settings and emits
            // `update-available` when a newer release exists. Never auto-downloads
            // or installs anything.
            let upd_handle = handle.clone();
            let upd_state = state.clone();
            std::thread::Builder::new()
                .name("clipmaster-update-check".to_string())
                .spawn(move || {
                    // None => check on the first tick; Some(t) => check at t.
                    let mut next_due: Option<std::time::Instant> = None;
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(60));
                        let settings = upd_state.get_settings();
                        if !settings.auto_check_updates {
                            next_due = None;
                            continue;
                        }
                        let interval = std::time::Duration::from_secs(
                            (settings.update_check_interval_hours.max(1) as u64) * 3600,
                        );
                        let due = match next_due {
                            None => true,
                            Some(t) => std::time::Instant::now() >= t,
                        };
                        if !due {
                            continue;
                        }
                        let current = upd_handle.package_info().version.to_string();
                        match updater::fetch_latest(&current, upd_state.portable_mode) {
                            Ok(info) => {
                                if info.available {
                                    let _ = upd_handle.emit("update-available", &info);
                                }
                                next_due = Some(std::time::Instant::now() + interval);
                            }
                            Err(_) => {
                                // Retry sooner than a full interval after a failure
                                // (offline / rate limited).
                                next_due = Some(
                                    std::time::Instant::now() + std::time::Duration::from_secs(300),
                                );
                            }
                        }
                    }
                })
                .ok();

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::history::get_history,
            commands::history::get_item_detail,
            commands::history::search_history_ids,
            commands::settings_window::get_settings,
            commands::settings_window::get_privacy_state,
            commands::settings_window::get_app_version,
            commands::updater::check_update,
            commands::updater::download_update,
            commands::updater::launch_installer,
            commands::settings_window::get_data_security_status,
            commands::settings_window::get_storage_health,
            commands::settings_window::get_hotkey_status,
            commands::settings_window::update_settings,
            commands::settings_window::apply_hotkey_preset,
            commands::history::copy_to_clipboard,
            commands::history::create_item,
            commands::history::update_item,
            commands::history::update_item_tags,
            commands::history::toggle_pin,
            commands::history::toggle_favorite,
            commands::history::batch_update_items,
            commands::history::delete_item,
            commands::history::delete_items,
            commands::history::restore_items,
            commands::history::clear_history,
            commands::history::clear_all_history,
            commands::backup_sync::export_backup_json,
            commands::backup_sync::import_history,
            commands::settings_window::pause_monitoring,
            commands::settings_window::resume_monitoring,
            commands::images_ocr::get_image_data_url,
            commands::images_ocr::get_image_info,
            commands::images_ocr::save_image_as,
            commands::images_ocr::cleanup_image_cache,
            commands::backup_sync::inspect_legacy_electron_data,
            commands::backup_sync::import_legacy_electron_data,
            commands::settings_window::open_external_url,
            commands::settings_window::show_file_in_folder,
            commands::settings_window::set_window_mode,
            commands::settings_window::minimize_window,
            commands::settings_window::close_window,
            commands::settings_window::toggle_maximize,
            commands::images_ocr::get_ocr_status,
            commands::images_ocr::run_ocr_for_item,
            commands::images_ocr::backfill_image_ocr,
            commands::redactor_actions::preview_redaction,
            commands::redactor_actions::copy_redacted,
            commands::settings_window::get_active_target,
            commands::redactor_actions::get_smart_actions,
            commands::redactor_actions::run_smart_action,
            commands::redactor_actions::render_template_preview,
            commands::paste_queue::get_paste_queue_state,
            commands::paste_queue::start_paste_queue,
            commands::paste_queue::advance_paste_queue,
            commands::paste_queue::step_back_paste_queue,
            commands::paste_queue::stop_paste_queue,
            commands::settings_window::get_log_dir,
            commands::settings_window::open_log_dir,
            commands::settings_window::export_diagnostics,
            commands::settings_window::validate_regex,
            commands::images_ocr::detect_image_sensitive_regions,
            commands::images_ocr::apply_image_redaction,
            commands::backup_sync::export_encrypted_backup,
            commands::backup_sync::import_encrypted_backup,
            commands::backup_sync::get_sync_status,
            commands::backup_sync::configure_folder_sync,
            commands::backup_sync::run_folder_sync,
            commands::backup_sync::disable_folder_sync,
            commands::history::diff_texts,
            commands::history::start_native_drag,
            commands::images_ocr::generate_qr_svg,
            commands::images_ocr::decode_qr_from_item,
            commands::images_ocr::start_screen_capture,
            commands::images_ocr::get_capture_preview,
            commands::images_ocr::complete_screen_capture,
            commands::images_ocr::cancel_screen_capture,
            commands::pin_window::pin_item_to_screen,
            commands::pin_window::get_pin_card,
            commands::pin_window::copy_pin_card,
            commands::pin_window::close_pin_window,
            commands::settings_window::get_clipboard_clear_status,
            commands::settings_window::clear_system_clipboard_now,
            commands::settings_window::get_app_lock_status,
            commands::settings_window::configure_app_lock,
            commands::settings_window::lock_app_now,
            commands::settings_window::unlock_app,
            commands::history::get_vault_items,
            commands::history::toggle_item_vault,
            commands::backup_sync::list_sync_devices,
            commands::backup_sync::delete_sync_device_snapshot,
            commands::lan_transfer::start_lan_transfer,
            commands::lan_transfer::stop_lan_transfer,
            commands::lan_transfer::get_lan_transfer_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ClipMaster Rust");
}
