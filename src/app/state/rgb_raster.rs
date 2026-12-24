//! Combining three variables of the staged dataset as red, green and blue
//! (`data::metadata::rgb`), and the list of the combinations. Listed by name,
//! so they outlive a refresh of the dataset; one deleted from the list stays a
//! variable, which a plot may still show.

use crate::app::OctantApp;

impl OctantApp {
    /// The names of the staged dataset's listed combinations, oldest first.
    pub(crate) fn rgb_rasters(&self) -> &[String] {
        let listed = self.data.rgb_rasters.get(&self.data.staged_source);
        listed.map_or(&[], Vec::as_slice)
    }

    fn rgb_rasters_mut(&mut self) -> &mut Vec<String> {
        let id = self.data.staged_source.clone();
        self.data.rgb_rasters.entry(id).or_default()
    }

    /// Identifies the staged dataset's load in cache keys (generations alone
    /// repeat between datasets).
    pub(crate) fn staged_dataset_key(&self) -> u64 {
        crate::utils::hash_key((self.selected.metadata_generation, &self.data.staged_source))
    }

    /// The index of the staged dataset's variables `picks` combined, listed
    /// from now on; `None` when they do not match.
    pub(crate) fn combine_rgb(&mut self, picks: [usize; 3]) -> Option<usize> {
        let (idx, name) = self.add_rgb(picks)?;
        let list = self.rgb_rasters_mut();
        if !list.contains(&name) {
            list.push(name);
        }
        Some(idx)
    }

    /// [`Self::combine_rgb`] of a combined variable's `name`, as links hold it.
    pub(crate) fn combine_named(&mut self, name: &str) -> Option<usize> {
        let picks = self.selected.metadata.as_ref()?.rgb_part_indices(name)?;
        self.combine_rgb(picks)
    }

    /// The index of a combined variable's `name` without adding it to the list.
    pub(crate) fn ensure_rgb_named(&mut self, name: &str) -> Option<usize> {
        let picks = self.selected.metadata.as_ref()?.rgb_part_indices(name)?;
        Some(self.add_rgb(picks)?.0)
    }

    /// [`Self::combine_rgb`], `picks` taking the place of `old` in the list.
    pub(crate) fn replace_rgb(&mut self, old: &str, picks: [usize; 3]) -> Option<usize> {
        let (idx, name) = self.add_rgb(picks)?;
        let list = self.rgb_rasters_mut();
        if list.contains(&name) {
            list.retain(|n| n != old);
        } else if let Some(slot) = list.iter_mut().find(|n| *n == old) {
            *slot = name;
        } else {
            list.push(name);
        }
        Some(idx)
    }

    /// Takes the combination `name` off the list.
    pub(crate) fn delete_rgb(&mut self, name: &str) {
        self.rgb_rasters_mut().retain(|n| n != name);
    }

    /// The index and name of the staged dataset's variables `picks` combined.
    fn add_rgb(&mut self, picks: [usize; 3]) -> Option<(usize, String)> {
        let staged_name = self.selected.variable_info().map(|v| v.name.clone());
        let staged = self.selected.metadata.as_mut()?;
        let [r, g, b] = picks.map(|i| staged.variables.get(i).map(|v| v.name.clone()));
        let part_names = [r?, g?, b?];
        let opened = (self.data.dataset_manager).get_mut(&self.data.staged_source);
        let mut replaced = false;
        let idx = match opened.and_then(|d| d.metadata.as_mut()) {
            // Added to the dataset's own copy: indices stay the same
            // variables' when it is staged again.
            Some(kept) => {
                let rgb_id =
                    crate::data::metadata::rgb::rgb_name(part_names.each_ref().map(String::as_str));
                let kept_picks = kept.rgb_part_indices(&rgb_id)?;
                let idx = kept.add_rgb(kept_picks)?;
                if kept_picks != picks
                    || staged.add_rgb(picks) != Some(idx)
                    || staged.variables.len() != kept.variables.len()
                {
                    if let Some(name) = &staged_name
                        && let Some(parts) = kept.rgb_part_indices(name)
                    {
                        kept.add_rgb(parts);
                    }
                    staged.clone_from(kept);
                    replaced = true;
                }
                idx
            }
            None => staged.add_rgb(picks)?,
        };
        let name = staged.variables.get(idx)?.name.clone();
        let (prev_pos, rebuilt_tree) = if replaced {
            let prev_pos = staged_name
                .as_deref()
                .and_then(|prev| staged.variables.iter().position(|v| v.name == prev));
            (prev_pos, Some(staged.build_variable_tree()))
        } else {
            (None, None)
        };
        if replaced {
            if let Some(pos) = prev_pos {
                self.selected.variable_idx = pos;
            }
            self.ui.cached_variable_tree = rebuilt_tree;
            self.bump_metadata_generation();
        }
        Some((idx, name))
    }
}
