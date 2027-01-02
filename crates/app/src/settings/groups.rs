// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The groups the listed favorites can be put in (#1272, #1026).
//!
//! `Settings::pinned` stays the one ordered list of all of them, which older versions read: the
//! ones in no group first, then every group's members once, in the groups' own order. A favorite
//! may be in several groups at once: it stays once in `pinned` and is listed in each of its groups.
//! [`Settings::tidy_favorite_groups`] brings the two in step after anything changes either.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{PinSlot, Settings};
use crate::key_reorder::KeyMove;

/// A group of favorites, a block of its own under the ungrouped ones.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FavoriteGroup {
    /// Its title. No other group has it, in any case: a group is found by its name.
    pub(crate) name: String,
    /// Folded to its title.
    pub(crate) collapsed: bool,
    pub(crate) items: Vec<PathBuf>,
}

/// A group taken apart ([`Settings::remove_favorite_group`]): what Undo puts back.
pub(crate) struct RemovedGroup {
    at: usize,
    group: FavoriteGroup,
}

impl PinSlot {
    /// The group the slot is in.
    pub(crate) const fn group(self) -> Option<usize> {
        match self {
            Self::Group { group, .. } => Some(group),
            Self::Tile(_) | Self::List(_) => None,
        }
    }

    /// The slot right after this one.
    pub(crate) const fn after(self) -> Self {
        match self {
            Self::Tile(at) => Self::Tile(at + 1),
            Self::List(at) => Self::List(at + 1),
            Self::Group { group, at } => Self::Group { group, at: at + 1 },
        }
    }

    /// Where it is within its part.
    pub(crate) const fn at(self) -> usize {
        match self {
            Self::Tile(at) | Self::List(at) | Self::Group { at, .. } => at,
        }
    }
}

