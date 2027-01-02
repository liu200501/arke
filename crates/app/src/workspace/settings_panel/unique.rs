// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Settings › Integration › "独有改动": the controls this fork adds on top of upstream Arke.

use std::borrow::Cow;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Focusable as _, MouseButton, Pixels,
    Point, SharedString, Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::*, px, rgb, size,
};

use super::rows::{
    OptionFont, card, choice, choice_with, command_field, read_row, readable, row_over, set,
    sub_row, sub_row_with, switch, text_button, text_column, under_title,
};
use super::{Page, SettingsPanel};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::gray_palette::GrayPaletteStore;
use crate::keynav::KeyStop as _;
use crate::settings::{Settings, SettingsStore};
use crate::text_input::{InputEvent, TextInput};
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

/// "结构性颜色程度": 0 to 100 %, the sidebar tree's guide-line opacity.
pub(super) fn structure_strength(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    let value = p.s.sidebar_structure_strength.min(100);
    let title = t!("settings.unique_structure_strength").into_owned();
    let dragging = Rc::clone(&p.panel.slider_drag);
    let track = crate::slider::slider(
        f32::from(value) / 100.,
        dragging,
        Rc::new(|fraction: f32, _: &mut Window, cx: &mut App| {
            let to = (fraction * 100.).round().clamp(0., 100.) as u8;
            set_structure_strength(to, cx);
        }),
    )
    .w(theme::scaled_px(160.));
    // A tab stop of its own: Left and Right move it by 1, Page Up and Page Down by 10, Home and
    // End to either end, as a Windows slider.
    let slider = div()
        .id("sidebar-structure-strength")
        .debug_selector(|| "sidebar-structure-strength".to_owned())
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
                "right" | "up" => (value + 1).min(100),
                "pagedown" => value.saturating_sub(10),
                "pageup" => (value + 10).min(100),
                "home" => 0,
                "end" => 100,
                _ => return,
            };
            cx.stop_propagation();
            set_structure_strength(to, cx);
        })
        .child(track);
    sub_row_with(
        t!("settings.unique_structure_strength"),
        Some(t!("settings.unique_structure_strength_desc")),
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

/// Sets the sidebar tree's guide-line opacity, only when it changes: the slider reports every
/// move.
fn set_structure_strength(value: u8, cx: &mut App) {
    let value = value.min(100);
    if SettingsStore::global(cx)
        .read(cx)
        .settings
        .sidebar_structure_strength
        != value
    {
        set(cx, move |st| st.sidebar_structure_strength = value);
    }
}

/// Wording of the structure strength for reset rows.
pub(super) fn structure_words(s: &Settings) -> Cow<'static, str> {
    Cow::Owned(format!("{}%", s.sidebar_structure_strength.min(100)))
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

/// F1 folder preview: click selects, highlights and previews, instead of hover preview.
pub(super) fn folder_look_click_select(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row_with(
        t!("settings.unique_folder_look_click_select"),
        Some(t!("settings.unique_folder_look_click_select_desc")),
        switch(
            "unique-folder-look-click-select",
            p.s.folder_look_click_select,
            |st| st.folder_look_click_select = !st.folder_look_click_select,
        ),
    )
}

/// Sidebar folder rows: one click opens and expands a collapsed folder, and collapses an
/// expanded one, instead of click-to-open with double-click to expand or collapse.
pub(super) fn sidebar_click_expand(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::Sidebar,
        t!("settings.unique_sidebar_click_expand"),
        Some(t!("settings.unique_sidebar_click_expand_desc")),
        switch(
            "unique-sidebar-click-expand",
            p.s.sidebar_click_expand,
            |st| st.sidebar_click_expand = !st.sidebar_click_expand,
        ),
    )
}

