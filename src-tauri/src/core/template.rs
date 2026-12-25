use crate::core::redactor::redact_text;
use crate::models::{RedactorRules, TemplatePromptField, TemplateRenderResult};
use chrono::{Datelike, Duration, Local, Months, Weekday};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const MAX_SNIPPET_DEPTH: usize = 5;

fn re_template_var() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"\{\{\s*(clipboard_redacted|clipboard|date(?:[+-]\d+[dwmyDWMY])?(?::[^}]+)?|time|datetime|uuid|weekday|app|cursor|snippet:[^}]+|input:[^}]+|choice:[^}]+)\s*\}\}",
        )
        .unwrap()
    })
}

fn re_date_token() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^date([+-]\d+)([dwmyDWMY])?(?::(.*))?$").unwrap())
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

fn apply_date_offset(
    now: chrono::DateTime<Local>,
    amount: i64,
    unit: char,
) -> chrono::DateTime<Local> {
    let clamped = amount.clamp(-3650, 3650);
    match unit.to_ascii_lowercase() {
        'w' => now + Duration::days(clamped * 7),
        'm' => {
            let months = Months::new(clamped.unsigned_abs().min(120) as u32);
            if clamped >= 0 {
                now.checked_add_months(months).unwrap_or(now)
            } else {
                now.checked_sub_months(months).unwrap_or(now)
            }
        }
        'y' => {
            let months = Months::new((clamped.unsigned_abs() * 12).min(1200) as u32);
            if clamped >= 0 {
                now.checked_add_months(months).unwrap_or(now)
            } else {
                now.checked_sub_months(months).unwrap_or(now)
            }
        }
        _ => now + Duration::days(clamped),
    }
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
    render_template_full(
        template,
        live_clipboard,
        redactor_rules,
        active_app,
        inputs,
        None,
    )
}

/// Lookup callback resolving a nested `{{snippet:trigger}}` keyword to its raw template body.
pub type SnippetLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Full template renderer supporting date arithmetic (`{{date+7d}}`, `{{date-1m:YYYY/MM}}`),
/// nested snippets (`{{snippet:sig}}`, cycle-guarded to depth 5), and `{{cursor}}` caret placement.
pub fn render_template_full<'a>(
    template: &str,
    live_clipboard: &str,
    redactor_rules: &RedactorRules,
    active_app: Option<&str>,
    inputs: Option<&HashMap<String, String>>,
    snippet_lookup: Option<SnippetLookup<'a>>,
) -> TemplateRenderResult {
    let re = re_template_var();
    if !re.is_match(template) {
        return TemplateRenderResult {
            is_template: false,
            rendered: template.to_string(),
            variables: Vec::new(),
            fields: Vec::new(),
            cursor_offset_from_end: None,
        };
    }

    let now = Local::now();
    let fields = extract_template_fields(template);
    let mut variables: Vec<String> = Vec::new();
    let mut visited = HashSet::<String>::new();

    #[allow(clippy::too_many_arguments)]
    fn expand(
        input: &str,
        now: chrono::DateTime<Local>,
        live_clipboard: &str,
        redactor_rules: &RedactorRules,
        active_app: Option<&str>,
        inputs: Option<&HashMap<String, String>>,
        snippet_lookup: Option<SnippetLookup<'_>>,
        variables: &mut Vec<String>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> String {
        re_template_var()
            .replace_all(input, |caps: &regex::Captures| {
                let token = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
                let var_name = format!("{{{{{token}}}}}");
                if !variables.contains(&var_name) {
                    variables.push(var_name);
                }
                if token == "cursor" {
                    // Preserve sentinel until outer pass computes exact cursor offset.
                    return "\u{e000}CM_CURSOR\u{e000}".to_string();
                }
                if let Some(trig) = token.strip_prefix("snippet:") {
                    let key = trig.trim();
                    if depth >= MAX_SNIPPET_DEPTH || key.is_empty() || visited.contains(key) {
                        return String::new();
                    }
                    if let Some(body) = snippet_lookup.and_then(|f| f(key)) {
                        visited.insert(key.to_string());
                        let out = expand(
                            &body,
                            now,
                            live_clipboard,
                            redactor_rules,
                            active_app,
                            inputs,
                            snippet_lookup,
                            variables,
                            visited,
                            depth + 1,
                        );
                        visited.remove(key);
                        return out;
                    }
                    return String::new();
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
                } else if let Some(dc) = re_date_token().captures(token) {
                    let amount = dc
                        .get(1)
                        .and_then(|m| m.as_str().parse::<i64>().ok())
                        .unwrap_or(0);
                    let unit = dc
                        .get(2)
                        .and_then(|m| m.as_str().chars().next())
                        .unwrap_or('d');
                    let shifted = apply_date_offset(now, amount, unit);
                    match dc
                        .get(3)
                        .map(|m| m.as_str().trim())
                        .filter(|s| !s.is_empty())
                    {
                        Some(spec) => format_custom_date(spec, shifted),
                        None => shifted.format("%Y-%m-%d").to_string(),
                    }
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
            .into_owned()
    }

    let raw_out = expand(
        template,
        now,
        live_clipboard,
        redactor_rules,
        active_app,
        inputs,
        snippet_lookup,
        &mut variables,
        &mut visited,
        0,
    );

    let marker = "\u{e000}CM_CURSOR\u{e000}";
    let (rendered, cursor_offset_from_end) = if let Some(pos) = raw_out.find(marker) {
        let before = &raw_out[..pos];
        let after = raw_out[pos + marker.len()..].replace(marker, "");
        let offset = after.replace("\r\n", "\n").chars().count();
        (format!("{before}{after}"), Some(offset))
    } else {
        (raw_out, None)
    };

    TemplateRenderResult {
        is_template: true,
        rendered,
        variables,
        fields,
        cursor_offset_from_end,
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
    fn renders_date_arithmetic_nested_snippets_cycles_and_cursor() {
        let lookup = |k: &str| match k {
            "sig" => Some("Best,\n{{snippet:name}}".to_string()),
            "name" => Some("ClipMaster".to_string()),
            "loopA" => Some("A{{snippet:loopB}}".to_string()),
            "loopB" => Some("B{{snippet:loopA}}".to_string()),
            _ => None,
        };
        let tpl = "Due {{date+7d}} ({{date-1m:YYYY/MM}}) — Hi {{cursor}}!\n{{snippet:sig}}";
        let res = render_template_full(
            tpl,
            "",
            &RedactorRules::default(),
            None,
            None,
            Some(&lookup),
        );
        assert!(res.is_template);
        assert!(res.rendered.contains("Best,\nClipMaster"));
        assert!(!res.rendered.contains("{{cursor}}"));
        let expected_after = "!\nBest,\nClipMaster";
        assert_eq!(
            res.cursor_offset_from_end,
            Some(expected_after.chars().count())
        );

        let cyc = render_template_full(
            "{{snippet:loopA}}",
            "",
            &RedactorRules::default(),
            None,
            None,
            Some(&lookup),
        );
        assert_eq!(cyc.rendered, "AB");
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

        let fallback = render_template(tpl, "", &RedactorRules::default(), None);
        assert_eq!(fallback.rendered, "请用中文总结「周报」，重点：");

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
