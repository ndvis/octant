//! Where each longitude/latitude reads its source: `SourceLut`, a node grid over a
//! dataset's geographic bounds holding the source x/y (in its CRS's unit) under
//! each node. The display draws through it backwards (screen lon/lat → source
//! x/y → cell), so values are never resampled and one table serves every level
//! of a stack, each turning x/y into its own indices.

use std::sync::Arc;

use super::projection::Projection;

/// A longitude/latitude box in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoBounds {
    pub lon: [f64; 2],
    pub lat: [f64; 2],
}

/// Samples per side of the source extent when finding its bounds.
const BOUNDS_SAMPLES: usize = 64;

/// A cell is read from its nearest node instead of blending its corners when its
/// exact centre lies this far from the corners' mean, as a share of its longer
/// diagonal. Smooth projections stay orders of magnitude below; a cell across an
/// interruption (corners in two lobes) sits near 0.25-0.5.
const TEAR: f64 = 0.1;

impl GeoBounds {
    /// The lon/lat box of the source extent `x`, `y` (CRS units): inverse-projected
    /// from a grid of samples, edges included, padded by one sample step and
    /// clamped to the globe. `None` when no sample has a lon/lat.
    pub fn of_extent(projection: &Projection, x: [f64; 2], y: [f64; 2]) -> Option<Self> {
        // shortcut: one lon/lat box, so data across the antimeridian spans the
        // whole -180..180 (correct, coarser); split it in two when such data shows up.
        let n = BOUNDS_SAMPLES;
        let (lon, mut lat) = sampled_box(x, y, n, |x, y| projection.inverse(x, y))?;
        let (x_lo, x_hi) = (x[0].min(x[1]), x[0].max(x[1]));
        let (y_lo, y_hi) = (y[0].min(y[1]), y[0].max(y[1]));
        for pole in [-90.0, 90.0] {
            // Multiple meridians so interrupted projections (e.g. Goode's 6 pole lobes) are all checked.
            for pole_lon in [-160.0, -100.0, -60.0, 20.0, 30.0, 140.0] {
                if let Some((px, py)) = projection.forward(pole_lon, pole)
                    && (x_lo..=x_hi).contains(&px)
                    && (y_lo..=y_hi).contains(&py)
                {
                    lat = [lat[0].min(pole), lat[1].max(pole)];
                    break;
                }
            }
        }
        let pad = |r: [f64; 2], limit: f64| {
            let step = (r[1] - r[0]) / n as f64;
            [(r[0] - step).max(-limit), (r[1] + step).min(limit)]
        };
        Some(Self {
            lon: pad(lon, 180.0),
            lat: pad(lat, 90.0),
        })
    }
}

/// A dataset's source x/y under a grid of longitudes/latitudes.
#[derive(Debug, Clone)]
pub struct SourceLut {
    pub bounds: GeoBounds,
    pub nx: usize,
    pub ny: usize,
    /// Node `(i, j)`, row-major, rows from the north: at longitude
    /// `lon[0] + i·(lon[1] − lon[0])/(nx − 1)` and latitude
    /// `lat[1] − j·(lat[1] − lat[0])/(ny − 1)`. Its source x/y in `f64`; NaN
    /// outside the CRS's domain. When uploading to the GPU (`f32`), convert to
    /// normalized data `u`/`v` or subtract an origin in `f64` first so large
    /// coordinates (e.g. UTM northings) do not lose precision.
    pub xy: Arc<[[f64; 2]]>,
    /// Per cell (`(nx − 1)·(ny − 1)`, row-major): 1 where its corners must not be
    /// blended (one is outside the domain, or the cell spans an interruption).
    pub nearest: Arc<[u8]>,
    /// The largest distance, over blended cells, between a cell centre's exact
    /// source x/y and its corners' mean (CRS units): the table's interpolation error.
    pub max_error: f64,
}

impl SourceLut {
    /// Nodes of a whole-globe table, 0.35° apart.
    pub const NODES: [usize; 2] = [1024, 512];

    /// The table of `projection` over `bounds`, `nx` × `ny` nodes (at least 2 × 2).
    /// Geographic projections store longitudes in `[-180, 180]`.
    pub fn build(projection: &Projection, bounds: GeoBounds, nx: usize, ny: usize) -> Option<Self> {
        Self::build_with(|lon, lat| projection.forward(lon, lat), bounds, nx, ny)
    }

