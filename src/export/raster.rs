//! Raster image encoding (PNG, JPEG, WebP) and color profile chunk injection.

use super::ExportFormat;
use super::color_profile::{ExportColorProfile, display_p3_icc_profile};
use image::{ExtendedColorType, ImageEncoder};
use std::io::Cursor;

/// Crops a sub-rectangle from a raw RGBA8 image buffer.
pub fn crop_rgba_buffer(
    source: &[u8],
    src_w: u32,
    src_h: u32,
    crop_x: u32,
    crop_y: u32,
    crop_w: u32,
    crop_h: u32,
) -> (Vec<u8>, u32, u32) {
    if src_w == 0 || src_h == 0 {
        return (Vec::new(), 0, 0);
    }
    let crop_x = crop_x.min(src_w.saturating_sub(1));
    let crop_y = crop_y.min(src_h.saturating_sub(1));
    let crop_w = crop_w.min(src_w.saturating_sub(crop_x)).max(1);
    let crop_h = crop_h.min(src_h.saturating_sub(crop_y)).max(1);

    let bytes_per_pixel = 4usize;
    let Some(row_bytes) = (crop_w as usize).checked_mul(bytes_per_pixel) else {
        return (Vec::new(), 0, 0);
    };
    let Some(total_bytes) = row_bytes.checked_mul(crop_h as usize) else {
        return (Vec::new(), 0, 0);
    };
    let mut out = vec![0u8; total_bytes];

    for row in 0..crop_h {
        let Some(src_row) = crop_y.checked_add(row) else {
            break;
        };
        let Some(src_start) = (src_row as usize)
            .checked_mul(src_w as usize)
            .and_then(|n| n.checked_add(crop_x as usize))
            .and_then(|n| n.checked_mul(bytes_per_pixel))
        else {
            break;
        };
        let Some(src_end) = src_start.checked_add(row_bytes) else {
            break;
        };
        let dst_start = (row as usize) * row_bytes;
        let dst_end = dst_start + row_bytes;

        if let (Some(src), Some(dst)) = (
            source.get(src_start..src_end),
            out.get_mut(dst_start..dst_end),
        ) {
            dst.copy_from_slice(src);
        }
    }

    (out, crop_w, crop_h)
}

/// The pixels `req` saves from the screenshot `image`: its crop of the
/// canvas, scaled to cover `req.size` when it has one.
pub fn request_pixels(
    req: &super::PendingExportRequest,
    image: &egui::ColorImage,
) -> (Vec<u8>, u32, u32) {
    let (w, h) = (image.width() as u32, image.height() as u32);
    if w == 0 || h == 0 {
        return (Vec::new(), 0, 0);
    }
    let (x, y, crop_w, crop_h) = req.compute_crop_rect(w, h);
    let crop_x = x.min(w.saturating_sub(1));
    let crop_y = y.min(h.saturating_sub(1));
    let crop_w = crop_w.min(w.saturating_sub(crop_x)).max(1);
    let crop_h = crop_h.min(h.saturating_sub(crop_y)).max(1);

    let Some(total_bytes) = (crop_w as usize)
        .checked_mul(crop_h as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return (Vec::new(), 0, 0);
    };
    let mut part = Vec::with_capacity(total_bytes);
    for row in 0..crop_h {
        let row_start = (crop_y + row) as usize * (w as usize) + crop_x as usize;
        let row_end = row_start + crop_w as usize;
        if let Some(pixels) = image.pixels().get(row_start..row_end) {
            for c in pixels {
                part.extend_from_slice(&c.to_array());
            }
        }
    }
    match req.size {
        Some(size) => cover_rgba(part, crop_w, crop_h, size),
        None => (part, crop_w, crop_h),
    }
}

/// `rgba` (`src_w` x `src_h`) scaled to cover `[w, h]` and centre-cropped
/// to exactly that: the widest centred window of the target's shape,
/// resized. A zero target leaves the image as it is.
pub fn cover_rgba(rgba: Vec<u8>, src_w: u32, src_h: u32, [w, h]: [u32; 2]) -> (Vec<u8>, u32, u32) {
    if w == 0 || h == 0 {
        return (rgba, src_w, src_h);
    }
    let (sw, sh, tw, th) = (src_w as u64, src_h as u64, w as u64, h as u64);
    // Each side at most its source side, so the casts keep their values.
    let (cw, ch) = if sw * th > sh * tw {
        ((sh * tw / th) as u32, src_h)
    } else {
        (src_w, (sw * th / tw) as u32)
    };
    let (x, y) = ((src_w - cw) / 2, (src_h - ch) / 2);
    let (part, cw, ch) = crop_rgba_buffer(&rgba, src_w, src_h, x, y, cw.max(1), ch.max(1));
    let Some(image) = image::RgbaImage::from_raw(cw, ch, part) else {
        return (rgba, src_w, src_h);
    };
    let filter = image::imageops::FilterType::Lanczos3;
    (
        image::imageops::resize(&image, w, h, filter).into_raw(),
        w,
        h,
    )
}

fn attach_profile<E: ImageEncoder>(
    encoder: &mut E,
    color_profile: ExportColorProfile,
    format_name: &str,
) -> Result<(), String> {
    if let Some(gamma) = color_profile.display_p3_gamma() {
        encoder
            .set_icc_profile(display_p3_icc_profile(gamma))
            .map_err(|e| format!("{format_name} ICC profile error: {e}"))?;
    }
    Ok(())
}

fn rgba_to_rgb(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((rgba.len() / 4) * 3);
    for &[r, g, b, _] in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[r, g, b]);
    }
    rgb
}

/// Encodes raw RGBA8 image pixels into PNG, JPEG, or WebP byte streams.
pub fn encode_raster_image(
    rgba: &[u8],
    width: u32,
    height: u32,
    format: ExportFormat,
    quality: u8,
    color_profile: ExportColorProfile,
) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if expected != Some(rgba.len()) {
        let expected_u64 = u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4);
        return Err(format!(
            "Invalid RGBA buffer length: expected {}, got {}",
            expected_u64,
            rgba.len()
        ));
    }

    let mut buffer = Vec::new();
    let cursor = Cursor::new(&mut buffer);
    match format {
        ExportFormat::Png => {
            let mut encoder = image::codecs::png::PngEncoder::new(cursor);
            attach_profile(&mut encoder, color_profile, "PNG")?;
            encoder
                .write_image(rgba, width, height, ExtendedColorType::Rgba8)
                .map_err(|e| format!("PNG encoding error: {e}"))?;
        }
        ExportFormat::Jpeg => {
            let rgb = rgba_to_rgb(rgba);
            let mut encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(cursor, quality.clamp(1, 100));
            attach_profile(&mut encoder, color_profile, "JPEG")?;
            encoder
                .write_image(&rgb, width, height, ExtendedColorType::Rgb8)
                .map_err(|e| format!("JPEG encoding error: {e}"))?;
        }
        ExportFormat::Webp => {
            let mut encoder = image::codecs::webp::WebPEncoder::new_lossless(cursor);
            attach_profile(&mut encoder, color_profile, "WebP")?;
            encoder
                .write_image(rgba, width, height, ExtendedColorType::Rgba8)
                .map_err(|e| format!("WebP encoding error: {e}"))?;
        }
        ExportFormat::Svg | ExportFormat::Pdf => {
            return Err("Vector formats (SVG/PDF) use dedicated generators".to_string());
        }
    }
    Ok(buffer)
}
