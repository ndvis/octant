//! egui layout, panel toggles, theme, and modal window states.

use crate::ui::panel_layout::Panel;

#[derive(Clone, Debug)]
pub struct UiLayoutState {
    pub show_dataset_panel: bool,
    pub dataset_overlay_width: f32,
    pub show_hero: bool,
    pub hero_state: crate::ui::hero::HeroState,
    /// The Dataset panel's format chip and override (`ui/dataset/format_pick.rs`).
    pub format_pick: crate::ui::dataset::format_pick::FormatPick,
    pub show_variables_overlay: bool,
    pub show_settings_panel: bool,
    pub show_variable_controls: bool,
    /// The Dimensions panel's Add Overlay toggle.
    pub plot_as_overlay: bool,
    /// Opens the Settings' Layers menu on the next frame.
    pub reveal_layers_menu: bool,
    pub variables_overlay_width: f32,
    pub variable_search: String,
    /// The search of the open band picker (`variables_overlay/picker.rs`).
    pub band_search: String,
    pub show_bottom_bar: bool,
    /// The top bar, else the thin strip that shows it again.
    pub show_top_bar: bool,
    /// The loading line under the top bar.
    pub loading_hairline: crate::ui::status::HairlineState,
    pub show_hover_card: bool,
    /// Scale bar on 2D plots of images with a physical pixel size.
    pub show_scale_bar: bool,
    /// Compass rose on rotating horizontal 3D plots (`Points`, `Surface`), on by default.
    pub show_compass: bool,
    /// Compass rose on North-up plots (`Heatmap`, `Sphere`), off by default.
    pub show_compass_static: bool,
    /// Dragged compass center as a canvas fraction (`None` = top-right corner).
    pub compass_pos: Option<egui::Pos2>,
    /// Ticks and grid lines on 2D plots' axes.
    pub axis_style: crate::ui::axes::AxisStyle,
    /// Whether 2D plots draw their axes (off for `--snapshot --no-axes`).
    pub show_axes: bool,
    pub settings_overlay_width: f32,
    pub panel_positions: crate::ui::panel_layout::PanelPositions,
    /// The canvas size in physical pixels, recorded every frame: the level
    /// of a multiscale variable a plot reads fits it.
    pub canvas_px: [u32; 2],
    pub theme_preference: egui::ThemePreference,
    pub enforce_data_aspect_ratio: bool,
    pub colorbar_transparency: f32,

    // Modal windows
    pub show_gallery_window: bool,
    pub show_about_window: bool,
    /// The keyboard shortcut list.
    pub show_shortcuts: bool,
    /// The centered plot type picker.
    pub show_plot_picker: bool,
    pub gallery_search_query: String,
    /// The gallery's domain and format chips; `None`: All.
    pub gallery_domain: Option<crate::gallery::Domain>,
    pub gallery_format: Option<crate::gallery::Format>,
    /// Panels opened (`true`) or closed since keyboard focus last followed
    /// them (`OctantApp::follow_panel_focus`).
    pub(crate) panel_focus: Vec<(Panel, bool)>,
}

impl Default for UiLayoutState {
    fn default() -> Self {
        Self {
            show_dataset_panel: false,
            dataset_overlay_width: 280.0,
            show_hero: true,
            hero_state: crate::ui::hero::HeroState::default(),
            format_pick: Default::default(),
            show_variables_overlay: false,
            show_settings_panel: false,
            show_variable_controls: false,
            plot_as_overlay: false,
            reveal_layers_menu: false,
            variables_overlay_width: 340.0,
            variable_search: String::new(),
            band_search: String::new(),
            show_bottom_bar: true,
            show_top_bar: true,
            loading_hairline: Default::default(),
            show_hover_card: true,
            show_scale_bar: true,
            show_compass: true,
            show_compass_static: false,
            compass_pos: None,
            axis_style: Default::default(),
            show_axes: true,
            settings_overlay_width: 0.0,
            panel_positions: Default::default(),
            canvas_px: [1920, 1080],
            theme_preference: egui::ThemePreference::System,
            enforce_data_aspect_ratio: true,
            colorbar_transparency: 0.0,
            show_gallery_window: false,
            show_about_window: false,
            show_shortcuts: false,
            show_plot_picker: false,
            gallery_search_query: String::new(),
            gallery_domain: None,
            gallery_format: None,
            panel_focus: Vec::new(),
        }
    }
}

impl UiLayoutState {
    /// Whether `panel` is open.
    pub fn panel_shown(&self, panel: Panel) -> bool {
        match panel {
            Panel::Dataset => self.show_dataset_panel,
            Panel::Variables => self.show_variables_overlay,
            Panel::Settings => self.show_settings_panel,
            Panel::Dimensions => self.show_variable_controls,
        }
    }

    pub(crate) fn panel_shown_mut(&mut self, panel: Panel) -> &mut bool {
        match panel {
            Panel::Dataset => &mut self.show_dataset_panel,
            Panel::Variables => &mut self.show_variables_overlay,
            Panel::Settings => &mut self.show_settings_panel,
            Panel::Dimensions => &mut self.show_variable_controls,
        }
    }

    /// Whether the compass is enabled for `plot_type`: on by default for rotating
    /// horizontal 3D plots (`Points`, `Surface`), off by default for `Heatmap` and `Sphere`.
    pub fn compass_shown(&self, plot_type: crate::plots::PlotType) -> bool {
        if plot_type.has_rotating_ground() {
            self.show_compass
        } else {
            self.show_compass_static
        }
    }

    pub fn compass_shown_mut(&mut self, plot_type: crate::plots::PlotType) -> &mut bool {
        if plot_type.has_rotating_ground() {
            &mut self.show_compass
        } else {
            &mut self.show_compass_static
        }
    }
}

impl super::app_state::OctantApp {
    /// Opens the Settings panel and closes the other panels (keeping the
    /// staged selection) and the windows.
    pub fn open_only_settings_panel(&mut self) {
        for panel in [Panel::Dataset, Panel::Variables, Panel::Dimensions] {
            self.ui.layout.show_panel(panel, false);
        }
        self.ui.layout.show_panel(Panel::Settings, true);
        let layout = &mut self.ui.layout;
        layout.show_gallery_window = false;
        layout.show_about_window = false;
        layout.show_shortcuts = false;
        layout.show_plot_picker = false;
    }
}

#[cfg(test)]
mod tests {
    use super::UiLayoutState;
    use crate::plots::PlotType;

    #[test]
    fn compass_defaults_on_for_rotating_3d_and_off_for_heatmap_and_sphere() {
        let mut layout = UiLayoutState::default();
        assert!(layout.compass_shown(PlotType::Points));
        assert!(layout.compass_shown(PlotType::Surface));
        assert!(!layout.compass_shown(PlotType::Heatmap));
        assert!(!layout.compass_shown(PlotType::Sphere));

        *layout.compass_shown_mut(PlotType::Heatmap) = true;
        assert!(layout.compass_shown(PlotType::Heatmap));
        assert!(layout.compass_shown(PlotType::Sphere));

        *layout.compass_shown_mut(PlotType::Points) = false;
        assert!(!layout.compass_shown(PlotType::Points));
        assert!(layout.compass_shown(PlotType::Heatmap));
    }
}
