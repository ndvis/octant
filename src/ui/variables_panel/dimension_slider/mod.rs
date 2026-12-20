//! Dimension slider controls and range widgets.

mod coord_label;
#[cfg(test)]
mod coord_label_tests;
pub mod double_slider;

#[cfg(test)]
mod request_window_tests;
mod role_row;
#[cfg(test)]
mod roles_tests;
pub mod slider_row;

pub use double_slider::double_slider_with_inputs;
pub use slider_row::show_dimension_sliders;
