// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The Details view's Type column filter: a checkbox dropdown under the Type header.
//!
//! Its options are the concrete types that occur in the folder shown: one for folders, one for
//! each type of file (the Type column's own name, so Windows' names and the built-in table agree
//! with the column), with files of no extension or no known type together as "File". Several
//! boxes may be checked; they are ORed with one another and ANDed with the search box's query
//! (including its `type:` coarse presets) and the list's sort. None checked means every item.
//!
//! The state lives on `Explorer` (`TypeFilter`), and its picks take part in `FilterKey`, so
//! `ensure_filtered` recomputes the list as soon as a box changes, whether the query is empty or
//! not. Only the Details view's Type header opens it; the other headers are unchanged.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use arke_core::filetype::FileKind;
use arke_core::Entry;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, FocusHandle, KeyBinding, MouseButton,
    MouseDownEvent, Pixels, Role, ScrollHandle, SharedString, Window, actions, anchored, deferred,
    div, point, prelude::*, px, svg,
};
use rust_i18n::t;

use super::view::cells::entry_icon;
use super::{Explorer, ViewMode};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::components::CheckState;
use crate::prefs::Col;
use crate::theme::{self, UiFont as _};

actions!(
    type_filter,
    [
        /// Up: the option before.
        TypeFilterUp,
        /// Down: the option after.
        TypeFilterDown,
        /// Page Up: a page of options before.
        TypeFilterPageUp,
        /// Page Down: a page of options after.
        TypeFilterPageDown,
        /// Home: the first option.
        TypeFilterHome,
        /// End: the last option.
        TypeFilterEnd,
        /// Enter or Space: check or uncheck the option the keyboard is on.
        TypeFilterToggle,
        /// Escape or Tab: close the filter and go back to its header.
        TypeFilterClose
    ]
);

/// Key context of the open Type filter.
const CONTEXT: &str = "TypeFilterMenu";

/// Rows the keyboard's Page Up and Page Down move by.
const PAGE_ROWS: usize = 6;

pub(in crate::explorer) fn bind_keys(cx: &mut App) {
    let menu = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", TypeFilterUp, menu),
        KeyBinding::new("down", TypeFilterDown, menu),
        KeyBinding::new("pageup", TypeFilterPageUp, menu),
        KeyBinding::new("pagedown", TypeFilterPageDown, menu),
        KeyBinding::new("home", TypeFilterHome, menu),
        KeyBinding::new("end", TypeFilterEnd, menu),
        KeyBinding::new("enter", TypeFilterToggle, menu),
        KeyBinding::new("space", TypeFilterToggle, menu),
        KeyBinding::new("escape", TypeFilterClose, menu),
        KeyBinding::new("tab", TypeFilterClose, menu),
        KeyBinding::new("shift-tab", TypeFilterClose, menu),
    ]);
}

/// How one item is classed for the Type column filter. Stable while Windows' names arrive: the
/// picks are kept by class, and only the options' labels change with the names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TypeClass {
    /// A folder or a link to one.
    Folder,
    /// `go.mod`, `go.sum`, `go.work`, `go.work.sum`: text, whatever `.mod` usually is.
    GoModule,
    /// A file by its lowercase extension without the dot.
    Extension(String),
    /// A file with no extension.
    NoExtension,
}

/// The class of `entry` for the Type column filter.
pub(crate) fn type_class(entry: &Entry) -> TypeClass {
    if entry.is_dir_like() {
        return TypeClass::Folder;
    }
    if arke_core::filetype::is_go_module_file(&entry.name) {
        return TypeClass::GoModule;
    }
    let ext = entry.extension();
    if ext.is_empty() {
        TypeClass::NoExtension
    } else {
        TypeClass::Extension(ext.to_owned())
    }
}

/// One check box of the Type filter: a type name and the classes it stands for (usually one;
/// extensions sharing a name, or every unknown type under "File", are one row).
#[derive(Clone, Debug)]
pub(crate) struct TypeOption {
    pub(crate) label: String,
    pub(crate) classes: Vec<TypeClass>,
    pub(crate) count: usize,
    /// An item of the group, for its type icon. `None`: the generic file icon.
    sample: Option<Entry>,
}

