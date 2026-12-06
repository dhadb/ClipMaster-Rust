use crate::core::redactor::redact_text;
use crate::models::{RedactorRules, TemplateRenderResult};
use chrono::{Datelike, Local, Weekday};
use regex::Regex;
use std::sync::OnceLock;

fn re_template_var() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\{\{\s*(clipboard_redacted|clipboard|date(?::[^}]+)?|time|datetime|uuid|weekday|app)\s*\}\}")
            .unwrap()
    })
}

pub fn has_template_variables(text: &str) -> bool {
    text.contains("{{") && re_template_var().is_match(text)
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
    let re = re_template_var();
    if !re.is_match(template) {
        return TemplateRenderResult {
            is_template: false,
            rendered: template.to_string(),
            variables: Vec::new(),
        };
    }

    let now = Local::now();
    let mut variables: Vec<String> = Vec::new();
    let rendered = re
        .replace_all(template, |caps: &regex::Captures| {
            let token = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let var_name = format!("{{{{{token}}}}}");
            if !variables.contains(&var_name) {
                variables.push(var_name);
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
}
