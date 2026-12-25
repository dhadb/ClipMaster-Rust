use regex::Regex;
use std::sync::OnceLock;

pub(super) fn is_han(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

/// Insert a single space between CJK ideographs and ASCII alphanumeric characters (Pangu spacing).
pub fn pangu_spacing(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    if chars.len() < 2 {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len() + 16);
    for i in 0..chars.len() {
        let cur = chars[i];
        out.push(cur);
        if let Some(&next) = chars.get(i + 1) {
            let cur_han = is_han(cur);
            let next_han = is_han(next);
            let cur_an = cur.is_ascii_alphanumeric();
            let next_an = next.is_ascii_alphanumeric();
            if (cur_han && next_an) || (cur_an && next_han) {
                out.push(' ');
            }
        }
    }
    out
}

fn is_list_or_heading(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("• ")
        || t.starts_with("#")
        || t.starts_with("> ")
        || (t.len() >= 3
            && t.chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
            && (t.contains(". ") || t.contains(") ") || t.contains("、")))
}

/// Remove spurious PDF/web hard line wraps, collapse weird whitespace, and apply Pangu CJK-Latin spacing.
pub fn clean_pdf_and_web_text(input: &str) -> String {
    let normalized = input
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{3000}', " ");
    let raw_lines: Vec<&str> = normalized.split('\n').collect();
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();

    for raw in raw_lines {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            continue;
        }
        if is_list_or_heading(trimmed) {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            paragraphs.push(trimmed.to_string());
            continue;
        }
        if current.is_empty() {
            current.push_str(trimmed);
        } else if current.ends_with('-')
            && current
                .chars()
                .rev()
                .nth(1)
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
            && trimmed
                .chars()
                .next()
                .map(|c| c.is_ascii_alphabetic())
                .unwrap_or(false)
        {
            current.pop();
            current.push_str(trimmed);
        } else {
            let last_c = current.chars().last().unwrap_or(' ');
            let first_c = trimmed.chars().next().unwrap_or(' ');
            let both_cjk = is_han(last_c) && is_han(first_c);
            let ends_cjk_punct = matches!(
                last_c,
                '，' | '。' | '！' | '？' | '：' | '；' | '、' | '）' | '】' | '》'
            );
            if !both_cjk && !ends_cjk_punct && !current.ends_with(' ') {
                current.push(' ');
            }
            current.push_str(trimmed);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }

    static MULTI_SPACE: OnceLock<Regex> = OnceLock::new();
    let re_sp = MULTI_SPACE.get_or_init(|| Regex::new(r"[ \t]{2,}").unwrap());

    paragraphs
        .into_iter()
        .map(|p| {
            let collapsed = re_sp.replace_all(p.trim(), " ");
            pangu_spacing(&collapsed)
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Normalize full-width ASCII punctuation/digits often pasted from PDFs/docs into code editors.
pub fn normalize_fullwidth_for_code(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '，' => ',',
            '。' => '.',
            '：' => ':',
            '；' => ';',
            '（' => '(',
            '）' => ')',
            '【' => '[',
            '】' => ']',
            '“' | '”' => '"',
            '‘' | '’' => '\'',
            '！' => '!',
            '？' => '?',
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32((c as u32) - 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect()
}

pub fn strip_blank_lines(input: &str) -> String {
    input
        .replace("\r\n", "\n")
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
