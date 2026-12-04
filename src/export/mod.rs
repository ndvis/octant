//! Figure and Canvas Export Subsystem.

pub mod clipboard;
pub mod color_profile;
#[cfg(target_arch = "wasm32")]
mod download;
pub mod raster;
pub mod vector;

pub use clipboard::reveal_in_file_manager;
pub use color_profile::{ExportColorProfile, MAX_DISPLAY_P3_GAMMA, MIN_DISPLAY_P3_GAMMA};
pub use raster::{cover_rgba, crop_rgba_buffer, encode_raster_image, request_pixels};
pub use vector::{generate_pdf, generate_svg};

use crate::i18n::{ExportKey, tr};
use std::path::{Path, PathBuf};

/// Supported export formats for saving figures and canvases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ExportFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
    Svg,
    Pdf,
}

impl ExportFormat {
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Webp, Self::Svg, Self::Pdf];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
        }
    }

    /// The format a file extension names, any case; `jpeg` too.
    pub fn from_extension(ext: &str) -> Option<Self> {
        let ext = ext.to_ascii_lowercase();
        let ext = if ext == "jpeg" { "jpg" } else { ext.as_str() };
        Self::ALL.into_iter().find(|f| f.extension() == ext)
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Svg => "image/svg+xml",
            Self::Pdf => "application/pdf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => tr(ExportKey::Png),
            Self::Jpeg => tr(ExportKey::Jpeg),
            Self::Webp => tr(ExportKey::Webp),
            Self::Svg => tr(ExportKey::Svg),
            Self::Pdf => tr(ExportKey::Pdf),
        }
    }
}

/// Target area of the canvas to export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ExportTarget {
    #[default]
    FullCanvas,
    RoiCrop,
}

/// Aspect ratio presets for the Region of Interest (ROI) crop box.
#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum AspectPreset {
    #[default]
    Freeform,
    Ratio16x9,
    Ratio4x3,
    Ratio1x1,
}

impl AspectPreset {
    pub const ALL: [Self; 4] = [
        Self::Freeform,
        Self::Ratio16x9,
        Self::Ratio4x3,
        Self::Ratio1x1,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Freeform => tr(ExportKey::AspectFreeform),
            Self::Ratio16x9 => tr(ExportKey::Aspect16x9),
            Self::Ratio4x3 => tr(ExportKey::Aspect4x3),
            Self::Ratio1x1 => tr(ExportKey::Aspect1x1),
        }
    }

    pub fn ratio(self) -> Option<f32> {
        match self {
            Self::Freeform => None,
            Self::Ratio16x9 => Some(16.0 / 9.0),
            Self::Ratio4x3 => Some(4.0 / 3.0),
            Self::Ratio1x1 => Some(1.0),
        }
    }
}

/// Interactive Region of Interest (ROI) crop box in normalized coordinates [0.0..=1.0].
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RoiCropBox {
    pub u_min: f32,
    pub v_min: f32,
    pub u_max: f32,
    pub v_max: f32,
    pub aspect: AspectPreset,
}

impl Default for RoiCropBox {
    fn default() -> Self {
        Self {
            u_min: 0.1,
            v_min: 0.1,
            u_max: 0.9,
            v_max: 0.9,
            aspect: AspectPreset::Freeform,
        }
    }
}

impl RoiCropBox {
    pub fn clamp_bounds(&mut self) {
        self.u_min = self.u_min.clamp(0.0, 0.95);
        self.v_min = self.v_min.clamp(0.0, 0.95);
        self.u_max = self.u_max.clamp(self.u_min + 0.05, 1.0);
        self.v_max = self.v_max.clamp(self.v_min + 0.05, 1.0);
    }
}

/// Generates a standardized timestamped export filename for a variable.
pub fn generate_export_filename(var_name: &str, format: ExportFormat) -> String {
    let now = web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe_var = var_name.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
    format!("octant_{}_{}.{}", safe_var, now, format.extension())
}

/// Returns default Downloads directory path or fallback.
pub fn default_downloads_dir() -> String {
    let dl = crate::utils::expand_tilde("~/Downloads");
    if dl.exists() {
        dl.to_string_lossy().to_string()
    } else {
        crate::utils::expand_tilde("~")
            .to_string_lossy()
            .to_string()
    }
}

/// Resolves user export directory strings (expanding ~ and relative paths).
pub fn resolve_export_path(dir: &str, filename: &str) -> PathBuf {
    crate::utils::expand_tilde(dir).join(filename)
}

