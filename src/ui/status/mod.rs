//! What the app is loading, shown as a hairline under the top bar
//! (`hairline.rs`) and, for slow loads, a floating chip with the progress
//! and a Stop button (`chip.rs`).

mod chip;
#[cfg(test)]
mod chip_tests;
mod hairline;
#[cfg(test)]
mod tests;

pub use chip::chip_stop;
pub use hairline::{HairlineState, show_loading_hairline};

use crate::{
    app::OctantApp,
    data::blocks::progress::{self, Snapshot},
    i18n::{CommonKey, fill, tr},
    utils::{ByteSize, stack_str},
};

/// Stack buffer large enough for the longest progress label.
type LabelBuf = [u8; 160];

/// One frame's loading: what the block fetches downloaded (a fraction when
/// a reader planned its chunks), and whether Stop can cancel it. Labels are
/// formatted into stack buffers, so building one per frame does not allocate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loading {
    pub(super) snapshot: Snapshot,
    pub(super) cancellable: bool,
}

impl Loading {
    /// `None` when nothing loads.
    pub fn from_app(app: &OctantApp) -> Option<Self> {
        let prefetcher = &app.data.block_prefetcher;
        // Fetches started beside aborted ones show no figure (`progress_known`).
        let blocks = (prefetcher.pending_count() > 0).then(|| match prefetcher.progress_known() {
            true => progress::snapshot(),
            false => Snapshot::default(),
        });
        let points = app.layers.base.data.scattered.as_ref();
        let other = app.data.is_loading
            || app.data.metadata_rx.is_some()
            || app.data.coordinate_loader.pending_count() > 0
            || app.geo.coastline_is_loading;
        Self::from_signals(blocks, points.is_some_and(|s| s.is_loading), other)
    }

    /// Block fetches (with their progress) and point batches can be
    /// stopped (`abort_current_fetch`); metadata, coordinates and coastlines
    /// cannot.
    fn from_signals(blocks: Option<Snapshot>, points: bool, other: bool) -> Option<Self> {
        match blocks {
            Some(snapshot) => Some(Self {
                snapshot,
                cancellable: true,
            }),
            None => (points || other).then_some(Self {
                snapshot: Snapshot::default(),
                cancellable: points,
            }),
        }
    }

    /// The fraction downloaded, `None` while unknown.
    pub fn fraction(&self) -> Option<f32> {
        self.snapshot.fraction
    }

    /// "12.4 MB (45%)" when a reader planned its chunks, else "Loading...".
    fn label<'a>(&self, buf: &'a mut LabelBuf) -> &'a str {
        let Some(fraction) = self.fraction() else {
            return tr(CommonKey::Loading);
        };
        let mut pct = [0; 8];
        let pct = stack_str(&mut pct, format_args!("{:.0}", fraction * 100.0));
        let bytes = ByteSize(self.snapshot.bytes);
        fill(buf, tr(CommonKey::FetchingProgress), &[&bytes, &pct])
    }
}
