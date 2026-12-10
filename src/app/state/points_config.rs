//! Settings of `PlotType::Points` (LiDAR point clouds).

/// Configuration for scattered 3D point cloud rendering (`PlotType::Points`).
#[derive(Clone, Debug, PartialEq)]
pub struct PointsPlotConfig {
    /// Point attribute name driving colour mapping (e.g. `"Z"`, `"Classification"`, `"Intensity"`).
    pub color_by: String,
    /// Point size on screen in logical pixels, the same for every point unless `size_by` is set.
    pub point_size: f32,
    /// Vertical exaggeration factor (`1.0` = true metric scale).
    pub vertical_exaggeration: f32,
    /// Maximum total points loaded across all batches.
    pub point_budget: usize,
    /// Optional variable name driving per-point size (`None` = uniform).
    pub size_by: Option<String>,
    /// Minimum relative size factor when `size_by` is active.
    pub size_min_factor: f32,
    /// Maximum relative size factor when `size_by` is active.
    pub size_max_factor: f32,
}

impl Default for PointsPlotConfig {
    fn default() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let point_budget = 25_000_000;
        #[cfg(target_arch = "wasm32")]
        let point_budget = 8_000_000;
        Self {
            color_by: "Z".to_owned(),
            point_size: 2.0,
            vertical_exaggeration: 1.0,
            point_budget,
            size_by: None,
            size_min_factor: 0.5,
            size_max_factor: 2.0,
        }
    }
}