/// The key button of one of the two opposite video triggers, recorded with the same key capture
/// as the other shortcut rows of this page.
fn video_trigger_key(
    p: &Page<'_>,
    id: &'static str,
    default: &'static str,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let recording = p.panel.unique_key_recording(id);
    let label = if recording {
        t!("shortcuts.press").into_owned()
    } else {
        crate::commands::key_now(id, cx).unwrap_or_else(|| default.to_owned())
    };
    let key_id = SharedString::from(format!("unique-key-{id}"));
    let key = crate::components::Button::new(key_id, label)
        .in_row()
        .key_stop()
        .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
            window.focus(&this.focus, cx);
            this.record_unique_key(id, cx);
        }))
        .into_any_element();
    let reset = p.s.shortcuts.contains_key(id).then(|| {
        let title = t!("settings.unique_video_trigger").into_owned();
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
    div()
        .flex()
        .items_center()
        .gap(theme::s_8())
        .child(key)
        .children(reset)
        .into_any_element()
}

/// One of the two opposite video triggers: "Preview launch" (`open = false`) or "Open method"
/// (`open = true`). One is a double click and the other is the recorded shortcut.
pub(super) fn video_trigger(
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
    open: bool,
) -> AnyElement {
    // `video_double_click_preview == false` (default) means: shortcut previews, double click
    // opens. So the preview row is a shortcut and the open row is a double click, and the two
    // rows always mirror each other.
    let is_shortcut = if open {
        p.s.video_double_click_preview
    } else {
        !p.s.video_double_click_preview
    };
    let (id, default, title) = if open {
        (
            "video_open",
            "enter",
            t!("settings.unique_video_open_trigger"),
        )
    } else {
        (
            "video_preview",
            "space",
            t!("settings.unique_video_trigger"),
        )
    };
    let choice = choice(
        if open {
            "unique-video-open-trigger"
        } else {
            "unique-video-preview-trigger"
        },
        &[
            (false, t!("settings.unique_video_double_click")),
            (true, t!("settings.unique_video_shortcut")),
        ],
        is_shortcut,
        move |st, v| st.video_double_click_preview = if open { v } else { !v },
        p.ui,
    );
    // Keep the recorded key on its own line so the row fits a narrow settings window.
    let control = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::s_4())
        .child(choice)
        .when(is_shortcut, |d| {
            d.child(video_trigger_key(p, id, default, cx))
        })
        .into_any_element();
    sub_row_with(
        title,
        (!open).then(|| t!("settings.unique_video_trigger_desc")),
        control,
    )
}

pub(super) fn video_preview_trigger(
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    video_trigger(p, cx, false)
}

pub(super) fn video_open_trigger(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    video_trigger(p, cx, true)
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

pub(super) fn wheel_nav_modifier_options() -> [(u8, Cow<'static, str>); 4] {
    [
        (0, t!("settings.unique_mod_alt")),
        (1, t!("settings.unique_mod_ctrl")),
        (2, t!("settings.unique_mod_shift")),
        (3, t!("settings.unique_mod_win")),
    ]
}

/// Modifier for Everything-style wheel navigation in the file list.
pub(super) fn wheel_nav_modifier(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    sub_row_with(
        t!("settings.unique_wheel_nav"),
        Some(t!("settings.unique_wheel_nav_desc")),
        choice(
            "unique-wheel-nav",
            &wheel_nav_modifier_options(),
            p.s.wheel_nav_modifier.min(3),
            |st, v| st.wheel_nav_modifier = v,
            p.ui,
        ),
    )
}

/// "滚轮导航灵敏度": 1 to 10 levels; default 5 keeps the original one-notch-per-step feel.
pub(super) fn wheel_nav_sensitivity(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    let value = p.s.wheel_nav_sensitivity.clamp(1, 10);
    let title = t!("settings.unique_wheel_nav_sensitivity").into_owned();
    let dragging = Rc::clone(&p.panel.slider_drag);
    let track = crate::slider::slider(
        f32::from(value - 1) / 9.,
        dragging,
        Rc::new(|fraction: f32, _: &mut Window, cx: &mut App| {
            let to = ((fraction * 9.).round() as i32 + 1).clamp(1, 10) as u8;
            set_wheel_nav_sensitivity(to, cx);
        }),
    )
    .w(theme::scaled_px(160.));
    let slider = div()
        .id("wheel-nav-sensitivity")
        .debug_selector(|| "wheel-nav-sensitivity".to_owned())
        .a11y(gpui::Role::Slider, title)
        .when(crate::a11y::active(), |d| {
            d.aria_value(format!("{value}/10"))
        })
        .key_stop()
        .rounded(theme::r_8())
        .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let to = match event.keystroke.key.as_str() {
                "left" | "down" => value.saturating_sub(1).max(1),
                "right" | "up" => (value + 1).min(10),
                "home" => 1,
                "end" => 10,
                _ => return,
            };
            cx.stop_propagation();
            set_wheel_nav_sensitivity(to, cx);
        })
        .child(track);
    sub_row_with(
        t!("settings.unique_wheel_nav_sensitivity"),
        Some(t!("settings.unique_wheel_nav_sensitivity_desc")),
        div()
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(slider)
            .child(
                div()
                    .w(theme::width_for_text(44.))
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(format!("{value}/10")),
            )
            .into_any_element(),
    )
}

