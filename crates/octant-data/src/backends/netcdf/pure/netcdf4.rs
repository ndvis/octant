//! netCDF-4's conventions over HDF5, read as netCDF-C reads them: a variable's dimensions
//! are the ids in its `_Netcdf4Coordinates`, each the dimension-scale dataset holding that
//! `_Netcdf4Dimid`; scales netCDF-C made only to hold a dimension (`NAME` "This is a netCDF
//! dimension but not a netCDF variable") are no variables; bookkeeping attributes are
//! hidden. Plain HDF5 files without them get dimensions by their scales' lengths, else
//! `dim_N`, one per length within a group, so variables on the same grid share them.

use std::collections::{BTreeMap, HashMap};

use hdf5_pure::{AttrValue, File, Group};

use super::attrs::{calibration, ints, text, texts};
use super::{Catalog, Entry, GroupBudget, chunks_of, shape_of, type_name, windowed};
use crate::backends::array_file::coord_read::{group_ancestors, group_of};
use crate::backends::array_file::reader::{FileVar, join, report_left_out};
use crate::i18n::DatasetKey;

const PHONY: &str = "This is a netCDF dimension but not a netCDF variable";
/// netCDF-4's dataset name for a variable named like a dimension it does not hold.
const NON_COORD: &str = "_nc4_non_coord_";

/// netCDF-4 bookkeeping netCDF-C never shows.
fn hidden(name: &str) -> bool {
    matches!(
        name,
        "CLASS"
            | "NAME"
            | "REFERENCE_LIST"
            | "DIMENSION_LIST"
            | "_Netcdf4Coordinates"
            | "_Netcdf4Dimid"
            | "_nc3_strict"
            | "_NCProperties"
            | "_IsNetcdf4"
            | "_SuperblockVersion"
    )
}

/// A dataset as found, before its dimensions are named.
struct Found {
    path: String,
    /// Its path in the file, before `_nc4_non_coord_` is taken off its name.
    stored: String,
    dataset: hdf5_pure::Dataset,
    shape: Vec<usize>,
    data_type: &'static str,
    attrs: BTreeMap<String, AttrValue>,
}

impl Found {
    fn text(&self, name: &str) -> Option<String> {
        self.attrs.get(name).and_then(text)
    }

    fn is_scale(&self) -> bool {
        self.text("CLASS").as_deref() == Some("DIMENSION_SCALE")
    }
}

/// The root's attributes and every variable of `file`.
pub(super) fn catalog(file: &File) -> Result<Catalog, hdf5_pure::Error> {
    let root = file.root();
    let globals = texts(&root.attrs()?, hidden);
    let (mut found, mut too_large) = (Vec::new(), Vec::new());
    let mut groups = GroupBudget::default();
    walk(&root, "", &mut found, &mut too_large, &mut groups)?;
    groups.report();
    report_left_out(DatasetKey::VariablesTooLargeForBrowser, &too_large);
    let dimids: HashMap<(&str, i64), String> = (found.iter())
        .filter(|f| f.is_scale())
        .filter_map(|f| {
            Some((
                (
                    group_of(&f.path),
                    *f.attrs.get("_Netcdf4Dimid").and_then(ints)?.first()?,
                ),
                leaf(&f.path),
            ))
        })
        .collect();
    let scales: Vec<(&str, String, usize)> = (found.iter())
        .filter(|f| f.is_scale() && f.shape.len() == 1)
        .map(|f| (group_of(&f.path), leaf(&f.path), f.shape[0]))
        .collect();
    let phony = |f: &Found| f.text("NAME").is_some_and(|n| n.starts_with(PHONY));
    let mut unnamed: HashMap<&str, Vec<usize>> = HashMap::new();
    let entries = (found.iter())
        .filter(|f| !phony(f))
        .map(|f| {
            let unnamed = unnamed.entry(group_of(&f.path)).or_default();
            let var = FileVar {
                path: f.path.clone(),
                data_type: f.data_type,
                dims: dimensions(f, &dimids, &scales, unnamed),
                attributes: texts(&f.attrs, hidden).into(),
                calibration: calibration(&f.attrs),
                chunks: chunks_of(&f.dataset),
            };
            Entry::new(var, f.stored.clone(), f.dataset.clone())
        })
        .collect();
    Ok(Catalog {
        globals,
        entries,
        has_scales: found.iter().any(Found::is_scale),
        may_loop: groups.may_loop(),
    })
}

fn leaf(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

/// The root's datasets, then each group's followed by its subgroups'; those whose
/// lengths do not fit `usize` (the browser's 32 bits) into `too_large`.
fn walk(
    group: &Group,
    prefix: &str,
    out: &mut Vec<Found>,
    too_large: &mut Vec<String>,
    groups: &mut GroupBudget,
) -> Result<(), hdf5_pure::Error> {
    let datasets: Vec<_> = group.iter_datasets()?.collect();
    if !groups.open(group, &datasets) {
        return Ok(());
    }
    for (name, ds) in datasets {
        let Some(shape) = shape_of(&ds)? else {
            too_large.push(join(prefix, &name));
            continue;
        };
        out.push(Found {
            path: join(prefix, name.strip_prefix(NON_COORD).unwrap_or(&name)),
            stored: join(prefix, &name),
            shape,
            data_type: type_name(&ds.datatype()?),
            attrs: ds.attrs()?,
            dataset: windowed(group, &name, ds),
        });
    }
    for (name, sub) in group.iter_groups()? {
        let path = join(prefix, &name);
        if groups.enter(&path) {
            walk(&sub, &path, out, too_large, groups)?;
        }
    }
    groups.close();
    Ok(())
}

/// Each dimension's name and length: from `_Netcdf4Coordinates`, a scale's own name, or
/// the one scale of its length up the group chain; else `dim_N`, `N` its place in `unnamed`,
/// the lengths of its group's unnamed dimensions (a variable names each once).
fn dimensions(
    f: &Found,
    dimids: &HashMap<(&str, i64), String>,
    scales: &[(&str, String, usize)],
    unnamed: &mut Vec<usize>,
) -> Vec<(String, usize)> {
    let ids = f.attrs.get("_Netcdf4Coordinates").and_then(ints);
    let by_id = |i: usize| {
        let id = *ids.as_ref()?.get(i)?;
        group_ancestors(group_of(&f.path))
            .find_map(|g| dimids.get(&(g, id)))
            .cloned()
    };
    let own = (f.is_scale() && f.shape.len() == 1).then(|| leaf(&f.path));
    let by_length = |len: usize| {
        let mut visible = (scales.iter()).filter(|(group, _, l)| {
            *l == len && group_ancestors(group_of(&f.path)).any(|g| g == *group)
        });
        match (visible.next(), visible.next()) {
            (Some((_, name, _)), None) => Some(name.clone()),
            _ => None,
        }
    };
    let mut used = Vec::new();
    let mut by_place = |len: usize| {
        let known = (unnamed.iter().enumerate()).position(|(n, l)| *l == len && !used.contains(&n));
        let place = known.unwrap_or_else(|| {
            unnamed.push(len);
            unnamed.len() - 1
        });
        used.push(place);
        format!("dim_{place}")
    };
    (f.shape.iter().enumerate())
        .map(|(i, &len)| {
            let name = (by_id(i).or_else(|| own.clone()).or_else(|| by_length(len)))
                .unwrap_or_else(|| by_place(len));
            (name, len)
        })
        .collect()
}
