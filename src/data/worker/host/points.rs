//! Point jobs in the worker: run on the store it opened (`points_job::run`), answered with
//! the reply's columns as one transferred `f32` array.

use super::super::js::{self, Part};
use super::super::wire::{FromWorker, PointReplyHeader};
use super::{LIFETIMES, open, release, report, scope};
use crate::data::DataSource;
use crate::data::points_job::PointJob;

pub(super) async fn run(id: u64, source: DataSource, job: PointJob, cache_limit: Option<usize>) {
    let mut cached_bytes = 0;
    let reply = match open(&source).await {
        Ok(store) => match store.as_point_source() {
            Some(src) => {
                if let Some(limit) = cache_limit {
                    src.set_cache_limit(limit);
                }
                let reply = crate::data::points_job::run(src, job);
                cached_bytes = src.cached_bytes();
                reply
            }
            None => job.failure("The store serves no points".to_owned()),
        },
        Err(e) => job.failure(e),
    };
    if LIFETIMES.with_borrow_mut(|l| l.end(&source.uri)) {
        release(&source.uri);
    }
    report();
    let (header, numbers) = PointReplyHeader::split(reply);
    let header = Box::new(header);
    let message = FromWorker::Points {
        id,
        header,
        cached_bytes,
    };
    if !js::post(&scope(), &message, &[Part::F32(&numbers)]) {
        let error = "The point reply could not be sent".to_owned();
        js::post(&scope(), &FromWorker::Failed { id, error }, &[]);
    }
}
