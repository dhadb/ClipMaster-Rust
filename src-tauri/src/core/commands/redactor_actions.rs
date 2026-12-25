use crate::core::context_paste::resolve_paste_method;
use crate::core::redactor::redact_text_localized;
use crate::core::state::AppState;
use crate::core::template::render_template_with_inputs;
use crate::core::transforms::{
    detect_smart_actions, execute_smart_action, run_custom_chain, run_local_script,
};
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
    state.touch_activity();
    let source = if let Some(raw) = raw_text {
        raw
    } else if let Some(ref id) = item_id {
        let item = state
            .get_item_detail(id)
            .ok_or_else(|| "Item not found or locked".to_string())?;
        if item.item_type == "image" {
            item.ocr_text.unwrap_or_default()
        } else {
            item.content
        }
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
    state.touch_activity();
    let settings = state.get_settings();
    let item = item_id.as_deref().and_then(|id| state.get_item_detail(id));
    let content =
        raw_text.unwrap_or_else(|| item.as_ref().map(|i| i.content.clone()).unwrap_or_default());
    let live_clip = state.read_live_clipboard_text(Some(&content));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);

    let mut actions = detect_smart_actions(
        item.as_ref(),
        &content,
        &settings.redactor_rules,
        &live_clip,
        active_app.as_deref(),
        is_english_language(&settings.language),
    );
    let is_en = is_english_language(&settings.language);
    if !content.trim().is_empty() && item.as_ref().is_none_or(|i| i.item_type != "image") {
        for chain in &settings.custom_transform_chains {
            if !chain.enabled {
                continue;
            }
            if let Ok(preview) = run_custom_chain(&content, chain, &settings.redactor_rules) {
                let short: String = preview.chars().take(240).collect();
                actions.push(SmartActionPreview {
                    id: format!("chain:{}", chain.id),
                    category: if is_en { "Chain" } else { "规则链" }.to_string(),
                    title: chain.name.clone(),
                    subtitle: if is_en {
                        format!("{} step(s)", chain.steps.len())
                    } else {
                        format!("{} 步自定义转换", chain.steps.len())
                    },
                    preview: short,
                    badge: Some("Chain".to_string()),
                });
            }
        }
        if settings.custom_scripts_enabled {
            for script in &settings.local_script_actions {
                if !script.enabled {
                    continue;
                }
                let cmd_display = if script.args.is_empty() {
                    script.command.clone()
                } else {
                    format!("{} {}", script.command, script.args.join(" "))
                };
                // Scripts are NEVER executed during preview.
                actions.push(SmartActionPreview {
                    id: format!("script:{}", script.id),
                    category: if is_en { "Script" } else { "脚本" }.to_string(),
                    title: script.name.clone(),
                    subtitle: if is_en {
                        "Runs locally on confirm (stdin → stdout)".to_string()
                    } else {
                        "确认执行后在本地运行 (stdin → stdout)".to_string()
                    },
                    preview: cmd_display,
                    badge: Some("CLI".to_string()),
                });
            }
        }
    }
    actions
}

#[tauri::command]
pub async fn run_smart_action(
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
    state.touch_activity();
    let settings = state.get_settings();
    let item = if raw_text.is_none() {
        if let Some(ref id) = item_id {
            Some(
                state
                    .get_item_detail(id)
                    .ok_or_else(|| "Item not found or locked".to_string())?,
            )
        } else {
            None
        }
    } else {
        item_id.as_deref().and_then(|id| state.get_item_detail(id))
    };
    let content =
        raw_text.unwrap_or_else(|| item.as_ref().map(|i| i.content.clone()).unwrap_or_default());
    let live_clip = state.read_live_clipboard_text(Some(&content));
    let active_app = state
        .foreground
        .peek_quick_paste_target()
        .map(|t| t.workspace);

    let settings_bg = settings.clone();
    let action_id_bg = action_id.clone();
    let content_bg = content.clone();
    let (title, output) = tauri::async_runtime::spawn_blocking(move || {
        if let Some(chain_id) = action_id_bg.strip_prefix("chain:") {
            let chain = settings_bg
                .custom_transform_chains
                .iter()
                .find(|c| c.enabled && c.id == chain_id)
                .ok_or_else(|| "Custom transform chain not found or disabled".to_string())?;
            let out = run_custom_chain(&content_bg, chain, &settings_bg.redactor_rules)?;
            Ok::<(String, String), String>((chain.name.clone(), out))
        } else if let Some(script_id) = action_id_bg.strip_prefix("script:") {
            if !settings_bg.custom_scripts_enabled {
                return Err("Custom local scripts are disabled in Settings".to_string());
            }
            let script = settings_bg
                .local_script_actions
                .iter()
                .find(|s| s.enabled && s.id == script_id)
                .ok_or_else(|| "Local script action not found or disabled".to_string())?;
            let out = run_local_script(script, &content_bg)?;
            Ok((script.name.clone(), out))
        } else {
            execute_smart_action(
                item.as_ref(),
                &content_bg,
                &action_id_bg,
                &settings_bg.redactor_rules,
                &live_clip,
                active_app.as_deref(),
                is_english_language(&settings_bg.language),
            )
        }
    })
    .await
    .map_err(|e| format!("Smart action task failed: {e}"))??;

    if state.is_full_app_locked() {
        return Err("App is locked".to_string());
    }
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
    let live = if state.is_full_app_locked() {
        String::new()
    } else {
        state.read_live_clipboard_text(Some(&template))
    };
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
