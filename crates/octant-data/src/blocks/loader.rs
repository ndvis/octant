//! Loading one block through its own store.
//!
//! `BlockLoader` is cache-agnostic: callers check `BlockCache` before
//! calling here, so loading has no cache side effects of its own.

use super::request::BlockRequest;
use super::rgb_stack::RgbStack;
use super::store::BlockStoreError;
use crate::octant_block::OctantBlock;

pub struct BlockLoader;

impl BlockLoader {
    /// Loads a single block through its own store (desktop stores report
    /// progress to `blocks::progress` themselves), a combined variable's parts at once.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_one(request: &BlockRequest) -> Result<OctantBlock, BlockStoreError> {
        use rayon::prelude::*;
        let Some(stack) = RgbStack::of(&request.slice)? else {
            return request.store.fetch(&request.slice);
        };
        // shortcut: each part is its own read (in the browser too), so a GeoTIFF with
        // interleaved bands fetches and decodes every tile once per part; when that is too
        // slow, read the parts of one image in one call (`read_region` takes several bands).
        // rayon keeps to the caller's pool: from the background pool, slow reads never
        // hold up the global one, which the UI uses.
        let blocks = (stack.requests.par_iter())
            .map(|part| request.store.fetch(part))
            .collect::<Result<Vec<_>, _>>()?;
        stack.build(blocks)
    }

    /// The browser's [`load_one`](Self::load_one), reporting downloaded bytes
    /// (`backends::web::load_block`).
    #[cfg(target_arch = "wasm32")]
    pub async fn load_one_wasm(
        request: &BlockRequest,
        on_progress: super::store::ProgressCallback<'_>,
    ) -> Result<OctantBlock, BlockStoreError> {
        let Some(stack) = RgbStack::of(&request.slice)? else {
            return crate::backends::web::load_block(request, on_progress).await;
        };
        let has_progress = on_progress.is_some();
        let progress = std::cell::RefCell::new(on_progress);
        let reads = stack.requests.iter().map(|part| {
            let part = BlockRequest::new(request.store.clone(), part.clone());
            let progress = &progress;
            async move {
                let mut cb = |bytes| {
                    if let Ok(mut cb) = progress.try_borrow_mut()
                        && let Some(cb) = cb.as_mut()
                    {
                        cb(bytes);
                    }
                };
                let callback = has_progress.then_some(&mut cb as &mut dyn FnMut(u64));
                crate::backends::web::load_block(&part, callback).await
            }
        });
        let blocks = futures::future::try_join_all(reads).await?;
        stack.build(blocks)
    }
}
