//! What opening a remote GRIB file costs through the read-ahead: requests and bytes, for
//! NOAA's 0.25 degree GFS analysis (500 MB, 743 messages), opened from its `.idx` sidecar
//! (as the app does) and by scanning every message's head. Needs the network, timed by
//! hand: `cargo test -j 1 --lib gfs_remote_timed -- --ignored --nocapture`.

use std::sync::Arc;
use std::time::Instant;

use hdf5_pure::{FormatError, Source};

use super::GribReader;
use crate::data::backends::netcdf::pure::read_ahead::{RangeSource, ReadAhead};
use crate::data::backends::netcdf::reader::NcReader;
use crate::data::backends::netcdf::test_support::Counts;

const GFS: &str =
    "https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20250101/00/atmos/gfs.t00z.pgrb2.0p25.f000";

/// The desktop's remote source (`netcdf/desktop.rs` `http_source`), counting its fetches.
fn counted(counts: Arc<Counts>) -> Result<impl RangeSource + Send + Sync + 'static, String> {
    let runtime = crate::utils::executor::get_shared_tokio_rt();
    let len = runtime.block_on(crate::data::backends::http::fetch_url_size(GFS))?;
    Ok(ReadAhead::new(len, move |offset, length| {
        counts.add(length);
        let read = crate::data::backends::http::fetch_url_byte_range(GFS, offset, length);
        runtime.block_on(read).map_err(FormatError::Source)
    }))
}

/// Opens the file from its sidecar or by scanning, then reads the first plane of its first
/// three variables (their messages far apart); prints time, requests and MiB of each.
fn run(sidecar: bool) {
    let label = if sidecar { "grib sidecar" } else { "grib scan" };
    let counts = Arc::new(Counts::default());
    let t = Instant::now();
    let Ok(source) = counted(counts.clone()) else {
        println!("{label}: {GFS} unreachable, skipped");
        return;
    };
    let offsets = sidecar
        .then(|| super::sidecar_offsets(GFS, source.len()))
        .flatten();
    let opened = match offsets {
        Some(offsets) => GribReader::open_at(Box::new(source), "gfs", &offsets),
        None => GribReader::open(Box::new(source), "gfs"),
    };
    let Ok(reader) = opened else {
        println!("{label}: cannot open");
        return;
    };
    let vars = reader.variables();
    println!(
        "{label:<13} open {:>6} ms {:?} ({} vars)",
        t.elapsed().as_millis(),
        counts.take(),
        vars.len()
    );
    let planes = vars
        .iter()
        .filter(|v| v.dims.len() >= 2 && v.data_type == "float32");
    for var in planes.take(3) {
        let rank = var.dims.len();
        let start = vec![0; rank];
        let count: Vec<usize> = (var.shape().enumerate())
            .map(|(i, n)| if i + 2 >= rank { n } else { 1 })
            .collect();
        let t = Instant::now();
        let ok = if reader.read(var, &start, &count).is_ok() {
            ""
        } else {
            " FAILED"
        };
        println!(
            "{label:<13} {:<16} {:>6} ms {:?}{ok}",
            var.path,
            t.elapsed().as_millis(),
            counts.take()
        );
    }
}

#[test]
#[ignore = "network, timed by hand"]
fn gfs_remote_timed() {
    run(true);
    run(false);
}