/// The options of a folder's entries: folders first, then the types by name, "File" last. Counts
/// include every item of the class in `entries`.
pub(crate) fn type_options(entries: &[Entry]) -> Vec<TypeOption> {
    struct Group {
        classes: BTreeSet<TypeClass>,
        count: usize,
        sample: Option<Entry>,
        folder: bool,
        generic: bool,
    }
    let folder_label = t!("filter.type_folder").into_owned();
    let file_label = t!("type.file").into_owned();
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for entry in entries {
        let class = type_class(entry);
        let (label, generic, sampleable) = match &class {
            TypeClass::Folder => (folder_label.clone(), false, true),
            TypeClass::NoExtension => (file_label.clone(), true, false),
            TypeClass::GoModule => (arke_core::format::type_label(entry), false, true),
            TypeClass::Extension(ext) => {
                let label = arke_core::format::type_label(entry);
                // No name Windows or the built-in table has for the extension: "File".
                let fallback = t!("type.ext_file", ext = ext.to_uppercase()).into_owned();
                if label == fallback {
                    (file_label.clone(), true, false)
                } else {
                    (label, false, true)
                }
            }
        };
        let group = groups.entry(label).or_insert_with(|| Group {
            classes: BTreeSet::new(),
            count: 0,
            sample: None,
            folder: false,
            generic: true,
        });
        let is_folder = matches!(class, TypeClass::Folder);
        group.classes.insert(class);
        group.count += 1;
        group.folder |= is_folder;
        group.generic &= generic;
        if sampleable && group.sample.is_none() {
            group.sample = Some(entry.clone());
        }
    }
    let mut options: Vec<(u8, String, TypeOption)> = groups
        .into_iter()
        .map(|(label, group)| {
            let rank: u8 = if group.folder {
                0
            } else if group.generic {
                2
            } else {
                1
            };
            let key = label.to_lowercase();
            (
                rank,
                key,
                TypeOption {
                    label,
                    classes: group.classes.into_iter().collect(),
                    count: group.count,
                    sample: group.sample,
                },
            )
        })
        .collect();
    options.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    options.into_iter().map(|(_, _, option)| option).collect()
}

/// The check state of `option` for `picked`.
fn option_state(picked: &BTreeSet<TypeClass>, option: &TypeOption) -> CheckState {
    let count = option
        .classes
        .iter()
        .filter(|class| picked.contains(*class))
        .count();
    if count == 0 {
        CheckState::Unchecked
    } else if count == option.classes.len() {
        CheckState::Checked
    } else {
        CheckState::Mixed
    }
}

/// Checks every class of `option`, or unchecks them all when it is already checked.
fn toggle_pick(picked: &mut BTreeSet<TypeClass>, option: &TypeOption) {
    if option_state(picked, option) == CheckState::Checked {
        for class in &option.classes {
            picked.remove(class);
        }
    } else {
        for class in &option.classes {
            picked.insert(class.clone());
        }
    }
}

/// Whether `entry` passes `picked`: none checked means every entry; otherwise its class must be
/// one of the checked ones.
fn picked_matches(picked: &BTreeSet<TypeClass>, entry: &Entry) -> bool {
    picked.is_empty() || picked.contains(&type_class(entry))
}

/// The Type filter's state: what is checked, whether its popup is open, where its keyboard cursor
/// is, and where its header was drawn last frame (the popup opens under it).
pub(super) struct TypeFilter {
    open: bool,
    picked: BTreeSet<TypeClass>,
    /// Bumped whenever the picks change; part of `FilterKey`.
    revision: u64,
    cursor: usize,
    /// The open popup's keyboard focus.
    focus: FocusHandle,
    /// The Type header's focus, returned to when the popup closes by key.
    pub(super) button_focus: FocusHandle,
    /// Where the Type header was drawn last frame, in window coordinates.
    pub(super) bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The open list's scroll position.
    scroll: ScrollHandle,
}

impl TypeFilter {
    pub(super) fn new(button_focus: FocusHandle, focus: FocusHandle) -> Self {
        Self {
            open: false,
            picked: BTreeSet::new(),
            revision: 0,
            cursor: 0,
            focus,
            button_focus,
            bounds: Rc::default(),
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) const fn is_open(&self) -> bool {
        self.open
    }

    /// Closes the popup without touching the picks or the focus.
    pub(super) fn dismiss(&mut self) {
        self.open = false;
    }

    pub(crate) fn has_picks(&self) -> bool {
        !self.picked.is_empty()
    }

    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }

