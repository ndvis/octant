//! A point job's reply between a data worker and the page: a JSON header, and every batch
//! column (positions, colours, sizes) one after the other in one `f32` part.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::data::points::{PointBatch, PointBatchLocator, PointRefinement};
use crate::data::points_details::PointHoverDetails;
use crate::data::points_job::{Fields, PointReply};

/// A batch without its columns: `points` positions (three numbers each), as many colours,
/// and as many sizes when `sized`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BatchHeader {
    id: u64,
    origin: [f64; 3],
    bounds: ([f64; 3], [f64; 3]),
    value_origin: Option<f64>,
    locator: Option<PointBatchLocator>,
    points: usize,
    sized: bool,
}

/// A [`PointReply`] without its columns, which follow in order.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum PointReplyHeader {
    Initial {
        fields: Fields,
        budget: usize,
        bounds: ([f64; 3], [f64; 3]),
        total_points: u64,
        batches: Vec<BatchHeader>,
    },
    /// `(batch id, values, value origin)`.
    Color {
        var: String,
        updates: Vec<(u64, usize, Option<f64>)>,
    },
    /// `(batch id, values)`.
    Size {
        var: String,
        updates: Vec<(u64, usize)>,
    },
    Refined {
        added: Vec<BatchHeader>,
        evicted_ids: BTreeSet<u64>,
    },
    Details {
        batch: u64,
        index: usize,
        details: Result<Box<PointHoverDetails>, String>,
    },
    Failed(String),
}

impl PointReplyHeader {
    /// `reply` as its header and its columns.
    pub fn split(reply: PointReply) -> (Self, Vec<f32>) {
        let mut numbers = Vec::new();
        let header = match reply {
            PointReply::Initial {
                fields,
                budget,
                bounds,
                total_points,
                batches,
            } => Self::Initial {
                fields,
                budget,
                bounds,
                total_points,
                batches: split_batches(&batches, &mut numbers),
            },
            PointReply::Color { var, updates } => Self::Color {
                var,
                updates: (updates.iter())
                    .map(|(id, column, origin)| {
                        numbers.extend_from_slice(column);
                        (*id, column.len(), *origin)
                    })
                    .collect(),
            },
            PointReply::Size { var, updates } => Self::Size {
                var,
                updates: (updates.iter())
                    .map(|(id, column)| {
                        numbers.extend_from_slice(column);
                        (*id, column.len())
                    })
                    .collect(),
            },
            PointReply::Refined(delta) => Self::Refined {
                added: split_batches(&delta.added, &mut numbers),
                evicted_ids: delta.evicted_ids,
            },
            PointReply::Details {
                batch,
                index,
                details,
            } => Self::Details {
                batch,
                index,
                details,
            },
            PointReply::Failed(error) => Self::Failed(error),
        };
        (header, numbers)
    }

    /// The reply [`split`](Self::split) took apart, checked against its columns.
    pub fn join(self, numbers: &[f32]) -> Result<PointReply, String> {
        let mut rest = numbers;
        let reply = match self {
            Self::Initial {
                fields,
                budget,
                bounds,
                total_points,
                batches,
            } => PointReply::Initial {
                fields,
                budget,
                bounds,
                total_points,
                batches: join_batches(batches, &mut rest)?,
            },
            Self::Color { var, updates } => {
                let updates = (updates.into_iter())
                    .map(|(id, len, origin)| Ok((id, take(&mut rest, len)?, origin)))
                    .collect::<Result<_, String>>()?;
                PointReply::Color { var, updates }
            }
            Self::Size { var, updates } => {
                let updates = (updates.into_iter())
                    .map(|(id, len)| Ok((id, take(&mut rest, len)?)))
                    .collect::<Result<_, String>>()?;
                PointReply::Size { var, updates }
            }
            Self::Refined { added, evicted_ids } => PointReply::Refined(PointRefinement {
                added: join_batches(added, &mut rest)?,
                evicted_ids,
            }),
            Self::Details {
                batch,
                index,
                details,
            } => PointReply::Details {
                batch,
                index,
                details,
            },
            Self::Failed(error) => PointReply::Failed(error),
        };
        if !rest.is_empty() {
            return Err("Point numbers left over".into());
        }
        Ok(reply)
    }
}

fn split_batches(batches: &[PointBatch], numbers: &mut Vec<f32>) -> Vec<BatchHeader> {
    let columns =
        |b: &PointBatch| b.positions.len() + b.color.len() + b.size.as_ref().map_or(0, |s| s.len());
    numbers.reserve(batches.iter().map(columns).sum());
    (batches.iter())
        .map(|b| {
            numbers.extend_from_slice(&b.positions);
            numbers.extend_from_slice(&b.color);
            if let Some(size) = &b.size {
                numbers.extend_from_slice(size);
            }
            BatchHeader {
                id: b.id,
                origin: b.origin,
                bounds: b.bounds,
                value_origin: b.value_origin,
                locator: b.locator,
                points: b.color.len(),
                sized: b.size.is_some(),
            }
        })
        .collect()
}

fn join_batches(headers: Vec<BatchHeader>, rest: &mut &[f32]) -> Result<Vec<PointBatch>, String> {
    (headers.into_iter())
        .map(|h| {
            let triples = h.points.checked_mul(3).ok_or("Point count overflows")?;
            Ok(PointBatch {
                id: h.id,
                origin: h.origin,
                positions: take(rest, triples)?,
                color: take(rest, h.points)?,
                size: h.sized.then(|| take(rest, h.points)).transpose()?,
                bounds: h.bounds,
                value_origin: h.value_origin,
                locator: h.locator,
            })
        })
        .collect()
}

/// The next `len` numbers of `rest`.
fn take(rest: &mut &[f32], len: usize) -> Result<Arc<[f32]>, String> {
    if len > rest.len() {
        return Err("A point column runs past the reply's numbers".into());
    }
    let (column, after) = rest.split_at(len);
    *rest = after;
    Ok(column.into())
}
