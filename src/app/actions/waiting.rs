//! What the command queue waits for before running the next action: a
//! dataset a command opened, something being read, a plot's block.

use crate::app::OctantApp;

impl OctantApp {
    /// Whether no `Plot` the queue ran still waits for its block.
    pub(super) fn plot_settled(&mut self) -> bool {
        if self.commands.plotting.is_some() && !self.new_plot_pending() {
            self.commands.plotting = None;
        }
        self.commands.plotting.is_none()
    }

    /// Whether nothing an action waits for (coordinates, a plate's wells) is
    /// still being read.
    pub(super) fn reads_settled(&mut self) -> bool {
        let busy = self.data.coordinate_loader.pending_count() > 0
            || self.data.plate.as_ref().is_some_and(|p| p.loading());
        let reading = self.commands.reading && busy;
        self.commands.reading = reading;
        !reading
    }

    /// Whether no dataset a command opened is still loading; one that did
    /// not become the active dataset drops the commands after it.
    pub(super) fn opened_dataset_settled(&mut self) -> bool {
        if self.data.metadata_rx.is_some() {
            return false;
        }
        if let Some((origin, store)) = self.commands.opening.take()
            && (self.selected.metadata.is_none() || self.selected.store_target != store)
        {
            self.commands.drop_origin(origin);
        }
        true
    }
}
