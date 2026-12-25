use qrcode::render::svg;
use qrcode::QrCode;

const MAX_QR_BYTES: usize = 2000;

/// Encode text/URL as a standalone crisp SVG string (safe to display via
/// `data:image/svg+xml` img tag without injecting raw HTML).
pub fn generate_qr_svg(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Cannot encode empty text as QR code".to_string());
    }
    if trimmed.len() > MAX_QR_BYTES {
        return Err(format!(
            "Text is too long for QR code ({} bytes; max {MAX_QR_BYTES})",
            trimmed.len()
        ));
    }
    let code = QrCode::new(trimmed.as_bytes()).map_err(|e| format!("QR encode failed: {e}"))?;
    let svg_str = code
        .render::<svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(svg::Color("#111827"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(svg_str)
}

/// Decode all QR codes detected in a PNG/JPEG/BMP image byte slice.
pub fn decode_qr_from_image_bytes(image_bytes: &[u8]) -> Result<Vec<String>, String> {
    if image_bytes.is_empty() {
        return Ok(Vec::new());
    }
    let gray = image::load_from_memory(image_bytes)
        .map_err(|e| format!("Failed to decode image for QR scan: {e}"))?
        .to_luma8();
    let mut img = rqrr::PreparedImage::prepare(gray);
    let grids = img.detect_grids();
    let mut results = Vec::new();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim();
            if !trimmed.is_empty() && !results.iter().any(|r| r == trimmed) {
                results.push(trimmed.to_string());
            }
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Luma};
    use std::io::Cursor;

    #[test]
    fn qr_svg_generation_and_raster_roundtrip_decode() {
        let payload = "https://github.com/dhadb/ClipMaster-Rust";
        let svg_out = generate_qr_svg(payload).expect("generate SVG");
        assert!(svg_out.contains("<svg"));

        // Rasterize matrix directly to PNG and round-trip through rqrr.
        let code = QrCode::new(payload.as_bytes()).unwrap();
        let w = code.width();
        let scale = 6usize;
        let quiet = 4usize;
        let dim = ((w + quiet * 2) * scale) as u32;
        let mut img = ImageBuffer::from_pixel(dim, dim, Luma([255u8]));
        for y in 0..w {
            for x in 0..w {
                if code[(x, y)] == qrcode::Color::Dark {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            img.put_pixel(
                                ((x + quiet) * scale + dx) as u32,
                                ((y + quiet) * scale + dy) as u32,
                                Luma([0u8]),
                            );
                        }
                    }
                }
            }
        }
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let decoded = decode_qr_from_image_bytes(&png).expect("decode QR");
        assert_eq!(decoded, vec![payload.to_string()]);
    }
}