    /// Forgets the picks and closes the popup (leaving the folder, Clear filters, Esc in the
    /// search box).
    pub(super) fn clear(&mut self) {
        self.open = false;
        if !self.picked.is_empty() {
            self.picked.clear();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Whether `entry` passes the checked boxes: none checked means every entry; otherwise its
    /// class must be one of the checked ones.
    pub(super) fn matches(&self, entry: &Entry) -> bool {
        picked_matches(&self.picked, entry)
    }

    /// The check state of `option`: unchecked, checked, or mixed when extensions of one type name
    /// were split or joined by Windows' names arriving after part of them were picked.
    pub(super) fn option_state(&self, option: &TypeOption) -> CheckState {
        option_state(&self.picked, option)
    }

    /// Checks every class of `option`, or unchecks them all when it is already checked.
    pub(super) fn toggle(&mut self, option: &TypeOption) {
        toggle_pick(&mut self.picked, option);
        self.revision = self.revision.wrapping_add(1);
    }
}

impl Explorer {
    /// The options of the Type column filter for the folder shown now.
    pub(crate) fn type_filter_options(&self) -> Vec<TypeOption> {
        self.model
            .as_ref()
            .map_or_else(Vec::new, |model| type_options(&model.entries))
    }

    /// Some type is checked.
    pub(super) fn has_type_filter(&self) -> bool {
        self.type_filter.has_picks()
    }

    /// The picks' version, for `FilterKey`.
    pub(super) fn type_filter_revision(&self) -> u64 {
        self.type_filter.revision()
    }

    /// Opens the filter under the Type header, putting the keyboard in it on the first checked
    /// option (or the first).
    pub(super) fn open_type_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = self.type_filter_options();
        if !self.type_filter.open {
            self.type_filter.open = true;
            self.type_filter.cursor = options
                .iter()
                .position(|option| self.type_filter.option_state(option) != CheckState::Unchecked)
                .unwrap_or(0)
                .min(options.len().saturating_sub(1));
            if !options.is_empty() {
                self.type_filter.scroll.scroll_to_item(self.type_filter.cursor);
            }
        }
        window.focus(&self.type_filter.focus, cx);
        cx.notify();
    }

    /// Closes the filter. From the keyboard the Type header gets the focus back.
    pub(super) fn close_type_filter(
        &mut self,
        focus_button: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !std::mem::take(&mut self.type_filter.open) {
            return;
        }
        if focus_button {
            window.focus(&self.type_filter.button_focus, cx);
        }
        cx.notify();
    }

    /// Opens or closes the filter from the keyboard or a screen reader (no sorting).
    pub(super) fn toggle_type_filter_by_key(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.type_filter.open {
            self.close_type_filter(true, window, cx);
        } else {
            self.open_type_filter(window, cx);
        }
    }

    /// A click on the Type header: sorts by Type as a click on the header always did, and opens
    /// the popup (or closes it when open). The keyboard opens and closes the popup alone.
    pub(super) fn click_type_header(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !event.is_keyboard()
            && let Some(column) = Col::Type.sort_column()
            && self.sort_offered(column)
        {
            let sort = if event.modifiers().shift {
                self.sort.shift_toggled(column)
            } else {
                self.sort.toggled(column)
            };
            self.set_sort(sort, cx);
        }
        if self.type_filter.open {
            self.close_type_filter(true, window, cx);
        } else {
            self.open_type_filter(window, cx);
        }
    }

    /// Checks or unchecks option `ix`, then filters the list at once.
    pub(super) fn toggle_type_option(&mut self, ix: usize, cx: &mut Context<Self>) {
        let options = self.type_filter_options();
        let Some(option) = options.get(ix) else {
            return;
        };
        self.type_filter.toggle(option);
        self.type_filter.cursor = ix.min(options.len().saturating_sub(1));
        self.ensure_filtered(cx);
        self.resolve_cursor();
        self.scroll_to_top();
        cx.notify();
    }

    fn type_filter_move(&mut self, key: &str, cx: &mut Context<Self>) {
        let options = self.type_filter_options();
        let Some(last) = options.len().checked_sub(1) else {
            return;
        };
        let at = self.type_filter.cursor.min(last);
        let to = match key {
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(last),
            "pageup" => at.saturating_sub(PAGE_ROWS),
            "pagedown" => (at + PAGE_ROWS).min(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.type_filter.cursor = to;
        self.type_filter.scroll.scroll_to_item(to);
        cx.notify();
    }

    fn on_type_filter_up(&mut self, _: &TypeFilterUp, _: &mut Window, cx: &mut Context<Self>) {
        self.type_filter_move("up", cx);
    }

    fn on_type_filter_down(&mut self, _: &TypeFilterDown, _: &mut Window, cx: &mut Context<Self>) {
        self.type_filter_move("down", cx);
    }

    fn on_type_filter_page_up(
        &mut self,
        _: &TypeFilterPageUp,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_filter_move("pageup", cx);
    }

    fn on_type_filter_page_down(
        &mut self,
        _: &TypeFilterPageDown,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.type_filter_move("pagedown", cx);
    }

    fn on_type_filter_home(&mut self, _: &TypeFilterHome, _: &mut Window, cx: &mut Context<Self>) {
        self.type_filter_move("home", cx);
    }

    fn on_type_filter_end(&mut self, _: &TypeFilterEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.type_filter_move("end", cx);
    }

    fn on_type_filter_toggle(
        &mut self,
        _: &TypeFilterToggle,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ix = self.type_filter.cursor;
        self.toggle_type_option(ix, cx);
    }

    fn on_type_filter_close(
        &mut self,
        _: &TypeFilterClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_type_filter(true, window, cx);
    }

    /// The open filter's popup, under the Type header. Drawn in the floating layer so the header's
    /// clip and sideways scroll don't cut it off.
    pub(super) fn render_type_filter(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.type_filter.open
            || self.search.mode
            || self.view_mode != ViewMode::Details
            || self.failed.is_some()
        {
            return None;
        }
        let anchor = self.type_filter.bounds.get()?;
        let options = self.type_filter_options();
        let count = options.len();
        let rows: Vec<AnyElement> = options
            .iter()
            .enumerate()
            .map(|(ix, option)| self.type_filter_row(ix, option, cx))
            .collect();
        let panel = div()
            .id("type-filter-menu")
            .debug_selector(|| "type-filter-menu".to_owned())
            .a11y(Role::Dialog, t!("filter.type_pick"))
            .aria_description(t!("filter.type_pick_desc").into_owned())
            .key_context(CONTEXT)
            .track_focus(&self.type_filter.focus)
            .on_action(cx.listener(Self::on_type_filter_up))
            .on_action(cx.listener(Self::on_type_filter_down))
            .on_action(cx.listener(Self::on_type_filter_page_up))
            .on_action(cx.listener(Self::on_type_filter_page_down))
            .on_action(cx.listener(Self::on_type_filter_home))
            .on_action(cx.listener(Self::on_type_filter_end))
            .on_action(cx.listener(Self::on_type_filter_toggle))
            .on_action(cx.listener(Self::on_type_filter_close))
            .occlude()
            .flex()
            .flex_col()
            .w(theme::scaled_px(366.))
            .border_1()
            .border_color(theme::type_filter_border())
            .bg(theme::type_filter_bg())
            .ui_font()
            .text_size(theme::fs_14())
            .text_color(theme::type_filter_text())
            .child(
                div()
                    .id("type-filter-rows")
                    .a11y_list(|| t!("filter.type_pick").into_owned(), count)
                    .max_h(theme::scaled_px(320.))
                    .overflow_y_scroll()
                    .track_scroll(&self.type_filter.scroll)
                    .children(rows),
            )
            // Presses in the popup belong to its rows, not to the list or the header underneath.
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
            })
            // A press anywhere outside closes it; on the header itself the header's click closes
            // it (closing here would open it again).
            .on_mouse_down_out({
                let bounds = Rc::clone(&self.type_filter.bounds);
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let on_header = bounds
                        .get()
                        .is_some_and(|b| b.contains(&event.position));
                    if !on_header && this.type_filter.open {
                        this.type_filter.open = false;
                        window.focus(&this.list_focus, cx);
                        cx.notify();
                    }
                })
            });
        Some(
            deferred(
                anchored()
                    .position(point(anchor.left(), anchor.bottom()))
                    .snap_to_window_with_margin(theme::s_8())
                    .child(panel),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The Windows-native check box of one Type filter row: `#626262` edge, `#F3F3F3` fill and
    /// `#005FB8` check, independent of the app's accent and theme.
    fn type_filter_check_box(state: CheckState) -> gpui::Stateful<gpui::Div> {
        div()
            .id("type-filter-box")
            .size(theme::icon())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::scaled_px(2.))
            .border_1()
            .border_color(theme::type_filter_check_border())
            .bg(theme::type_filter_check_bg())
            .when(state != CheckState::Unchecked, |d| {
                d.child(match state {
                    CheckState::Checked => svg()
                        .path(Icon::Check.path())
                        .size(theme::icon_sm())
                        .text_color(theme::type_filter_check_mark())
                        .into_any_element(),
                    CheckState::Mixed => div()
                        .w(theme::scaled_px(8.))
                        .h(px(2.))
                        .bg(theme::type_filter_check_mark())
                        .into_any_element(),
                    CheckState::Unchecked => div().into_any_element(),
                })
            })
    }

    fn type_filter_hover(s: gpui::StyleRefinement) -> gpui::StyleRefinement {
        s.bg(theme::type_filter_hover_bg())
            .border_t_1()
            .border_b_1()
            .border_color(theme::type_filter_hover_line())
    }

    fn type_filter_row(
        &self,
        ix: usize,
        option: &TypeOption,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.type_filter.option_state(option);
        let at = ix == self.type_filter.cursor;
        let group = SharedString::from(format!("type-filter-check-{ix}"));
        let label: SharedString = option.label.clone().into();
        let size = theme::icon();
        let icon = if option.classes.contains(&TypeClass::Folder) {
            svg()
                .path(Icon::Folder.path())
                .size(size)
                .text_color(theme::type_filter_folder_blue())
                .into_any_element()
        } else {
            option
                .sample
                .as_ref()
                .map_or_else(|| super::kind_icon(FileKind::Other, size), |sample| entry_icon(sample, size))
        };
        let toggled = match state {
            CheckState::Unchecked => gpui::Toggled::False,
            CheckState::Checked => gpui::Toggled::True,
            CheckState::Mixed => gpui::Toggled::Mixed,
        };
        div()
            .id(("type-filter-row", ix))
            .debug_selector(move || format!("type-filter-row-{ix}"))
            .a11y(Role::CheckBox, label.clone())
            .aria_toggled(toggled)
            .aria_position_in_set(ix)
            .when(at, gpui::StatefulInteractiveElement::aria_active_descendant)
            .group(group.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_8())
            .h(theme::type_filter_row_h())
            .px(theme::s_8())
            .text_color(theme::type_filter_text())
            .when(at, |d| {
                d.bg(theme::type_filter_hover_bg())
                    .border_t_1()
                    .border_b_1()
                    .border_color(theme::type_filter_hover_line())
            })
            .when(!at, |d| {
                d.cursor_pointer().group_hover(group.clone(), Self::type_filter_hover)
            })
            .when(at, |d| d.cursor_pointer())
            .child(
                div()
                    .flex_none()
                    .child(Self::type_filter_check_box(state))
                    .into_any_element(),
            )
            .child(icon)
            .child(div().flex_1().min_w_0().truncate().child(label.clone()))
            .child(
                div()
                    .flex_none()
                    .text_size(theme::fs_12())
                    .text_color(theme::type_filter_text())
                    .child(option.count.to_string()),
            )
            .tooltip(crate::workspace::tooltip(label))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.toggle_type_option(ix, cx);
            }))
            .into_any_element()
    }
}

