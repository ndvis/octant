//! Share links: a remote store, a variable, its dimensions, the plot type
//! and how it looks as a readable query (`?src=https://x/a.zarr&var=t2m
//! &anim=time&step=2020-01-15&time=2020-01-01..2020-12-31&lat=30..60
//! &plot=heatmap&cmap=cmocean:thermal&range=250..310`), replayed as
//! `AppAction`s through the command queue (`Origin::Link`), so a link fails
//! as a command does. Keys apply in a fixed order whatever their order:
//! `src`, `var`, `multiscale_level` (`n` pinned, `auto:n` Auto from level
//! n; the variable and its indices stay level 0's), `axes` (x, y[, z] dimensions), `anim`, the
//! dimensions (any other key, `dim.<name>` for one named like a key; `a..b`
//! a range, since ISO times hold `:`), `step`, `plot`, then how it looks
//! (`look_actions`):
//! `cmap`, the composite (`style.rs`), `range` and the colors, `coastlines`,
//! `proj` (`lonlat`, a preset or typed CRS; Native when absent), `view`,
//! `camera` and `overlay` (repeatable). A Points plot's settings (`points.rs`) apply just
//! before `plot`. Values are what the actions take:
//! ISO dates, numbers in the coordinate's units, labels, `#n` positions.
//! `view=x0..x1,y0..y1` is the heatmap's visible window, x then y as `axes`
//! names them; `camera=pitch,yaw,distance[,tx,ty,tz]` a 3D plot's camera,
//! angles in degrees.

use percent_encoding::percent_decode_str;

use values::{camera_action, level_action, numbers, view_action};

use super::actions::{AppAction, DimRole};
use super::reprojection::DisplayProjection;

mod build;
mod camera_value;
pub(crate) use build::pair;
#[cfg(test)]
mod camera_tests;
mod coastlines;
#[cfg(test)]
mod level_tests;
mod loopback;
#[cfg(test)]
mod loopback_tests;
#[cfg(test)]
mod network_tests;
mod points;
#[cfg(test)]
mod points_tests;
#[cfg(test)]
mod projection_tests;
#[cfg(test)]
mod rgb_tests;
#[cfg(test)]
mod step_tests;
mod style;
#[cfg(test)]
mod style_tests;
#[cfg(test)]
mod tests;
mod values;
#[cfg(test)]
mod view_tests;

/// Keys that are no dimension; `dim.<key>` names a dimension called so.
const KEYS: [&str; 28] = [
    "src",
    "var",
    "multiscale_level",
    "axes",
    "anim",
    "step",
    "plot",
    "cmap",
    "composite",
    "rgb",
    "channels",
    "range",
    "scale",
    "opacity",
    "reverse",
    "nan",
    "low",
    "high",
    "coastlines",
    "proj",
    "view",
    "camera",
    "overlay",
    "point_color",
    "point_size_by",
    "point_size",
    "point_size_range",
    "zscale",
];

/// Remote stores a link may open (a link is untrusted text: never a local
/// path); `icechunk+` before one opens it as an Icechunk repository.
pub(crate) const REMOTE: [&str; 4] = ["http://", "https://", "s3://", "gs://"];

fn starts_with_ascii_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Whether `src` is a remote store (`http://`, `https://`, `s3://`, `gs://`),
/// optionally prefixed with `icechunk+` (case-insensitive scheme matching).
pub(crate) fn is_remote_store(src: &str) -> bool {
    let inner = if starts_with_ascii_ci(src, "icechunk+") {
        &src["icechunk+".len()..]
    } else {
        src
    };
    REMOTE.iter().any(|p| starts_with_ascii_ci(inner, p))
}

/// Whether a link may open `src`: a remote store, an Icechunk repository at
/// one (`icechunk+https://...`) or a procedural dataset.
pub(crate) fn openable(src: &str) -> bool {
    is_remote_store(src) || starts_with_ascii_ci(src, "procedural://")
}