fn set_wheel_nav_sensitivity(value: u8, cx: &mut App) {
    let value = value.clamp(1, 10);
    if SettingsStore::global(cx)
        .read(cx)
        .settings
        .wheel_nav_sensitivity
        != value
    {
        set(cx, move |st| st.wheel_nav_sensitivity = value);
    }
}

/// Wording of the wheel navigation sensitivity for reset rows.
pub(super) fn wheel_sensitivity_words(s: &Settings) -> Cow<'static, str> {
    Cow::Owned(format!("{}/10", s.wheel_nav_sensitivity.clamp(1, 10)))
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

/// Right-click "Properties (R)" uses Windows' dialog instead of Arke's.
pub(super) fn properties_use_windows(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    card(
        Icon::Info,
        t!("settings.unique_properties_use_windows"),
        Some(t!("settings.unique_properties_use_windows_desc")),
        switch("unique-properties-use-windows", p.s.properties_use_windows, |st| {
            st.properties_use_windows = !st.properties_use_windows;
        }),
    )
}

/// Custom icon image path for one Network sub-group's rows ("网络分组图片").
fn net_icon_row(
    title: Cow<'static, str>,
    input: &gpui::Entity<crate::text_input::TextInput>,
    p: &Page<'_>,
    cx: &mut Context<SettingsPanel>,
) -> AnyElement {
    let focused = input.focus_handle(cx).is_focused(p.window);
    sub_row_with(title, Some(t!("settings.unique_net_icon_desc")), command_field((input, focused)))
}

pub(super) fn net_icon_smb(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    net_icon_row(t!("settings.unique_net_icon_smb"), &p.panel.net_icon_smb, p, cx)
}

pub(super) fn net_icon_sftp(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    net_icon_row(t!("settings.unique_net_icon_sftp"), &p.panel.net_icon_sftp, p, cx)
}

pub(super) fn net_icon_ftp(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    net_icon_row(t!("settings.unique_net_icon_ftp"), &p.panel.net_icon_ftp, p, cx)
}

pub(super) fn net_icon_webdav(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    net_icon_row(t!("settings.unique_net_icon_webdav"), &p.panel.net_icon_webdav, p, cx)
}

pub(super) fn net_icon_openlist(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    net_icon_row(t!("settings.unique_net_icon_openlist"), &p.panel.net_icon_openlist, p, cx)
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

/// "列顺序": opens the column order popup, where all details columns can be dragged into the
/// global default order and the current folder can be put back on it.
pub(super) fn column_order(_p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let open = text_button(
        "open-column-order-dialog",
        t!("settings.unique_column_order_open"),
        cx.listener(|panel, _: &gpui::ClickEvent, window, cx| {
            panel.column_order_open = true;
            window.focus(&panel.column_order_focus, cx);
            cx.notify();
        }),
    );
    card(
        Icon::ViewColumns,
        t!("settings.unique_column_order"),
        Some(t!("settings.unique_column_order_desc")),
        open,
    )
}

/// The "虚线 | 实线" segmented control shown beside a border color row.
fn border_style_segments(
    id: &'static str,
    dashed: bool,
    hover: bool,
    store: gpui::Entity<GrayPaletteStore>,
) -> AnyElement {
    let option = |value: bool, suffix: &'static str, label: Cow<'static, str>| {
        let active = dashed == value;
        let store = store.clone();
        let label = label.into_owned();
        let a11y_label = label.clone();
        div()
            .id(SharedString::from(format!("{id}-{suffix}")))
            .debug_selector(move || format!("{id}-{suffix}"))
            .key_stop()
            .a11y(gpui::Role::RadioButton, a11y_label)
            .aria_toggled(crate::a11y::toggled(active))
            .h(theme::h_ctl_sm())
            .px(theme::s_12())
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::fs_12())
            .cursor_pointer()
            .map(|d| crate::components::segment(d, active, theme::text_muted()))
            .on_click(move |_, window, cx| {
                store.update(cx, |store, cx| {
                    if hover {
                        store.set_hover_border_dashed(value, cx);
                    } else {
                        store.set_selected_border_dashed(value, cx);
                    }
                });
                window.refresh();
            })
            .child(label)
    };
    crate::components::Segmented::new()
        .into_div()
        .debug_selector(move || format!("{id}-segments"))
        .child(option(
            true,
            "dashed",
            t!("settings.unique_gray_border_dashed"),
        ))
        .child(option(
            false,
            "solid",
            t!("settings.unique_gray_border_solid"),
        ))
        .into_any_element()
}