/// User configurable export settings.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ExportSettings {
    pub format: ExportFormat,
    pub target: ExportTarget,
    pub jpeg_quality: u8,
    pub export_dir: String,
    pub custom_filename: String,
    #[serde(default)]
    pub color_profile: ExportColorProfile,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::Png,
            target: ExportTarget::FullCanvas,
            jpeg_quality: 90,
            export_dir: default_downloads_dir(),
            custom_filename: String::new(),
            color_profile: ExportColorProfile::default(),
        }
    }
}

/// In-flight screenshot / export request dispatched to the frame lifecycle.
#[derive(Clone, Debug)]
pub struct PendingExportRequest {
    pub format: ExportFormat,
    pub target: ExportTarget,
    pub roi: RoiCropBox,
    pub jpeg_quality: u8,
    pub color_profile: ExportColorProfile,
    pub copy_to_clipboard: bool,
    pub output_path: Option<PathBuf>,
    pub canvas_rect_in_points: egui::Rect,
    pub pixels_per_point: f32,
    /// The saved image's exact pixels (`--snapshot --size`): the capture
    /// scaled to cover them and centre-cropped; `None` keeps the canvas's.
    pub size: Option<[u32; 2]>,
    /// Filled by the screenshot callback once the frame's pixels are read.
    pub screenshot: ScreenshotSlot,
}

/// Where a requested screenshot lands; egui calls back outside the frame.
pub type ScreenshotSlot =
    std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>;

impl PendingExportRequest {
    /// Computes the pixel-space crop rectangle `(crop_x, crop_y, crop_w, crop_h)` clamped to source bounds.
    pub fn compute_crop_rect(&self, full_w: u32, full_h: u32) -> (u32, u32, u32, u32) {
        let ppp = self.pixels_per_point.max(1.0);
        let cr = self.canvas_rect_in_points;
        let (u0, v0, u1, v1) = match self.target {
            ExportTarget::FullCanvas => (0.0, 0.0, 1.0, 1.0),
            ExportTarget::RoiCrop => (
                self.roi.u_min,
                self.roi.v_min,
                self.roi.u_max,
                self.roi.v_max,
            ),
        };
        let cx = ((cr.left() + u0 * cr.width()) * ppp).round() as u32;
        let cy = ((cr.top() + v0 * cr.height()) * ppp).round() as u32;
        let cw = (((u1 - u0) * cr.width()) * ppp).round() as u32;
        let ch = (((v1 - v0) * cr.height()) * ppp).round() as u32;
        let crop_x = cx.min(full_w.saturating_sub(1));
        let crop_y = cy.min(full_h.saturating_sub(1));
        let crop_w = cw.min(full_w.saturating_sub(crop_x)).max(1);
        let crop_h = ch.min(full_h.saturating_sub(crop_y)).max(1);
        (crop_x, crop_y, crop_w, crop_h)
    }
}

/// Encodes raw RGBA8 image pixels into any supported figure export format (PNG, JPEG, WebP, SVG, PDF).
pub fn encode_figure(
    rgba: &[u8],
    [width, height]: [u32; 2],
    format: ExportFormat,
    quality: u8,
    color_profile: ExportColorProfile,
    title: &str,
    var_name: &str,
) -> Result<Vec<u8>, String> {
    match format {
        ExportFormat::Png | ExportFormat::Jpeg | ExportFormat::Webp => {
            encode_raster_image(rgba, width, height, format, quality, color_profile)
        }
        ExportFormat::Svg => generate_svg(rgba, width, height, title, var_name, color_profile),
        ExportFormat::Pdf => generate_pdf(rgba, width, height, title, color_profile),
    }
}

