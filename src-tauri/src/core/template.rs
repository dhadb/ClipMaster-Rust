use crate::core::redactor::redact_text;
use crate::models::{RedactorRules, TemplatePromptField, TemplateRenderResult};
use chrono::{Datelike, Local, Weekday};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

fn re_template_var() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"\{\{\s*(clipboard_redacted|clipboard|date(?::[^}]+)?|time|datetime|uuid|weekday|app|input:[^}]+|choice:[^}]+)\s*\}\}",
        )
        .unwrap()
    })
}

pub fn has_template_variables(text: &str) -> bool {
    text.contains("{{") && re_template_var().is_match(text)
}

fn parse_prompt_field(token: &str) -> Option<TemplatePromptField> {
    if let Some(rest) = token.strip_prefix("input:") {
        let mut parts = rest.splitn(2, '|');
        let label = parts.next().unwrap_or("").trim();
        if label.is_empty() {
            return None;
        }
        let default_value = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        return Some(TemplatePromptField {
            key: format!("input:{label}"),
            kind: "input".to_string(),
            label: label.to_string(),
            default_value,
            options: Vec::new(),
        });
    }
    if let Some(rest) = token.strip_prefix("choice:") {
        let mut parts = rest.split('|').map(str::trim);
        let label = parts.next().unwrap_or("");
        if label.is_empty() {
            return None;
        }
        let options: Vec<String> = parts.filter(|s| !s.is_empty()).map(String::from).collect();
        if options.is_empty() {
            return None;
        }
        let default_value = options.first().cloned();
        return Some(TemplatePromptField {
            key: format!("choice:{label}"),
            kind: "choice".to_string(),
            label: label.to_string(),
            default_value,
            options,
        });
    }
    None
}

/// Extract deduplicated interactive `{{input:...}}` and `{{choice:...}}` fields
/// preserving first-seen order.
pub fn extract_template_fields(template: &str) -> Vec<TemplatePromptField> {
    if !template.contains("{{") {
        return Vec::new();
    }
    let mut seen = Vec::<String>::new();
    let mut out = Vec::new();
    for caps in re_template_var().captures_iter(template) {
        let token = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        if let Some(field) = parse_prompt_field(token) {
            if !seen.contains(&field.key) {
                seen.push(field.key.clone());
                out.push(field);
            }
        }
    }
    out
}

fn format_custom_date(spec: &str, now: chrono::DateTime<Local>) -> String {
    let fmt = spec
        .replace("YYYY", "%Y")
        .replace("MM", "%m")
        .replace("DD", "%d")
        .replace("HH", "%H")
        .replace("mm", "%M")
        .replace("ss", "%S");
    now.format(&fmt).to_string()
}

fn zh_weekday(wd: Weekday) -> &'static str {
    match wd {
        Weekday::Mon => "星期一",
        Weekday::Tue => "星期二",
        Weekday::Wed => "星期三",
        Weekday::Thu => "星期四",
        Weekday::Fri => "星期五",
        Weekday::Sat => "星期六",
        Weekday::Sun => "星期日",
    }
}

pub fn render_template(
    template: &str,
    live_clipboard: &str,
    redactor_rules: &RedactorRules,
    active_app: Option<&str>,
) -> TemplateRenderResult {
    render_template_with_inputs(template, live_clipboard, redactor_rules, active_app, None)
}

pub fn render_template_with_inputs(
    template: &str,
    live_clipboard: &str,
    redactor_rules: &RedactorRules,
    active_app: Option<&str>,
    inputs: Option<&HashMap<String, String>>,
) -> TemplateRenderResult {
    let re = re_template_var();
    if !re.is_match(template) {
        return TemplateRenderResult {
            is_template: false,
            rendered: template.to_string(),
            variables: Vec::new(),
            fields: Vec::new(),
        };
    }

    let now = Local::now();
    let fields = extract_template_fields(template);
    let mut variables: Vec<String> = Vec::new();
    let rendered = re
        .replace_all(template, |caps: &regex::Captures| {
            let token = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
            let var_name = format!("{{{{{token}}}}}");
            if !variables.contains(&var_name) {
                variables.push(var_name);
            }
            if let Some(field) = parse_prompt_field(token) {
                if let Some(val) =
                    inputs.and_then(|map| map.get(&field.key).or_else(|| map.get(&field.label)))
                {
                    return val.clone();
                }
                return field.default_value.unwrap_or_default();
            }
            if token == "clipboard" {
                live_clipboard.to_string()
            } else if token == "clipboard_redacted" {
                redact_text(live_clipboard, redactor_rules).redacted
            } else if token == "date" {
                now.format("%Y-%m-%d").to_string()
            } else if let Some(spec) = token.strip_prefix("date:") {
                format_custom_date(spec.trim(), now)
            } else if token == "time" {
                now.format("%H:%M:%S").to_string()
            } else if token == "datetime" {
                now.format("%Y-%m-%d %H:%M:%S").to_string()
            } else if token == "uuid" {
                uuid::Uuid::new_v4().to_string()
            } else if token == "weekday" {
                zh_weekday(now.weekday()).to_string()
            } else if token == "app" {
                active_app.unwrap_or("Desktop").to_string()
            } else {
                caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string()
            }
        })
        .into_owned();

    TemplateRenderResult {
        is_template: true,
        rendered,
        variables,
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_clipboard_redacted_date_and_uuid() {
        let tpl = "请帮我审查下面代码 ({{date}} / {{uuid}}):\n\n{{clipboard_redacted}}";
        assert!(has_template_variables(tpl));
        let clip = "const key = 'sk-proj-1234567890abcdefghijklmnop';";
        let res = render_template(tpl, clip, &RedactorRules::default(), Some("VS Code"));
        assert!(res.is_template);
        assert!(res.rendered.contains("[REDACTED_KEY]"));
        assert!(!res.rendered.contains("sk-proj-"));
        assert!(!res.rendered.contains("{{date}}"));
        assert!(!res.rendered.contains("{{uuid}}"));
        assert_eq!(res.variables.len(), 3);
    }

    #[test]
    fn renders_custom_date_format() {
        let tpl = "报告日期：{{date:YYYY/MM/DD}}";
        let res = render_template(tpl, "", &RedactorRules::default(), None);
        assert!(res.is_template);
        assert!(res.rendered.contains('/'));
        assert!(!res.rendered.contains("YYYY"));
    }

    #[test]
    fn extracts_and_renders_interactive_input_and_choice_fields() {
        let tpl = "请用{{choice:语言|中文|英文}}总结「{{input:主题|周报}}」，重点：{{input:重点}}";
        assert!(has_template_variables(tpl));
        let fields = extract_template_fields(tpl);
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0].key, "choice:语言");
        assert_eq!(fields[0].options, vec!["中文", "英文"]);
        assert_eq!(fields[1].default_value.as_deref(), Some("周报"));
        assert_eq!(fields[2].default_value, None);

        // Fallback when no inputs provided.
        let fallback = render_template(tpl, "", &RedactorRules::default(), None);
        assert_eq!(fallback.rendered, "请用中文总结「周报」，重点：");

        // Supplied values override defaults.
        let mut inputs = HashMap::new();
        inputs.insert("choice:语言".to_string(), "英文".to_string());
        inputs.insert("input:主题".to_string(), "Release Notes".to_string());
        inputs.insert("input:重点".to_string(), "隐私拦截".to_string());
        let res =
            render_template_with_inputs(tpl, "", &RedactorRules::default(), None, Some(&inputs));
        assert_eq!(
            res.rendered,
            "请用英文总结「Release Notes」，重点：隐私拦截"
        );
    }
}
