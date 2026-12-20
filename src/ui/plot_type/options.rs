//! Which plot types the staged (else plotted) variable can be drawn as, and
//! why the others cannot: shared by the top bar's menu and the centered
//! picker.

use crate::app::dimension_defaults::{
    calculate_selected_2d_elements, calculate_selected_surface_elements,
    calculate_selected_volume_elements,
};
use crate::app::{OctantApp, SpatialRole};
use crate::data::coordinates::CoordinateGrid;
use crate::i18n::{PlotKey, fill, tr};
use crate::plots::PlotType;
use crate::plots::common::MAX_GPU_STORAGE_BUFFER_BYTES;
use crate::utils::stack_str;

/// Every plot type, in the order the menus list them.
pub const ORDER: [PlotType; 7] = [
    PlotType::Heatmap,
    PlotType::Line,
    PlotType::Sphere,
    PlotType::Surface,
    PlotType::Volume,
    PlotType::PointCloud,
    PlotType::Points,
];

/// Why a plot type cannot be picked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blocked {
    /// Label images draw only on the heatmap.
    LabelsOnly,
    /// The grid, by name, does not support it.
    Unsupported(&'static str),
    /// 2D aggregation (resampling) is on.
    Aggregation,
    /// Its data, in MB, is past the GPU limit.
    GpuLimit(f64),
}

/// A plot type and, when it cannot be picked, why.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotOption {
    pub plot_type: PlotType,
    pub blocked: Option<Blocked>,
}

/// What decides the plot types of the variable shown.
struct Facts {
    label_image: bool,
    volume_mb: f64,
    volume_fits: bool,
    /// A HEALPix grid's cells, never thinned, past one storage buffer.
    healpix_mb: Option<f64>,
    /// Whether the active variable is scattered 1D point data (only `PlotType::Points`).
    is_points: bool,
    supported: Option<&'static [PlotType]>,
    grid_name: &'static str,
    aggregated: bool,
}

impl Facts {
    fn of(app: &OctantApp) -> Self {
        let var = app
            .selected_variable_info()
            .or_else(|| app.effective_variable_info());
        let is_points = is_point_variable(app, var);
        let has_3d = var.is_some_and(|v| v.shape.len() >= 3 || v.dimension_names.len() >= 3);
        // 3D types read their own level of a multiscale variable: measured
        // there, and never aggregated like the heatmap.
        let volume = var.map_or(0, |_| calculate_selected_volume_elements(app));
        let multiscale = var.is_some_and(|v| v.stack_base().is_some());
        let discrete = app
            .selected
            .dim_config
            .iter()
            .any(|c| c.spatial == SpatialRole::Grid);
        let (supported, grid_name) = if is_points {
            // Point stores plot only as points (named like the other grids' topologies).
            (
                Some(&[PlotType::Points][..]),
                crate::i18n::tr(crate::i18n::PlotKey::GridScatteredPoints),
            )
        } else {
            supported_plots(app, discrete)
        };
        let healpix = discrete || plotted_grid(app).is_some_and(CoordinateGrid::is_healpix);
        let mesh = calculate_selected_surface_elements(app);
        let max = crate::plots::common::MAX_GPU_STORAGE_BUFFER_ELEMENTS;
        let healpix_mb = (healpix && mesh > max).then(|| megabytes(mesh));
        let aggregated = !is_points
            && !multiscale
            && if app.is_exploring_unplotted_variable() {
                !has_3d
                    && calculate_selected_2d_elements(app)
                        > crate::plots::limits::max_storage_elements()
            } else {
                app.base_resampled()
            };
        Self {
            label_image: var.is_some_and(crate::data::VariableInfo::is_label_image),
            volume_mb: megabytes(volume),
            volume_fits: volume <= crate::plots::common::MAX_GPU_STORAGE_BUFFER_ELEMENTS,
            healpix_mb,
            is_points,
            supported,
            grid_name,
            aggregated,
        }
    }

    /// Why `plot_type` cannot be picked, `None` when it can.
    fn blocked(&self, plot_type: PlotType) -> Option<Blocked> {
        if self.is_points {
            return (plot_type != PlotType::Points).then_some(Blocked::Unsupported(self.grid_name));
        }
        if plot_type == PlotType::Points {
            return Some(Blocked::Unsupported(self.grid_name));
        }
        let volumetric = matches!(plot_type, PlotType::Volume | PlotType::PointCloud);
        let surface = matches!(plot_type, PlotType::Sphere | PlotType::Surface);
        Some(if self.label_image && plot_type != PlotType::Heatmap {
            Blocked::LabelsOnly
        } else if !self.supported.is_none_or(|p| p.contains(&plot_type)) {
            Blocked::Unsupported(self.grid_name)
        } else if plot_type == PlotType::Heatmap {
            return None;
        } else if surface {
            // Meshes draw a thinned grid of any size (`LayerData::mesh`),
            // except HEALPix, whose cells are not laid out in rows.
            return self.healpix_mb.map(Blocked::GpuLimit);
        } else if self.aggregated {
            Blocked::Aggregation
        } else if volumetric && !self.volume_fits {
            Blocked::GpuLimit(self.volume_mb)
        } else {
            return None;
        })
    }
}

