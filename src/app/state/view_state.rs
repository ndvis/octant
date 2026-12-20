//! How the plot is viewed: the camera and pan/zoom, each plot type's
//! settings, and pyramid resampling.

#[derive(Default)]
pub struct ViewState {
    pub nav: super::NavigationState,
    pub plot_configs: super::PlotConfigs,
    pub enable_pyramid_resampling: bool,
    pub pyramid_aggregation_op: crate::data::AggregationOp,
}
