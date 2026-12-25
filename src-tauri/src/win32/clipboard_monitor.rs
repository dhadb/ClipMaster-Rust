use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[cfg(windows)]
use image::ImageFormat;
#[cfg(windows)]
use std::io::Cursor;
#[cfg(windows)]
use windows::core::w;
#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, WPARAM};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
#[cfg(windows)]
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
#[cfg(windows)]
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    TranslateMessage, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE,
    WNDCLASSW,
};

#[derive(Debug, Clone, Default)]
pub struct ClipboardSnapshot {
    pub text: String,
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub source_url: Option<String>,
    pub files: Vec<String>,
    pub image_png: Option<Vec<u8>>,
    pub sequence_number: u32,
    pub excluded_from_history: bool,
}

/// Extract a validated `http://` or `https://` `SourceURL:` header from a
/// Windows `CF_HTML` clipboard payload (before `<html` / `<!--StartFragment-->`).
pub fn parse_cf_html_source_url(raw_cf_html: &str) -> Option<String> {
    for line in raw_cf_html.lines().take(32) {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("<html") || lower.starts_with("<!--startfragment") {
            break;
        }
        if let Some(rest) = trimmed
            .strip_prefix("SourceURL:")
            .or_else(|| trimmed.strip_prefix("sourceurl:"))
            .or_else(|| {
                trimmed
                    .get(..10)
                    .filter(|p| p.eq_ignore_ascii_case("sourceurl:"))
                    .and_then(|_| trimmed.get(10..))
            })
        {
            let candidate = rest.trim();
            if candidate.is_empty()
                || candidate.len() > 2048
                || candidate.chars().any(|c| (c as u32) <= 0x20)
            {
                return None;
            }
            let cand_lower = candidate.to_ascii_lowercase();
            let after_scheme = cand_lower
                .strip_prefix("https://")
                .or_else(|| cand_lower.strip_prefix("http://"))?;
            let host = after_scheme
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("")
                .trim();
            if host.is_empty() || host.starts_with(':') || host.contains('@') {
                return None;
            }
            return Some(candidate.to_string());
        }
    }
    None
}

#[cfg(windows)]
struct ClipboardGuard;

#[cfg(windows)]
impl ClipboardGuard {
    fn open() -> Result<Self, String> {
        for attempt in 0..8 {
            let ok = unsafe { OpenClipboard(HWND(std::ptr::null_mut())).is_ok() };
            if ok {
                return Ok(Self);
            }
            if attempt < 7 {
                std::thread::sleep(Duration::from_millis(12));
            }
        }
        Err("Failed to open Windows clipboard after retries".to_string())
    }
}

#[cfg(windows)]
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

#[cfg(windows)]
fn cf_html() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("HTML Format")) })
}

#[cfg(windows)]
fn cf_rtf() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Rich Text Format")) })
}

#[cfg(windows)]
fn cf_png() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("PNG")) })
}

#[cfg(windows)]
fn cf_exclude_monitor() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe {
        RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))
    })
}

#[cfg(windows)]
fn cf_viewer_ignore() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")) })
}

#[cfg(windows)]
fn cf_can_include_history() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) })
}

