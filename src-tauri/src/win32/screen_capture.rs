use image::{ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;

#[derive(Debug, Clone)]
pub struct ScreenCaptureSnapshot {
    pub png_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub vx: i32,
    pub vy: i32,
    pub vw: i32,
    pub vh: i32,
}

#[cfg(windows)]
pub fn capture_virtual_screen() -> Result<ScreenCaptureSnapshot, String> {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        RGBQUAD, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if vw <= 0 || vh <= 0 {
            return Err("Invalid virtual screen dimensions".to_string());
        }

        let hdc_screen = GetDC(None);
        if hdc_screen.0.is_null() {
            return Err("GetDC failed".to_string());
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, vw, vh);
        let old = SelectObject(hdc_mem, hbm);
        let ok = BitBlt(hdc_mem, 0, 0, vw, vh, hdc_screen, vx, vy, SRCCOPY).is_ok();

        let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw,
                biHeight: -vh, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default(); 1],
        };
        let lines = if ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                vh as u32,
                Some(buf.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        if !ok || lines == 0 {
            return Err("Failed to capture virtual desktop bitmap".to_string());
        }

        // Convert BGRA -> RGBA (opaque alpha)
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(vw as u32, vh as u32, buf)
            .ok_or_else(|| "Failed to construct screenshot buffer".to_string())?;
        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(|e| format!("Failed to encode screenshot PNG: {e}"))?;

        Ok(ScreenCaptureSnapshot {
            png_bytes,
            width: vw as u32,
            height: vh as u32,
            vx,
            vy,
            vw,
            vh,
        })
    }
}

#[cfg(not(windows))]
pub fn capture_virtual_screen() -> Result<ScreenCaptureSnapshot, String> {
    Err("Screen capture is only supported on Windows".to_string())
}

/// Crop a normalized `[0.0..1.0]` rectangle from a captured virtual-screen PNG.
pub fn crop_normalized_png(
    snapshot: &ScreenCaptureSnapshot,
    nx: f64,
    ny: f64,
    nw: f64,
    nh: f64,
) -> Result<Vec<u8>, String> {
    if !nx.is_finite() || !ny.is_finite() || !nw.is_finite() || !nh.is_finite() {
        return Err("Invalid crop coordinates".to_string());
    }
    let img = image::load_from_memory(&snapshot.png_bytes)
        .map_err(|e| format!("Failed to decode capture PNG: {e}"))?;
    let w = img.width();
    let h = img.height();
    let x0 = (nx.clamp(0.0, 1.0) * w as f64).floor() as u32;
    let y0 = (ny.clamp(0.0, 1.0) * h as f64).floor() as u32;
    let cw = (nw.clamp(0.0, 1.0) * w as f64).round().max(1.0) as u32;
    let ch = (nh.clamp(0.0, 1.0) * h as f64).round().max(1.0) as u32;
    let x0 = x0.min(w.saturating_sub(1));
    let y0 = y0.min(h.saturating_sub(1));
    let cw = cw.min(w.saturating_sub(x0)).max(1);
    let ch = ch.min(h.saturating_sub(y0)).max(1);
    let cropped = img.crop_imm(x0, y0, cw, ch);
    let mut out = Vec::new();
    cropped
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| format!("Failed to encode cropped PNG: {e}"))?;
    Ok(out)
}

/// Sample the exact `#RRGGBB` pixel color at normalized coordinates `[0.0..1.0]`.
pub fn sample_pixel_hex(
    snapshot: &ScreenCaptureSnapshot,
    nx: f64,
    ny: f64,
) -> Result<String, String> {
    if !nx.is_finite() || !ny.is_finite() {
        return Err("Invalid eyedropper coordinates".to_string());
    }
    let img = image::load_from_memory(&snapshot.png_bytes)
        .map_err(|e| format!("Failed to decode capture PNG: {e}"))?
        .to_rgba8();
    let w = img.width();
    let h = img.height();
    if w == 0 || h == 0 {
        return Err("Empty capture image".to_string());
    }
    let x = ((nx.clamp(0.0, 1.0) * (w - 1) as f64).round() as u32).min(w - 1);
    let y = ((ny.clamp(0.0, 1.0) * (h - 1) as f64).round() as u32).min(h - 1);
    let p = img.get_pixel(x, y).0;
    Ok(format!("#{:02X}{:02X}{:02X}", p[0], p[1], p[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_normalized_bounds_safely() {
        let img = ImageBuffer::from_pixel(100, 80, Rgba([10u8, 20, 30, 255]));
        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();
        let snap = ScreenCaptureSnapshot {
            png_bytes,
            width: 100,
            height: 80,
            vx: 0,
            vy: 0,
            vw: 100,
            vh: 80,
        };
        let cropped = crop_normalized_png(&snap, 0.25, 0.5, 0.5, 0.8).unwrap();
        let decoded = image::load_from_memory(&cropped).unwrap();
        assert_eq!(decoded.width(), 50);
        assert_eq!(decoded.height(), 40);
        assert_eq!(sample_pixel_hex(&snap, 0.5, 0.5).unwrap(), "#0A141E");
    }
}
