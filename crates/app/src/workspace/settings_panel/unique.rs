// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Settings › Integration › "独有改动": the controls this fork adds on top of upstream Arke.

use std::borrow::Cow;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Focusable as _, SharedString, Window, div, prelude::*,
};
use rust_i18n::t;

use super::rows::{
    OptionFont, card, choice, choice_with, command_field, readable, set, sub_row, sub_row_with,
    switch, text_button, under_title,
};
use super::{Page, SettingsPanel};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::keynav::KeyStop as _;
use crate::settings::{Settings, SettingsStore};
use crate::theme;

/// Placeholder of the video player path box.
pub(super) const VIDEO_PLAYER_PLACEHOLDER: &str = r"D:\tools\mpv\mpv.exe";
/// Placeholder of the archive preview ratio box.
pub(super) const ARCHIVE_RATIO_PLACEHOLDER: &str = "55";
/// Placeholder of the folder preview ratio box.
pub(super) const FOLDER_RATIO_PLACEHOLDER: &str = "55";

/// "交错行颜色 · 对比程度": 0 to 30 %.
pub(super) fn stripe_strength(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    let value = p.s.alternating_rows_strength.min(30);
    let title = t!("settings.unique_stripe").into_owned();
    let dragging = Rc::clone(&p.panel.slider_drag);
    let track = crate::slider::slider(
        f32::from(value) / 30.,
        dragging,
        Rc::new(|fraction: f32, _: &mut Window, cx: &mut App| {
            let to = (fraction * 30.).round().clamp(0., 30.) as u8;
            set_stripe_strength(to, cx);
        }),
    )
    .w(theme::scaled_px(160.));
    // A tab stop of its own: Left and Right move it by 1, Page Up and Page Down by 5, Home and
    // End to either end, as a Windows slider.
    let slider = div()
        .id("alternating-row-contrast")
        .debug_selector(|| "alternating-row-contrast".to_owned())
        .a11y(gpui::Role::Slider, title)
        .when(crate::a11y::active(), |d| {
            d.aria_value(format!("{value}%"))
        })
        .key_stop()
        .rounded(theme::r_8())
        .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let to = match event.keystroke.key.as_str() {
                "left" | "down" => value.saturating_sub(1),
                "right" | "up" => (value + 1).min(30),
                "pagedown" => value.saturating_sub(5),
                "pageup" => (value + 5).min(30),
                "home" => 0,
                "end" => 30,
                _ => return,
            };
            cx.stop_propagation();
            set_stripe_strength(to, cx);
        })
        .child(track);
    sub_row(
        t!("settings.unique_stripe"),
        div()
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(slider)
            .child(
                div()
                    .w(theme::width_for_text(36.))
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(format!("{value}%")),
            )
            .into_any_element(),
    )
}

/// Sets the zebra stripe contrast, only when it changes: the slider reports every move.
fn set_stripe_strength(value: u8, cx: &mut App) {
    if SettingsStore::global(cx)
        .read(cx)
        .settings
        .alternating_rows_strength
        != value
    {
        set(cx, move |st| st.alternating_rows_strength = value);
    }
}

/// Hovering an item shows it in the side preview pane.
pub(super) fn hover_preview(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::EyeOff,
        t!("settings.unique_hover_preview"),
        Some(t!("settings.unique_hover_preview_desc")),
        switch("unique-hover-preview", p.s.hover_preview, |st| {
            st.hover_preview = !st.hover_preview;
        }),
    )
}

/// Folder contents in the preview pane: direct opening and the old enter-and-select.
pub(super) fn folder_preview(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::Folder,
        t!("settings.unique_folder_preview"),
        Some(t!("settings.unique_folder_preview_desc")),
        switch("unique-folder-preview", p.s.folder_preview_enabled, |st| {
            st.folder_preview_enabled = !st.folder_preview_enabled;
        }),
    )
}

pub(super) fn open_mode_options() -> [(bool, Cow<'static, str>); 2] {
    [
        (false, t!("settings.unique_open_double")),
        (true, t!("settings.unique_open_single")),
    ]
}

pub(super) fn folder_open_mode(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_folder_open_mode"),
        choice(
            "unique-folder-open-mode",
            &open_mode_options(),
            p.s.folder_preview_single_click,
            |st, v| st.folder_preview_single_click = v,
            p.ui,
        ),
    )
}

