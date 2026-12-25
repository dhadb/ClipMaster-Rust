//! Developer micro-transforms: cURL conversion, 5-field cron explanation,
//! HTML -> Markdown conversion, multi-line helpers (dedupe / sort / SQL IN),
//! and HEX/RGB/HSL/OKLCH color conversions (zero external crates).

use chrono::{Datelike, Duration, Local, Timelike};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct ParsedCurl {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

fn tokenize_shell(input: &str) -> Vec<String> {
    let joined = input
        .replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .replace("^\r\n", " ")
        .replace("^\n", " ");
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = joined.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == '\\' && q == '"' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else if c == q {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            None => {
                if c == '\'' || c == '"' {
                    quote = Some(c);
                } else if c.is_whitespace() {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                } else if c == '\\' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else {
                    cur.push(c);
                }
            }
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

pub fn parse_curl(raw: &str) -> Option<ParsedCurl> {
    let trimmed = raw.trim();
    if !trimmed.to_ascii_lowercase().starts_with("curl ") {
        return None;
    }
    let tokens = tokenize_shell(trimmed);
    if tokens.len() < 2 {
        return None;
    }
    let mut url: Option<String> = None;
    let mut method: Option<String> = None;
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body: Option<String> = None;
    let mut i = 1;
    while i < tokens.len() {
        let tok = tokens[i].as_str();
        match tok {
            "-X" | "--request" if i + 1 < tokens.len() => {
                method = Some(tokens[i + 1].to_ascii_uppercase());
                i += 2;
            }
            "-H" | "--header" if i + 1 < tokens.len() => {
                if let Some((k, v)) = tokens[i + 1].split_once(':') {
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
                i += 2;
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" if i + 1 < tokens.len() => {
                body = Some(tokens[i + 1].clone());
                if method.is_none() {
                    method = Some("POST".to_string());
                }
                i += 2;
            }
            "-u" | "--user" if i + 1 < tokens.len() => {
                use base64::engine::general_purpose::STANDARD;
                use base64::Engine;
                let encoded = STANDARD.encode(tokens[i + 1].as_bytes());
                headers.push(("Authorization".to_string(), format!("Basic {encoded}")));
                i += 2;
            }
            "--url" if i + 1 < tokens.len() => {
                url = Some(tokens[i + 1].clone());
                i += 2;
            }
            t if t.starts_with("http://") || t.starts_with("https://") => {
                url = Some(t.to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    Some(ParsedCurl {
        url: url?,
        method: method.unwrap_or_else(|| "GET".to_string()),
        headers,
        body,
    })
}

fn sanitize_http_method(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "GET" => "GET",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PATCH",
        "DELETE" => "DELETE",
        "HEAD" => "HEAD",
        "OPTIONS" => "OPTIONS",
        _ => "GET",
    }
}

pub fn curl_to_fetch(raw: &str) -> Option<String> {
    let c = parse_curl(raw)?;
    let url_json = serde_json::to_string(&c.url).ok()?;
    let method = sanitize_http_method(&c.method);
    let mut lines = vec![
        format!("const res = await fetch({url_json}, {{"),
        format!("  method: '{method}',"),
    ];
    if !c.headers.is_empty() {
        lines.push("  headers: {".to_string());
        for (k, v) in &c.headers {
            let kj = serde_json::to_string(k).ok()?;
            let vj = serde_json::to_string(v).ok()?;
            lines.push(format!("    {kj}: {vj},"));
        }
        lines.push("  },".to_string());
    }
    if let Some(body) = &c.body {
        let bj = serde_json::to_string(body).ok()?;
        lines.push(format!("  body: {bj},"));
    }
    lines.push("});".to_string());
    lines.push("const data = await res.text();".to_string());
    Some(lines.join("\n"))
}

pub fn curl_to_python_requests(raw: &str) -> Option<String> {
    let c = parse_curl(raw)?;
    let url_json = serde_json::to_string(&c.url).ok()?;
    let fn_name = sanitize_http_method(&c.method).to_ascii_lowercase();
    let mut lines = vec!["import requests".to_string(), String::new()];
    let mut call_args = vec![url_json];
    if !c.headers.is_empty() {
        lines.push("headers = {".to_string());
        for (k, v) in &c.headers {
            let kj = serde_json::to_string(k).ok()?;
            let vj = serde_json::to_string(v).ok()?;
            lines.push(format!("    {kj}: {vj},"));
        }
        lines.push("}".to_string());
        call_args.push("headers=headers".to_string());
    }
    if let Some(body) = &c.body {
        if serde_json::from_str::<serde_json::Value>(body).is_ok() {
            lines.push(format!("payload = {}", serde_json::to_string(body).ok()?));
            call_args.push("data=payload".to_string());
        } else {
            lines.push(format!("data = {}", serde_json::to_string(body).ok()?));
            call_args.push("data=data".to_string());
        }
    }
    lines.push(format!(
        "res = requests.{fn_name}({})",
        call_args.join(", ")
    ));
    lines.push("print(res.status_code, res.text)".to_string());
    Some(lines.join("\n"))
}

fn cron_field_matches(field: &str, value: u32, min: u32, max: u32) -> bool {
    for part in field.split(',') {
        let part = part.trim();
        let (range_str, step) = if let Some((r, s)) = part.split_once('/') {
            let Ok(st) = s.parse::<u32>() else {
                return false;
            };
            if st == 0 {
                return false;
            }
            (r, st)
        } else {
            (part, 1)
        };
        let (lo, hi) = if range_str == "*" {
            (min, max)
        } else if let Some((a, b)) = range_str.split_once('-') {
            let (Ok(lo), Ok(hi)) = (a.parse::<u32>(), b.parse::<u32>()) else {
                return false;
            };
            (lo, hi)
        } else {
            let Ok(v) = range_str.parse::<u32>() else {
                return false;
            };
            (v, if step > 1 { max } else { v })
        };
        if lo < min || hi > max || lo > hi {
            return false;
        }
        if value >= lo && value <= hi && (value - lo).is_multiple_of(step) {
            return true;
        }
    }
    false
}

fn validate_cron_field(field: &str, min: u32, max: u32) -> bool {
    if field.is_empty() {
        return false;
    }
    for part in field.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return false;
        }
        let (range_str, step) = if let Some((r, s)) = part.split_once('/') {
            let Ok(st) = s.parse::<u32>() else {
                return false;
            };
            if st == 0 || st > max {
                return false;
            }
            (r, Some(st))
        } else {
            (part, None)
        };
        if range_str == "*" {
            continue;
        }
        if let Some((a, b)) = range_str.split_once('-') {
            let (Ok(lo), Ok(hi)) = (a.parse::<u32>(), b.parse::<u32>()) else {
                return false;
            };
            if lo < min || hi > max || lo > hi {
                return false;
            }
        } else {
            let Ok(v) = range_str.parse::<u32>() else {
                return false;
            };
            if v < min || v > max {
                return false;
            }
            let _ = step;
        }
    }
    true
}

pub fn explain_cron(expr: &str, is_en: bool) -> Option<String> {
    let parts: Vec<&str> = expr.split_whitespace().collect();
    if parts.len() != 5 {
        return None;
    }
    let (min_f, hour_f, dom_f, mon_f, dow_f) = (parts[0], parts[1], parts[2], parts[3], parts[4]);
    if !validate_cron_field(min_f, 0, 59)
        || !validate_cron_field(hour_f, 0, 23)
        || !validate_cron_field(dom_f, 1, 31)
        || !validate_cron_field(mon_f, 1, 12)
        || !validate_cron_field(dow_f, 0, 7)
    {
        return None;
    }

    let summary = if is_en {
        format!(
            "Cron `{expr}`: min={min_f}, hour={hour_f}, dom={dom_f}, month={mon_f}, dow={dow_f}"
        )
    } else {
        format!("Cron `{expr}`：分钟={min_f}，小时={hour_f}，日={dom_f}，月={mon_f}，星期={dow_f}")
    };

    let mut next_runs = Vec::new();
    let base = Local::now();
    let mut cursor = base + Duration::minutes(1);
    cursor = cursor
        .with_second(0)
        .and_then(|d| d.with_nanosecond(0))
        .unwrap_or(cursor);
    for _ in 0..(60 * 24 * 60) {
        let dow = cursor.weekday().num_days_from_sunday();
        let dow_ok = cron_field_matches(dow_f, dow, 0, 7)
            || (dow == 0 && cron_field_matches(dow_f, 7, 0, 7));
        if cron_field_matches(min_f, cursor.minute(), 0, 59)
            && cron_field_matches(hour_f, cursor.hour(), 0, 23)
            && cron_field_matches(dom_f, cursor.day(), 1, 31)
            && cron_field_matches(mon_f, cursor.month(), 1, 12)
            && dow_ok
        {
            next_runs.push(cursor.format("%Y-%m-%d %H:%M").to_string());
            if next_runs.len() >= 3 {
                break;
            }
        }
        cursor += Duration::minutes(1);
    }

    if next_runs.is_empty() {
        Some(summary)
    } else if is_en {
        Some(format!(
            "{summary}\nNext runs:\n- {}",
            next_runs.join("\n- ")
        ))
    } else {
        Some(format!(
            "{summary}\n接下来 3 次执行：\n- {}",
            next_runs.join("\n- ")
        ))
    }
}

pub fn looks_like_html(raw: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)<(?:p|div|span|h[1-6]|a|strong|b|em|i|code|pre|ul|ol|li|br|blockquote|table)\b[^>]*>").unwrap()
    });
    re.is_match(raw)
}

pub fn html_to_markdown(html: &str) -> String {
    static RE_SCRIPT: OnceLock<Regex> = OnceLock::new();
    static RE_PRE: OnceLock<Regex> = OnceLock::new();
    static RE_H: OnceLock<Regex> = OnceLock::new();
    static RE_A: OnceLock<Regex> = OnceLock::new();
    static RE_TAGS: OnceLock<Regex> = OnceLock::new();

    let mut s = RE_SCRIPT
        .get_or_init(|| Regex::new(r"(?is)<(script|style)\b[^>]*>.*?</(script|style)>").unwrap())
        .replace_all(html, "")
        .into_owned();
    s = RE_PRE
        .get_or_init(|| {
            Regex::new(r"(?is)<pre\b[^>]*>(?:\s*<code\b[^>]*>)?(.*?)(?:</code>\s*)?</pre>").unwrap()
        })
        .replace_all(&s, "\n```\n$1\n```\n")
        .into_owned();
    static RE_HEADINGS: OnceLock<Vec<(Regex, String)>> = OnceLock::new();
    for (re, prefix) in RE_HEADINGS.get_or_init(|| {
        (1..=6)
            .rev()
            .map(|lvl| {
                (
                    Regex::new(&format!(r"(?is)<h{lvl}\b[^>]*>(.*?)</h{lvl}>")).unwrap(),
                    format!("\n{} $1\n", "#".repeat(lvl)),
                )
            })
            .collect()
    }) {
        s = re.replace_all(&s, prefix.as_str()).into_owned();
    }
    let _ = RE_H;
    s = RE_A
        .get_or_init(|| {
            Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>"#).unwrap()
        })
        .replace_all(&s, "[$2]($1)")
        .into_owned();
    static RE_PAIRS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    for (re, rep) in RE_PAIRS.get_or_init(|| {
        [
            (r"(?is)<(?:strong|b)\b[^>]*>(.*?)</(?:strong|b)>", "**$1**"),
            (r"(?is)<(?:em|i)\b[^>]*>(.*?)</(?:em|i)>", "*$1*"),
            (r"(?is)<code\b[^>]*>(.*?)</code>", "`$1`"),
            (r"(?is)<blockquote\b[^>]*>(.*?)</blockquote>", "\n> $1\n"),
            (r"(?is)<li\b[^>]*>(.*?)</li>", "\n- $1"),
            (r"(?i)<br\s*/?>", "\n"),
            (r"(?i)</(?:p|div|tr)>", "\n\n"),
        ]
        .into_iter()
        .map(|(pat, rep)| (Regex::new(pat).unwrap(), rep))
        .collect()
    }) {
        s = re.replace_all(&s, *rep).into_owned();
    }
    s = RE_TAGS
        .get_or_init(|| Regex::new(r"<[^>]+>").unwrap())
        .replace_all(&s, "")
        .into_owned();
    s = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    let lines: Vec<&str> = s.lines().map(str::trim_end).collect();
    let mut out = Vec::new();
    let mut prev_blank = false;
    for l in lines {
        let blank = l.trim().is_empty();
        if blank && prev_blank {
            continue;
        }
        prev_blank = blank;
        out.push(l);
    }
    out.join("\n").trim().to_string()
}

pub fn lines_dedupe(raw: &str) -> String {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        let key = line.trim_end();
        if seen.insert(key.to_string()) {
            out.push(key);
        }
    }
    out.join("\n")
}

pub fn lines_sort(raw: &str) -> String {
    let mut lines: Vec<&str> = raw.lines().map(str::trim_end).collect();
    lines.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    lines.join("\n")
}

pub fn lines_to_sql_in(raw: &str) -> String {
    let vals: Vec<String> = raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("'{}'", s.replace('\'', "''")))
        .collect();
    format!("({})", vals.join(", "))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedColor {
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub oklch: String,
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    let clamped = c.clamp(0.0, 1.0);
    if clamped <= 0.0031308 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    }
}

