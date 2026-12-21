//! How a point attribute is coloured: its colormap, whether it is categorical, and the value
//! range of the loaded points.

use crate::app::OctantApp;
use crate::data::points::{PointBatch, compute_percentile_range};
use crate::utils::colormap::registry;

use crate::app::pipeline::color::is_direct_point_color_var;

/// Attributes holding codes or counts, coloured as categories.
pub const CATEGORICAL_POINT_VARS: &[&str] = &[
    "Classification",
    "ReturnNumber",
    "NumberOfReturns",
    "ScannerChannel",
    "ScanDirectionFlag",
    "EdgeOfFlightLine",
    "Synthetic",
    "KeyPoint",
    "Withheld",
    "Overlap",
    "UserData",
    "PointSourceId",
];

/// Whether `var` is coloured as categories.
pub fn is_categorical_point_var(var: &str) -> bool {
    CATEGORICAL_POINT_VARS.contains(&var)
}

impl OctantApp {
    /// Labels the colorbar `var` and picks its colormap kind: Classification takes the ASPRS
    /// class colours, and the colormap they replaced comes back for any other attribute.
    pub(super) fn apply_point_variable_style(&mut self, var: &str) {
        let base = &mut self.layers.base;
        let color = &mut base.color;
        color.custom_label = Some(var.to_owned());
        color.categorical = is_categorical_point_var(var);
        let classes = (var == "Classification")
            .then(|| registry::find("classic:ASPRS classification"))
            .flatten();
        let mut spare = None;
        let saved = match base.data.scattered.as_mut() {
            Some(s) => &mut s.colormap_before_classes,
            None => &mut spare,
        };
        // Saved by key: a row id moves when a custom colormap is removed.
        let mut saved_id = saved.as_deref().and_then(registry::find);
        color.colormap = style_colormap(color.colormap, &mut saved_id, classes);
        *saved = saved_id.map(registry::key_of);
    }

    /// The colour range of the plotted points' colour attribute (`None` for RGB or no points).
    pub(crate) fn point_color_extent(&self) -> Option<(f32, f32)> {
        let state = self.layers.base.data.scattered.as_ref()?;
        let var = (state.color_var()).unwrap_or(self.view.plot_configs.points.color_by.as_str());
        color_range(&state.batches, var).map(|(lo, hi, _)| (lo, hi))
    }
}

/// The colormap to colour with: `classes` when set, saving `current` the first time;
/// otherwise the saved colormap, if any, else `current`.
fn style_colormap(current: u32, saved: &mut Option<u32>, classes: Option<u32>) -> u32 {
    match classes {
        Some(id) => {
            saved.get_or_insert(current);
            id
        }
        None => saved.take().unwrap_or(current),
    }
}

/// The colour range of `var` over `batches`, and whether it is categorical; `None` for direct
/// RGB colours.
pub(super) fn color_range(batches: &[PointBatch], var: &str) -> Option<(f32, f32, bool)> {
    if is_direct_point_color_var(var) {
        return None;
    }
    if var == "Classification" {
        // The ASPRS standard classes, so a class keeps its colour whatever loaded.
        return Some((0.0, 22.0, true));
    }
    let categorical = is_categorical_point_var(var);
    let (lo, hi) = if var == "Intensity" {
        (0.02, 0.98)
    } else {
        (0.0, 1.0)
    };
    let total = batches.iter().map(PointBatch::point_count).sum();
    let columns = batches.iter().map(|b| &b.color[..]);
    compute_percentile_range(columns, total, lo, hi).map(|(lo, hi)| (lo, hi, categorical))
}

/// Whether `var` is a direct RGB mode and every loaded point's RGB is zero.
pub(super) fn is_empty_direct_rgb(batches: &[PointBatch], var: &str) -> bool {
    is_direct_point_color_var(var)
        && batches.iter().any(|b| !b.color.is_empty())
        && !batches
            .iter()
            .flat_map(|b| b.color.iter())
            .any(|v| (v.to_bits() & 0x00FF_FFFF) != 0)
}

#[cfg(test)]
mod tests {
    use super::style_colormap;

    #[test]
    fn classification_colormap_is_restored() {
        let mut saved = None;
        assert_eq!(style_colormap(3, &mut saved, Some(9)), 9);
        assert_eq!(saved, Some(3));
        // Classification again keeps the first colormap saved.
        assert_eq!(style_colormap(9, &mut saved, Some(9)), 9);
        assert_eq!(saved, Some(3));
        assert_eq!(style_colormap(9, &mut saved, None), 3);
        assert_eq!(saved, None);
        assert_eq!(style_colormap(5, &mut saved, None), 5);
    }
}
