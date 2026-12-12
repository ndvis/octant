//! How fast each reader reads the windows the app asks of a `t2m(time,
//! latitude, longitude)` file (`plans/NETCDF_LOAD_PLAN.md` phase 0), timed
//! by hand on the git-ignored files in `dev/test-data`:
//! `cargo test -j 1 --release --lib netcdf_load_timed -- --ignored --nocapture`.
//! `OCTANT_BENCH_WHOLE=1` also reads the whole variable (1.5 GB, slow).
//! `OCTANT_BENCH_URL=<base>` reads the files at `<base><name>` instead, by ranged
//! requests (`octant-serve dev/test-data` prints such a base), the desktop's
//! remote path and, but for the synchronous requests, the browser's.

use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::time::Instant;

use super::c_reader::CReader;
use super::test_support::{Counts, netcdf_lock};
use crate::data::backends::array_file::inspect::inspect_reader;
use crate::data::backends::array_file::open::{Shared, open_path, open_source};
use crate::data::backends::range::{RangeError, ReadAhead};

const DIR: &str = "dev/test-data";

/// Each file and the steps of one of its time chunks.
const FILES: [(&str, usize); 4] = [
    ("t2m.daily.an.era5.1440.720.2024.nc", 6),
    ("t2m_F2_map.nc", 1),
    ("t2m_F3_balanced.nc", 24),
    ("t2m_F4_classic.nc", 1),
];

/// A scenario: its name, and the window's start and count.
type Window = (&'static str, [usize; 3], [usize; 3]);

fn windows(time_chunk: usize) -> Vec<Window> {
    let mut w = vec![
        ("S3 step 10", [10, 0, 0], [1, 720, 1440]),
        ("S4 step 11", [11, 0, 0], [1, 720, 1440]),
        ("S5 step 12", [12, 0, 0], [1, 720, 1440]),
        ("S7 series", [0, 360, 720], [366, 1, 1]),
        ("S8 tile", [10, 200, 400], [1, 180, 360]),
        ("S1 chunk", [0, 0, 0], [time_chunk, 720, 1440]),
    ];
    if std::env::var_os("OCTANT_BENCH_WHOLE").is_some() {
        w.push(("S9 whole", [0, 0, 0], [366, 720, 1440]));
    }
    w
}

/// `hdf5-pure` (or the classic reader) over a counting [`ReadAhead`] on
/// `path`: the browser's and remote files' path, without the network.
fn read_ahead(path: &str, counts: Arc<Counts>) -> Result<Shared, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    let source = ReadAhead::new(len, move |offset, length| {
        counts.add(length);
        let mut buf = vec![0; length as usize];
        (file.read_exact_at(&mut buf, offset)).map_err(RangeError::from)?;
        Ok(buf)
    });
    open_source(source, path).map_err(|e| e.to_string())
}

/// Reads the file once so every reader starts from a warm OS cache.
fn warm(path: &str) {
    if let Ok(mut f) = std::fs::File::open(path) {
        let _ = std::io::copy(&mut f, &mut std::io::sink());
    }
}

fn ms(since: Instant) -> u128 {
    since.elapsed().as_millis()
}

/// Opens with `open` and inspects (what opening a dataset does), then reads
/// every window, `reopen` opening again before each (netCDF-C today).
fn run(
    label: &str,
    path: &str,
    time_chunk: usize,
    open: &dyn Fn() -> Result<Shared, String>,
    reopen: bool,
    counts: Option<&Counts>,
) {
    let take = || counts.map(Counts::take);
    let t = Instant::now();
    let Ok(mut reader) = open() else {
        println!("{label}: cannot open {path}");
        return;
    };
    let meta = inspect_reader(reader.as_ref(), path);
    println!(
        "{label:<18} open+inspect {:>7} ms {:?} ({} vars)",
        ms(t),
        take(),
        meta.variables.len()
    );
    let Some(var) = reader.variable("t2m") else {
        println!("{label}: no t2m");
        return;
    };
    for (name, start, count) in windows(time_chunk) {
        take();
        let t = Instant::now();
        if reopen && let Ok(again) = open() {
            reader = again;
        }
        let read = reader.read(&var, &start, &count);
        let delta = take();
        let ok = if read.is_ok() { "" } else { " FAILED" };
        println!(
            "{label:<18} {name:<11} {:>7} ms requests, MiB {delta:?}{ok}",
            ms(t)
        );
    }
}

#[test]
#[ignore = "local files, timed by hand"]
fn netcdf_load_timed() {
    let _lock = netcdf_lock();
    for (name, time_chunk) in FILES {
        let path = format!("{DIR}/{name}");
        if !std::path::Path::new(&path).exists() {
            println!("{path}: missing, skipped");
            continue;
        }
        println!("\n{name}");
        warm(&path);
        if let Some(base) = std::env::var_os("OCTANT_BENCH_URL") {
            let url = format!("{}{name}", base.to_string_lossy());
            let http = || {
                crate::data::backends::array_file::store_desktop::open_remote(&url, name)
                    .map_err(|e| e.to_string())
            };
            run("pure http", &url, time_chunk, &http, false, None);
            continue;
        }
        let c_open = || -> Result<Shared, String> {
            CReader::open(&path)
                .map(|r| Arc::new(r) as Shared)
                .map_err(|e| e.to_string())
        };
        run("netcdf-c reopen", &path, time_chunk, &c_open, true, None);
        run("netcdf-c kept", &path, time_chunk, &c_open, false, None);
        let pure = || open_path(&path).map_err(|e| e.to_string());
        run("pure file", &path, time_chunk, &pure, false, None);
        let counts = Arc::new(Counts::default());
        let ahead = || read_ahead(&path, counts.clone());
        run(
            "pure read-ahead",
            &path,
            time_chunk,
            &ahead,
            false,
            Some(&counts),
        );
    }
}