fn rgb_to_oklch(r: u8, g: u8, b: u8) -> String {
    let lr = srgb_to_linear(r as f64 / 255.0);
    let lg = srgb_to_linear(g as f64 / 255.0);
    let lb = srgb_to_linear(b as f64 / 255.0);

    let l = 0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb;
    let m = 0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb;
    let s = 0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    let ok_l = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
    let ok_a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
    let ok_b = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;

    let c = (ok_a * ok_a + ok_b * ok_b).sqrt();
    let mut h = ok_b.atan2(ok_a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    format!("oklch({:.1}% {:.4} {:.1})", ok_l * 100.0, c, h)
}

fn oklch_to_rgb(l_val: f64, is_percent: bool, c: f64, h_deg: f64) -> (u8, u8, u8) {
    let ok_l = if is_percent || l_val > 1.0 {
        (l_val / 100.0).clamp(0.0, 1.0)
    } else {
        l_val.clamp(0.0, 1.0)
    };
    let h_rad = h_deg.to_radians();
    let ok_a = c * h_rad.cos();
    let ok_b = c * h_rad.sin();

    let l_ = ok_l + 0.3963377774 * ok_a + 0.2158037573 * ok_b;
    let m_ = ok_l - 0.1055613458 * ok_a - 0.0638541728 * ok_b;
    let s_ = ok_l - 0.0894841775 * ok_a - 1.2914855480 * ok_b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let lr = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let lg = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let lb = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

    (
        (linear_to_srgb(lr) * 255.0).round() as u8,
        (linear_to_srgb(lg) * 255.0).round() as u8,
        (linear_to_srgb(lb) * 255.0).round() as u8,
    )
}

fn hsl_to_rgb(h_deg: f64, s_pct: f64, l_pct: f64) -> (u8, u8, u8) {
    let h = ((h_deg % 360.0) + 360.0) % 360.0 / 360.0;
    let s = (s_pct / 100.0).clamp(0.0, 1.0);
    let l = (l_pct / 100.0).clamp(0.0, 1.0);
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return (v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        (hue(h + 1.0 / 3.0) * 255.0).round() as u8,
        (hue(h) * 255.0).round() as u8,
        (hue(h - 1.0 / 3.0) * 255.0).round() as u8,
    )
}

fn rgb_to_hsl_string(r: u8, g: u8, b: u8) -> String {
    let rn = r as f64 / 255.0;
    let gn = g as f64 / 255.0;
    let bn = b as f64 / 255.0;
    let max = rn.max(gn).max(bn);
    let min = rn.min(gn).min(bn);
    let l = (max + min) / 2.0;
    let (h, s) = if (max - min).abs() < f64::EPSILON {
        (0.0, 0.0)
    } else {
        let d = max - min;
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let h = if (max - rn).abs() < f64::EPSILON {
            ((gn - bn) / d + if gn < bn { 6.0 } else { 0.0 }) / 6.0
        } else if (max - gn).abs() < f64::EPSILON {
            ((bn - rn) / d + 2.0) / 6.0
        } else {
            ((rn - gn) / d + 4.0) / 6.0
        };
        (h * 360.0, s * 100.0)
    };
    format!(
        "hsl({}, {}%, {}%)",
        h.round() as i32,
        s.round() as i32,
        (l * 100.0).round() as i32
    )
}

pub fn parse_and_convert_color(raw: &str) -> Option<ConvertedColor> {
    let s = raw.trim();
    static RE_HEX: OnceLock<Regex> = OnceLock::new();
    static RE_RGB: OnceLock<Regex> = OnceLock::new();
    static RE_HSL: OnceLock<Regex> = OnceLock::new();
    static RE_OKLCH: OnceLock<Regex> = OnceLock::new();

    let (r, g, b) = if let Some(c) = RE_HEX
        .get_or_init(|| Regex::new(r"^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$").unwrap())
        .captures(s)
    {
        let h = c.get(1)?.as_str();
        let full = if h.len() == 3 {
            let mut f = String::with_capacity(6);
            for ch in h.chars() {
                f.push(ch);
                f.push(ch);
            }
            f
        } else {
            h.to_string()
        };
        (
            u8::from_str_radix(&full[0..2], 16).ok()?,
            u8::from_str_radix(&full[2..4], 16).ok()?,
            u8::from_str_radix(&full[4..6], 16).ok()?,
        )
    } else if let Some(c) = RE_RGB
        .get_or_init(|| {
            Regex::new(r"(?i)^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})(?:\s*,\s*[\d.]+)?\s*\)$").unwrap()
        })
        .captures(s)
    {
        (
            c.get(1)?.as_str().parse::<u16>().ok()?.min(255) as u8,
            c.get(2)?.as_str().parse::<u16>().ok()?.min(255) as u8,
            c.get(3)?.as_str().parse::<u16>().ok()?.min(255) as u8,
        )
    } else if let Some(c) = RE_HSL
        .get_or_init(|| {
            Regex::new(r"(?i)^hsla?\(\s*([\d.]+)(?:deg)?\s*,\s*([\d.]+)%\s*,\s*([\d.]+)%(?:\s*,\s*[\d.]+)?\s*\)$").unwrap()
        })
        .captures(s)
    {
        hsl_to_rgb(
            c.get(1)?.as_str().parse().ok()?,
            c.get(2)?.as_str().parse().ok()?,
            c.get(3)?.as_str().parse().ok()?,
        )
    } else if let Some(c) = RE_OKLCH
        .get_or_init(|| {
            Regex::new(
                r"(?i)^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)(?:deg)?\s*(?:/\s*[\d.%]+)?\s*\)$",
            )
            .unwrap()
        })
        .captures(s)
    {
        oklch_to_rgb(
            c.get(1)?.as_str().parse().ok()?,
            c.get(2).is_some_and(|m| m.as_str() == "%"),
            c.get(3)?.as_str().parse().ok()?,
            c.get(4)?.as_str().parse().ok()?,
        )
    } else {
        return None;
    };

    Some(ConvertedColor {
        hex: format!("#{r:02X}{g:02X}{b:02X}"),
        rgb: format!("rgb({r}, {g}, {b})"),
        hsl: rgb_to_hsl_string(r, g, b),
        oklch: rgb_to_oklch(r, g, b),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_curl_to_fetch_and_python() {
        let curl = r#"curl -X POST https://api.example.com/v1/items -H "Content-Type: application/json" -d '{"name":"test"}'"#;
        let fetch = curl_to_fetch(curl).unwrap();
        assert!(fetch.contains("method: 'POST'"));
        assert!(fetch.contains("Content-Type"));
        let py = curl_to_python_requests(curl).unwrap();
        assert!(py.contains("requests.post("));
        assert!(py.contains("headers=headers"));
    }

    #[test]
    fn explains_valid_cron_and_rejects_invalid() {
        let exp = explain_cron("*/15 9-18 * * 1-5", true).unwrap();
        assert!(exp.contains("Next runs:"));
        assert!(explain_cron("99 * * * *", true).is_none());
        assert!(explain_cron("not a cron", false).is_none());
    }

    #[test]
    fn converts_html_to_markdown_safely() {
        let md = html_to_markdown(
            "<h1>Title</h1><script>alert(1)</script><p>Hello <strong>world</strong> <a href=\"https://a.com\">link</a></p><ul><li>one</li><li>two</li></ul>",
        );
        assert!(md.contains("# Title"));
        assert!(md.contains("**world**"));
        assert!(md.contains("[link](https://a.com)"));
        assert!(md.contains("- one"));
        assert!(!md.contains("alert(1)"));
    }

    #[test]
    fn transforms_lines_and_converts_colors_including_oklch() {
        assert_eq!(lines_dedupe("b\na\nb\nc"), "b\na\nc");
        assert_eq!(lines_sort("c\nA\nb"), "A\nb\nc");
        assert_eq!(lines_to_sql_in("o'neill\nbob\n"), "('o''neill', 'bob')");

        let col = parse_and_convert_color("#3b82f6").unwrap();
        assert_eq!(col.hex, "#3B82F6");
        assert_eq!(col.rgb, "rgb(59, 130, 246)");
        assert!(col.oklch.starts_with("oklch("));
        let back = parse_and_convert_color(&col.oklch).unwrap();
        assert_eq!(back.hex.len(), 7);

        // Explicit 1% lightness must be dark (~0.01), NOT treated as 1.0 (white).
        let dark = parse_and_convert_color("oklch(1% 0.01 200)").unwrap();
        assert_ne!(dark.hex, "#FFFFFF");
    }
}