pub(super) fn original_modifier_options() -> [(u8, Cow<'static, str>); 3] {
    [
        (0, t!("settings.unique_mod_ctrl")),
        (1, t!("settings.unique_mod_alt")),
        (2, t!("settings.unique_mod_shift")),
    ]
}

pub(super) fn folder_original_modifier(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_folder_original"),
        choice(
            "unique-folder-original",
            &original_modifier_options(),
            p.s.folder_preview_original_modifier.min(2),
            |st, v| st.folder_preview_original_modifier = v,
            p.ui,
        ),
    )
}

/// The heading card of the "Video preview" group; the rows below belong to it.
pub(super) fn video_section(_: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::PlayBadge,
        t!("settings.unique_video_section"),
        None,
        div().into_any_element(),
    )
}

/// Video player launched by Space on a video (mpv by default).
pub(super) fn video_player(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let input = &p.panel.video_input;
    let focused = input.focus_handle(cx).is_focused(p.window);
    sub_row_with(
        t!("settings.unique_video_player"),
        Some(t!("settings.unique_video_player_desc")),
        command_field((input, focused)),
    )
}

/// The dedicated mpv adaptation for Space preview videos.
pub(super) fn video_mpv_adapt(
    p: &Page<'_>,
    _: &mut Context<SettingsPanel>,
) -> AnyElement {
    sub_row_with(
        t!("settings.unique_video_mpv_adapt"),
        Some(t!("settings.unique_video_mpv_adapt_desc")),
        switch("unique-video-mpv-adapt", p.s.video_mpv_adapt, |st| {
            st.video_mpv_adapt = !st.video_mpv_adapt;
        }),
    )
}

/// Player for the video shown in the right preview pane (empty: built-in minimal player).
pub(super) fn video_pane_player(
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let input = &p.panel.pane_video_input;
    let focused = input.focus_handle(cx).is_focused(p.window);
    sub_row_with(
        t!("settings.unique_video_pane_player"),
        Some(t!("settings.unique_video_pane_player_desc")),
        command_field((input, focused)),
    )
}

/// Right preview pane video: start playing when it opens.
pub(super) fn video_autoplay(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_video_autoplay"),
        switch("unique-video-autoplay", p.s.video_autoplay, |st| {
            st.video_autoplay = !st.video_autoplay;
        }),
    )
}

/// Right preview pane video: wheel up rewinds, wheel down goes forward.
pub(super) fn video_wheel_seek(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_video_wheel_seek"),
        switch("unique-video-wheel-seek", p.s.video_wheel_seek, |st| {
            st.video_wheel_seek = !st.video_wheel_seek;
        }),
    )
}

/// Right preview pane video: Ctrl + wheel adjusts the volume.
pub(super) fn video_ctrl_wheel_volume(
    p: &Page<'_>,
    _: &mut Context<SettingsPanel>,
) -> AnyElement {
    sub_row(
        t!("settings.unique_video_ctrl_wheel_volume"),
        switch(
            "unique-video-ctrl-wheel-volume",
            p.s.video_ctrl_wheel_volume,
            |st| {
                st.video_ctrl_wheel_volume = !st.video_ctrl_wheel_volume;
            },
        ),
    )
}

/// Space pauses or resumes the video under the pointer instead of opening preview.
pub(super) fn video_space_pause(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row_with(
        t!("settings.unique_video_space_pause"),
        Some(t!("settings.unique_video_space_pause_desc")),
        switch("unique-video-space-pause", p.s.video_space_pause, |st| {
            st.video_space_pause = !st.video_space_pause;
        }),
    )
}

/// The note under the video switches: which way the wheel seeks.
pub(super) fn video_note(_: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    div()
        .pl(under_title())
        .pr(theme::s_16())
        .pb(theme::s_12())
        .text_size(theme::fs_12())
        .text_color(theme::text_muted())
        .child(readable(t!("settings.unique_video_wheel_note").into_owned()))
        .into_any_element()
}

/// Words for the pane player row: "Built-in minimal player" while empty, else the command line.
pub(super) fn pane_player_words(line: &str) -> Cow<'static, str> {
    let line = line.trim();
    if line.is_empty() {
        t!("settings.unique_video_pane_builtin")
    } else {
        Cow::Owned(line.to_owned())
    }
}

/// Wording of the stripe strength for reset rows.
pub(super) fn stripe_words(s: &crate::settings::Settings) -> Cow<'static, str> {
    Cow::Owned(format!("{}%", s.alternating_rows_strength.min(30)))
}

