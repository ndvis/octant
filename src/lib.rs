#![cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))]
#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::dbg_macro)
)]

pub mod app;
pub use octant_data as data;
pub mod export;
pub mod gallery;
pub use octant_i18n as i18n;
pub mod plots;
mod run;
pub mod ui;
pub mod utils;
pub mod voice;

pub use run::run;