/// Honour standard Windows password-manager privacy clipboard markers before
/// reading any payload bytes so secrets never enter our heap memory.
#[cfg(windows)]
fn is_clipboard_excluded() -> bool {
    unsafe {
        if IsClipboardFormatAvailable(cf_exclude_monitor()).is_ok()
            || IsClipboardFormatAvailable(cf_viewer_ignore()).is_ok()
        {
            return true;
        }
        let can_include_fmt = cf_can_include_history();
        if IsClipboardFormatAvailable(can_include_fmt).is_ok() {
            if let Some(bytes) = read_clipboard_bytes(can_include_fmt) {
                if bytes.len() >= 4
                    && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(windows)]
fn read_clipboard_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        if IsClipboardFormatAvailable(format).is_err() {
            return None;
        }
        let handle = GetClipboardData(format).ok()?;
        if handle.0.is_null() {
            return None;
        }
        let hglobal = HGLOBAL(handle.0);
        let size = GlobalSize(hglobal);
        if size == 0 {
            return None;
        }
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
        let _ = GlobalUnlock(hglobal);
        Some(bytes)
    }
}

#[cfg(windows)]
fn read_unicode_text() -> Option<String> {
    // Read UTF-16 straight out of the locked HGLOBAL instead of copying the whole
    // buffer into an intermediate byte Vec and re-collecting every u16. This is
    // the per-copy hot path for plain text.
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        if handle.0.is_null() {
            return None;
        }
        let hglobal = HGLOBAL(handle.0);
        let size = GlobalSize(hglobal);
        if size < 2 {
            return None;
        }
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return None;
        }
        let u16_len = size / 2;
        let slice = std::slice::from_raw_parts(ptr as *const u16, u16_len);
        let end = slice.iter().position(|&c| c == 0).unwrap_or(u16_len);
        let text = String::from_utf16_lossy(&slice[..end]);
        let _ = GlobalUnlock(hglobal);
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

#[cfg(windows)]
fn read_c_string_format(format: u32) -> Option<String> {
    let bytes = read_clipboard_bytes(format)?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    if end == 0 {
        return None;
    }
    let s = String::from_utf8_lossy(&bytes[..end]).into_owned();
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(windows)]
fn read_hdrop_files() -> Vec<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() {
            return Vec::new();
        }
        let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) else {
            return Vec::new();
        };
        if handle.0.is_null() {
            return Vec::new();
        }
        let hdrop = HDROP(handle.0);
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
        if count == 0 {
            return Vec::new();
        }
        let mut files = Vec::with_capacity((count as usize).min(200));
        for idx in 0..count.min(200) {
            let len = DragQueryFileW(hdrop, idx, None);
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = DragQueryFileW(hdrop, idx, Some(&mut buf));
            if copied > 0 {
                let path = String::from_utf16_lossy(&buf[..copied as usize]);
                if !path.trim().is_empty() {
                    files.push(path);
                }
            }
        }
        files
    }
}

#[cfg(windows)]
fn dib_to_png(dib_bytes: &[u8]) -> Option<Vec<u8>> {
    if dib_bytes.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(dib_bytes[0..4].try_into().ok()?);
    let bit_count = u16::from_le_bytes(dib_bytes[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib_bytes[16..20].try_into().ok()?);
    let clr_used = u32::from_le_bytes(dib_bytes[32..36].try_into().ok()?);

    let color_table_bytes = if bit_count <= 8 {
        let entries = if clr_used > 0 {
            clr_used
        } else {
            1u32 << bit_count
        };
        entries * 4
    } else if header_size == 40 && compression == 3 {
        // BI_BITFIELDS adds 3 DWORD masks after BITMAPINFOHEADER
        12
    } else {
        clr_used * 4
    };

    let pixel_offset = 14u32
        .saturating_add(header_size)
        .saturating_add(color_table_bytes);
    let file_size = 14u32.saturating_add(dib_bytes.len() as u32);

    let mut bmp = Vec::with_capacity(file_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_offset.to_le_bytes());
    bmp.extend_from_slice(dib_bytes);

    let img = image::load_from_memory_with_format(&bmp, ImageFormat::Bmp).ok()?;
    let mut png_out = Vec::new();
    img.write_to(&mut Cursor::new(&mut png_out), ImageFormat::Png)
        .ok()?;
    Some(png_out)
}

#[cfg(windows)]
fn read_clipboard_image_png() -> Option<Vec<u8>> {
    // 1. Prefer native PNG format when provided (browsers, snipping tool, modern apps)
    let png_fmt = cf_png();
    if png_fmt != 0 {
        if let Some(bytes) = read_clipboard_bytes(png_fmt) {
            if bytes.len() > 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
                return Some(bytes);
            }
        }
    }
    // 2. Fallback to CF_DIBV5 or CF_DIB
    if let Some(dib) = read_clipboard_bytes(CF_DIBV5.0 as u32) {
        if let Some(png) = dib_to_png(&dib) {
            return Some(png);
        }
    }
    if let Some(dib) = read_clipboard_bytes(CF_DIB.0 as u32) {
        if let Some(png) = dib_to_png(&dib) {
            return Some(png);
        }
    }
    None
}

