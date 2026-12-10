use std::collections::BTreeSet;
use std::sync::Arc;

use super::points_wire::PointReplyHeader;
use crate::data::points::{PointBatch, PointBatchLocator, PointRefinement};
use crate::data::points_job::{Fields, PointReply};

fn batch(id: u64, sized: bool) -> PointBatch {
    PointBatch {
        id,
        origin: [10.0, 20.0, 30.5],
        positions: Arc::from([0.0, 1.0, 2.0, 3.0, 4.0, 5.0]),
        color: Arc::from([7.0, 8.0]),
        size: sized.then(|| Arc::from([0.5, 0.25])),
        bounds: ([10.0, 20.0, 30.5], [13.0, 24.0, 35.5]),
        value_origin: Some(1.5e9),
        locator: Some(PointBatchLocator {
            offset: 100,
            byte_size: 50,
            point_count: 2,
            first_point: 4,
        }),
    }
}

/// `reply` through the wire and back, split again: what the page receives.
fn round_trip(reply: PointReply) -> (PointReplyHeader, Vec<f32>) {
    let (header, numbers) = PointReplyHeader::split(reply);
    let json = serde_json::to_string(&header).unwrap();
    let header: PointReplyHeader = serde_json::from_str(&json).unwrap();
    let joined = header.clone().join(&numbers).unwrap();
    let again = PointReplyHeader::split(joined);
    assert_eq!(again, (header.clone(), numbers.clone()));
    (header, numbers)
}

#[test]
fn initial_batches_cross_with_every_column_in_order() {
    let reply = PointReply::Initial {
        fields: Fields {
            color: "Intensity".to_owned(),
            size: Some("Z".to_owned()),
        },
        budget: 1000,
        bounds: ([0.0; 3], [1.0; 3]),
        total_points: 4,
        batches: vec![batch(1, true), batch(2, false)],
    };
    let (_, numbers) = round_trip(reply);
    let first = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 8.0, 0.5, 0.25];
    let second = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 8.0];
    assert_eq!(numbers, [&first[..], &second[..]].concat());
}

#[test]
fn updates_and_refinements_cross() {
    let color = vec![
        (3, Arc::from([1.0, 2.0]), Some(5.0)),
        (4, Arc::from([3.0]), None),
    ];
    let reply = PointReply::Color {
        var: "GpsTime".to_owned(),
        updates: color,
    };
    assert_eq!(round_trip(reply).1, [1.0, 2.0, 3.0]);
    let reply = PointReply::Size {
        var: "Z".to_owned(),
        updates: vec![(3, Arc::from([9.0]))],
    };
    assert_eq!(round_trip(reply).1, [9.0]);
    let reply = PointReply::Refined(PointRefinement {
        added: vec![batch(5, false)],
        evicted_ids: BTreeSet::from([1, 2]),
    });
    assert_eq!(round_trip(reply).1.len(), 8);
}

#[test]
fn a_reply_missing_or_with_extra_numbers_is_refused() {
    let reply = PointReply::Size {
        var: "Z".to_owned(),
        updates: vec![(3, Arc::from([9.0, 8.0]))],
    };
    let (header, _) = PointReplyHeader::split(reply);
    let short = header.clone().join(&[9.0]).err();
    assert_eq!(
        short.as_deref(),
        Some("A point column runs past the reply's numbers")
    );
    let long = header.join(&[9.0, 8.0, 7.0]).err();
    assert_eq!(long.as_deref(), Some("Point numbers left over"));
}