/// The purpose name of one gray palette slot ("标准背景", "行文字", ...).
fn gray_slot_name(slot: usize) -> SharedString {
    let name = match slot {
        0 => t!("settings.unique_gray_surface"),
        1 => t!("settings.unique_gray_deep"),
        2 => t!("settings.unique_gray_header_bg"),
        3 => t!("settings.unique_gray_divider"),
        4 => t!("settings.unique_gray_row_odd"),
        5 => t!("settings.unique_gray_row_even"),
        6 => t!("settings.unique_gray_row_hover"),
        7 => t!("settings.unique_gray_row_selected"),
        8 => t!("settings.unique_gray_sidebar_selected"),
        9 => t!("settings.unique_gray_text_primary"),
        10 => t!("settings.unique_gray_text_secondary"),
        11 => t!("settings.unique_gray_text_selected"),
        12 => t!("settings.unique_gray_selected_border"),
        13 => t!("settings.unique_gray_hover_border"),
        14 => t!("settings.unique_gray_column_odd"),
        15 => t!("settings.unique_gray_column_even"),
        _ => t!("settings.unique_gray_surface"),
    };
    SharedString::from(name.into_owned())
}

/// Maps a pointer position inside the saturation/value field to `(saturation, value)`.
fn sv_point(bounds: Bounds<Pixels>, pos: Point<Pixels>) -> (f32, f32) {
    let saturation = ((pos.x - bounds.origin.x) / bounds.size.width).clamp(0., 1.);
    let value = 1. - ((pos.y - bounds.origin.y) / bounds.size.height).clamp(0., 1.);
    (saturation, value)
}

