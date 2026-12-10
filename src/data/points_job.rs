//! The work a point source does for the app, as values: the desktop runs a job on a
//! background thread, the browser in the data worker that holds the store
//! (`data/worker/points.rs`); both through [`run`].

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::points::{
    BatchColorUpdate, BatchColumnUpdate, PointBatch, PointBatchLocator, PointBatchSource,
    PointRefinement, PointViewQuery,
};
use super::points_details::PointHoverDetails;

/// What a source needs of a loaded batch to read more of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BatchRef {
    pub id: u64,
    pub origin: [f64; 3],
    pub locator: Option<PointBatchLocator>,
}

impl BatchRef {
    pub fn of(batch: &PointBatch) -> Self {
        Self {
            id: batch.id,
            origin: batch.origin,
            locator: batch.locator,
        }
    }
}

/// The colour and optional size attribute batches load with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fields {
    pub color: String,
    pub size: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PointJob {
    /// The first batches, up to `budget` points.
    Initial { fields: Fields, budget: usize },
    /// Another colour attribute for the loaded batches.
    Color { batches: Vec<BatchRef>, var: String },
    /// Another size attribute for the loaded batches.
    Size { batches: Vec<BatchRef>, var: String },
    /// The batches `view` needs (COPC), up to `budget` points.
    Refine {
        loaded: BTreeSet<u64>,
        view: PointViewQuery,
        budget: usize,
        fields: Fields,
    },
    /// Every attribute of point `index` of `batch`.
    Details { batch: BatchRef, index: usize },
}

#[derive(Debug)]
pub enum PointReply {
    Initial {
        fields: Fields,
        budget: usize,
        bounds: ([f64; 3], [f64; 3]),
        total_points: u64,
        batches: Vec<PointBatch>,
    },
    Color {
        var: String,
        updates: Vec<BatchColorUpdate>,
    },
    Size {
        var: String,
        updates: Vec<BatchColumnUpdate>,
    },
    Refined(PointRefinement),
    Details {
        batch: u64,
        index: usize,
        details: Result<Box<PointHoverDetails>, String>,
    },
    /// A load (any job but `Details`) failed.
    Failed(String),
}

impl PointJob {
    /// What answers this job when it could not run: a details job answers its point with
    /// the error (a hover never fails a load), any other job `Failed`.
    pub fn failure(&self, error: String) -> PointReply {
        match self {
            Self::Details { batch, index } => PointReply::Details {
                batch: batch.id,
                index: *index,
                details: Err(error),
            },
            _ => PointReply::Failed(error),
        }
    }
}

/// Runs `job` on `source`.
pub fn run(source: &dyn PointBatchSource, job: PointJob) -> PointReply {
    let reply = match job {
        PointJob::Initial { fields, budget } => source
            .load_initial_batches(&fields.color, fields.size.as_deref(), budget)
            .map(|batches| PointReply::Initial {
                bounds: source.point_bounds(),
                total_points: source.total_points(),
                fields,
                budget,
                batches,
            }),
        PointJob::Color { batches, var } => source
            .reload_color(&batches, &var)
            .map(|updates| PointReply::Color { var, updates }),
        PointJob::Size { batches, var } => source
            .reload_size(&batches, &var)
            .map(|updates| PointReply::Size { var, updates }),
        PointJob::Refine {
            loaded,
            view,
            budget,
            fields,
        } => source
            .refine_for_view(&loaded, &view, budget, &fields)
            .map(PointReply::Refined),
        PointJob::Details { batch, index } => {
            let details = source.inspect_point(&batch, index);
            return PointReply::Details {
                batch: batch.id,
                index,
                details: details.map(Box::new).map_err(|e| e.to_string()),
            };
        }
    };
    reply.unwrap_or_else(|e| PointReply::Failed(e.to_string()))
}