#[cfg(windows)]
pub fn read_clipboard_snapshot(record_images: bool) -> Result<ClipboardSnapshot, String> {
    let _guard = ClipboardGuard::open()?;
    let seq = unsafe { GetClipboardSequenceNumber() };

    if is_clipboard_excluded() {
        return Ok(ClipboardSnapshot {
            excluded_from_history: true,
            sequence_number: seq,
            ..Default::default()
        });
    }

    let files = read_hdrop_files();
    if !files.is_empty() {
        return Ok(ClipboardSnapshot {
            text: files.join("\n"),
            html: None,
            rtf: None,
            source_url: None,
            files,
            image_png: None,
            sequence_number: seq,
            excluded_from_history: false,
        });
    }

    let text = read_unicode_text().unwrap_or_default();
    let html = read_c_string_format(cf_html());
    let source_url = html.as_deref().and_then(parse_cf_html_source_url);
    let rtf = read_c_string_format(cf_rtf());
    let image_png = if record_images
        && text.is_empty()
        && (html.is_none()
            || unsafe {
                IsClipboardFormatAvailable(cf_png()).is_ok()
                    || IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok()
            }) {
        read_clipboard_image_png()
    } else {
        None
    };

    Ok(ClipboardSnapshot {
        text,
        html,
        rtf,
        source_url,
        files: Vec::new(),
        image_png,
        sequence_number: seq,
        excluded_from_history: false,
    })
}