/// The two-dimensional saturation/value color field of the gray palette picker: x is
/// saturation (white to the pure hue), y is brightness (bright at the top, black at the bottom),
/// with a round marker and a drag handle. A real palette area, not a single brightness slider.
fn gray_sv_picker(
    key: &'static str,
    label: SharedString,
    hue: f32,
    saturation: f32,
    value: f32,
    dragging: Rc<std::cell::Cell<bool>>,
    on_pick: Rc<dyn Fn(f32, f32, &mut Window, &mut App)>,
) -> AnyElement {
    let saturation = saturation.clamp(0., 1.);
    let value = value.clamp(0., 1.);
    let pure_hue = crate::gray_palette::hsv_to_rgb(hue, 1., 1.);
    let field = canvas(
        |bounds, _, _| bounds,
        move |_, bounds: Bounds<Pixels>, window, cx| {
            // Left to right: white to the pure hue. Top to bottom: transparent to black. Together
            // they give the standard HSV saturation/value square.
            let hue_axis = linear_gradient(
                90.,
                linear_color_stop(gpui::white(), 0.),
                linear_color_stop(rgb(pure_hue), 1.),
            );
            window.paint_quad(fill(bounds, hue_axis).corner_radii(px(4.)));
            let value_axis = linear_gradient(
                180.,
                linear_color_stop(gpui::transparent_black(), 0.),
                linear_color_stop(gpui::black(), 1.),
            );
            window.paint_quad(fill(bounds, value_axis).corner_radii(px(4.)));

            let x = bounds.origin.x + bounds.size.width * saturation;
            let y = bounds.origin.y + bounds.size.height * (1. - value);
            let disc = |diameter: f32| {
                let radius = diameter / 2.;
                Bounds::new(
                    point(x - px(radius), y - px(radius)),
                    size(px(diameter), px(diameter)),
                )
            };
            window.paint_quad(
                fill(disc(14.), gpui::black().opacity(0.7)).corner_radii(px(7.)),
            );
            window.paint_quad(fill(disc(10.), gpui::white()).corner_radii(px(5.)));
            window.paint_quad(
                fill(disc(6.), rgb(crate::gray_palette::hsv_to_rgb(hue, saturation, value)))
                    .corner_radii(px(3.)),
            );

            let (d, pick) = (Rc::clone(&dragging), Rc::clone(&on_pick));
            window.on_mouse_event(move |e: &gpui::MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || e.button != MouseButton::Left
                    || !bounds.contains(&e.position)
                {
                    return;
                }
                cx.stop_propagation();
                d.set(true);
                let (s, v) = sv_point(bounds, e.position);
                pick(s, v, window, cx);
                window.refresh();
            });
            let (d, pick) = (Rc::clone(&dragging), Rc::clone(&on_pick));
            window.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !d.get() {
                    return;
                }
                if e.pressed_button == Some(MouseButton::Left) {
                    cx.stop_propagation();
                    let (s, v) = sv_point(bounds, e.position);
                    pick(s, v, window, cx);
                } else {
                    d.set(false);
                }
                window.refresh();
            });
            let d = dragging;
            window.on_mouse_event(move |_: &gpui::MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && d.replace(false) {
                    cx.stop_propagation();
                    window.refresh();
                }
            });
        },
    )
    .size_full();
    div()
        .id(SharedString::from(format!("gray-sv-{key}")))
        .debug_selector(move || format!("gray-sv-{key}"))
        .key_stop()
        .a11y(
            gpui::Role::Slider,
            SharedString::from(format!(
                "{label} saturation {} value {}",
                (saturation * 100.).round() as u32,
                (value * 100.).round() as u32
            )),
        )
        .w(theme::scaled_px(180.))
        .h(theme::scaled_px(96.))
        .cursor_pointer()
        .child(field)
        .into_any_element()
}

