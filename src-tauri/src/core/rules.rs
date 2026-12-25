//! Copy-time automated rules engine: matches newly captured text items by
//! source app, detected type, and validated Rust regex, then applies safe
//! metadata actions (tags, workspace, pin/favorite, vault, auto-clear) and
//! optional built-in transforms.

use crate::core::privacy::domain_matches_pattern;
use crate::core::redactor::redact_text;
use crate::core::transforms::{
    clean_pdf_and_web_text, clean_tracking_url, pangu_spacing, strip_blank_lines,
};
use crate::models::{normalize_tags, CopyRule, RedactorRules};
use regex::Regex;

#[derive(Debug, Default, Clone)]
pub struct CopyRuleOutcome {
    pub transformed_text: Option<String>,
    pub add_tags: Vec<String>,
    pub set_workspace: Option<String>,
    pub auto_pin: bool,
    pub auto_favorite: bool,
    pub move_to_vault: bool,
    pub auto_clear_seconds: u32,
}

fn apply_safe_builtin(
    text: &str,
    transform_id: &str,
    redactor_rules: &RedactorRules,
) -> Option<String> {
    match transform_id {
        "url_clean" => clean_tracking_url(text),
        "redact" => {
            let res = redact_text(text, redactor_rules);
            (res.total_redactions > 0).then_some(res.redacted)
        }
        "pdf_clean" => {
            let out = clean_pdf_and_web_text(text);
            (out != text).then_some(out)
        }
        "pangu" => {
            let out = pangu_spacing(text);
            (out != text).then_some(out)
        }
        "trim_lines" => {
            let out = strip_blank_lines(text);
            (out != text).then_some(out)
        }
        "json_pretty" => serde_json::from_str::<serde_json::Value>(text.trim())
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok())
            .filter(|out| out != text),
        "json_minify" => serde_json::from_str::<serde_json::Value>(text.trim())
            .ok()
            .and_then(|v| serde_json::to_string(&v).ok())
            .filter(|out| out != text),
        _ => None,
    }
}

pub fn evaluate_copy_rules(
    item_type: &str,
    content: &str,
    source_app: Option<&str>,
    rules: &[CopyRule],
    redactor_rules: &RedactorRules,
) -> CopyRuleOutcome {
    evaluate_copy_rules_with_context(
        item_type,
        content,
        source_app,
        None,
        None,
        rules,
        redactor_rules,
    )
}

