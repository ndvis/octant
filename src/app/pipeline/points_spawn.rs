//! Runs a point job off the frame: on a background thread on the desktop, in the data worker
//! that holds the store in the browser. Its reply comes back on the layer's channel.

use std::sync::atomic::Ordering;

use crate::app::OctantApp;
use crate::app::layers::points_state::PointsWant;
use crate::data::points_job::PointJob;

impl OctantApp {
    /// Runs `job` for the base layer's points. A load (`want`) holds further loads until it
    /// answers; a details job (`None`) runs beside them.
    pub(super) fn spawn_point_job(
        &mut self,
        ctx: &egui::Context,
        job: PointJob,
        want: Option<PointsWant>,
    ) {
        let Some(state) = self.layers.base.data.scattered.as_mut() else {
            return;
        };
        if want.is_some() {
            state.is_loading = true;
            state.in_flight = want;
        }
        let tx = state.tx.clone();
        let store = state.store.clone();
        let bytes = state.cache_bytes.clone();
        let ctx = ctx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        crate::utils::executor::TaskExecutor::spawn_background(move || {
            let reply = match store.as_point_source() {
                Some(src) => {
                    let reply = crate::data::points_job::run(src, job);
                    bytes.store(src.cached_bytes(), Ordering::Relaxed);
                    reply
                }
                None => job.failure("No point store".to_owned()),
            };
            tx.send(reply).ok();
            ctx.request_repaint();
        });
        #[cfg(target_arch = "wasm32")]
        {
            let limit = state.cache_limit;
            wasm_bindgen_futures::spawn_local(async move {
                let (reply, cached) = crate::data::worker::points(store.source(), job, limit).await;
                if let Some(cached) = cached {
                    bytes.store(cached, Ordering::Relaxed);
                }
                tx.send(reply).ok();
                ctx.request_repaint();
            });
        }
    }
}