/// What the share link in `text` (a whole URL, or its query) does, in the
/// order it applies; `None` when `text` holds no `src` with a remote store.
pub fn parse_share(text: &str) -> Option<Vec<AppAction>> {
    let text = text.trim();
    let query = text.split_once('?').map_or(text, |(_, q)| q);
    let query = query.split_once('#').map_or(query, |(q, _)| q);
    let pairs: Vec<(String, String)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    let last = |key: &str| last_value(&pairs, key);
    let src = last("src").filter(|s| openable(s))?;
    let mut actions = vec![AppAction::OpenSource {
        source: src.clone(),
    }];
    let Some(var) = last("var") else {
        return Some(actions);
    };
    actions.push(AppAction::SelectVariable { path: var.clone() });
    // The multiscale level, the variable and indices staying level 0's.
    if let Some(action) = last("multiscale_level").and_then(|l| level_action(l)) {
        actions.push(action);
    }
    let axes = last("axes").map_or("", |a| a.as_str()).split(',');
    for (dim, role) in axes.zip([DimRole::X, DimRole::Y, DimRole::Z]) {
        if !dim.is_empty() {
            actions.push(AppAction::SetRole {
                dim: dim.into(),
                role,
            });
        }
    }
    if let Some(dim) = last("anim") {
        let role = DimRole::Animate;
        actions.push(AppAction::SetRole {
            dim: dim.clone(),
            role,
        });
    }
    actions.extend(dimension_actions(&pairs));
    // The plot's step, after the animated window it falls in.
    if let (Some(dim), Some(value)) = (last("anim"), last("step")) {
        let (dim, value) = (Some(dim.clone()), value.clone());
        actions.push(AppAction::SetDim { dim, value });
    }
    // Before the plot, so its first table is built in the link's display; Native
    // when absent (links leave out the default).
    actions.push(AppAction::SetProjection {
        projection: projection(&pairs).to_string(),
    });
    // Before the plot, so its first load reads the link's attributes.
    actions.extend(points::points_action(|key| last(key).cloned()));
    let plot_type = last("plot").cloned();
    actions.push(AppAction::Plot { plot_type });
    actions.extend(look_actions(&pairs));
    Some(actions)
}

/// How the plot looks once plotted: colormap, composite, colors, the zoom
/// window and overlays.
fn look_actions(pairs: &[(String, String)]) -> Vec<AppAction> {
    let last = |key: &str| last_value(pairs, key);
    let mut actions = Vec::new();
    if let Some(name) = last("cmap") {
        let (name, layer) = (name.clone(), None);
        actions.push(AppAction::SetColormap { name, layer });
    }
    // After the colormap, which turns a composite off as its picker does.
    let text = |key: &str| last(key).map(String::as_str);
    let composite = style::composite_action(text("composite"), text("rgb"), text("channels"));
    actions.extend(composite);
    if let Some((min, max)) = last("range").and_then(|r| numbers(r)) {
        actions.push(AppAction::SetColorRange {
            min,
            max,
            layer: None,
        });
    }
    actions.extend(style::style_action(|key| last(key).cloned()));
    actions.extend(coastlines::coastlines_action(text("coastlines")));
    // Links carry a view only where nothing is reprojected (`view_value`); a
    // display's table (preset or typed in) is built after the view would apply.
    let proj = projection(pairs);
    let plain = match DisplayProjection::from_id(proj) {
        Some(display) => matches!(
            display,
            DisplayProjection::Native | DisplayProjection::LonLat
        ),
        // A value naming no CRS leaves the plot as it is.
        None => {
            crate::data::crs::parse(proj).is_none()
                && crate::app::reprojection::orthographic_centre(proj).is_none()
        }
    };
    if let Some(view) = last("view").filter(|_| plain).and_then(|v| view_action(v)) {
        actions.push(view);
    }
    if let Some(camera) = last("camera").and_then(|c| camera_action(c)) {
        actions.push(camera);
    }
    for (_, path) in pairs.iter().filter(|(k, _)| k == "overlay") {
        actions.push(AppAction::SelectVariable { path: path.clone() });
        actions.push(AppAction::AddOverlay);
    }
    actions
}

/// The display a link names (`proj`), Native when it names none.
fn projection(pairs: &[(String, String)]) -> &str {
    last_value(pairs, "proj").map_or("native", String::as_str)
}

/// The value of the last `key` in `pairs`.
fn last_value<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a String> {
    pairs.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// `SetDim`/`SetRange` for each dimension key, the last of a repeated one.
fn dimension_actions(pairs: &[(String, String)]) -> Vec<AppAction> {
    let mut actions = Vec::new();
    for (i, (key, value)) in pairs.iter().enumerate() {
        let dim = match key.strip_prefix("dim.") {
            Some(dim) => dim,
            None if KEYS.contains(&key.as_str()) => continue,
            None => key,
        };
        if pairs[i + 1..].iter().any(|(k, _)| k == key) {
            continue;
        }
        let dim = Some(dim.to_string());
        actions.push(match value.split_once("..") {
            Some((from, to)) => AppAction::SetRange {
                dim,
                from: from.into(),
                to: to.into(),
            },
            None => AppAction::SetDim {
                dim,
                value: value.clone(),
            },
        });
    }
    actions
}

/// A query component: `+` is a space, `%XX` a byte.
fn decode(text: &str) -> String {
    percent_decode_str(&text.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned()
}
