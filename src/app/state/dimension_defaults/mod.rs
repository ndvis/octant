//! Default dimension roles, composite initialization, and selection size metrics.

mod composite;
mod defaults;
mod defaults_clamp;
mod defaults_dggs;
mod defaults_spatial;
mod metrics;
mod roles;

pub use composite::{init_composite_defaults, init_layer_composite_defaults};
pub use defaults::init_variable_dimension_defaults;
pub(crate) use defaults_clamp::clamp_2d_selection_to_gpu_limits;
pub use metrics::{
    calculate_download_sizes, calculate_max_animated_steps, calculate_selected_2d_elements,
    calculate_selected_surface_elements, calculate_selected_volume_elements, is_volume_allowed,
    variable_bytes, window_2d_elements,
};
pub use roles::apply_role_change;
