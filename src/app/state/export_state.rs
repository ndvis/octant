//! The figure export's state: its settings, the export dialog and crop box,
//! and the capture in flight.

#[derive(Default)]
pub struct ExportState {
    pub export_settings: crate::export::ExportSettings,
    pub show_export_modal: bool,
    pub show_crop_overlay: bool,
    pub roi_crop_box: crate::export::RoiCropBox,
    pub pending_export: Option<crate::export::PendingExportRequest>,
    pub export_flash_timer: Option<web_time::Instant>,
}

impl ExportState {
    /// Whether a figure capture is in flight: transient overlays, toolbars
    /// and tooltips stay hidden so they never land in the figure.
    pub fn capturing(&self) -> bool {
        self.pending_export.is_some()
    }

    /// Triggers an export request for the canvas / figure.
    pub fn request(&mut self, output_path: std::path::PathBuf, copy_to_clipboard: bool) {
        let target = if self.show_crop_overlay {
            crate::export::ExportTarget::RoiCrop
        } else {
            self.export_settings.target
        };

        self.pending_export = Some(crate::export::PendingExportRequest {
            format: self.export_settings.format,
            target,
            roi: self.roi_crop_box,
            jpeg_quality: self.export_settings.jpeg_quality,
            color_profile: self.export_settings.color_profile,
            copy_to_clipboard,
            output_path: if output_path.as_os_str().is_empty() {
                None
            } else {
                Some(output_path)
            },
            canvas_rect_in_points: egui::Rect::NOTHING,
            pixels_per_point: 1.0,
            size: None,
            screenshot: Default::default(),
        });
    }

    /// Takes the pending export once its screenshot has arrived, starting the
    /// canvas flash; until then the request stays pending.
    pub fn take_captured(
        &mut self,
    ) -> Option<(
        crate::export::PendingExportRequest,
        std::sync::Arc<egui::ColorImage>,
    )> {
        let req = self.pending_export.take()?;
        if req.canvas_rect_in_points == egui::Rect::NOTHING {
            self.pending_export = Some(req);
            return None;
        }
        let screenshot = req
            .screenshot
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        let Some(image) = screenshot else {
            self.pending_export = Some(req);
            return None;
        };
        self.export_flash_timer = Some(web_time::Instant::now());
        Some((req, image))
    }
}
