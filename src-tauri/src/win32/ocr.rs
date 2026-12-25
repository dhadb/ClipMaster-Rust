use crate::core::redactor::find_redaction_byte_spans;
use crate::models::{OcrSensitiveRegion, OcrStatus, RedactorRules};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

#[cfg(windows)]
use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
#[cfg(windows)]
use windows::Media::Ocr::OcrEngine;
#[cfg(windows)]
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
#[cfg(windows)]
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F
            | 0x3040..=0x30FF // Hiragana & Katakana
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF // Hangul Syllables
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF
    )
}

/// Windows.Media.Ocr inserts spaces between CJK characters (e.g. "错 误 码 500").
/// Collapse spaces flanked by CJK characters while preserving ASCII word spacing.
pub fn clean_cjk_ocr_line(line: &str) -> String {
    let chars: Vec<char> = line.trim().chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(line.len());
    for i in 0..chars.len() {
        let ch = chars[i];
        if ch == ' ' {
            let prev = out.chars().last();
            let next = chars.get(i + 1).copied();
            if let (Some(p), Some(n)) = (prev, next) {
                if is_cjk(p) && is_cjk(n) {
                    continue;
                }
                if (is_cjk(p)
                    && matches!(
                        n,
                        '，' | '。' | '！' | '？' | '：' | '；' | '、' | '）' | '】' | '》'
                    ))
                    || (matches!(p, '（' | '【' | '《') && is_cjk(n))
                {
                    continue;
                }
                if p == ' ' {
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out.trim().to_string()
}

#[cfg(windows)]
fn build_best_ocr_engine(preferred_lang: Option<&str>) -> Result<(OcrEngine, String), String> {
    let langs = OcrEngine::AvailableRecognizerLanguages()
        .map_err(|e| format!("Failed to query Windows OCR languages: {e}"))?;
    let count = langs.Size().unwrap_or(0);

    // 0. Honour explicit user-selected language tag when not "auto".
    if let Some(pref) = preferred_lang
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
    {
        let pref_l = pref.to_lowercase();
        for i in 0..count {
            if let Ok(lang) = langs.GetAt(i) {
                let tag = lang
                    .LanguageTag()
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default();
                if tag.to_lowercase() == pref_l {
                    if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                        return Ok((engine, tag));
                    }
                }
            }
        }
    }

    // 1. Prefer Simplified Chinese (zh-Hans / zh-CN) which recognizes both Chinese & English/digits cleanly
    for i in 0..count {
        if let Ok(lang) = langs.GetAt(i) {
            let tag = lang
                .LanguageTag()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            let lower = tag.to_lowercase();
            if lower.starts_with("zh-hans") || lower == "zh-cn" {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                    return Ok((engine, tag));
                }
            }
        }
    }

    // 2. Fallback to any Chinese recognizer (e.g. zh-Hant)
    for i in 0..count {
        if let Ok(lang) = langs.GetAt(i) {
            let tag = lang
                .LanguageTag()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            if tag.to_lowercase().starts_with("zh") {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                    return Ok((engine, tag));
                }
            }
        }
    }

    // 3. Fallback to User Profile languages
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        let tag = engine
            .RecognizerLanguage()
            .ok()
            .and_then(|l| l.LanguageTag().ok())
            .map(|s| s.to_string_lossy())
            .unwrap_or_else(|| "user-profile".to_string());
        return Ok((engine, tag));
    }

    // 4. Fallback to first available recognizer language
    for i in 0..count {
        if let Ok(lang) = langs.GetAt(i) {
            let tag = lang
                .LanguageTag()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok((engine, tag));
            }
        }
    }

    Err("No Windows OCR language packs installed".to_string())
}

