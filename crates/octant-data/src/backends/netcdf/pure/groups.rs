//! Bounded walks over an HDF5 file's groups.

use hdf5_pure::{ContiguousStorage, Dataset, Group, Layout, PhysicalAddress};

use crate::backends::array_file::reader::report_left_out;

/// The deepest group a walk descends into (the root is level 0).
pub(super) const MAX_GROUP_DEPTH: usize = 32;
/// The most groups a walk reads: above what real files hold (one per event or sample), while
/// a loop no address confirms, which can branch at every level, still ends.
pub(super) const MAX_GROUPS: usize = 100_000;

/// Bounds a walk over a file's groups. Hard links can make them a cycle (a group linking
/// back to one that contains it): [`open`](Self::open) leaves out a group that is one of those
/// it is reached through. `hdf5-pure` exposes no object identity, so a group is told by where
/// its datasets are stored, and one whose datasets have no address (none, never written, or
/// kept in their headers) is walked again; a walk therefore also reads at most [`MAX_GROUPS`]
/// groups, [`MAX_GROUP_DEPTH`] levels deep, the groups it skips named in one warning.
#[derive(Default)]
pub(super) struct GroupBudget {
    pub(super) read: usize,
    pub(super) skipped: Vec<String>,
    /// Whether a group was one of those it is reached through.
    looped: bool,
    /// The groups from the root to the one being read, each with its datasets.
    ancestors: Vec<(Group, Vec<(String, Dataset)>)>,
}

impl GroupBudget {
    /// Whether to read the group at `path` (`a/b`: two levels below the root).
    pub(super) fn enter(&mut self, path: &str) -> bool {
        if path.split('/').count() > MAX_GROUP_DEPTH || self.read >= MAX_GROUPS {
            self.skipped.push(path.to_owned());
            return false;
        }
        self.read += 1;
        true
    }

    /// Whether `group`, holding `datasets`, is none of the groups it is reached through. It is
    /// then one of them until [`close`](Self::close).
    pub(super) fn open(&mut self, group: &Group, datasets: &[(String, Dataset)]) -> bool {
        let seen = |(g, d): &(Group, Vec<_>)| same_datasets(d, datasets) && same_groups(g, group);
        if self.ancestors.iter().any(seen) {
            self.looped = true;
            return false;
        }
        self.ancestors.push((group.clone(), datasets.to_vec()));
        true
    }

    /// Ends the group last [`open`](Self::open)ed.
    pub(super) fn close(&mut self) {
        self.ancestors.pop();
    }

    /// Whether the groups loop, or were not all read and so may.
    pub(super) fn may_loop(&self) -> bool {
        self.looped || !self.skipped.is_empty()
    }

    /// Warns of the groups skipped, if any.
    pub(super) fn report(&self) {
        report_left_out(crate::i18n::DatasetKey::GroupsLeftOut, &self.skipped);
    }
}

/// Whether `a` and `b` are the same datasets: same names and shapes, stored at the same
/// addresses. Addresses are read last, since a chunked dataset's takes its whole chunk index.
fn same_datasets(a: &[(String, Dataset)], b: &[(String, Dataset)]) -> bool {
    let alike = a.len() == b.len()
        && (a.iter().zip(b)).all(|((m, x), (n, y))| m == n && x.shape().ok() == y.shape().ok());
    if !alike {
        return false;
    }
    let mut confirmed = false;
    for ((_, x), (_, y)) in a.iter().zip(b) {
        match (address(x), address(y)) {
            (None, None) => {}
            (x, y) if x == y => confirmed = true,
            _ => return false,
        }
    }
    confirmed
}

/// Whether `a` and `b` hold subgroups of the same names.
fn same_groups(a: &Group, b: &Group) -> bool {
    matches!((a.groups(), b.groups()), (Ok(a), Ok(b)) if a == b)
}

/// Where `ds`'s values start in the file, `None` when it stores none of its own there.
fn address(ds: &Dataset) -> Option<PhysicalAddress> {
    match ds.layout().ok()? {
        Layout::Contiguous {
            storage: ContiguousStorage::Allocated(address),
            ..
        } => Some(address),
        Layout::Chunked { .. } => ds.chunks().ok()?.first().map(|c| c.address()),
        _ => None,
    }
}