#[cfg(windows)]
unsafe fn set_clipboard_bytes(format: u32, data: &[u8]) -> Result<(), String> {
    let hglobal =
        GlobalAlloc(GMEM_MOVEABLE, data.len()).map_err(|e| format!("GlobalAlloc failed: {e}"))?;
    let ptr = GlobalLock(hglobal);
    if ptr.is_null() {
        return Err("GlobalLock returned null".to_string());
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
    let _ = GlobalUnlock(hglobal);
    SetClipboardData(format, HANDLE(hglobal.0))
        .map_err(|e| format!("SetClipboardData failed: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn format_cf_html_payload(html: &str) -> Vec<u8> {
    if html.starts_with("Version:") && html.contains("StartHTML:") {
        let mut bytes = html.as_bytes().to_vec();
        bytes.push(0);
        return bytes;
    }
    let header_template = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let start_html = header_template.len();
    let start_fragment = start_html + prefix.len();
    let end_fragment = start_fragment + html.len();
    let end_html = end_fragment + suffix.len();
    let payload = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n{}{}{}",
        start_html, end_html, start_fragment, end_fragment, prefix, html, suffix
    );
    let mut bytes = payload.into_bytes();
    bytes.push(0);
    bytes
}

#[cfg(windows)]
pub fn write_clipboard_text(
    text: &str,
    html: Option<&str>,
    rtf: Option<&str>,
) -> Result<u32, String> {
    let _guard = ClipboardGuard::open()?;
    unsafe {
        EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;

        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let wide_bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        set_clipboard_bytes(CF_UNICODETEXT.0 as u32, wide_bytes)?;

        if let Some(html_str) = html {
            if !html_str.is_empty() {
                let cf = cf_html();
                if cf != 0 {
                    let payload = format_cf_html_payload(html_str);
                    let _ = set_clipboard_bytes(cf, &payload);
                }
            }
        }
        if let Some(rtf_str) = rtf {
            if !rtf_str.is_empty() {
                let cf = cf_rtf();
                if cf != 0 {
                    let mut bytes = rtf_str.as_bytes().to_vec();
                    bytes.push(0);
                    let _ = set_clipboard_bytes(cf, &bytes);
                }
            }
        }
        Ok(GetClipboardSequenceNumber())
    }
}

#[cfg(windows)]
fn png_to_dib_bytes(png_bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let pixel_bytes = (width as usize) * (height as usize) * 4;
    let mut dib = Vec::with_capacity(40 + pixel_bytes);
    // BITMAPINFOHEADER (40 bytes), 32-bit BI_RGB bottom-up BGRA
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    for y in (0..height).rev() {
        for x in 0..width {
            let px = img.get_pixel(x, y);
            dib.push(px[2]); // B
            dib.push(px[1]); // G
            dib.push(px[0]); // R
            dib.push(px[3]); // A
        }
    }
    Some(dib)
}

#[cfg(windows)]
pub fn write_clipboard_image(png_bytes: &[u8]) -> Result<u32, String> {
    let _guard = ClipboardGuard::open()?;
    unsafe {
        EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
        let png_fmt = cf_png();
        if png_fmt != 0 {
            let _ = set_clipboard_bytes(png_fmt, png_bytes);
        }
        if let Some(dib) = png_to_dib_bytes(png_bytes) {
            set_clipboard_bytes(CF_DIB.0 as u32, &dib)?;
        }
        Ok(GetClipboardSequenceNumber())
    }
}

/// Write a list of existing local file paths as `CF_HDROP` (`DROPFILES` with
/// wide UTF-16 paths) so Explorer/WeChat/Feishu can paste the actual files,
/// plus a `CF_UNICODETEXT` fallback containing the newline-joined paths.
#[cfg(windows)]
pub fn write_clipboard_files(paths: &[String]) -> Result<u32, String> {
    let existing: Vec<&str> = paths
        .iter()
        .map(String::as_str)
        .filter(|p| !p.trim().is_empty() && std::path::Path::new(p).exists())
        .collect();
    if existing.is_empty() {
        return Err("No existing files to copy".to_string());
    }

    let header = DROPFILES {
        pFiles: std::mem::size_of::<DROPFILES>() as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: BOOL(0),
        fWide: BOOL(1),
    };
    let mut payload = Vec::with_capacity(std::mem::size_of::<DROPFILES>() + 256);
    unsafe {
        let header_bytes = std::slice::from_raw_parts(
            (&header as *const DROPFILES) as *const u8,
            std::mem::size_of::<DROPFILES>(),
        );
        payload.extend_from_slice(header_bytes);
    }
    for path in &existing {
        for unit in path.encode_utf16() {
            payload.extend_from_slice(&unit.to_le_bytes());
        }
        payload.extend_from_slice(&0u16.to_le_bytes());
    }
    // Double-NUL terminator required by DROPFILES.
    payload.extend_from_slice(&0u16.to_le_bytes());

    let fallback_text = existing.join("\n");
    let mut wide_text: Vec<u16> = fallback_text.encode_utf16().collect();
    wide_text.push(0);

    let _guard = ClipboardGuard::open()?;
    unsafe {
        EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
        set_clipboard_bytes(CF_HDROP.0 as u32, &payload)?;
        let wide_bytes =
            std::slice::from_raw_parts(wide_text.as_ptr() as *const u8, wide_text.len() * 2);
        let _ = set_clipboard_bytes(CF_UNICODETEXT.0 as u32, wide_bytes);
        Ok(GetClipboardSequenceNumber())
    }
}

#[cfg(windows)]
pub fn clear_system_clipboard_if_seq(expected_seq: u32) -> Result<Option<u32>, String> {
    if expected_seq != 0 && current_sequence_number() != expected_seq {
        return Ok(None);
    }
    let _guard = ClipboardGuard::open()?;
    unsafe {
        if expected_seq != 0 && GetClipboardSequenceNumber() != expected_seq {
            return Ok(None);
        }
        EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
        Ok(Some(GetClipboardSequenceNumber()))
    }
}

#[cfg(not(windows))]
pub fn clear_system_clipboard_if_seq(_expected_seq: u32) -> Result<Option<u32>, String> {
    Ok(None)
}

#[cfg(windows)]
pub fn current_sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
pub fn current_sequence_number() -> u32 {
    0
}

#[cfg(not(windows))]
pub fn read_clipboard_snapshot(_record_images: bool) -> Result<ClipboardSnapshot, String> {
    Ok(ClipboardSnapshot::default())
}

#[cfg(not(windows))]
pub fn write_clipboard_text(
    _text: &str,
    _html: Option<&str>,
    _rtf: Option<&str>,
) -> Result<u32, String> {
    Ok(0)
}

#[cfg(not(windows))]
pub fn write_clipboard_image(_png_bytes: &[u8]) -> Result<u32, String> {
    Ok(0)
}

#[cfg(not(windows))]
pub fn write_clipboard_files(_paths: &[String]) -> Result<u32, String> {
    Ok(0)
}

type ClipboardCallback = Arc<dyn Fn() + Send + Sync>;
static CLIPBOARD_LISTENER_CB: OnceLock<ClipboardCallback> = OnceLock::new();

#[cfg(windows)]
unsafe extern "system" fn clipboard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(cb) = CLIPBOARD_LISTENER_CB.get() {
            cb();
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn start_clipboard_listener(on_update: ClipboardCallback) {
    let _ = CLIPBOARD_LISTENER_CB.set(on_update);

    #[cfg(windows)]
    {
        let spawned = std::thread::Builder::new()
            .name("clipmaster-clipboard-listener".to_string())
            .spawn(|| unsafe {
                let Ok(hinstance) = GetModuleHandleW(None) else {
                    log::error!(
                        "clipboard listener: GetModuleHandleW failed; clipboard monitoring disabled"
                    );
                    return;
                };
                let class_name = w!("ClipMasterRustClipboardListener");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(clipboard_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                RegisterClassW(&wc);

                let Ok(hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class_name,
                    w!("ClipMasterRustListener"),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    None,
                    hinstance,
                    None,
                ) else {
                    log::error!(
                        "clipboard listener: CreateWindowExW failed; clipboard monitoring disabled"
                    );
                    return;
                };

                if let Err(e) = AddClipboardFormatListener(hwnd) {
                    log::error!("clipboard listener: AddClipboardFormatListener failed: {e}");
                    return;
                }

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).into() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = RemoveClipboardFormatListener(hwnd);
            });
        if let Err(e) = spawned {
            log::error!("failed to spawn clipboard listener thread: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cf_html_source_url_and_rejects_unsafe_schemes() {
        let cf = "Version:0.9\r\nStartHTML:00000100\r\nSourceURL:https://docs.rs/tauri/latest/tauri/\r\n<html><body><!--StartFragment-->hello";
        assert_eq!(
            parse_cf_html_source_url(cf).as_deref(),
            Some("https://docs.rs/tauri/latest/tauri/")
        );
        let lower = "Version:0.9\r\nsourceurl:http://example.com:8080/a?b=1\r\n<html>";
        assert_eq!(
            parse_cf_html_source_url(lower).as_deref(),
            Some("http://example.com:8080/a?b=1")
        );
        assert_eq!(
            parse_cf_html_source_url("SourceURL:javascript:alert(1)\r\n<html>"),
            None
        );
        assert_eq!(
            parse_cf_html_source_url("SourceURL:file:///C:/secret.txt\r\n<html>"),
            None
        );
        assert_eq!(
            parse_cf_html_source_url("<html><body>SourceURL:https://evil.example/</body></html>"),
            None
        );
    }
}