#[cfg(test)]
impl Explorer {
    /// The Type filter popup is open (tests).
    pub(crate) fn type_filter_open_for_test(&self) -> bool {
        self.type_filter.open
    }

    /// The Type filter's checked options by name (tests).
    pub(crate) fn type_filter_checked_for_test(&self) -> Vec<String> {
        self.type_filter_options()
            .into_iter()
            .filter(|option| self.type_filter.option_state(option) != CheckState::Unchecked)
            .map(|option| option.label)
            .collect()
    }

    /// Types `text` into the search box as the user would (tests; closes the popup as the box
    /// takes the focus).
    pub(crate) fn write_query_for_test(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_query(text.to_owned(), None, false, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arke_core::EntryKind;

    fn file(name: &str) -> Entry {
        Entry::new(name, EntryKind::File, 1, None, 0)
    }

    fn folder(name: &str) -> Entry {
        Entry::new(name, EntryKind::Dir, 0, None, 0)
    }

    #[test]
    fn classes_keep_folders_go_files_and_unknown_extensions_apart() {
        assert_eq!(type_class(&folder("docs")), TypeClass::Folder);
        assert_eq!(type_class(&file("go.mod")), TypeClass::GoModule);
        assert_eq!(type_class(&file("a.MOD")), TypeClass::Extension("mod".into()));
        assert_eq!(type_class(&file("README")), TypeClass::NoExtension);
        assert_eq!(type_class(&file("a.TXT")), TypeClass::Extension("txt".into()));
    }

    #[test]
    fn options_are_the_folders_actual_types_and_none_means_everything() {
        rust_i18n::set_locale("en");
        let entries = [
            folder("docs"),
            file("a.txt"),
            file("b.txt"),
            file("c.jpg"),
            file("README"),
            file("x.qqq"),
        ];
        let options = type_options(&entries);
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels.first(), Some(&"Folders"), "{labels:?}");
        assert_eq!(labels.last(), Some(&"File"), "{labels:?}");
        let txt = options
            .iter()
            .find(|o| o.classes.contains(&TypeClass::Extension("txt".into())))
            .unwrap();
        assert_eq!(txt.count, 2);
        let generic = options.last().unwrap();
        assert_eq!(generic.count, 2, "no extension and unknown extension");
        assert!(generic.classes.contains(&TypeClass::NoExtension));
        assert!(generic.classes.contains(&TypeClass::Extension("qqq".into())));

        let mut picked = BTreeSet::new();
        assert!(
            entries.iter().all(|e| picked_matches(&picked, e)),
            "none checked: all"
        );
        toggle_pick(&mut picked, txt);
        let shown: Vec<&str> = entries
            .iter()
            .filter(|e| picked_matches(&picked, e))
            .map(|e| &*e.name)
            .collect();
        assert_eq!(shown, ["a.txt", "b.txt"]);
        let generic = options.last().unwrap();
        toggle_pick(&mut picked, generic);
        let shown: Vec<&str> = entries
            .iter()
            .filter(|e| picked_matches(&picked, e))
            .map(|e| &*e.name)
            .collect();
        assert_eq!(shown, ["a.txt", "b.txt", "README", "x.qqq"], "checked types are ORed");
        toggle_pick(&mut picked, txt);
        toggle_pick(&mut picked, generic);
        assert!(
            entries.iter().all(|e| picked_matches(&picked, e)),
            "none checked again"
        );
    }

    #[test]
    fn extensions_with_one_type_name_share_a_row_and_toggle_together() {
        let option = TypeOption {
            label: "JPEG Image".into(),
            classes: vec![
                TypeClass::Extension("jpg".into()),
                TypeClass::Extension("jpeg".into()),
            ],
            count: 2,
            sample: None,
        };
        let mut picked = BTreeSet::new();
        toggle_pick(&mut picked, &option);
        assert_eq!(option_state(&picked, &option), CheckState::Checked);
        assert!(picked_matches(&picked, &file("a.jpg")));
        assert!(picked_matches(&picked, &file("b.jpeg")));
        toggle_pick(&mut picked, &option);
        assert_eq!(option_state(&picked, &option), CheckState::Unchecked);
        assert!(picked.is_empty());
    }

    #[test]
    fn a_partly_picked_group_is_mixed_and_checking_it_takes_all() {
        let option = TypeOption {
            label: "JPEG Image".into(),
            classes: vec![
                TypeClass::Extension("jpg".into()),
                TypeClass::Extension("jpeg".into()),
            ],
            count: 2,
            sample: None,
        };
        let mut picked = BTreeSet::from([TypeClass::Extension("jpg".into())]);
        assert_eq!(option_state(&picked, &option), CheckState::Mixed);
        toggle_pick(&mut picked, &option);
        assert_eq!(option_state(&picked, &option), CheckState::Checked);
        assert!(picked.contains(&TypeClass::Extension("jpeg".into())));
    }
}
