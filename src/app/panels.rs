//! Opening and closing the floating panels, by their toolbar buttons, close
//! buttons or shortcuts alike: keyboard focus enters a panel opened by keys
//! and returns to what opened it when it closes (`ui::chrome::follow_panel_focus`).

use super::OctantApp;
use crate::ui::panel_layout::Panel;

impl OctantApp {
    /// Opens or closes `panel`. Closing the last of Variables and
    /// Dimensions drops the staged, unplotted selection.
    pub fn set_panel_open(&mut self, panel: Panel, open: bool) {
        if !self.ui.layout.show_panel(panel, open) || open {
            return;
        }
        let exploring = matches!(panel, Panel::Variables | Panel::Dimensions);
        if exploring
            && !self.ui.layout.show_variables_overlay
            && !self.ui.layout.show_variable_controls
        {
            self.revert_selected_state_to_plotted();
        }
    }

    pub fn toggle_panel(&mut self, panel: Panel) {
        let open = !self.ui.layout.panel_shown(panel);
        self.set_panel_open(panel, open);
    }
}

impl crate::app::state::UiLayoutState {
    /// Opens or closes `panel`, keeping a staged selection (plotting closes
    /// the panels while its block loads); whether it changed. Keyboard focus
    /// follows when the chrome next draws (`ui::chrome::follow_panel_focus`).
    pub fn show_panel(&mut self, panel: Panel, open: bool) -> bool {
        let shown = self.panel_shown_mut(panel);
        if *shown == open {
            return false;
        }
        *shown = open;
        self.panel_focus.push((panel, open));
        true
    }
}
