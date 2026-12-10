//! A GPU buffer read back without ever waiting on the GPU (the points pick's answer).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// Where one GPU read-back is.
enum Phase {
    Idle,
    /// Copied in this frame's encoder; mapped once that has been submitted.
    Copied(wgpu::Buffer),
    /// Mapping; the flag turns `MAPPED` or `FAILED` when the map answers.
    Mapping(wgpu::Buffer, Arc<AtomicU8>),
}

const PENDING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

/// A staging buffer read back without ever waiting on the GPU: `start` after the copy is
/// recorded, then `poll` once per frame maps it and, once it lands, reads it.
pub(super) struct Readback(Phase);

impl Default for Readback {
    fn default() -> Self {
        Self(Phase::Idle)
    }
}

impl Readback {
    pub fn busy(&self) -> bool {
        !matches!(self.0, Phase::Idle)
    }

    /// `staging` (`MAP_READ`) has a copy recorded into it in this frame's encoder.
    pub fn start(&mut self, staging: wgpu::Buffer) {
        self.0 = Phase::Copied(staging);
    }

    /// Maps what an earlier frame copied; reads it with `read` once mapped.
    pub fn poll<T>(&mut self, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
        let mut out = None;
        self.0 = match std::mem::replace(&mut self.0, Phase::Idle) {
            Phase::Copied(buf) => {
                let state = Arc::new(AtomicU8::new(PENDING));
                let flag = state.clone();
                buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    flag.store(if r.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
                });
                Phase::Mapping(buf, state)
            }
            Phase::Mapping(buf, state) => match state.load(Ordering::Acquire) {
                PENDING => Phase::Mapping(buf, state),
                MAPPED => {
                    if let Ok(bytes) = buf.slice(..).get_mapped_range() {
                        out = Some(read(&bytes));
                    }
                    buf.unmap();
                    Phase::Idle
                }
                // A failed map frees the read-back for the next one.
                _ => Phase::Idle,
            },
            Phase::Idle => Phase::Idle,
        };
        out
    }
}