/// The heading card of the "Archive preview" group; the rows below belong to it.
pub(super) fn archive_section(_: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::Zip,
        t!("settings.unique_archive_section"),
        None,
        div().into_any_element(),
    )
}

/// Archive Quick Look: the split hover preview on the right.
pub(super) fn archive_hover(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row_with(
        t!("settings.unique_archive_hover"),
        Some(t!("settings.unique_archive_hover_desc")),
        switch("unique-archive-hover", p.s.archive_hover_preview, |st| {
            st.archive_hover_preview = !st.archive_hover_preview;
        }),
    )
}

pub(super) fn archive_ratio(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let input = &p.panel.archive_ratio_input;
    let focused = input.focus_handle(cx).is_focused(p.window);
    sub_row_with(
        t!("settings.unique_archive_ratio"),
        Some(t!("settings.unique_archive_ratio_desc")),
        div()
            .flex()
            .items_center()
            .gap(theme::s_4())
            .child(command_field((input, focused)))
            .child(
                div()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child("%"),
            )
            .into_any_element(),
    )
}

/// The note under the archive switches: videos inside an archive support the same controls.
pub(super) fn archive_note(_: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    div()
        .pl(under_title())
        .pr(theme::s_16())
        .pb(theme::s_12())
        .text_size(theme::fs_12())
        .text_color(theme::text_muted())
        .child(readable(t!("settings.unique_archive_note").into_owned()))
        .into_any_element()
}

pub(super) fn folder_ratio(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let input = &p.panel.folder_ratio_input;
    let focused = input.focus_handle(cx).is_focused(p.window);
    sub_row_with(
        t!("settings.unique_folder_ratio"),
        Some(t!("settings.unique_folder_ratio_desc")),
        div()
            .flex()
            .items_center()
            .gap(theme::s_4())
            .child(command_field((input, focused)))
            .child(
                div()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child("%"),
            )
            .into_any_element(),
    )
}

/// Wording of the folder preview ratio for reset rows.
pub(super) fn folder_ratio_words(s: &Settings) -> Cow<'static, str> {
    Cow::Owned(format!(
        "{}%",
        crate::settings::folder_preview_share(&s.folder_preview_ratio)
    ))
}

/// The starred Favorites list at the top of the sidebar, and the original Favorites section now
/// shown as Quick Access below it.
pub(super) fn starred_favorites(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::Star,
        t!("settings.unique_starred"),
        Some(t!("settings.unique_starred_desc")),
        switch(
            "unique-starred-favorites",
            p.s.starred_favorites_on,
            |st| {
                st.starred_favorites_on = !st.starred_favorites_on;
            },
        ),
    )
}

/// How many items are starred in the list at the top of the sidebar.
pub(super) fn starred_count(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_starred_count"),
        div()
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(
                t!(
                    "settings.unique_starred_count_value",
                    count = p.s.starred_favorites.len()
                )
                .into_owned(),
            )
            .into_any_element(),
    )
}

/// A shortcut row: the key the command has now, click it and press a new key (Esc cancels), and
/// a reset button once the command's keys differ from their defaults.
fn shortcut_row(
    p: &Page<'_>,
    id: &'static str,
    title: Cow<'static, str>,
    desc: Cow<'static, str>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let recording = p.panel.unique_key_recording(id);
    let label = if recording {
        t!("shortcuts.press").into_owned()
    } else {
        crate::commands::key_now(id, cx).unwrap_or_else(|| t!("shortcuts.none").into_owned())
    };
    let key_id = SharedString::from(format!("unique-key-{id}"));
    let key = crate::components::Button::new(key_id, label)
        .in_row()
        .key_stop()
        .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
            // Back to the page: the keys pressed while recording are caught by the page's own
            // recording subscription, as on the Keyboard shortcuts page.
            window.focus(&this.focus, cx);
            this.record_unique_key(id, cx);
        }))
        .into_any_element();
    let reset = p.s.shortcuts.contains_key(id).then(|| {
        let label = t!("settings.reset_row", name = title.clone()).into_owned();
        let reset_id = SharedString::from(format!("unique-reset-key-{id}"));
        crate::components::IconButton::new(reset_id, Icon::Restore, label.clone())
            .size(crate::components::IconButtonSize::Small)
            .key_stop()
            .tooltip(crate::workspace::tooltip(label))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                this.reset_unique_key(id, cx);
            }))
            .into_div()
            .into_any_element()
    });
    card(
        Icon::Bolt,
        title,
        Some(desc),
        div()
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(key)
            .children(reset)
            .into_any_element(),
    )
}