/// Whether two groups' names are the same one.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Settings {
    /// Brings the groups and `pinned` in step: members no longer listed leave their group, and
    /// the list has the ungrouped ones first and then every group's members once, in the groups'
    /// own order. A favorite may be in several groups at once.
    pub(crate) fn tidy_favorite_groups(&mut self) {
        let listed: HashSet<PathBuf> = self.pinned.iter().cloned().collect();
        for group in &mut self.favorite_groups {
            let mut seen = HashSet::new();
            group
                .items
                .retain(|path| listed.contains(path) && seen.insert(path.clone()));
        }
        let grouped: HashSet<PathBuf> = self
            .favorite_groups
            .iter()
            .flat_map(|g| g.items.iter().cloned())
            .collect();
        let mut pinned: Vec<PathBuf> = self
            .pinned
            .iter()
            .filter(|path| !grouped.contains(*path))
            .cloned()
            .collect();
        for group in &self.favorite_groups {
            for path in &group.items {
                if !pinned.contains(path) {
                    pinned.push(path.clone());
                }
            }
        }
        self.pinned = pinned;
    }

    /// The groups of a file just read: brought in step with its favorites, which a version without
    /// groups may have changed, and each with a name of its own.
    pub(super) fn check_favorite_groups(&mut self) {
        for mut group in std::mem::take(&mut self.favorite_groups) {
            group.name = self.free_group_name(&group.name, None);
            self.favorite_groups.push(group);
        }
        self.tidy_favorite_groups();
    }

    /// How many listed favorites are in no group: the first ones of `pinned`.
    pub(crate) fn ungrouped(&self) -> usize {
        self.pinned
            .iter()
            .filter(|path| !self.is_in_any_favorite_group(path))
            .count()
    }

    /// Whether `path` is in the group called `name`.
    pub(crate) fn is_in_favorite_group(&self, path: &Path, name: &str) -> bool {
        self.group_named(name).is_some_and(|ix| {
            self.favorite_groups[ix]
                .items
                .iter()
                .any(|p| p == path)
        })
    }

    /// Whether `path` is in at least one group.
    pub(crate) fn is_in_any_favorite_group(&self, path: &Path) -> bool {
        self.favorite_groups
            .iter()
            .any(|g| g.items.iter().any(|p| p == path))
    }

    /// Whether any favorite is in a group: what the "Release from groups" menu row needs.
    pub(crate) fn has_grouped_favorites(&self) -> bool {
        self.favorite_groups.iter().any(|g| !g.items.is_empty())
    }

    /// Every favorite in at least one group, once, in `pinned` order.
    pub(crate) fn grouped_paths(&self) -> Vec<PathBuf> {
        self.pinned
            .iter()
            .filter(|path| self.is_in_any_favorite_group(path))
            .cloned()
            .collect()
    }

    /// The row of `pinned` that `group`'s favorites start at (its first member's place there).
    pub(crate) fn group_start(&self, group: usize) -> usize {
        let first = self
            .favorite_groups
            .get(group)
            .and_then(|g| g.items.first())
            .and_then(|path| self.pinned.iter().position(|p| p == path));
        first.unwrap_or_else(|| self.ungrouped())
    }

    /// The slot of row `ix` of `pinned`, in the first group it is in; `after`: the one behind it.
    pub(crate) fn row_slot(&self, ix: usize, after: bool) -> PinSlot {
        let step = usize::from(after);
        let end = self.ungrouped();
        if ix < end {
            return PinSlot::List((ix + step).min(end));
        }
        let Some(path) = self.pinned.get(ix) else {
            return PinSlot::List(end);
        };
        for (group, g) in self.favorite_groups.iter().enumerate() {
            if let Some(at) = g.items.iter().position(|p| p == path) {
                return PinSlot::Group {
                    group,
                    at: at + step,
                };
            }
        }
        PinSlot::List(end)
    }

    /// Where the favorite at `path` is in the list, if it is: among the ungrouped ones, or in the
    /// first group that has it.
    pub(crate) fn listed_slot(&self, path: &Path) -> Option<PinSlot> {
        if !self.pinned.iter().any(|p| p == path) {
            return None;
        }
        let ungrouped = self.ungrouped();
        if let Some(ix) = self.pinned[..ungrouped].iter().position(|p| p == path) {
            return Some(PinSlot::List(ix));
        }
        for (group, g) in self.favorite_groups.iter().enumerate() {
            if let Some(at) = g.items.iter().position(|p| p == path) {
                return Some(PinSlot::Group { group, at });
            }
        }
        None
    }

    /// Whether the favorite at `path` is where moving it to `slot`, in the list, would put it.
    pub(crate) fn is_at(&self, path: &Path, slot: PinSlot) -> bool {
        match slot {
            PinSlot::Tile(_) => false,
            PinSlot::List(at) => {
                let end = self.ungrouped();
                let Some(ix) = self.pinned[..end].iter().position(|p| p == path) else {
                    return false;
                };
                ix == at.min(end.saturating_sub(1))
            }
            PinSlot::Group { group, at } => {
                let Some(items) = self.favorite_groups.get(group).map(|g| &g.items) else {
                    return false;
                };
                let Some(ix) = items.iter().position(|p| p == path) else {
                    return false;
                };
                ix == at.min(items.len().saturating_sub(1))
            }
        }
    }

    /// How many favorites are in the same part of the list as `slot`: its group, or the ones in
    /// none.
    pub(crate) fn beside(&self, slot: PinSlot) -> usize {
        match slot.group() {
            Some(group) => self.favorite_groups.get(group).map_or(0, |g| g.items.len()),
            None => self.ungrouped(),
        }
    }

    /// Where the keyboard moves the listed favorite at `slot`: within its group or among the
    /// ungrouped ones, and past the end of one part into the next visible one. Groups come before
    /// the ungrouped rows, as they are drawn. `None` when it stays.
    pub(crate) fn key_slot(&self, slot: PinSlot, to: KeyMove) -> Option<PinSlot> {
        let (group, at) = match slot {
            PinSlot::Tile(_) => return None,
            PinSlot::List(at) => (None, at),
            PinSlot::Group { group, at } => (Some(group), at),
        };
        let slot = |group: Option<usize>, at| match group {
            Some(group) => PinSlot::Group { group, at },
            None => PinSlot::List(at),
        };
        if let Some(next) = crate::key_reorder::target(at, self.beside(slot(group, at)), to) {
            // Slots are insertion points counted with the favorite still there
            // (`place_pin`/`insert_row`), so moving down one place means after the next one.
            let at = if next > at { next + 1 } else { next };
            return Some(slot(group, at));
        }
        let mut parts: Vec<Option<usize>> = self
            .favorite_groups
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.collapsed)
            .map(|(ix, _)| Some(ix))
            .collect();
        if self.ungrouped() > 0 {
            parts.push(None);
        }
        let cur = parts.iter().position(|part| *part == group)?;
        let next = match to {
            KeyMove::Earlier | KeyMove::Above => cur.checked_sub(1).and_then(|ix| parts.get(ix)),
            KeyMove::Later | KeyMove::Below => parts.get(cur + 1),
            KeyMove::First | KeyMove::Last => None,
        }?;
        Some(match *next {
            Some(group) => PinSlot::Group {
                group,
                at: if matches!(to, KeyMove::Earlier | KeyMove::Above) {
                    usize::MAX
                } else {
                    0
                },
            },
            None => PinSlot::List(if matches!(to, KeyMove::Earlier | KeyMove::Above) {
                usize::MAX
            } else {
                0
            }),
        })
    }

    /// The first group the favorite at `path` is in.
    pub(crate) fn favorite_group(&self, path: &Path) -> Option<&FavoriteGroup> {
        self.favorite_groups
            .iter()
            .find(|g| g.items.iter().any(|p| p == path))
    }

    fn remove_memberships(&mut self, path: &Path) {
        for group in &mut self.favorite_groups {
            group.items.retain(|p| p != path);
        }
    }

    /// Takes the favorite at `path` out of the list and every group. Where it was.
    pub(super) fn take_row(&mut self, path: &Path) -> Option<PinSlot> {
        let slot = self.listed_slot(path)?;
        self.pinned.retain(|p| p != path);
        self.remove_memberships(path);
        Some(slot)
    }

    /// Puts `path`, which isn't in the list, in at `slot`: past the end of the ungrouped ones or
    /// of the group means last there, and a group that is gone means none. Moving it there takes
    /// it out of every other group. Returns where it went.
    pub(super) fn insert_row(&mut self, path: PathBuf, slot: PinSlot) -> PinSlot {
        if let PinSlot::Group { group, at } = slot
            && group < self.favorite_groups.len()
        {
            self.pinned.retain(|p| p != &path);
            self.remove_memberships(&path);
            let items = &mut self.favorite_groups[group].items;
            let at = at.min(items.len());
            items.insert(at, path.clone());
            self.pinned.push(path);
            self.tidy_favorite_groups();
            return PinSlot::Group { group, at };
        }
        self.pinned.retain(|p| p != &path);
        self.remove_memberships(&path);
        let end = self.ungrouped();
        let at = match slot {
            PinSlot::List(at) => at.min(end),
            PinSlot::Tile(_) | PinSlot::Group { .. } => end,
        };
        self.pinned.insert(at, path);
        PinSlot::List(at)
    }

    /// Adds `path` to a group at `at` without taking it out of its other groups.
    pub(crate) fn add_to_favorite_group_at(&mut self, path: &Path, group: usize, at: usize) {
        if group >= self.favorite_groups.len() {
            return;
        }
        if !self.pinned.iter().any(|p| p == path) {
            self.pinned.push(path.to_path_buf());
        }
        let items = &mut self.favorite_groups[group].items;
        if let Some(ix) = items.iter().position(|p| p == path) {
            let path = items.remove(ix);
            let at = at.min(items.len());
            items.insert(at, path);
        } else {
            let at = at.min(items.len());
            items.insert(at, path.to_path_buf());
        }
        self.tidy_favorite_groups();
    }

    /// Moves `path` to `at` inside one group, keeping its other groups.
    pub(crate) fn move_in_favorite_group(&mut self, path: &Path, group: usize, at: usize) {
        if group >= self.favorite_groups.len() {
            return;
        }
        let items = &mut self.favorite_groups[group].items;
        let Some(from) = items.iter().position(|p| p == path) else {
            return;
        };
        let path = items.remove(from);
        let at = at.min(items.len());
        items.insert(at, path);
        self.tidy_favorite_groups();
    }

    /// Lists a new favorite, `path`: the last of the ungrouped ones.
    pub(crate) fn add_row(&mut self, path: &Path) {
        self.insert_row(path.to_path_buf(), PinSlot::List(usize::MAX));
    }

    /// The place of the group called `name` among the groups.
    pub(crate) fn group_named(&self, name: &str) -> Option<usize> {
        self.favorite_groups
            .iter()
            .position(|g| same_name(&g.name, name))
    }

    /// The place of the group that was `was` before the favorite at `path` was taken out: by its
    /// name, or by the others in it when it has another name now.
    pub(super) fn group_without(&self, was: &FavoriteGroup, path: &Path) -> Option<usize> {
        self.group_named(&was.name).or_else(|| {
            let others: Vec<_> = was.items.iter().filter(|p| *p != path).collect();
            let mut groups = self.favorite_groups.iter();
            groups.position(|g| !others.is_empty() && g.items.iter().eq(others.iter().copied()))
        })
    }

    /// `name`, or with the first number that makes it one no group has (`Work 2`). `but`: a group
    /// that may have it, the one being renamed.
    pub(crate) fn free_group_name(&self, name: &str, but: Option<usize>) -> String {
        let taken = |name: &str| {
            let mut others = self.favorite_groups.iter().enumerate();
            others.any(|(ix, g)| Some(ix) != but && same_name(&g.name, name))
        };
        if !taken(name) {
            return name.to_owned();
        }
        // One of these is free: they are one more than the groups.
        (2..=self.favorite_groups.len() + 2)
            .map(|n| format!("{name} {n}"))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    /// Makes a group called `name`, the last one, with the favorite at `path` in it: a tile leaves
    /// the tiles. Returns the name it got ([`Self::free_group_name`]).
    pub(crate) fn add_favorite_group(
        &mut self,
        name: &str,
        path: &Path,
        places: &[crate::shell::Place],
    ) -> String {
        let name = self.free_group_name(name, None);
        let group = self.favorite_groups.len();
        self.favorite_groups.push(FavoriteGroup {
            name: name.clone(),
            ..FavoriteGroup::default()
        });
        self.insert_pin(path, PinSlot::Group { group, at: 0 }, places);
        name
    }

    /// Adds the favorite at `path` to the end of the group called `group`, keeping its other
    /// groups, or releases it from every group when `group` is `None`. One already in the group
    /// stays put.
    pub(crate) fn move_to_group(
        &mut self,
        path: &Path,
        group: Option<&str>,
        places: &[crate::shell::Place],
    ) {
        let Some(name) = group else {
            if !self.is_in_any_favorite_group(path) {
                return;
            }
            if !self.pinned.iter().any(|p| p == path) {
                self.pinned.push(path.to_path_buf());
            }
            self.remove_memberships(path);
            self.tidy_favorite_groups();
            return;
        };
        let Some(ix) = self.group_named(name) else {
            return;
        };
        if self.is_in_favorite_group(path, name) {
            return;
        }
        self.insert_pin(
            path,
            PinSlot::Group {
                group: ix,
                at: usize::MAX,
            },
            places,
        );
    }

    /// Applies the checks of a group's "Add" window: checked entries join `group`, unchecked ones
    /// leave it. Other groups are not touched.
    pub(crate) fn set_favorite_group_members(&mut self, group: &str, checked: &[(PathBuf, bool)]) {
        let Some(ix) = self.group_named(group) else {
            return;
        };
        for (path, wanted) in checked {
            if *wanted {
                if !self.pinned.iter().any(|p| p == path) {
                    self.pinned.push(path.clone());
                }
                if !self.favorite_groups[ix].items.contains(path) {
                    self.favorite_groups[ix].items.push(path.clone());
                }
            } else {
                self.favorite_groups[ix].items.retain(|p| p != path);
            }
        }
        self.tidy_favorite_groups();
    }

    /// Applies the checks of the "Release from groups" window: unchecked entries leave every
    /// group.
    pub(crate) fn release_favorites_from_groups(&mut self, checked: &[(PathBuf, bool)]) {
        let released: HashSet<&PathBuf> = checked
            .iter()
            .filter(|(_, kept)| !*kept)
            .map(|(path, _)| path)
            .collect();
        for group in &mut self.favorite_groups {
            group.items.retain(|p| !released.contains(p));
        }
        self.tidy_favorite_groups();
    }

    /// Gives the group called `name` a new one; empty keeps the one it has. A name another group
    /// has gets a number. Returns the name it has now, if there is such a group.
    pub(crate) fn rename_favorite_group(&mut self, name: &str, new: &str) -> Option<String> {
        let ix = self.group_named(name)?;
        let new = crate::place_names::clean_name(new);
        if !new.is_empty() {
            self.favorite_groups[ix].name = self.free_group_name(&new, Some(ix));
        }
        Some(self.favorite_groups[ix].name.clone())
    }

    /// Folds the group called `name` to its title, or opens it.
    pub(crate) fn toggle_favorite_group(&mut self, name: &str) {
        if let Some(ix) = self.group_named(name) {
            let group = &mut self.favorite_groups[ix];
            group.collapsed = !group.collapsed;
        }
    }

    /// Moves the group called `name` to place `to` among the groups, its favorites with it.
    pub(crate) fn move_favorite_group(&mut self, name: &str, to: usize) {
        let Some(from) = self.group_named(name) else {
            return;
        };
        let group = self.favorite_groups.remove(from);
        let to = to.min(self.favorite_groups.len());
        self.favorite_groups.insert(to, group);
        self.tidy_favorite_groups();
    }

    /// Takes the group called `name` apart: members left in no other group stay, at the end of
    /// the ungrouped ones. Returns what [`Self::put_back_favorite_group`] puts back.
    pub(crate) fn remove_favorite_group(&mut self, name: &str) -> Option<RemovedGroup> {
        let at = self.group_named(name)?;
        let group = self.favorite_groups.remove(at);
        self.tidy_favorite_groups();
        Some(RemovedGroup { at, group })
    }

    /// Undoes [`Self::remove_favorite_group`]. Members still listed come back with it; those
    /// still in another group stay there too.
    pub(crate) fn put_back_favorite_group(&mut self, removed: &RemovedGroup) {
        let mut group = removed.group.clone();
        group.items.retain(|p| self.pinned.contains(p));
        group.name = self.free_group_name(&group.name, None);
        let at = removed.at.min(self.favorite_groups.len());
        self.favorite_groups.insert(at, group);
        self.tidy_favorite_groups();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> PathBuf {
        PathBuf::from(format!(r"C:\{name}"))
    }

    fn paths(names: &str) -> Vec<PathBuf> {
        names.split_whitespace().map(p).collect()
    }

    /// `a b` ungrouped, `c d` in "Work" and `e` in "Home".
    fn grouped() -> Settings {
        let group = |name: &str, items| FavoriteGroup {
            name: name.to_owned(),
            items: paths(items),
            ..FavoriteGroup::default()
        };
        Settings {
            favorites: Some(Vec::new()),
            pinned: paths("a b c d e"),
            favorite_groups: vec![group("Work", "c d"), group("Home", "e")],
            ..Settings::default()
        }
    }

    fn items(s: &Settings, group: usize) -> Vec<PathBuf> {
        s.favorite_groups[group].items.clone()
    }

    #[test]
    fn the_list_has_the_ungrouped_ones_first_and_then_each_groups() {
        let mut s = grouped();
        // As a version without groups may leave the file: another order, one gone, one new.
        s.pinned = paths("e d a new c");
        s.favorite_groups[1].items = paths("e d gone");
        s.check_favorite_groups();
        // A favorite may belong to several groups: `d` stays in both, but is listed once.
        assert_eq!(s.pinned, paths("a new c d e"));
        assert_eq!(items(&s, 0), paths("c d"));
        assert_eq!(items(&s, 1), paths("e d"));
        assert_eq!(s.ungrouped(), 2);
        assert_eq!(s.group_start(1), 4);
    }

    #[test]
    fn a_row_knows_its_slot() {
        let s = grouped();
        assert_eq!(s.row_slot(1, false), PinSlot::List(1));
        assert_eq!(s.row_slot(1, true), PinSlot::List(2));
        assert_eq!(s.row_slot(2, false), PinSlot::Group { group: 0, at: 0 });
        assert_eq!(s.row_slot(3, true), PinSlot::Group { group: 0, at: 2 });
        assert_eq!(s.row_slot(4, false), PinSlot::Group { group: 1, at: 0 });
        // Without groups a row is a place in the list, as ever.
        let plain = Settings {
            pinned: paths("a b"),
            ..Settings::default()
        };
        assert_eq!(plain.row_slot(1, true), PinSlot::List(2));
        assert_eq!(plain.row_slot(5, false), PinSlot::List(2));
        // Past the end is the last place, in a group as among the others.
        let last = PinSlot::Group {
            group: 0,
            at: usize::MAX,
        };
        assert!(s.is_at(&p("d"), last) && !s.is_at(&p("c"), last));
        assert!(s.is_at(&p("b"), PinSlot::List(4)) && !s.is_at(&p("e"), PinSlot::List(4)));
    }

    #[test]
    fn the_keyboard_goes_on_between_the_open_groups_and_the_list() {
        let mut s = grouped();
        let in_group = |group, at| PinSlot::Group { group, at };
        let (up, down) = (KeyMove::Earlier, KeyMove::Later);
        // Groups are drawn before the ungrouped list: Work, Home, then a b.
        // Moving down a place is the insertion point after the next favorite.
        assert_eq!(s.key_slot(in_group(0, 0), down), Some(in_group(0, 2)));
        assert_eq!(s.key_slot(in_group(0, 1), down), Some(in_group(1, 0)));
        assert_eq!(s.key_slot(in_group(1, 0), down), Some(PinSlot::List(0)));
        assert_eq!(s.key_slot(PinSlot::List(0), down), Some(PinSlot::List(2)));
        assert_eq!(s.key_slot(PinSlot::List(1), down), None, "the very last");
        let back = Some(in_group(1, usize::MAX));
        assert_eq!(s.key_slot(PinSlot::List(0), up), back);
        let back = Some(in_group(0, usize::MAX));
        assert_eq!(s.key_slot(in_group(1, 0), up), back);
        assert_eq!(s.key_slot(in_group(0, 0), up), None);
        // Home and End stay in the group; a collapsed one is passed by.
        assert_eq!(s.key_slot(in_group(0, 1), KeyMove::Last), None);
        assert_eq!(
            s.key_slot(in_group(0, 1), KeyMove::First),
            Some(in_group(0, 0))
        );
        s.toggle_favorite_group("Work");
        assert_eq!(s.key_slot(in_group(1, 0), up), None);
        assert_eq!(
            s.key_slot(PinSlot::List(0), up),
            Some(in_group(1, usize::MAX))
        );
    }

    #[test]
    fn favorites_move_in_between_and_out_of_groups() {
        let mut s = grouped();
        s.place_pin(&p("a"), PinSlot::Group { group: 0, at: 1 }, &[]);
        assert_eq!(s.pinned, paths("b c a d e"));
        assert_eq!(items(&s, 0), paths("c a d"));
        // The end of the ungrouped ones, however far the slot says.
        s.place_pin(&p("e"), PinSlot::List(usize::MAX), &[]);
        assert_eq!(s.pinned, paths("b e c a d"));
        assert!(items(&s, 1).is_empty());
        // Within its group, counted with it still there.
        let slot = PinSlot::Group { group: 0, at: 3 };
        let landed = s.insert_pin(&p("c"), slot, &[]);
        assert_eq!(landed, PinSlot::Group { group: 0, at: 2 });
        assert_eq!(items(&s, 0), paths("a d c"));
        // New ones join the ungrouped ones, not the last group.
        s.pin(&p("n"), &[]);
        s.pin_file(&p("f.txt"));
        assert_eq!(s.pinned, paths("b e n f.txt a d c"));
        s.unpin(&p("d"), &[]);
        assert_eq!(items(&s, 0), paths("a c"));
        s.insert_pins(&[(p("x"), true), (p("y.txt"), false)], slot, &[]);
        assert_eq!(items(&s, 0), paths("a c x y.txt"));
        assert!(s.is_favorite_file(&p("y.txt")));
    }

    #[test]
    fn a_tile_leaves_the_tiles_for_a_group() {
        let mut s = grouped();
        s.favorites = Some(paths("t u"));
        assert_eq!(s.add_favorite_group("work", &p("t"), &[]), "work 2");
        assert_eq!(s.favorites, Some(paths("u")));
        assert_eq!(items(&s, 2), paths("t"));
        s.move_to_group(&p("u"), Some("Home"), &[]);
        assert_eq!(items(&s, 1), paths("e u"));
        s.move_to_group(&p("e"), Some("Home"), &[]);
        assert_eq!(items(&s, 1), paths("e u"), "already there: it stays put");
        s.move_to_group(&p("e"), None, &[]);
        assert_eq!(s.pinned, paths("a b e c d u t"));
        assert!(s.move_to_tiles(&p("c"), &[]));
        assert_eq!(items(&s, 0), paths("d"));
    }

    #[test]
    fn full_tiles_put_none_in_a_group() {
        let mut s = grouped();
        let tiles: Vec<PathBuf> = (0..super::super::FAVORITES_MAX)
            .map(|n| p(&format!("t{n}")))
            .collect();
        s.favorites = Some(tiles.clone());
        // Swapped with the tile it lands on, which goes to the ungrouped ones.
        s.place_pin(&p("c"), PinSlot::Tile(0), &[]);
        assert_eq!(items(&s, 0), paths("d"));
        assert_eq!(s.listed_slot(&tiles[0]), Some(PinSlot::List(0)));
    }

    #[test]
    fn an_undone_removal_goes_back_to_its_group() {
        let mut s = grouped();
        let before = s.clone();
        let removed = s.take_favorite(&p("d"), &[]).expect("a favorite");
        assert_eq!(items(&s, 0), paths("c"));
        s.put_back_favorite(&removed, &[]);
        assert_eq!(s, before);
        // Its group moved, and then it is gone.
        let removed = s.take_favorite(&p("d"), &[]).expect("a favorite");
        s.move_favorite_group("Work", 1);
        s.put_back_favorite(&removed, &[]);
        assert_eq!(items(&s, 1), paths("c d"));
        let removed = s.take_favorite(&p("d"), &[]).expect("a favorite");
        s.remove_favorite_group("Work");
        s.put_back_favorite(&removed, &[]);
        assert_eq!(s.pinned, paths("a b c d e"));
        assert_eq!(s.ungrouped(), 4);
    }

    #[test]
    fn a_group_taken_apart_comes_back_as_it_was() {
        let mut s = grouped();
        s.toggle_favorite_group("work");
        assert!(s.favorite_groups[0].collapsed);
        let before = s.clone();
        let removed = s.remove_favorite_group("Work").expect("a group");
        assert_eq!(s.pinned, before.pinned, "only the group is gone");
        assert_eq!(s.ungrouped(), 4);
        s.put_back_favorite_group(&removed);
        assert_eq!(s, before);
        // What joined another group meanwhile stays in both groups.
        let removed = s.remove_favorite_group("Work").expect("a group");
        s.move_to_group(&p("c"), Some("Home"), &[]);
        s.put_back_favorite_group(&removed);
        assert_eq!(items(&s, 0), paths("c d"));
        assert_eq!(items(&s, 1), paths("e c"));
    }

    #[test]
    fn names_are_unique_and_never_empty() {
        let mut s = grouped();
        s.rename_favorite_group("Work", "  home ");
        assert_eq!(s.favorite_groups[0].name, "home 2");
        s.rename_favorite_group("home 2", "HOME 2");
        assert_eq!(s.favorite_groups[0].name, "HOME 2", "its own name");
        s.rename_favorite_group("HOME 2", "   ");
        assert_eq!(s.favorite_groups[0].name, "HOME 2");
    }

    #[test]
    fn groups_change_places_with_their_favorites() {
        let mut s = grouped();
        s.move_favorite_group("Home", 0);
        assert_eq!(s.pinned, paths("a b e c d"));
        assert_eq!(s.favorite_groups[0].name, "Home");
        s.move_favorite_group("Home", usize::MAX);
        assert_eq!(s, grouped());
    }

    #[test]
    fn show_all_as_list_keeps_the_groups() {
        let mut s = grouped();
        s.favorites = Some(paths("t"));
        s.set_favorites_in_list(true, &[]);
        assert_eq!(s.pinned, paths("t a b c d e"));
        s.set_favorites_in_list(false, &[]);
        assert_eq!(s.favorites, Some(paths("t a b")));
        assert_eq!(s.pinned, paths("c d e"), "the groups stay whole");
        assert_eq!(s.ungrouped(), 0);
    }

    #[test]
    fn a_favorite_moved_on_home_lands_where_it_is_put() {
        let mut s = grouped();
        // Home shows a b c d e; `a` goes to the third place, which is in a group.
        let slot = s.home_slot(&p("a"), 2);
        s.place_pin(&p("a"), slot, &[]);
        assert_eq!(s.pinned, paths("b c a d e"));
        let slot = s.home_slot(&p("d"), 1);
        s.place_pin(&p("d"), slot, &[]);
        assert_eq!(s.pinned, paths("b d c a e"));
    }

    #[test]
    fn undo_finds_a_group_renamed_meanwhile() {
        let mut s = grouped();
        let name = s.favorite_group(&p("c")).expect("in a group").name.clone();
        let before = s.pinned.clone();
        let removed = s.take_favorite(&p("c"), &[]).expect("a favorite");
        s.rename_favorite_group(&name, "Renamed");
        s.put_back_favorite(&removed, &[]);
        assert_eq!(s.pinned, before);
        let group = s.favorite_group(&p("c")).expect("back in its group");
        assert_eq!(group.name, "Renamed");
    }

    #[test]
    fn folders_put_on_the_tiles_after_a_file_in_a_group_go_there() {
        let mut s = grouped();
        s.favorites = Some(paths("t"));
        s.favorite_files.push(p("c"));
        let items = [(p("c"), false), (p("n"), true)];
        s.insert_pins(&items, PinSlot::Tile(1), &[]);
        assert_eq!(s.favorites, Some(paths("t n")));
        assert_eq!(s.pinned, paths("a b c d e"));
    }

    #[test]
    fn a_file_without_groups_has_none_and_an_empty_list_of_them_isnt_written() {
        let old: Settings = serde_json::from_str(r#"{"pinned": ["C:\\a"]}"#).expect("settings");
        assert!(old.favorite_groups.is_empty());
        let written = serde_json::to_value(&old).expect("json");
        assert!(written.get("favorite_groups").is_none());
        let written = serde_json::to_vec(&grouped()).expect("json");
        let read: Settings = serde_json::from_slice(&written).expect("settings");
        assert_eq!(read, grouped());
        // Every favorite is in the list older versions read.
        let value: serde_json::Value = serde_json::from_slice(&written).expect("json");
        assert_eq!(value["pinned"].as_array().map(Vec::len), Some(5));
    }
}
