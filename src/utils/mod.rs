pub mod colormap;
/// Development-only log helpers, called by hand while debugging; kept though nothing calls them.
pub mod diagnostics;
/// Future work: the typed error meant to replace `BlockStoreError` (`Box<dyn Error>`) and
/// `Result<_, String>`; not used yet.
pub use octant_data::utils::{
    ByteSize, CountMetric, calculate_variable_size_bytes, data_type_bytes, error, executor,
    expand_tilde, expand_tilde_str, extract_store_variables_consolidated, format_byte_size, grid,
    grid_flips, infer_store_kind_from_target, metadata, path, remote,
    resolve_array_dimension_names, units,
};
pub mod height;
pub mod math;
pub use octant_i18n::stack_str;

pub use math::{
    apply_zoom_pan_at_point, compute_finite_min_max, ease_in_out_cubic, lerp3, scroll_zoom_factor,
    xorshift64_f32,
};

/// A 64-bit key for `value`, for caches keyed on several inputs at once.
pub fn hash_key(value: impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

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