#[cfg(windows)]
pub fn query_ocr_status(preferred_lang: Option<&str>) -> OcrStatus {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut available_languages = Vec::new();
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        let count = langs.Size().unwrap_or(0);
        for i in 0..count {
            if let Ok(lang) = langs.GetAt(i) {
                if let Ok(tag) = lang.LanguageTag() {
                    available_languages.push(tag.to_string_lossy());
                }
            }
        }
    }
    let active_language = build_best_ocr_engine(preferred_lang)
        .ok()
        .map(|(_, tag)| tag);
    OcrStatus {
        available: active_language.is_some(),
        active_language,
        available_languages,
    }
}

#[cfg(not(windows))]
pub fn query_ocr_status(_preferred_lang: Option<&str>) -> OcrStatus {
    OcrStatus {
        available: false,
        active_language: None,
        available_languages: Vec::new(),
    }
}

#[cfg(windows)]
pub fn recognize_image_bytes(
    image_bytes: &[u8],
    preferred_lang: Option<&str>,
) -> Result<String, String> {
    if image_bytes.is_empty() {
        return Ok(String::new());
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let (engine, _lang) = build_best_ocr_engine(preferred_lang)?;

    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| format!("InMemoryRandomAccessStream failed: {e}"))?;
    let writer = DataWriter::CreateDataWriter(&stream)
        .map_err(|e| format!("DataWriter creation failed: {e}"))?;
    writer
        .WriteBytes(image_bytes)
        .map_err(|e| format!("DataWriter WriteBytes failed: {e}"))?;
    writer
        .StoreAsync()
        .map_err(|e| format!("DataWriter StoreAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("DataWriter StoreAsync.get failed: {e}"))?;
    writer
        .FlushAsync()
        .map_err(|e| format!("DataWriter FlushAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("DataWriter FlushAsync.get failed: {e}"))?;
    let _ = writer.DetachStream();
    stream
        .Seek(0)
        .map_err(|e| format!("Stream seek failed: {e}"))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("BitmapDecoder CreateAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("BitmapDecoder decode failed: {e}"))?;

    let mut bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("GetSoftwareBitmapAsync.get failed: {e}"))?;

    let fmt = bitmap
        .BitmapPixelFormat()
        .unwrap_or(BitmapPixelFormat::Bgra8);
    if fmt != BitmapPixelFormat::Bgra8 && fmt != BitmapPixelFormat::Gray8 {
        if let Ok(converted) = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8) {
            bitmap = converted;
        }
    }

    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("OcrEngine RecognizeAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("OcrEngine RecognizeAsync.get failed: {e}"))?;

    let lines = result
        .Lines()
        .map_err(|e| format!("OCR Lines() failed: {e}"))?;
    let line_count = lines.Size().unwrap_or(0);
    let mut out_lines = Vec::with_capacity(line_count as usize);
    for i in 0..line_count {
        if let Ok(line) = lines.GetAt(i) {
            if let Ok(raw) = line.Text() {
                let cleaned = clean_cjk_ocr_line(&raw.to_string_lossy());
                if !cleaned.is_empty() {
                    out_lines.push(cleaned);
                }
            }
        }
    }
    Ok(out_lines.join("\n"))
}

/// Pure mapping from OCR word boxes `(text, x, y, width, height)` in one line
/// to merged pixel-space sensitive bounding boxes clamped to `(img_w, img_h)`.
/// Kept platform-independent so it can be unit-tested without WinRT.
pub fn map_sensitive_spans_to_boxes(
    words: &[(String, f32, f32, f32, f32)],
    img_w: u32,
    img_h: u32,
    rules: &RedactorRules,
    is_en: bool,
) -> Vec<OcrSensitiveRegion> {
    if words.is_empty() || img_w == 0 || img_h == 0 {
        return Vec::new();
    }
    let mut line = String::new();
    let mut ranges: Vec<(usize, usize, f32, f32, f32, f32)> = Vec::with_capacity(words.len());
    for (text, x, y, w, h) in words {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(prev_ch) = line.chars().last() {
            let next_ch = trimmed.chars().next().unwrap_or(' ');
            if !(is_cjk(prev_ch) && is_cjk(next_ch)) {
                line.push(' ');
            }
        }
        let start = line.len();
        line.push_str(trimmed);
        let end = line.len();
        ranges.push((start, end, *x, *y, *w, *h));
    }
    if line.is_empty() {
        return Vec::new();
    }

    let spans = find_redaction_byte_spans(&line, rules, is_en);
    let mut out = Vec::new();
    const PAD: f32 = 3.0;
    for (s_start, s_end, kind, label, original_text) in spans {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(w_start, w_end, x, y, w, h) in &ranges {
            if w_end > s_start && w_start < s_end {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x + w);
                max_y = max_y.max(y + h);
            }
        }
        if !min_x.is_finite() || !min_y.is_finite() || max_x <= min_x || max_y <= min_y {
            continue;
        }
        let rx = (min_x - PAD).max(0.0).floor() as u32;
        let ry = (min_y - PAD).max(0.0).floor() as u32;
        let r_right = (max_x + PAD).min(img_w as f32).ceil() as u32;
        let r_bottom = (max_y + PAD).min(img_h as f32).ceil() as u32;
        if r_right > rx && r_bottom > ry {
            out.push(OcrSensitiveRegion {
                kind,
                label,
                text: original_text,
                x: rx,
                y: ry,
                width: r_right - rx,
                height: r_bottom - ry,
            });
        }
    }
    out
}

#[cfg(windows)]
pub fn detect_sensitive_boxes_in_image(
    image_bytes: &[u8],
    rules: &RedactorRules,
    is_en: bool,
    preferred_lang: Option<&str>,
) -> Result<Vec<OcrSensitiveRegion>, String> {
    if image_bytes.is_empty() {
        return Ok(Vec::new());
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let (engine, _lang) = build_best_ocr_engine(preferred_lang)?;

    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| format!("InMemoryRandomAccessStream failed: {e}"))?;
    let writer = DataWriter::CreateDataWriter(&stream)
        .map_err(|e| format!("DataWriter creation failed: {e}"))?;
    writer
        .WriteBytes(image_bytes)
        .map_err(|e| format!("DataWriter WriteBytes failed: {e}"))?;
    writer
        .StoreAsync()
        .map_err(|e| format!("DataWriter StoreAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("DataWriter StoreAsync.get failed: {e}"))?;
    writer
        .FlushAsync()
        .map_err(|e| format!("DataWriter FlushAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("DataWriter FlushAsync.get failed: {e}"))?;
    let _ = writer.DetachStream();
    stream
        .Seek(0)
        .map_err(|e| format!("Stream seek failed: {e}"))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("BitmapDecoder CreateAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("BitmapDecoder decode failed: {e}"))?;
    let mut bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("GetSoftwareBitmapAsync.get failed: {e}"))?;
    let img_w = bitmap.PixelWidth().unwrap_or(0).max(0) as u32;
    let img_h = bitmap.PixelHeight().unwrap_or(0).max(0) as u32;

    let fmt = bitmap
        .BitmapPixelFormat()
        .unwrap_or(BitmapPixelFormat::Bgra8);
    if fmt != BitmapPixelFormat::Bgra8 && fmt != BitmapPixelFormat::Gray8 {
        if let Ok(converted) = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8) {
            bitmap = converted;
        }
    }

    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("OcrEngine RecognizeAsync failed: {e}"))?
        .get()
        .map_err(|e| format!("OcrEngine RecognizeAsync.get failed: {e}"))?;

    let lines = result
        .Lines()
        .map_err(|e| format!("OCR Lines() failed: {e}"))?;
    let line_count = lines.Size().unwrap_or(0);
    let mut regions = Vec::new();
    for i in 0..line_count {
        let Ok(line) = lines.GetAt(i) else {
            continue;
        };
        let Ok(words_view) = line.Words() else {
            continue;
        };
        let word_count = words_view.Size().unwrap_or(0);
        let mut words = Vec::with_capacity(word_count as usize);
        for j in 0..word_count {
            if let Ok(word) = words_view.GetAt(j) {
                if let (Ok(txt), Ok(rect)) = (word.Text(), word.BoundingRect()) {
                    words.push((
                        txt.to_string_lossy(),
                        rect.X,
                        rect.Y,
                        rect.Width,
                        rect.Height,
                    ));
                }
            }
        }
        regions.extend(map_sensitive_spans_to_boxes(
            &words, img_w, img_h, rules, is_en,
        ));
    }
    Ok(regions)
}

#[cfg(not(windows))]
pub fn detect_sensitive_boxes_in_image(
    _image_bytes: &[u8],
    _rules: &RedactorRules,
    _is_en: bool,
    _preferred_lang: Option<&str>,
) -> Result<Vec<OcrSensitiveRegion>, String> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub fn recognize_image_bytes(
    _image_bytes: &[u8],
    _preferred_lang: Option<&str>,
) -> Result<String, String> {
    Ok(String::new())
}

pub struct OcrJob {
    pub item_id: String,
    pub png_bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct OcrWorker {
    tx: Sender<OcrJob>,
    preferred_lang: Arc<parking_lot::RwLock<String>>,
}

impl OcrWorker {
    pub fn start(
        initial_lang: String,
        on_complete: Arc<dyn Fn(String, String) + Send + Sync>,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<OcrJob>();
        let preferred_lang = Arc::new(parking_lot::RwLock::new(initial_lang));
        let lang_ref = preferred_lang.clone();
        std::thread::Builder::new()
            .name("clipmaster-ocr-worker".to_string())
            .spawn(move || {
                #[cfg(windows)]
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }

                while let Ok(job) = rx.recv() {
                    let lang = lang_ref.read().clone();
                    if let Ok(text) = recognize_image_bytes(&job.png_bytes, Some(&lang)) {
                        let trimmed = text.trim().to_string();
                        if !trimmed.is_empty() {
                            on_complete(job.item_id, trimmed);
                        }
                    }
                }

                #[cfg(windows)]
                unsafe {
                    CoUninitialize();
                }
            })
            .ok();

        Self { tx, preferred_lang }
    }

    pub fn set_language(&self, lang: &str) {
        *self.preferred_lang.write() = lang.to_string();
    }

    pub fn enqueue(&self, item_id: String, png_bytes: Vec<u8>) {
        let _ = self.tx.send(OcrJob { item_id, png_bytes });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_cjk_spaces_while_keeping_english_spaces() {
        assert_eq!(
            clean_cjk_ocr_line("订 单 号 ： 20261206001 Error Code 500"),
            "订单号： 20261206001 Error Code 500"
        );
        assert_eq!(
            clean_cjk_ocr_line("Hello   World  测试 文本 ， 你 好 ！"),
            "Hello World 测试文本，你好！"
        );
    }

    #[test]
    fn maps_sensitive_spans_to_clamped_word_boxes() {
        let words = vec![
            ("联".to_string(), 10.0, 20.0, 12.0, 16.0),
            ("系".to_string(), 22.0, 20.0, 12.0, 16.0),
            ("alice@example.com".to_string(), 40.0, 20.0, 120.0, 16.0),
            ("手机".to_string(), 170.0, 20.0, 24.0, 16.0),
            ("13800138000".to_string(), 200.0, 20.0, 90.0, 16.0),
        ];
        let boxes = map_sensitive_spans_to_boxes(&words, 280, 100, &RedactorRules::default(), true);
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].kind, "email");
        assert_eq!(boxes[0].x, 37);
        assert_eq!(boxes[0].width, 126);
        assert_eq!(boxes[1].kind, "phone");
        // Clamped right edge at img_w = 280
        assert!(boxes[1].x + boxes[1].width <= 280);
    }
}
