//! Data-layer utility modules (executor, metadata normalization, grids,
//! paths, remote URLs, units, and typed error).

pub mod error;
pub mod executor;
#[cfg(test)]
mod executor_tests;
pub mod grid;
pub mod grid_flips;
pub mod metadata;
pub mod path;
pub mod remote;
pub mod units;

pub use metadata::extract_store_variables as extract_store_variables_consolidated;
pub use metadata::resolve_array_dimension_names;
pub use path::{expand_tilde, expand_tilde_str, infer_store_kind_from_target};
pub use units::{
    ByteSize, CountMetric, calculate_variable_size_bytes, data_type_bytes, format_byte_size,
};

/// Computes `(min, max)` over finite values with `|v| <= 1e30`, falling back
/// to `(0.0, 1.0)` when none are finite.
pub fn compute_finite_min_max(values: &[f32]) -> (f32, f32) {
    let (lo, hi) = values
        .iter()
        .copied()
        .filter(|v| v.is_finite() && v.abs() <= 1e30)
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });

    if lo.is_finite() && hi.is_finite() {
        (lo, hi)
    } else {
        (0.0, 1.0)
    }
}