/// Helper to write an exported file safely to disk (creates directories if missing).
/// The web has no filesystem: there the browser downloads it under the path's file name.
pub fn save_exported_file(data: &[u8], path: &Path, format: ExportFormat) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let name = path.file_name().map(|s| s.to_string_lossy());
        let name = name.as_deref().unwrap_or(tr(ExportKey::FallbackFilename));
        download::download(data, name, format.mime()).map_err(|e| {
            log::error!("Browser download of {name} failed: {e}");
            crate::i18n::filled(tr(ExportKey::WriteFileFailed), &[&name])
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = format;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| crate::i18n::filled(tr(ExportKey::CreateDirFailed), &[&e]))?;
        }
        std::fs::write(path, data)
            .map_err(|e| crate::i18n::filled(tr(ExportKey::WriteFileFailed), &[&e]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crop_rgba_buffer() {
        let src = vec![
            10, 10, 10, 255, 20, 20, 20, 255, 30, 30, 30, 255, 40, 40, 40, 255,
        ];
        let (cropped, w, h) = crop_rgba_buffer(&src, 2, 2, 1, 0, 1, 2);
        assert_eq!(w, 1);
        assert_eq!(h, 2);
        assert_eq!(cropped.len(), 8);
        assert_eq!(&cropped[0..4], &[20, 20, 20, 255]);
        assert_eq!(&cropped[4..8], &[40, 40, 40, 255]);
    }

    #[test]
    fn cover_keeps_the_centre_and_gives_the_exact_size() {
        // Three pixels in a row: a square target keeps the middle one.
        let row = [10, 10, 10, 255, 20, 20, 20, 255, 30, 30, 30, 255];
        let (out, w, h) = cover_rgba(row.to_vec(), 3, 1, [1, 1]);
        assert_eq!((w, h, out), (1, 1, vec![20, 20, 20, 255]));
        // A tall capture to a wide target: scaled and cut to exactly 4 x 2.
        let (out, w, h) = cover_rgba(vec![128; 2 * 4 * 4], 2, 4, [4, 2]);
        assert_eq!((w, h, out.len()), (4, 2, 4 * 2 * 4));
        let unchanged = cover_rgba(row.to_vec(), 3, 1, [0, 5]);
        assert_eq!(
            unchanged,
            (row.to_vec(), 3, 1),
            "a zero target changes nothing"
        );
    }

    #[test]
    fn test_encode_raster_profiles() {
        let rgba = [255u8, 0, 0, 255, 0, 255, 0, 255];
        let srgb = ExportColorProfile::default();
        let p3 = ExportColorProfile {
            display_p3: true,
            gamma: 2.2,
        };
        let cases: [(ExportFormat, &[u8]); 3] = [
            (ExportFormat::Png, b"iCCP"),
            (ExportFormat::Jpeg, b"ICC_PROFILE"),
            (ExportFormat::Webp, b"ICCP"),
        ];
        for (fmt, marker) in cases {
            let off = encode_raster_image(&rgba, 2, 1, fmt, 90, srgb).unwrap();
            let on = encode_raster_image(&rgba, 2, 1, fmt, 90, p3).unwrap();
            assert!(!off.windows(marker.len()).any(|w| w == marker));
            assert!(on.windows(marker.len()).any(|w| w == marker));
        }
    }

    #[test]
    fn test_generate_svg_and_pdf() {
        let rgba = vec![0u8, 0, 255, 255];
        let srgb = ExportColorProfile::default();
        let p3 = ExportColorProfile {
            display_p3: true,
            gamma: 2.4,
        };

        let svg_srgb = generate_svg(&rgba, 1, 1, "Test Plot", "temp", srgb).unwrap();
        let svg_p3 = generate_svg(&rgba, 1, 1, "Test Plot", "temp", p3).unwrap();
        assert!(
            String::from_utf8(svg_srgb.clone())
                .unwrap()
                .contains("<svg")
        );
        assert!(String::from_utf8(svg_p3.clone()).unwrap().contains("<svg"));
        // Display P3 embeds the ICC profile inside the SVG's base64 PNG payload.
        assert!(svg_p3.len() > svg_srgb.len());

        let pdf_srgb = generate_pdf(&rgba, 1, 1, "Test PDF", srgb).unwrap();
        assert!(pdf_srgb.starts_with(b"%PDF-1.4"));
        assert!(pdf_srgb.ends_with(b"%%EOF\n"));
        let pdf_str = String::from_utf8_lossy(&pdf_srgb);
        assert!(pdf_str.contains("/ColorSpace /DeviceRGB"));
        assert!(!pdf_str.contains("/CalRGB"));

        let pdf_p3 = generate_pdf(&rgba, 1, 1, "Test PDF", p3).unwrap();
        let pdf_p3_str = String::from_utf8_lossy(&pdf_p3);
        assert!(pdf_p3_str.contains("/ColorSpace [/CalRGB"));
        assert!(pdf_p3_str.contains("/Gamma [2.4000 2.4000 2.4000]"));
    }
}