    /// The table of any mapping to source x/y over `bounds` (in what `source`
    /// takes: a display's x/y as `lon` and `lat`), `nx` × `ny` nodes.
    pub fn build_with(
        source: impl Fn(f64, f64) -> Option<(f64, f64)>,
        bounds: GeoBounds,
        nx: usize,
        ny: usize,
    ) -> Option<Self> {
        if nx < 2 || ny < 2 {
            return None;
        }
        let len = nx.checked_mul(ny)?;
        let lat_range = [bounds.lat[1], bounds.lat[0]];
        let mut xy = Vec::with_capacity(len);
        for j in 0..ny {
            let lat = lerp(lat_range, j, ny - 1);
            for i in 0..nx {
                let lon = lerp(bounds.lon, i, nx - 1);
                let pt = source(lon, lat).map_or([f64::NAN; 2], |(x, y)| [x, y]);
                xy.push(pt);
            }
        }
        let (nearest, max_error) = check_cells(&source, bounds, &xy, nx, ny);
        Some(Self {
            bounds,
            nx,
            ny,
            xy: xy.into(),
            nearest,
            max_error,
        })
    }
}

/// The value `t` of the way through `r`.
fn lerp_t(r: [f64; 2], t: f64) -> f64 {
    r[0] + (r[1] - r[0]) * t
}

/// The ranges of `f`'s results over an `(n + 1)`² grid of `x` × `y`, edges
/// included; `None` when it has none.
pub fn sampled_box(
    x: [f64; 2],
    y: [f64; 2],
    n: usize,
    f: impl Fn(f64, f64) -> Option<(f64, f64)>,
) -> Option<([f64; 2], [f64; 2])> {
    if n == 0 {
        return None;
    }
    let mut a = [f64::INFINITY, f64::NEG_INFINITY];
    let mut b = a;
    for j in 0..=n {
        let yj = lerp(y, j, n);
        for i in 0..=n {
            let Some((p, q)) = f(lerp(x, i, n), yj) else {
                continue;
            };
            a = [a[0].min(p), a[1].max(p)];
            b = [b[0].min(q), b[1].max(q)];
        }
    }
    (a[0] <= a[1] && b[0] <= b[1]).then_some((a, b))
}

/// The value `i/n` of the way through `r`.
fn lerp(r: [f64; 2], i: usize, n: usize) -> f64 {
    lerp_t(r, i as f64 / n as f64)
}

/// Each cell's nearest flag, and the largest error over the blended ones.
fn check_cells(
    source: &impl Fn(f64, f64) -> Option<(f64, f64)>,
    bounds: GeoBounds,
    xy: &[[f64; 2]],
    nx: usize,
    ny: usize,
) -> (Arc<[u8]>, f64) {
    let (cx, cy) = (nx - 1, ny - 1);
    let lat_range = [bounds.lat[1], bounds.lat[0]];
    let mut max_error = 0.0_f64;
    let mut nearest = Vec::with_capacity(cx * cy);
    for (j, (row0, row1)) in xy
        .chunks_exact(nx)
        .zip(xy.chunks_exact(nx).skip(1))
        .enumerate()
    {
        let lat = lerp_t(lat_range, (j as f64 + 0.5) / cy as f64);
        for (i, (top, bot)) in row0.windows(2).zip(row1.windows(2)).enumerate() {
            let corners = [top[0], top[1], bot[0], bot[1]];
            if corners.iter().flatten().any(|v| !v.is_finite()) {
                nearest.push(1);
                continue;
            }
            let lon = lerp_t(bounds.lon, (i as f64 + 0.5) / cx as f64);
            let error = source(lon, lat).and_then(|centre| blend_error(centre, corners));
            nearest.push(error.map_or(1, |e| {
                max_error = max_error.max(e);
                0
            }));
        }
    }
    (nearest.into(), max_error)
}

/// The distance between a cell's exact centre and its corners' mean (what
/// bilinear blending gives there), or `None` when the cell must not be blended.
fn blend_error((x, y): (f64, f64), c: [[f64; 2]; 4]) -> Option<f64> {
    let mean = |a: usize| (c[0][a] + c[1][a] + c[2][a] + c[3][a]) / 4.0;
    let error = (x - mean(0)).hypot(y - mean(1));
    let diagonal = |p: [f64; 2], q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
    let longer = diagonal(c[0], c[3]).max(diagonal(c[1], c[2]));
    (error <= TEAR * longer).then_some(error)
}