/// The Everything dark gray palette ("文件列表灰阶配色"): one row per color, a swatch that opens a
/// hue strip and a saturation/value color field under it, a HEX box, and a reset button; the JSON
/// file's buttons are under them all. On the web build the file's JSON is imported/exported as text instead.
pub(super) fn gray_palette(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let store = GrayPaletteStore::global(cx);
    let (
        slots,
        warnings,
        style_names,
        active_style,
        hover_border_dashed,
        selected_border_dashed,
    ) = {
        let guard = store.read(cx);
        let slots: Vec<(Option<u32>, u32)> = (0..theme::GRAY_PALETTE_SLOT_COUNT)
            .map(|slot| (guard.color(slot), guard.palette().effective(slot)))
            .collect();
        let names: Vec<String> = (0..crate::gray_palette::STYLE_COUNT)
            .map(|index| guard.style_name(index).to_owned())
            .collect();
        (
            slots,
            guard.warnings().to_vec(),
            names,
            guard.active_style(),
            guard.hover_border_dashed(),
            guard.selected_border_dashed(),
        )
    };
    let mut body = div().flex().flex_col().gap(theme::s_4());

    let mut style_buttons = Vec::new();
    for index in 0..crate::gray_palette::STYLE_COUNT {
        let custom = style_names.get(index).cloned().unwrap_or_default();
        let label = if custom.trim().is_empty() {
            let n = (index + 1).to_string();
            t!("settings.unique_gray_style_default", n = n.as_str()).into_owned()
        } else {
            custom
        };
        let switch_store = store.clone();
        let button = crate::components::Button::new(
            SharedString::from(format!("gray-style-{index}")),
            label,
        )
        .in_row()
        .key_stop();
        let button = if index == active_style {
            button.variant(crate::components::ButtonVariant::Primary)
        } else {
            button
        };
        let button = button.on_click(cx.listener(
            move |this, _: &gpui::ClickEvent, window, cx| {
                switch_store.update(cx, |store, cx| store.set_active_style(index, cx));
                window.focus(&this.focus, cx);
                window.refresh();
            },
        ));
        style_buttons.push(button.into_any_element());
    }
    let name_input = p.panel.gray_name_input.clone();
    let name_field = crate::components::field(&name_input, p.window, cx)
        .debug_selector(|| "gray-style-name".to_owned())
        .w(theme::width_for_text(160.))
        .h(theme::h_ctl_sm())
        .text_size(theme::fs_12());
    let styles_title = SharedString::from(t!("settings.unique_gray_styles").into_owned());
    let styles_heading = styles_title.clone();
    let styles_bar = read_row(
        div()
            .py(theme::s_6())
            .flex()
            .items_center()
            .gap(theme::s_12()),
        &styles_title,
        None,
        |row| {
            row.child(text_column(styles_heading, None)).child(
                super::rows::row_control(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(theme::s_8())
                        .children(style_buttons)
                        .child(name_field)
                        .into_any_element(),
                ),
            )
        },
    );
    body = body.child(styles_bar);
    for slot in 0..theme::GRAY_PALETTE_SLOT_COUNT {
        let key = theme::GRAY_PALETTE_SLOTS[slot];
        let title = gray_slot_name(slot);
        let (_, effective) = slots[slot];
        let hex = crate::gray_palette::hex_of(effective);
        let open = p.panel.gray_picker == Some(slot);
        let input = p.panel.gray_inputs[slot].clone();

        // The swatch opens/closes the hue and brightness picker under the row.
        let swatch_label = SharedString::from(format!("{} {hex}", title));
        let swatch = div()
            .id(SharedString::from(format!("gray-swatch-{key}")))
            .debug_selector(move || format!("gray-swatch-{key}"))
            .flex_none()
            .flex()
            .items_center()
            .key_stop()
            .a11y(gpui::Role::Button, swatch_label)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                this.gray_picker = if this.gray_picker == Some(slot) {
                    None
                } else {
                    Some(slot)
                };
                cx.notify();
            }))
            .child(
                crate::components::swatch_ring(
                    open,
                    crate::components::swatch_dot(
                        theme::scaled_px(18.),
                        gpui::rgb(effective),
                    )
                    .into_any_element(),
                ),
            );

        let code = crate::components::field(&input, p.window, cx)
            .debug_selector(move || format!("gray-hex-{key}"))
            .w(theme::width_for_text(96.))
            .h(theme::h_ctl_sm())
            .text_size(theme::fs_12());

        let reset_store = store.clone();
        let reset = crate::components::Button::new(
            SharedString::from(format!("gray-reset-{key}")),
            t!("settings.unique_gray_reset").into_owned(),
        )
        .in_row()
        .key_stop()
        .on_click(move |_, window, cx| {
            reset_store.update(cx, |store, cx| store.reset_slot(slot, cx));
            window.refresh();
        })
        .into_any_element();

        let mut controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .min_w_0()
            .gap(theme::s_8())
            .child(swatch)
            .child(code);
        if key == "hover_border" {
            controls = controls.child(border_style_segments(
                "gray-hover-border-style",
                hover_border_dashed,
                true,
                store.clone(),
            ));
        } else if key == "selected_border" {
            controls = controls.child(border_style_segments(
                "gray-selected-border-style",
                selected_border_dashed,
                false,
                store.clone(),
            ));
        }
        let controls = controls.child(reset);
        let row_title = title.clone();
        let row = read_row(
            div()
                .debug_selector(move || format!("gray-row-{key}"))
                .py(theme::s_6())
                .flex()
                .items_center()
                .gap(theme::s_12()),
            &title,
            None,
            |row| {
                row.child(text_column(row_title, None))
                    .child(super::rows::row_control(controls))
            },
        );
        body = body.child(row);

        if open {
            let (h, sat, val) = crate::gray_palette::rgb_to_hsv(effective);
            let hue_store = store.clone();
            let hue = crate::components::hue_strip(
                SharedString::from(format!("gray-hue-cell-{key}")),
                |rgb| gpui::rgb(rgb),
                move |color, window, cx| {
                    let hue = crate::gray_palette::rgb_to_hsv(color).0;
                    // A pure gray has no hue to keep: give the picked hue enough saturation and
                    // brightness to show in the dark list.
                    let sat = if sat < 0.05 { 0.35 } else { sat };
                    let val = val.max(0.18);
                    let rgb = crate::gray_palette::hsv_to_rgb(hue, sat, val);
                    hue_store.update(cx, |store, cx| store.set_color(slot, rgb, cx));
                    window.refresh();
                },
            )
            .w(theme::scaled_px(160.));
            let hue_group = div()
                .id(SharedString::from(format!("gray-hue-{key}")))
                .debug_selector(move || format!("gray-hue-{key}"))
                .key_stop()
                .a11y(gpui::Role::Group, title.clone())
                .child(hue);
            let sv_store = store.clone();
            let dragging = Rc::clone(&p.panel.slider_drag);
            let sv = gray_sv_picker(
                key,
                title.clone(),
                h,
                sat,
                val,
                dragging,
                Rc::new(move |saturation, value, window, cx| {
                    let rgb = crate::gray_palette::hsv_to_rgb(h, saturation, value);
                    sv_store.update(cx, |store, cx| store.set_color(slot, rgb, cx));
                    window.refresh();
                }),
            );
            let picker = div()
                .debug_selector(move || format!("gray-picker-{key}"))
                .flex()
                .items_center()
                .gap(theme::s_12())
                .pl(theme::s_12())
                .pb(theme::s_6())
                .child(hue_group)
                .child(sv);
            body = body.child(picker);
        }
    }

    let reload_store = store.clone();
    let reload = text_button(
        "gray-reload-json",
        t!("settings.unique_gray_reload_json"),
        move |_, window, cx| {
            reload_store.update(cx, |store, cx| store.reload(cx));
            window.refresh();
        },
    );
    let reset_all_store = store.clone();
    let reset_all = text_button(
        "gray-reset-all",
        t!("settings.unique_gray_reset_all"),
        move |_, window, cx| {
            reset_all_store.update(cx, |store, cx| store.reset_all(cx));
            window.refresh();
        },
    );
    let mut footer = div().flex().flex_wrap().items_center().gap(theme::s_8());

    #[cfg(not(target_family = "wasm"))]
    {
        let open_store = store.clone();
        footer = footer.child(text_button(
            "gray-open-json",
            t!("settings.unique_gray_open_json"),
            move |_, window, cx| {
                open_store.update(cx, |store, cx| store.open_file(cx));
                window.refresh();
            },
        ));
        let copy_store = store.clone();
        footer = footer.child(text_button(
            "gray-copy-all-json",
            t!("settings.unique_gray_copy_all_json"),
            move |_, window, cx| {
                let text = copy_store.read(cx).full_json_text();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                window.refresh();
            },
        ));
    }
    footer = footer.child(reload).child(reset_all);

    #[cfg(target_family = "wasm")]
    {
        let input = p.panel.gray_json_input.clone();
        let import_store = store.clone();
        footer = footer.child(text_button(
            "gray-import-json",
            t!("settings.unique_gray_import_json"),
            move |_, window, cx| {
                let text = input.read(cx).committed_text();
                import_store.update(cx, |store, cx| store.import_text(&text, cx));
                window.refresh();
            },
        ));
        let input = p.panel.gray_json_input.clone();
        let export_store = store.clone();
        footer = footer.child(text_button(
            "gray-export-json",
            t!("settings.unique_gray_export_json"),
            move |_, window, cx| {
                let text = export_store.read(cx).json_text();
                let export = text.clone();
                input.update(cx, |input, cx| input.set_text(text, cx));
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(export));
                window.refresh();
            },
        ));
    }

    body = body.child(div().pt(theme::s_8()).child(footer));
    #[cfg(target_family = "wasm")]
    {
        let placeholder = div()
            .pt(theme::s_8())
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(readable(t!("settings.unique_gray_export_json").into_owned()));
        body = body.child(placeholder).child(
            crate::components::field(&p.panel.gray_json_input, p.window, cx)
                .debug_selector(|| "gray-json-text".to_owned())
                .w_full()
                .min_w_0(),
        );
    }
    if !warnings.is_empty() {
        body = body.child(
            div()
                .pt(theme::s_8())
                .text_size(theme::fs_12())
                .text_color(theme::text_muted())
                .child(warnings.join("\n")),
        );
    }

    row_over(
        Icon::Info,
        t!("settings.unique_gray_palette"),
        Some(t!("settings.unique_gray_palette_desc")),
        None,
        body.into_any_element(),
    )
}

