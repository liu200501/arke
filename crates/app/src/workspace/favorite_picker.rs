// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The checkbox window for a favorite group:
//! - "Add" on a group: choose which favorites belong to it;
//! - "Release from groups" in Quick Access: uncheck favorites to take them out of every group.
//!
//! Both list names and types, have a search box at the top right, and sort by name or type with
//! folders always first.

use std::cmp::Ordering;
use std::path::PathBuf;

use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    Subscription, Window, actions, div, prelude::*, px,
};

use crate::components::{
    Button, ButtonSize, ButtonVariant, Checkbox, Dialog, DialogButtons, DialogWidth,
};
use crate::settings::SettingsStore;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

use super::Workspace;
use super::sidebar::favorite_label;

actions!(favorite_picker, [FavoritePickerCancel]);

const CONTEXT: &str = "FavoritePicker";
const TYPE_COLUMN: f32 = 92.;

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "escape",
        FavoritePickerCancel,
        Some(CONTEXT),
    )]);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FavoritePickerScope {
    AddToGroup(String),
    Release,
}

#[derive(Clone)]
pub(crate) struct PickerEntry {
    pub(crate) path: PathBuf,
    pub(crate) label: String,
    pub(crate) file: bool,
    pub(crate) type_text: String,
    pub(crate) checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FavoritePickerEvent {
    Save {
        scope: FavoritePickerScope,
        checked: Vec<(PathBuf, bool)>,
    },
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortKey {
    Name,
    Type,
}

pub(crate) struct FavoritePickerDialog {
    scope: FavoritePickerScope,
    entries: Vec<PickerEntry>,
    search: Entity<TextInput>,
    focus: FocusHandle,
    sort: SortKey,
    descending: bool,
    _input: Subscription,
}

impl EventEmitter<FavoritePickerEvent> for FavoritePickerDialog {}

impl Focusable for FavoritePickerDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn name_key(entry: &PickerEntry) -> String {
    if entry.file {
        entry
            .path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
            .unwrap_or_else(|| entry.label.to_lowercase())
    } else {
        entry.label.to_lowercase()
    }
}

fn full_name_key(entry: &PickerEntry) -> String {
    entry
        .path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| entry.label.to_lowercase())
}

fn extension_key(entry: &PickerEntry) -> String {
    if !entry.file {
        return String::new();
    }
    entry
        .path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

impl FavoritePickerDialog {
    pub(crate) fn new(
        scope: FavoritePickerScope,
        entries: Vec<PickerEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(t!("sidebar.picker_search").into_owned(), cx).key_stop()
        });
        let input = cx.subscribe_in(&search, window, Self::on_input);
        window.focus(&search.focus_handle(cx), cx);
        Self {
            scope,
            entries,
            search,
            focus: cx.focus_handle(),
            sort: SortKey::Name,
            descending: false,
            _input: input,
        }
    }

    fn on_input(
        &mut self,
        _: &Entity<TextInput>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Confirm => self.save(cx),
            InputEvent::Cancel => self.cancel(cx),
            InputEvent::Changed => cx.notify(),
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(FavoritePickerEvent::Closed);
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let checked = self
            .entries
            .iter()
            .map(|entry| (entry.path.clone(), entry.checked))
            .collect();
        cx.emit(FavoritePickerEvent::Save {
            scope: self.scope.clone(),
            checked,
        });
    }

    fn sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        if self.sort == key {
            self.descending = !self.descending;
        } else {
            self.sort = key;
            self.descending = false;
        }
        cx.notify();
    }

    fn compare(&self, a: &PickerEntry, b: &PickerEntry) -> Ordering {
        // Folders always stay first, whichever direction the column sorts in.
        let group = a.file.cmp(&b.file);
        if group != Ordering::Equal {
            return group;
        }
        let ord = match self.sort {
            SortKey::Name => name_key(a)
                .cmp(&name_key(b))
                .then_with(|| full_name_key(a).cmp(&full_name_key(b)))
                .then_with(|| a.path.cmp(&b.path)),
            SortKey::Type => extension_key(a)
                .cmp(&extension_key(b))
                .then_with(|| name_key(a).cmp(&name_key(b)))
                .then_with(|| full_name_key(a).cmp(&full_name_key(b)))
                .then_with(|| a.path.cmp(&b.path)),
        };
        if self.descending {
            ord.reverse()
        } else {
            ord
        }
    }

    fn arrow(&self, key: SortKey) -> &'static str {
        if self.sort == key {
            if self.descending { " ▼" } else { " ▲" }
        } else {
            ""
        }
    }
}

fn type_column_width() -> gpui::Pixels {
    theme::scaled_px(TYPE_COLUMN)
}

impl Workspace {
    pub(crate) fn open_favorite_picker(
        &mut self,
        scope: FavoritePickerScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = {
            let store = SettingsStore::global(cx);
            let store = store.read(cx);
            let settings = &store.settings;
            let places = self.active_view().read(cx).places.clone();
            let tiles = settings.tiles(&places);
            let make = |path: &PathBuf, checked: bool| {
                let file = settings.is_favorite_file(path);
                let label = favorite_label(settings, &places, path);
                let type_text = if file {
                    path.extension()
                        .map(|ext| ext.to_string_lossy().to_ascii_uppercase())
                        .filter(|ext| !ext.is_empty())
                        .unwrap_or_else(|| t!("sidebar.picker_file").into_owned())
                } else {
                    t!("sidebar.picker_folder").into_owned()
                };
                PickerEntry {
                    path: path.clone(),
                    label,
                    file,
                    type_text,
                    checked,
                }
            };
            match &scope {
                FavoritePickerScope::AddToGroup(group) => settings
                    .pinned
                    .iter()
                    .filter(|path| !tiles.iter().any(|tile| tile == *path))
                    .map(|path| make(path, settings.is_in_favorite_group(path, group)))
                    .collect(),
                FavoritePickerScope::Release => settings
                    .grouped_paths()
                    .iter()
                    .map(|path| make(path, true))
                    .collect(),
            }
        };
        let dialog = cx.new(|cx| FavoritePickerDialog::new(scope, entries, window, cx));
        let subscription =
            cx.subscribe_in(&dialog, window, Self::on_favorite_picker_event);
        self.favorite_picker = Some((dialog, subscription));
        cx.notify();
    }