pub(super) fn shortcut_open_folder(
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    shortcut_row(
        p,
        "quick_look",
        t!("settings.unique_open_folder_key"),
        t!("settings.unique_open_folder_key_desc"),
        cx,
    )
}

pub(super) fn shortcut_folder_preview(
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    shortcut_row(
        p,
        "folder_preview",
        t!("settings.unique_folder_preview_key"),
        t!("settings.unique_folder_preview_key_desc"),
        cx,
    )
}

/// A font dropdown: the global font or one component's (`global`: the default entry; else "follow
/// the global font").
fn font_pick(
    p: &Page<'_>,
    id: &'static str,
    current: &str,
    global: bool,
    apply: impl Fn(&mut Settings, String) + Clone + 'static,
) -> AnyElement {
    let current = current.trim();
    let mut options: Vec<(usize, Cow<'static, str>)> = vec![(
        0,
        if global {
            t!("settings.font_default")
        } else {
            t!("settings.font_follow_global")
        },
    )];
    options.extend(
        p.panel
            .fonts
            .iter()
            .enumerate()
            .map(|(ix, name)| (ix + 1, Cow::Owned(name.to_string()))),
    );
    let mut selected = p
        .panel
        .fonts
        .iter()
        .position(|name| name.as_ref() == current)
        .map_or(0, |ix| ix + 1);
    if selected == 0 && !current.is_empty() {
        selected = options.len();
        options.push((selected, Cow::Owned(current.to_owned())));
    }
    // Each option is drawn in its own font; "Default" and "Follow global font" in the global one.
    let global_font = if p.s.font.trim().is_empty() {
        theme::default_ui_font()
    } else {
        SharedString::from(p.s.font.trim().to_owned())
    };
    // What picking each option stores: empty for the default / follow-global entry, else its
    // font name (including a configured font the installed list doesn't have).
    let choices: Rc<Vec<String>> = Rc::new(
        options
            .iter()
            .enumerate()
            .map(|(ix, (_, label))| {
                if ix == 0 {
                    String::new()
                } else {
                    label.to_string()
                }
            })
            .collect(),
    );
    let names: Rc<Vec<SharedString>> = Rc::new(
        choices
            .iter()
            .map(|name| {
                if name.is_empty() {
                    global_font.clone()
                } else {
                    SharedString::from(name.clone())
                }
            })
            .collect(),
    );
    let font_of: OptionFont = {
        let names = Rc::clone(&names);
        Rc::new(move |ix: usize| names.get(ix).cloned())
    };
    choice_with(
        id,
        &options,
        selected,
        move |ix: usize, cx| {
            let choices = Rc::clone(&choices);
            let apply = apply.clone();
            set(cx, move |st| {
                let name = choices.get(ix).cloned().unwrap_or_default();
                apply(st, name);
            });
        },
        Some(font_of),
        p.ui,
    )
}

/// The "Font" card's heading: the six font choices below it belong to this card.
pub(super) fn font_section(_: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::Font,
        t!("settings.font"),
        None,
        div().into_any_element(),
    )
}

pub(super) fn font_global(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_font_global"),
        font_pick(p, "unique-font-global", &p.s.font, true, |st, name| {
            st.font = name;
            st.font_weight = Settings::default().font_weight;
        }),
    )
}

pub(super) fn font_list(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_font_list"),
        font_pick(p, "unique-font-list", &p.s.font_list, false, |st, name| {
            st.font_list = name;
        }),
    )
}

pub(super) fn font_sidebar(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_font_sidebar"),
        font_pick(
            p,
            "unique-font-sidebar",
            &p.s.font_sidebar,
            false,
            |st, name| {
                st.font_sidebar = name;
            },
        ),
    )
}

pub(super) fn font_preview(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_font_preview"),
        font_pick(
            p,
            "unique-font-preview",
            &p.s.font_preview,
            false,
            |st, name| {
                st.font_preview = name;
            },
        ),
    )
}

pub(super) fn font_tabs(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_font_tabs"),
        font_pick(p, "unique-font-tabs", &p.s.font_tabs, false, |st, name| {
            st.font_tabs = name;
        }),
    )
}

