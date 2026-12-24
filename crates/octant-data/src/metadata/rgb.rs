//! Three variables on one grid combined as the bands of one, `rgb(B04,B03,B02)`: listed
//! nowhere, read part by part (`blocks::rgb_stack`), and otherwise a variable like any with
//! a `band` dimension.

use super::{CoordValues, DatasetMetadata, VariableInfo};
use crate::coordinates::{dggs::DggsMetadata, naming::is_healpix_dim_name};
use crate::multiscale::{Multiscale, ScaleLevel, try_link};

/// The combined variable's dimension across its parts.
pub const RGB_DIM: &str = "band";

/// The name of `parts` combined; [`rgb_parts`] reads it back.
pub fn rgb_name([r, g, b]: [&str; 3]) -> String {
    format!("rgb({r},{g},{b})")
}

/// The variables a combined variable's `name` stacks; `None` for any other name.
pub fn rgb_parts(name: &str) -> Option<[&str; 3]> {
    let mut parts = name.strip_prefix("rgb(")?.strip_suffix(')')?.split(',');
    let picks = [parts.next()?, parts.next()?, parts.next()?];
    (parts.next().is_none() && !picks.contains(&"")).then_some(picks)
}

/// Whether `var` can be a band: a gridded variable without bands of its own.
fn is_part(var: &VariableInfo) -> bool {
    var.shape.len() >= 2
        && var.ome.is_none()
        && var.channel_axis().is_none()
        && !var.is_coarser_level()
        && !var.name.contains(',')
        && DggsMetadata::from_attributes(&var.attributes).is_none()
        && !var.dimension_names.iter().any(|d| is_healpix_dim_name(d))
}

fn same_grid(a: &VariableInfo, b: &VariableInfo) -> bool {
    a.shape == b.shape
        && a.dimension_names == b.dimension_names
        && a.crs == b.crs
        && a.affine == b.affine
}

/// `first` before `rest`, for the parts' dimensions behind the band's.
fn prepend<T: Clone>(first: T, rest: &[T]) -> Vec<T> {
    std::iter::once(first).chain(rest.iter().cloned()).collect()
}

/// `parts` as one variable, placed and described as the first, with units only
/// when all share them.
fn combined(parts: [&VariableInfo; 3]) -> VariableInfo {
    let [first, ..] = parts;
    fn units(p: &VariableInfo) -> Option<&str> {
        p.units
            .as_deref()
            .or_else(|| p.attributes.get("units").map(String::as_str))
    }
    let same_units = parts.iter().all(|p| units(p) == units(first));
    let mut attributes = first.attributes.clone();
    if !same_units {
        attributes.remove("units");
    }
    VariableInfo {
        name: rgb_name(parts.map(|p| p.name.as_str())),
        data_type: first.data_type.clone(),
        shape: prepend(3, &first.shape),
        dimension_names: prepend(RGB_DIM.to_string(), &first.dimension_names),
        chunk_shape: if first.chunk_shape.is_empty() {
            Vec::new()
        } else {
            prepend(1, &first.chunk_shape)
        },
        shard_shape: first.shard_shape.as_ref().map(|s| prepend(1, s)),
        file_size: parts.iter().fold(0, |n, p| n.saturating_add(p.file_size)),
        units: same_units.then(|| first.units.clone()).flatten(),
        long_name: None,
        time_coverage_start: first.time_coverage_start.clone(),
        time_coverage_end: first.time_coverage_end.clone(),
        temporal_resolution: first.temporal_resolution.clone(),
        attributes,
        ome: None,
        multiscale: None,
        crs: first.crs.clone(),
        affine: first.affine,
    }
}

impl DatasetMetadata {
    /// The variables that can be combined, grouped by grid: groups of two or more.
    pub fn rgb_groups(&self) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, var) in self
            .variables
            .iter()
            .enumerate()
            .filter(|(_, v)| is_part(v))
        {
            match (groups.iter_mut()).find(|g| same_grid(&self.variables[g[0]], var)) {
                Some(group) => group.push(i),
                None => groups.push(vec![i]),
            }
        }
        groups.retain(|g| g.len() >= 2);
        groups
    }

    /// The indices of the variables combined under `name`; stores differ in their
    /// names' leading `/`.
    pub fn rgb_part_indices(&self, name: &str) -> Option<[usize; 3]> {
        let index = |part: &str| {
            let part = part.trim_matches('/');
            (self.variables.iter()).position(|v| v.name.trim_matches('/') == part)
        };
        let [r, g, b] = rgb_parts(name)?.map(index);
        Some([r?, g?, b?])
    }

    /// The index of `picks` combined, added behind the variables (with its coarser levels
    /// when the picks share theirs) unless it is there; `None` when they do not match.
    pub fn add_rgb(&mut self, picks: [usize; 3]) -> Option<usize> {
        let [r, g, b] = picks.map(|i| self.variables.get(i).filter(|v| is_part(v)));
        let parts = [r?, g?, b?];
        if !parts.iter().all(|p| same_grid(parts[0], p)) {
            return None;
        }
        let base = combined(parts);
        if let Some(idx) = self.variables.iter().position(|v| v.name == base.name) {
            return Some(idx);
        }
        // A GeoTIFF names its bands (`Red`) in their long names.
        let is_tiff = self.store_type == "GeoTIFF";
        let label = |p: &VariableInfo| match &p.long_name {
            Some(name) if is_tiff && !name.is_empty() => name.clone(),
            _ => p.leaf_name().to_string(),
        };
        let labels = CoordValues::from_labels(parts.map(label).to_vec());
        let name = base.name.clone();
        let (coarser, levels) = self.rgb_levels(parts).unwrap_or_default();

        let idx = self.variables.len();
        self.variables.push(base);
        self.variables.extend(coarser);
        for var in &self.variables[idx..] {
            if let Some(labels) = &labels {
                let key = format!("{}/{RGB_DIM}", var.name).to_lowercase();
                self.dimension_coordinates.insert(key, labels.clone());
            }
        }
        let dims = self.variables[idx].dimension_names.clone();
        try_link(name, dims, levels, &mut self.variables[idx..]);
        Some(idx)
    }

    /// The levels of `parts` combined, and the variables of those past level 0; `None`
    /// unless every part has the same ones.
    fn rgb_levels(
        &self,
        parts: [&VariableInfo; 3],
    ) -> Option<(Vec<VariableInfo>, Vec<ScaleLevel>)> {
        let [r, g, b] = parts.map(|p| p.stack_base().map(|l| l.set.as_ref()));
        let sets: [&Multiscale; 3] = [r?, g?, b?];
        let mut coarser = Vec::new();
        let mut levels = Vec::new();
        for (l, level) in sets[0].levels.iter().enumerate() {
            let [r, g, b] = sets.map(|s| {
                let same = s.level(l).filter(|o| {
                    (&o.shape, &o.factor, &o.offset) == (&level.shape, &level.factor, &level.offset)
                })?;
                self.variables.iter().find(|v| v.name == same.path)
            });
            let var = combined([r?, g?, b?]);
            levels.push(ScaleLevel {
                path: var.name.clone(),
                shape: var.shape.clone(),
                factor: prepend(1.0, &level.factor),
                offset: prepend(0.0, &level.offset),
            });
            if l > 0 {
                coarser.push(var);
            }
        }
        sets.iter()
            .all(|s| s.len() == levels.len())
            .then_some((coarser, levels))
    }
}