    fn on_favorite_picker_event(
        &mut self,
        _: &Entity<FavoritePickerDialog>,
        event: &FavoritePickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FavoritePickerEvent::Closed => {
                self.favorite_picker = None;
                window.focus(&self.focus_handle(cx), cx);
                cx.notify();
            }
            FavoritePickerEvent::Save { scope, checked } => {
                let scope = scope.clone();
                let checked = checked.clone();
                SettingsStore::global(cx).update(cx, |store, cx| {
                    store.update(
                        |settings| match scope {
                            FavoritePickerScope::AddToGroup(group) => {
                                settings.set_favorite_group_members(&group, &checked);
                            }
                            FavoritePickerScope::Release => {
                                settings.release_favorites_from_groups(&checked);
                            }
                        },
                        cx,
                    );
                });
                self.favorite_picker = None;
                window.focus(&self.focus_handle(cx), cx);
                cx.notify();
            }
        }
    }
}

impl Render for FavoritePickerDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match &self.scope {
            FavoritePickerScope::AddToGroup(group) => {
                t!("sidebar.picker_add_title", group = group.as_str()).into_owned()
            }
            FavoritePickerScope::Release => t!("sidebar.picker_release_title").into_owned(),
        };
        let query = self.search.read(cx).text().trim().to_lowercase();
        let mut rows: Vec<(usize, PickerEntry)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                query.is_empty() || entry.label.to_lowercase().contains(&query)
            })
            .map(|(ix, entry)| (ix, entry.clone()))
            .collect();
        rows.sort_by(|(_, a), (_, b)| self.compare(a, b));
        let this = cx.entity().downgrade();

        let name_head = format!("{}{}", t!("sidebar.picker_name"), self.arrow(SortKey::Name));
        let type_head = format!("{}{}", t!("sidebar.picker_type"), self.arrow(SortKey::Type));
        let header = div()
            .id("fav-picker-header")
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_8())
            .h(theme::h_row_side())
            .px(theme::s_8())
            .border_b_1()
            .border_color(theme::line())
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(div().w(theme::icon()).flex_none())
            .child(
                div()
                    .id("fav-picker-sort-name")
                    .debug_selector(|| "fav-picker-sort-name".to_owned())
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::text()))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.sort_by(SortKey::Name, cx);
                    }))
                    .child(name_head),
            )
            .child(
                div()
                    .id("fav-picker-sort-type")
                    .debug_selector(|| "fav-picker-sort-type".to_owned())
                    .w(type_column_width())
                    .flex_none()
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::text()))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.sort_by(SortKey::Type, cx);
                    }))
                    .child(type_head),
            );

        let list = if rows.is_empty() {
            div()
                .id("fav-picker-empty")
                .h(px(320.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(t!("sidebar.picker_empty").into_owned())
                .into_any_element()
        } else {
            let mut list = div()
                .id("fav-picker-list")
                .debug_selector(|| "fav-picker-list".to_owned())
                .h(px(320.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .py(theme::s_4());
            for (ix, entry) in rows {
                let label = entry.label.clone();
                let type_text = entry.type_text.clone();
                let this = this.clone();
                let row = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .rounded(theme::r_8())
                    .hover(|s| s.bg(theme::wash()))
                    .child(
                        Checkbox::new(("fav-picker-row", ix), label.clone(), entry.checked)
                            .key_stop()
                            .w_full()
                            .h(theme::h_row_side())
                            .px(theme::s_8())
                            .text_size(theme::fs_13())
                            .text_color(theme::text())
                            .on_toggle(move |want, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if let Some(entry) = this.entries.get_mut(ix) {
                                        entry.checked = want;
                                    }
                                    cx.notify();
                                });
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(theme::s_8())
                                    .child(div().flex_1().min_w_0().truncate().child(label))
                                    .child(
                                        div()
                                            .w(type_column_width())
                                            .flex_none()
                                            .truncate()
                                            .text_size(theme::fs_12())
                                            .text_color(theme::text_muted())
                                            .child(type_text),
                                    ),
                            ),
                    );
                list = list.child(row);
            }
            list.into_any_element()
        };

        Dialog::new("fav-picker-dialog", title)
            .width(DialogWidth::Form)
            .key_context(CONTEXT)
            .focus_scope(&self.focus)
            .on_action(cx.listener(|this, _: &FavoritePickerCancel, _, cx| this.cancel(cx)))
            .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.cancel(cx)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .mb(theme::s_6())
                    .child(
                        div()
                            .w(px(220.))
                            .debug_selector(|| "fav-picker-search".to_owned())
                            .child(crate::net_dialog::field(&self.search, window, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .rounded(theme::r_8())
                    .border_1()
                    .border_color(theme::line())
                    .child(header)
                    .child(list),
            )
            .buttons(DialogButtons::new(
                Button::new("fav-picker-cancel", t!("confirm.cancel").into_owned())
                    .variant(ButtonVariant::Quiet)
                    .size(ButtonSize::Regular)
                    .key_stop()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel(cx))),
                Button::new("fav-picker-save", t!("owncmd.save").into_owned())
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Regular)
                    .key_stop()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save(cx))),
            ))
    }
}
