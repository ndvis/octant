//! Refusing files whose groups loop: hard links can make a group hold one that contains it.

use hdf5_pure::{File, Group};

use crate::blocks::BlockStoreError;

/// The deepest group read (the root is level 0). A loop never ends, so it goes deeper.
const MAX_DEPTH: usize = 32;

/// Most group visits allowed in one file: bounds branching hard-link DAGs (a 32-level
/// diamond has 2^32 paths without exceeding [`MAX_DEPTH`]).
const MAX_GROUPS: usize = 100_000;

/// Fails on a file whose groups loop, or nest too deeply to tell: reading one overflows the
/// stack, or never ends in netCDF-C. A MATLAB file's internals (`#refs#`), which are not read
/// and can hold an object per cell, are passed over.
///
/// shortcut: loops through soft links, which netCDF-C follows, are not seen, nor those in a
/// group `hdf5-pure` cannot read: it lists hard links only. Check them once it names others.
pub(super) fn refuse_loops(file: &File, matlab: bool) -> Result<(), BlockStoreError> {
    refuse_loops_within(file, matlab, MAX_GROUPS)
}

pub(super) fn refuse_loops_within(
    file: &File,
    matlab: bool,
    max_groups: usize,
) -> Result<(), BlockStoreError> {
    let is_read = |name: &str| !(matlab && name.starts_with('#'));
    let mut remaining = max_groups;
    if exceeds_limits(&file.root(), MAX_DEPTH, &mut remaining, &is_read) {
        return Err(
            "Not supported: too many groups, or groups that nest too deeply or link back to themselves"
                .into(),
        );
    }
    Ok(())
}

/// Whether `group` holds groups more than `levels` below it or visits more than `remaining`
/// groups in total; unreadable ones count as none.
fn exceeds_limits(
    group: &Group,
    levels: usize,
    remaining: &mut usize,
    is_read: &impl Fn(&str) -> bool,
) -> bool {
    let Ok(mut groups) = group.iter_groups() else {
        return false;
    };
    groups.any(|(name, sub)| {
        if !is_read(&name) {
            return false;
        }
        if levels == 0 || *remaining == 0 {
            return true;
        }
        *remaining -= 1;
        exceeds_limits(&sub, levels - 1, remaining, is_read)
    })
}