/// Whether `var` holds scattered points (one `point` dimension and the `point_attributes`
/// only point stores list, so a NetCDF `[point]` array stays gridded data); without a
/// variable, whether points are plotted.
pub fn is_point_variable(app: &OctantApp, var: Option<&crate::data::VariableInfo>) -> bool {
    match var {
        Some(v) => {
            v.attributes.contains_key("point_attributes")
                && matches!(&v.dimension_names[..], [d] if d.eq_ignore_ascii_case("point"))
        }
        None => app.layers.base.data.scattered.is_some(),
    }
}

fn megabytes(elements: usize) -> f64 {
    (elements as f64 * 4.0) / (1024.0 * 1024.0)
}

const STRUCTURED_PLOTS: &[PlotType] = &[
    PlotType::Heatmap,
    PlotType::Line,
    PlotType::Surface,
    PlotType::Volume,
    PlotType::Sphere,
    PlotType::PointCloud,
];

const DISCRETE_PLOTS: &[PlotType] = &[
    PlotType::Heatmap,
    PlotType::Line,
    PlotType::Surface,
    PlotType::Sphere,
];

/// The plot types a discrete grid, or the plotted variable's grid, supports
/// and the grid's name; `None` when any goes.
fn supported_plots(app: &OctantApp, discrete: bool) -> (Option<&'static [PlotType]>, &'static str) {
    if discrete {
        return (Some(DISCRETE_PLOTS), tr(PlotKey::GridHealpixDiscrete));
    }
    match plotted_grid(app) {
        Some(grid) => {
            let plots = if grid.spatial_rank() == 1 {
                DISCRETE_PLOTS
            } else {
                STRUCTURED_PLOTS
            };
            (Some(plots), grid.name())
        }
        None => (None, "active"),
    }
}

/// The plotted grid, when the variable shown is the plotted one.
fn plotted_grid(app: &OctantApp) -> Option<&CoordinateGrid> {
    let var = app
        .selected_variable_info()
        .or_else(|| app.effective_variable_info());
    let plotted = app.effective_variable_info().map(|p| &p.name);
    let matrix = app.layers.base.data.matrix.as_ref()?;
    (var.map(|v| &v.name) == plotted).then_some(&matrix.grid)
}

/// The options menus list: `Points` (last) only for point data, the one type it plots.
pub fn listed(options: &[PlotOption]) -> &[PlotOption] {
    match options.split_last() {
        Some((last, rest)) if last.plot_type == PlotType::Points && last.blocked.is_some() => rest,
        _ => options,
    }
}

/// Every plot type and whether it can be picked (menus run
/// `fall_back_to_heatmap` first).
pub fn plot_options(app: &OctantApp) -> [PlotOption; 7] {
    let facts = Facts::of(app);
    ORDER.map(|plot_type| PlotOption {
        plot_type,
        blocked: facts.blocked(plot_type),
    })
}

/// The heatmap, once the plotted type lost what it draws, or a label image
/// or aggregation rules it out (and no new variable is staged or loading).
pub fn fall_back_to_heatmap(app: &mut OctantApp) {
    let var = (app.selected_variable_info()).or_else(|| app.effective_variable_info());
    let label_image = var.is_some_and(crate::data::VariableInfo::is_label_image);
    let loading =
        app.layers.base.load.block_key.is_some() || app.data.block_prefetcher.pending_count() > 0;
    if app.is_exploring_unplotted_variable() || loading {
        return;
    }
    let base = &app.layers.base;
    let lost = match app.selected.plot_type {
        PlotType::Heatmap => false,
        _ if app.base_resampled() || label_image => true,
        PlotType::Volume | PlotType::PointCloud => base.data.volume.is_none(),
        PlotType::Sphere | PlotType::Surface => {
            base.renderers.sphere.is_none() && base.data.matrix.is_none()
        }
        PlotType::Line => false,
        PlotType::Points => false,
    };
    if lost {
        app.switch_plot_type(PlotType::Heatmap);
    }
}

/// Why a plot type is blocked, for the menus.
pub fn blocked_text(buf: &mut [u8; 256], blocked: Blocked) -> &str {
    match blocked {
        Blocked::LabelsOnly => tr(PlotKey::LabelsHeatmapOnly),
        Blocked::Unsupported(grid) => fill(buf, tr(PlotKey::UnsupportedForGrid), &[&grid]),
        Blocked::Aggregation => tr(PlotKey::DisabledAggregation),
        Blocked::GpuLimit(mb) => {
            let mut mb_buf = [0; 24];
            let mb = stack_str(&mut mb_buf, format_args!("{mb:.0}"));
            // Volumes, point clouds and meshes keep the default budget.
            let limit = MAX_GPU_STORAGE_BUFFER_BYTES / (1024 * 1024);
            fill(buf, tr(PlotKey::DisabledGpuLimit), &[&mb, &limit])
        }
    }
}
