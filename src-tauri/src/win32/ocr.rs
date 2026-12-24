use crate::models::OcrStatus;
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
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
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
fn build_best_ocr_engine() -> Result<(OcrEngine, String), String> {
    let langs = OcrEngine::AvailableRecognizerLanguages()
        .map_err(|e| format!("Failed to query Windows OCR languages: {e}"))?;
    let count = langs.Size().unwrap_or(0);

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
pub fn query_ocr_status() -> OcrStatus {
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
    let active_language = build_best_ocr_engine().ok().map(|(_, tag)| tag);
    OcrStatus {
        available: active_language.is_some(),
        active_language,
        available_languages,
    }
}

#[cfg(not(windows))]
pub fn query_ocr_status() -> OcrStatus {
    OcrStatus {
        available: false,
        active_language: None,
        available_languages: Vec::new(),
    }
}

#[cfg(windows)]
pub fn recognize_image_bytes(image_bytes: &[u8]) -> Result<String, String> {
    if image_bytes.is_empty() {
        return Ok(String::new());
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let (engine, _lang) = build_best_ocr_engine()?;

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

#[cfg(not(windows))]
pub fn recognize_image_bytes(_image_bytes: &[u8]) -> Result<String, String> {
    Ok(String::new())
}

pub struct OcrJob {
    pub item_id: String,
    pub png_bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct OcrWorker {
    tx: Sender<OcrJob>,
}

impl OcrWorker {
    pub fn start(on_complete: Arc<dyn Fn(String, String) + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel::<OcrJob>();
        std::thread::Builder::new()
            .name("clipmaster-ocr-worker".to_string())
            .spawn(move || {
                #[cfg(windows)]
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }

                while let Ok(job) = rx.recv() {
                    if let Ok(text) = recognize_image_bytes(&job.png_bytes) {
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

        Self { tx }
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
}