impl SettingsPanel {
    /// Hex box of one gray palette slot: a complete six-digit value applies as soon as it is typed
    /// or pasted; Enter and Esc return to the page and show the color actually in use.
    pub(super) fn on_gray_input(
        &mut self,
        slot: usize,
        input: &gpui::Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = input.read(cx).committed_text();
        let trimmed = text.trim();
        let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
        let complete = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
        let candidate = if trimmed.starts_with('#') {
            trimmed.to_owned()
        } else {
            format!("#{digits}")
        };
        if (complete || *event == InputEvent::Confirm)
            && let Some(rgb) = crate::gray_palette::parse_hex(&candidate)
        {
            let store = GrayPaletteStore::global(cx);
            store.update(cx, |store, cx| store.set_color(slot, rgb, cx));
            window.refresh();
        }
        if matches!(*event, InputEvent::Confirm | InputEvent::Cancel) {
            window.focus(&self.focus, cx);
            self.sync_gray_inputs(window, cx);
        }
    }

    /// Style name box: edits rename the active style as you type; Enter and Esc leave the box.
    pub(super) fn on_gray_name_input(
        &mut self,
        input: &gpui::Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            InputEvent::Changed => {
                let text = input.read(cx).committed_text();
                let store = GrayPaletteStore::global(cx);
                let active = store.read(cx).active_style();
                store.update(cx, |store, cx| store.rename_style(active, text, cx));
                window.refresh();
            }
            InputEvent::Confirm | InputEvent::Cancel => {
                window.focus(&self.focus, cx);
                self.sync_gray_inputs(window, cx);
            }
        }
    }

    /// Keeps the gray palette HEX boxes (and the web build's JSON box) in step with the palette
    /// when it changes elsewhere: a swatch, the picker, reload, or reset. A focused box is left
    /// alone while the user is typing in it.
    pub(super) fn sync_gray_inputs(&mut self, window: &Window, cx: &mut Context<Self>) {
        let store = GrayPaletteStore::global(cx);
        let (texts, style_name, style_placeholder) = {
            let guard = store.read(cx);
            let texts: Vec<String> = (0..theme::GRAY_PALETTE_SLOT_COUNT)
                .map(|slot| guard.effective_hex(slot))
                .collect();
            let active = guard.active_style();
            let n = (active + 1).to_string();
            (
                texts,
                guard.style_name(active).to_owned(),
                t!("settings.unique_gray_style_default", n = n.as_str()).into_owned(),
            )
        };
        self.gray_name_input.update(cx, |input, cx| {
            input.set_placeholder(style_placeholder, cx);
        });
        let name_input = self.gray_name_input.clone();
        if !name_input.focus_handle(cx).is_focused(window)
            && name_input.read(cx).text() != style_name
        {
            name_input.update(cx, |input, cx| {
                if input.text() != style_name {
                    input.set_text(style_name, cx);
                }
            });
        }
        for (slot, input) in self.gray_inputs.iter().enumerate() {
            if input.focus_handle(cx).is_focused(window) {
                continue;
            }
            let text = texts[slot].clone();
            if input.read(cx).text() != text {
                input.update(cx, |input, cx| {
                    if input.text() != text {
                        input.set_text(text, cx);
                    }
                });
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let json = store.read(cx).json_text();
            let input = self.gray_json_input.clone();
            if !input.focus_handle(cx).is_focused(window) && input.read(cx).text() != json {
                input.update(cx, |input, cx| {
                    if input.text() != json {
                        input.set_text(json, cx);
                    }
                });
            }
        }
    }
}