pub(super) fn font_dialog(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row(
        t!("settings.unique_font_dialog"),
        font_pick(
            p,
            "unique-font-dialog",
            &p.s.font_dialog,
            false,
            |st, name| {
                st.font_dialog = name;
            },
        ),
    )
}

/// The sample under the font choices: the global font's text first, then each component's own
/// name in the font it actually uses (following the global when it has none).
pub(super) fn font_preview_sample(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    let global = if p.s.font.trim().is_empty() {
        theme::default_ui_font()
    } else {
        SharedString::from(p.s.font.trim().to_owned())
    };
    let font_of = |name: &str| {
        let name = name.trim();
        if name.is_empty() {
            global.clone()
        } else {
            SharedString::from(name.to_owned())
        }
    };
    let label = |font: SharedString, text: Cow<'static, str>| {
        div()
            .font_family(font)
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(readable(text.into_owned()))
    };
    let sample = div()
        .debug_selector(|| "unique-font-preview".to_owned())
        .px(theme::s_12())
        .py(theme::s_8())
        .rounded(theme::r_8())
        .border_1()
        .border_color(theme::line())
        .bg(theme::paper())
        .flex()
        .flex_col()
        .gap(theme::s_4())
        .child(
            div()
                .font_family(global.clone())
                .text_size(theme::fs_13())
                .text_color(theme::text())
                .child(readable(t!("settings.font_sample").into_owned())),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(theme::s_8())
                .gap_y(theme::s_4())
                .child(label(
                    font_of(&p.s.font_list),
                    t!("settings.unique_font_list"),
                ))
                .child(label(
                    font_of(&p.s.font_sidebar),
                    t!("settings.unique_font_sidebar"),
                ))
                .child(label(
                    font_of(&p.s.font_preview),
                    t!("settings.unique_font_preview"),
                ))
                .child(label(font_of(&p.s.font_tabs), t!("settings.unique_font_tabs")))
                .child(label(
                    font_of(&p.s.font_dialog),
                    t!("settings.unique_font_dialog"),
                )),
        );
    div()
        .pl(under_title())
        .pr(theme::s_16())
        .pb(theme::s_12())
        .child(sample)
        .into_any_element()
}

/// Words for a component font row: "Follow global" or the font's name.
pub(super) fn font_words(value: &str) -> Cow<'static, str> {
    if value.trim().is_empty() {
        t!("settings.font_follow_global")
    } else {
        Cow::Owned(value.trim().to_owned())
    }
}

/// "列顺序": the Details columns are reordered by dragging the main window's headers; a folder
/// that changed its order keeps its own, and this button puts the current folder back on the
/// app-wide default.
pub(super) fn column_order(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let workspace = p.panel.workspace.clone();
    let panel = cx.entity().downgrade();
    let reset = text_button(
        "reset-current-column-order",
        t!("settings.unique_column_order_reset"),
        move |_: &gpui::ClickEvent, _, cx: &mut App| {
            let Some(workspace) = workspace.upgrade() else {
                return;
            };
            let changed = workspace.update(cx, |workspace, cx| {
                workspace.reset_current_folder_column_order(cx)
            });
            if changed && let Some(panel) = panel.upgrade() {
                let _ = panel.update(cx, |_, cx| cx.notify());
            }
        },
    );
    card(
        Icon::ViewColumns,
        t!("settings.unique_column_order"),
        Some(t!("settings.unique_column_order_desc")),
        reset,
    )
}

/// Whether the folder under the Settings page has a column order of its own, different from the
/// app-wide one.
fn custom_column_order(p: &Page<'_>, cx: &App) -> bool {
    if !p.s.remember_folder_views {
        return false;
    }
    let Some(workspace) = p.panel.workspace.upgrade() else {
        return false;
    };
    let Some(path) = workspace.read(cx).current_folder_path(cx) else {
        return false;
    };
    let Some(store) = crate::folder_views::FolderViewStore::get(cx) else {
        return false;
    };
    let global = crate::prefs::parse_order(&p.s.column_order);
    store
        .columns_for(&path)
        .is_some_and(|columns| columns.order() != global)
}

/// The folder under the Settings page: using its own column order or following the app-wide one.
pub(super) fn column_order_status(
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let custom = custom_column_order(p, cx);
    let words = if custom {
        t!("settings.unique_column_order_custom")
    } else {
        t!("settings.unique_column_order_global")
    };
    sub_row(
        t!("settings.unique_column_order_current"),
        div()
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(readable(words.into_owned()))
            .into_any_element(),
    )
}
