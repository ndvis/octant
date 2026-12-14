//! Which point attributes a LAS/LAZ file actually fills: a field that is zero (or absent) in
//! every sampled point is not offered as a variable.

use super::attributes::{LasField, available_attributes};
use super::header::LasHeaderInfo;
use super::records::NodeRef;
use super::store::LasBlockStore;

/// Points decoded per sampled chunk at most.
pub(super) const SAMPLE_POINTS_PER_CHUNK: usize = 20_000;

/// The format's attributes that hold a non-zero value in the sampled chunks (`Z` always). The
/// sampled chunks stay in the store's record cache, so hovering them later reads no file.
/// shortcut: samples a few chunks (`sample_nodes`), so a field set only elsewhere in the
/// file is hidden; scan every chunk in the background if that shows up in real files.
pub fn present_attributes(store: &LasBlockStore) -> Result<Vec<String>, String> {
    let header = store.header();
    let all = available_attributes(header.point_format, &header.extra_dims);
    let nodes = sample_nodes(store)?;
    if nodes.is_empty() {
        return Ok(all);
    }
    let mut seen = Seen {
        extra: vec![false; header.extra_dims.len()],
        ..Seen::default()
    };
    for node in &nodes {
        let raw = store.full_records(node)?;
        for rec in super::columns::records(&raw, header)?.take(SAMPLE_POINTS_PER_CHUNK) {
            seen.add(header, rec);
        }
    }
    Ok(all
        .into_iter()
        .filter(|name| {
            LasField::resolve(name, header.point_format, &header.extra_dims)
                .is_some_and(|f| seen.has(&f))
        })
        .collect())
}

/// The chunks sampled: COPC's root node (spread over the whole cloud, already read with the
/// root page), or a plain file's first, middle and last chunk.
pub(super) fn sample_nodes(store: &LasBlockStore) -> Result<Vec<NodeRef>, String> {
    let header = store.header();
    let node = |offset, byte_size, points: u64| -> Result<NodeRef, String> {
        let point_count = usize::try_from(points).map_err(|e| e.to_string())?;
        let origin = header.bbox_min;
        Ok(NodeRef {
            offset,
            byte_size,
            point_count,
            origin,
        })
    };
    if header.is_copc() {
        let hier = store.copc_hierarchy(Some(0))?;
        return (hier.nodes.values())
            .filter(|e| e.key.level == 0)
            .map(|e| {
                let (bytes, points) = (u64::try_from(e.byte_size), u64::try_from(e.point_count));
                node(e.offset, bytes.unwrap_or(0), points.unwrap_or(0))
            })
            .collect();
    }
    let spans = store.chunk_table()?;
    let mut picks = vec![0, spans.len() / 2, spans.len().saturating_sub(1)];
    picks.dedup();
    (picks.into_iter())
        .filter_map(|idx| spans.get(idx))
        .map(|s| node(s.offset, s.byte_size, s.point_count))
        .collect()
}

/// Per field, whether any sampled point holds a non-zero value.
#[derive(Default)]
struct Seen {
    intensity: bool,
    return_number: bool,
    number_of_returns: bool,
    scan_direction: bool,
    edge: bool,
    classification: bool,
    synthetic: bool,
    key_point: bool,
    withheld: bool,
    overlap: bool,
    channel: bool,
    scan_angle: bool,
    user_data: bool,
    source_id: bool,
    gps_time: bool,
    rgb: bool,
    nir: bool,
    extra: Vec<bool>,
}

impl Seen {
    fn add(&mut self, header: &LasHeaderInfo, rec: &[u8]) {
        let l = &header.layout;
        let f = l.flags(rec);
        self.intensity |= l.intensity(rec) != 0;
        self.return_number |= f.return_number != 0;
        self.number_of_returns |= f.number_of_returns != 0;
        self.scan_direction |= f.scan_direction;
        self.edge |= f.edge_of_flight_line;
        self.classification |= f.classification != 0;
        self.synthetic |= f.synthetic;
        self.key_point |= f.key_point;
        self.withheld |= f.withheld;
        self.overlap |= f.overlap;
        self.channel |= f.scanner_channel != 0;
        self.scan_angle |= l.scan_angle_deg(rec) != 0.0;
        self.user_data |= l.user_data(rec) != 0;
        self.source_id |= l.point_source_id(rec) != 0;
        self.gps_time |= l.gps_time(rec).is_some_and(|t| t != 0.0);
        self.rgb |= l.rgb(rec).is_some_and(|c| c != [0, 0, 0]);
        self.nir |= l.nir(rec).is_some_and(|n| n != 0);
        let extra = l.extra_bytes(rec);
        for (seen, dim) in self.extra.iter_mut().zip(&header.extra_dims) {
            let v = dim.decode_f32(extra);
            *seen |= v.is_finite() && v != 0.0;
        }
    }

    fn has(&self, field: &LasField) -> bool {
        match field {
            LasField::X | LasField::Y | LasField::Z => true,
            LasField::Intensity => self.intensity,
            LasField::ReturnNumber => self.return_number,
            LasField::NumberOfReturns => self.number_of_returns,
            LasField::ScanDirectionFlag => self.scan_direction,
            LasField::EdgeOfFlightLine => self.edge,
            LasField::Classification => self.classification,
            LasField::Synthetic => self.synthetic,
            LasField::KeyPoint => self.key_point,
            LasField::Withheld => self.withheld,
            LasField::Overlap => self.overlap,
            LasField::ScannerChannel => self.channel,
            LasField::ScanAngleRank | LasField::ScanAngle => self.scan_angle,
            LasField::UserData => self.user_data,
            LasField::PointSourceId => self.source_id,
            LasField::GpsTime => self.gps_time,
            LasField::Rgb | LasField::Red | LasField::Green | LasField::Blue => self.rgb,
            LasField::RgbaIntensity => self.rgb && self.intensity,
            LasField::Infrared => self.nir,
            LasField::Extra(i) => self.extra.get(*i).copied().unwrap_or(false),
        }
    }
}