pub fn evaluate_copy_rules_with_context(
    item_type: &str,
    content: &str,
    source_app: Option<&str>,
    source_url: Option<&str>,
    window_title: Option<&str>,
    rules: &[CopyRule],
    redactor_rules: &RedactorRules,
) -> CopyRuleOutcome {
    let mut outcome = CopyRuleOutcome::default();
    if rules.is_empty() {
        return outcome;
    }
    let app_l = source_app
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .trim_end_matches(".exe")
        .to_string();
    let title_l = window_title.unwrap_or("").to_lowercase();
    let mut current_text = content.to_string();
    let mut text_changed = false;
    let mut collected_tags = Vec::new();

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let app_pat = rule.app_pattern.trim().to_ascii_lowercase();
        if !app_pat.is_empty() && !app_l.contains(&app_pat) {
            continue;
        }
        let dom_pat = rule.domain_pattern.trim();
        if !dom_pat.is_empty() && !source_url.is_some_and(|u| domain_matches_pattern(u, dom_pat)) {
            continue;
        }
        let title_pat = rule.window_title_pattern.trim().to_lowercase();
        if !title_pat.is_empty() && !title_l.contains(&title_pat) {
            continue;
        }
        if !rule.item_type.trim().is_empty() && !rule.item_type.eq_ignore_ascii_case(item_type) {
            continue;
        }
        if !rule.content_regex.trim().is_empty() {
            let Ok(re) = Regex::new(&rule.content_regex) else {
                continue;
            };
            if !re.is_match(&current_text) {
                continue;
            }
        }

        if !rule.add_tags.is_empty() {
            collected_tags.extend(rule.add_tags.iter().cloned());
        }
        if outcome.set_workspace.is_none() && !rule.set_workspace.trim().is_empty() {
            outcome.set_workspace = Some(rule.set_workspace.trim().to_string());
        }
        outcome.auto_pin |= rule.auto_pin;
        outcome.auto_favorite |= rule.auto_favorite;
        outcome.move_to_vault |= rule.move_to_vault;
        if rule.auto_clear_seconds > 0 {
            outcome.auto_clear_seconds = outcome.auto_clear_seconds.max(rule.auto_clear_seconds);
        }
        if !rule.transform_id.is_empty() {
            if let Some(next) =
                apply_safe_builtin(&current_text, &rule.transform_id, redactor_rules)
            {
                current_text = next;
                text_changed = true;
            }
        }
    }

    outcome.add_tags = normalize_tags(&collected_tags);
    if text_changed {
        outcome.transformed_text = Some(current_text);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_rules_match_app_type_regex_and_apply_actions() {
        let rules = vec![CopyRule {
            id: "r1".to_string(),
            name: "Clean links from browser".to_string(),
            enabled: true,
            app_pattern: "chrome".to_string(),
            domain_pattern: String::new(),
            window_title_pattern: String::new(),
            item_type: "link".to_string(),
            content_regex: "utm_source".to_string(),
            add_tags: vec!["clean".to_string(), "web".to_string()],
            set_workspace: "Links".to_string(),
            auto_pin: false,
            auto_favorite: true,
            move_to_vault: false,
            auto_clear_seconds: 45,
            transform_id: "url_clean".to_string(),
        }];
        let out = evaluate_copy_rules(
            "link",
            "https://example.com/a?id=1&utm_source=x",
            Some("chrome.exe"),
            &rules,
            &RedactorRules::default(),
        );
        assert_eq!(
            out.transformed_text.as_deref(),
            Some("https://example.com/a?id=1")
        );
        assert_eq!(out.add_tags, vec!["clean", "web"]);
        assert_eq!(out.set_workspace.as_deref(), Some("Links"));
        assert!(out.auto_favorite);
        assert_eq!(out.auto_clear_seconds, 45);

        let no_match = evaluate_copy_rules(
            "text",
            "hello",
            Some("notepad.exe"),
            &rules,
            &RedactorRules::default(),
        );
        assert!(no_match.transformed_text.is_none());
        assert!(no_match.add_tags.is_empty());
        assert!(!no_match.auto_favorite);
    }

    #[test]
    fn copy_rules_match_domain_and_window_title() {
        let rules = vec![CopyRule {
            id: "r2".to_string(),
            name: "Bank to vault".to_string(),
            enabled: true,
            app_pattern: String::new(),
            domain_pattern: "github.com".to_string(),
            window_title_pattern: "tokens".to_string(),
            item_type: String::new(),
            content_regex: String::new(),
            add_tags: vec!["secret".to_string()],
            set_workspace: String::new(),
            auto_pin: false,
            auto_favorite: false,
            move_to_vault: true,
            auto_clear_seconds: 30,
            transform_id: String::new(),
        }];
        let hit = evaluate_copy_rules_with_context(
            "text",
            "ghp_exampletoken",
            Some("chrome"),
            Some("https://github.com/settings/tokens"),
            Some("Personal Access Tokens - Chrome"),
            &rules,
            &RedactorRules::default(),
        );
        assert!(hit.move_to_vault);
        assert_eq!(hit.add_tags, vec!["secret"]);
        assert_eq!(hit.auto_clear_seconds, 30);

        let wrong_domain = evaluate_copy_rules_with_context(
            "text",
            "ghp_exampletoken",
            Some("chrome"),
            Some("https://notgithub.com/settings/tokens"),
            Some("Personal Access Tokens"),
            &rules,
            &RedactorRules::default(),
        );
        assert!(!wrong_domain.move_to_vault);
    }
}
