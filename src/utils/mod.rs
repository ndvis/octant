pub mod colormap;
/// Development-only log helpers, called by hand while debugging; kept though nothing calls them.
pub mod diagnostics;
/// Future work: the typed error meant to replace `BlockStoreError` (`Box<dyn Error>`) and
/// `Result<_, String>`; not used yet.
pub mod error;
pub mod executor;
#[cfg(test)]
mod executor_tests;
pub mod grid;
pub mod grid_flips;
pub mod height;
pub mod math;
pub mod metadata;
pub mod path;
pub mod remote;
pub use octant_i18n::stack_str;
pub mod units;

pub use path::{expand_tilde, expand_tilde_str, infer_store_kind_from_target};

pub use math::{
    apply_zoom_pan_at_point, compute_finite_min_max, ease_in_out_cubic, lerp3, scroll_zoom_factor,
    xorshift64_f32,
};
pub use metadata::resolve_array_dimension_names;

pub use units::{
    ByteSize, CountMetric, calculate_variable_size_bytes, data_type_bytes, format_byte_size,
};

/// Convenience alias for format-agnostic metadata extraction
pub use metadata::extract_store_variables as extract_store_variables_consolidated;

#[cfg(test)]
mod stack_str_tests {
    use super::{ByteSize, format_byte_size, stack_str};

    #[test]
    fn test_byte_size_matches_string_formatter() {
        for bytes in [
            0,
            512,
            1024,
            1536,
            50 * 1024 * 1024,
            3 * 1024_u64.pow(4) / 2,
        ] {
            let mut buf = [0u8; 32];
            let stacked = stack_str(&mut buf, format_args!("{}", ByteSize(bytes)));
            assert_eq!(stacked, format_byte_size(bytes));
        }
    }
}
