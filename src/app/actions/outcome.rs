//! What actions did, or why they did nothing: data, worded by the front
//! ends (`answer.rs` for voice).

use super::DimRole;
use super::ask::DimSummary;
use super::resolve::Resolution;
use crate::plots::PlotType;

/// A variable's formatted attributes (`card.rs`) for answers and the speaker.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VariableCard {
    pub attributes: Vec<(String, String)>,
}

/// What an action did.
#[derive(Debug, Clone, PartialEq)]
pub enum Done {
    Opening(String),
    GalleryOpened,
    Selected(String),
    OverlayAdded(String),
    LayerShown {
        layer: String,
        visible: bool,
    },
    OverlayRemoved(String),
    ColorRange {
        layer: String,
        min: f32,
        max: f32,
    },
    /// The export dialog opened on this format.
    ExportOpened(String),
    WellPicked(String),
    /// A dataset or group: its name, its variables counted, the first
    /// entries (groups, then variables).
    DatasetShown {
        name: String,
        variables: usize,
        entries: Vec<String>,
    },
    /// The Variables panel searched for `text`.
    Searching {
        text: String,
        matches: usize,
    },
    VariableShown {
        name: String,
        long_name: Option<String>,
        units: Option<String>,
        dims: Vec<DimSummary>,
        card: VariableCard,
    },
    /// What is plotted: the step of its animated dimension, its colormap,
    /// its overlays, the variable staged when another one is, its units, the
    /// values seen (the data's extent) and where it slices the dimensions
    /// read at one index.
    ViewShown {
        variable: String,
        plot_type: PlotType,
        step: Option<(String, String)>,
        colormap: String,
        overlays: usize,
        staged: Option<String>,
        units: Option<String>,
        values: Option<(f32, f32)>,
        slice: Vec<(String, String)>,
        /// The plotted variable's card.
        card: VariableCard,
    },
    /// A dimension and the coordinate it moved to, as the hover writes it.
    DimSet {
        dim: String,
        value: String,
    },
    RangeSet {
        dim: String,
        from: String,
        to: String,
    },
    RoleSet {
        dim: String,
        role: DimRole,
    },
    Plotted {
        variable: String,
        plot_type: PlotType,
    },
    Playing,
    Paused,
    Stepped(i32),
    Colormap(String),
    /// The heatmap zoomed to a window (`SetView`).
    ViewSet,
    /// The 3D camera turned and moved (`SetCamera`).
    CameraSet,
    /// The staged variable's multiscale level (`SetLevel`).
    LevelSet(crate::app::layers::LevelChoice),
    CompositeSet,
    ColorStyleSet,
    CoastlinesSet,
    /// What heatmaps of projected data are drawn in (`SetProjection`).
    ProjectionSet,
    ViewReset,
}

/// What a name named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Source,
    Layer,
    Format,
    Well,
    Group,
    Dimension,
    Variable,
    PlotType,
    Colormap,
}

/// Why an action did nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    NoDataset,
    NotFound {
        kind: NameKind,
        text: String,
        closest: Vec<String>,
    },
    Ambiguous {
        kind: NameKind,
        text: String,
        matches: Vec<String>,
    },
    /// The staged variable cannot be drawn as this plot type.
    Blocked {
        plot_type: PlotType,
        reason: String,
    },
    NothingToAnimate,
    /// A field asked without a well named or picked.
    NoWellPicked,
    NotUnderstood(String),
    /// The app refused and said why (a desktop-only gallery entry).
    Refused,
    /// No overlay can be added: why.
    OverlayUnavailable(String),
    /// No coordinate of `dim` matches `value`.
    NoValue {
        dim: String,
        value: String,
    },
    /// `value` is not a projection Octant can draw in, and why.
    ProjectionRefused {
        value: String,
        refusal: crate::app::reprojection::Refusal,
    },
    /// What it needs is being read (coordinates, a plate's wells): the
    /// command waits for it.
    Reading,
}

pub type Outcome = Result<Done, Failure>;

/// `resolution` of `text` as a value or the failure it answers.
pub(super) fn resolved<T>(
    resolution: Resolution<T>,
    kind: NameKind,
    text: &str,
) -> Result<T, Failure> {
    let text = text.to_string();
    match resolution {
        Resolution::Resolved(value) => Ok(value),
        Resolution::Ambiguous(matches) => Err(Failure::Ambiguous {
            kind,
            text,
            matches,
        }),
        Resolution::NotFound(closest) => Err(Failure::NotFound {
            kind,
            text,
            closest,
        }),
    }
}
