//! Compass eligibility: which plot types, CRSs, and plotted axes have a
//! meaningful North-up horizontal orientation.

use crate::app::OctantApp;
use crate::data::coordinates::naming::{contains_ascii_case_insensitive, is_lat_name, is_lon_name};
use crate::data::crs::{self, CrsRef, Resolution};
use crate::data::metadata::VariableInfo;
use crate::plots::PlotType;

/// Whether `plot_type` can display a horizontal map compass.
pub fn plot_supports_compass(plot_type: PlotType) -> bool {
    matches!(
        plot_type,
        PlotType::Heatmap | PlotType::Surface | PlotType::Sphere | PlotType::Points
    )
}

/// Whether `plot_type` has a rotating horizontal ground plane (`Points`, `Surface`),
/// as opposed to a fixed North-up view (`Heatmap`, `Sphere`).
pub fn is_rotating(plot_type: PlotType) -> bool {
    matches!(plot_type, PlotType::Points | PlotType::Surface)
}

/// Whether `app`'s plotted dataset and axes represent a georeferenced
/// horizontal map (or point cloud) whose grid north matches true north.
pub fn is_georeferenced_plot(app: &OctantApp, plot_type: PlotType) -> bool {
    if !plot_supports_compass(plot_type) || app.is_ome_dataset() {
        return false;
    }
    let Some(var) = app.effective_variable_info() else {
        return false;
    };
    let Some(crs_ref) = var.crs.as_ref() else {
        return false;
    };
    if !crs_is_north_up(crs_ref) {
        return false;
    }
    if plot_type == PlotType::Points {
        return true;
    }
    if app
        .layers
        .base
        .data
        .matrix
        .as_ref()
        .is_some_and(|m| m.grid.is_healpix())
    {
        return true;
    }
    let x_dim = app.get_spatial_dim_index(0);
    let y_dim = app.get_spatial_dim_index(1);
    has_horizontal_axes(var, x_dim, y_dim)
}

/// Whether `crs` has grid +Y aligned closely with true north (geographic,
/// cylindrical, UTM, transverse Mercator; excludes polar stereographic,
/// Lambert/Albers conic, and rotated-pole projections).
pub(super) fn crs_is_north_up(crs_ref: &CrsRef) -> bool {
    match crs::resolve(crs_ref) {
        Resolution::Ready(crs) => crs.north_up,
        Resolution::Pending => false,
        Resolution::Unsupported(_) => match crs_ref {
            CrsRef::Wkt(wkt) => wkt_is_north_up(wkt),
            _ => false,
        },
    }
}

/// Fallback north-up check for WKT strings when `proj4wkt` is unavailable (WASM).
pub(super) fn wkt_is_north_up(wkt: &str) -> bool {
    let rejected = [
        "stereographic",
        "lambert",
        "albers",
        "oblique",
        "orthographic",
        "azimuthal",
        "sinusoidal",
        "mollweide",
        "robinson",
        "rotated",
    ];
    if rejected
        .iter()
        .any(|k| contains_ascii_case_insensitive(wkt, k))
    {
        return false;
    }
    let accepted = [
        "geogcs[",
        "geogcrs[",
        "mercator",
        "utm",
        "equidistant_cylindrical",
    ];
    accepted
        .iter()
        .any(|k| contains_ascii_case_insensitive(wkt, k))
}

/// Whether `x_dim` and `y_dim` of `var` name non-rotated east-west and
/// north-south axes (or generic `dim_*` axes placed by an explicit spatial affine).
pub(super) fn has_horizontal_axes(var: &VariableInfo, x_dim: usize, y_dim: usize) -> bool {
    if x_dim == y_dim {
        return false;
    }
    let (Some(x_name), Some(y_name)) = (
        var.dimension_names.get(x_dim),
        var.dimension_names.get(y_dim),
    ) else {
        return false;
    };
    if is_rotated_pole_dim(x_name) || is_rotated_pole_dim(y_name) {
        return false;
    }
    if is_east_axis(x_name) && is_north_axis(y_name) {
        return true;
    }
    var.affine.is_some() && has_dim_prefix(x_name) && has_dim_prefix(y_name)
}

fn is_rotated_pole_dim(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.eq_ignore_ascii_case("rlat")
        || trimmed.eq_ignore_ascii_case("rlon")
        || contains_ascii_case_insensitive(trimmed, "rotated")
}

fn has_dim_prefix(name: &str) -> bool {
    name.as_bytes()
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"dim_"))
}

fn is_east_axis(name: &str) -> bool {
    is_lon_name(name) || contains_ascii_case_insensitive(name, "east")
}

fn is_north_axis(name: &str) -> bool {
    is_lat_name(name) || contains_ascii_case_insensitive(name, "north")
}
