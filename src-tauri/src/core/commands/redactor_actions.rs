use crate::core::context_paste::resolve_paste_method;
use crate::core::redactor::redact_text_localized;
use crate::core::state::AppState;
use crate::core::template::render_template_with_inputs;
use crate::core::transforms::{detect_smart_actions, execute_smart_action};
use crate::models::{
    is_english_language, RedactionResult, RedactorRules, SmartActionExecResult, SmartActionPreview,
    TemplateRenderResult,
};
use crate::spawn_paste_with_feedback;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn preview_redaction(
    state: State<'_, Arc<AppState>>,
    text: String,
    rules: Option<RedactorRules>,
) -> RedactionResult {
    let settings = state.get_settings();
    let active_rules = rules.unwrap_or(settings.redactor_rules);
    redact_text_localized(
        &text,
        &active_rules,
        is_english_language(&settings.language),
    )
}

#[tauri::command]
pub fn copy_redacted(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
    rules: Option<RedactorRules>,
    paste_after: Option<bool>,
) -> Result<RedactionResult, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let source = if let Some(raw) = raw_text {
        raw
    } else if let Some(ref id) = item_id {
        let item = state.get_item_detail(id);
        item.map(|i| {
            if i.item_type == "image" {
                i.ocr_text.unwrap_or_default()
            } else {
                i.content
            }
        })
        .unwrap_or_default()
    } else {
        state.read_live_clipboard_text(None)
    };

    let settings = state.get_settings();
    let active_rules = rules.unwrap_or(settings.redactor_rules);
    let result = redact_text_localized(
        &source,
        &active_rules,
        is_english_language(&settings.language),
    );
    state.write_raw_text_silent(&result.redacted)?;
    if settings.auto_clear_redacted_seconds > 0 {
        if let Some(status) = state.schedule_clipboard_clear(
            crate::win32::clipboard_monitor::current_sequence_number(),
            settings.auto_clear_redacted_seconds,
            "redacted",
        ) {
            let _ = app.emit("clipboard-clear-scheduled", &status);
        }
    }

    let should_paste = paste_after.unwrap_or(false) && state.get_settings().quick_paste;
    if should_paste {
        let target = state.foreground.take_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        if let Some(target) = target {
            let method = resolve_paste_method(Some(&target), &settings.context_paste);
            let is_en = is_english_language(&settings.language);
            spawn_paste_with_feedback(
                app.clone(),
                target,
                method,
                Some(result.redacted.clone()),
                is_en,
                55,
            );
        }
    }

    Ok(result)
}

// ============================================================================
// Feature 3: Active Foreground Target
// ============================================================================

#[tauri::command]
pub fn get_smart_actions(
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
) -> Vec<SmartActionPreview> {
    if state.is_full_app_locked() {
        return Vec::new();
    }
    let settings = state.get_settings();
    let item = item_id.as_deref().and_then(|id| state.get_item_detail(id));
    let content =
        raw_text.unwrap_or_else(|| item.as_ref().map(|i| i.content.clone()).unwrap_or_default());
    let live_clip = state.read_live_clipboard_text(Some(&content));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);

    detect_smart_actions(
        item.as_ref(),
        &content,
        &settings.redactor_rules,
        &live_clip,
        active_app.as_deref(),
        is_english_language(&settings.language),
    )
}

#[tauri::command]
pub fn run_smart_action(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    item_id: Option<String>,
    raw_text: Option<String>,
    action_id: String,
    paste_after: Option<bool>,
) -> Result<SmartActionExecResult, String> {
    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
    let settings = state.get_settings();
    let item = item_id.as_deref().and_then(|id| state.get_item_detail(id));
    let content =
        raw_text.unwrap_or_else(|| item.as_ref().map(|i| i.content.clone()).unwrap_or_default());
    let live_clip = state.read_live_clipboard_text(Some(&content));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);

    let (title, output) = execute_smart_action(
        item.as_ref(),
        &content,
        &action_id,
        &settings.redactor_rules,
        &live_clip,
        active_app.as_deref(),
        is_english_language(&settings.language),
    )?;

    state.write_raw_text_silent(&output)?;

    let do_paste = paste_after.unwrap_or(false) && settings.quick_paste;
    if do_paste {
        let target = state.foreground.take_quick_paste_target();
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.hide();
        }
        if let Some(target) = target {
            let method = resolve_paste_method(Some(&target), &settings.context_paste);
            let is_en = is_english_language(&settings.language);
            spawn_paste_with_feedback(app.clone(), target, method, Some(output.clone()), is_en, 55);
        }
    }

    Ok(SmartActionExecResult {
        action_id,
        title,
        output,
        pasted: do_paste,
    })
}

// ============================================================================
// Feature 5: Dynamic Prompt Templates & Auto-Advance Paste Queue
// ============================================================================

#[tauri::command]
pub fn render_template_preview(
    state: State<'_, Arc<AppState>>,
    template: String,
    template_inputs: Option<std::collections::HashMap<String, String>>,
) -> TemplateRenderResult {
    let settings = state.get_settings();
    let live = state.read_live_clipboard_text(Some(&template));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);
    render_template_with_inputs(
        &template,
        &live,
        &settings.redactor_rules,
        active_app.as_deref(),
        template_inputs.as_ref(),
    )
}
