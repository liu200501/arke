// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Settings › Integration › "独有改动": the controls this fork adds on top of upstream Arke.

use std::borrow::Cow;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, Focusable as _, Window, div, prelude::*};
use rust_i18n::t;

use super::rows::{card, choice, command_field, set, sub_row, switch};
use super::{Page, SettingsPanel};
use crate::assets::Icon;
use crate::theme;

/// Placeholder of the video player path box.
pub(super) const VIDEO_PLAYER_PLACEHOLDER: &str = r"D:\tools\mpv\mpv.exe";

/// "交错行颜色 · 对比程度": 0 to 30 %.
pub(super) fn stripe_strength(p: &Page<'_>, _: &mut Context<SettingsPanel>) -> AnyElement {
    let value = p.s.alternating_rows_strength.min(30);
    let dragging = Rc::clone(&p.panel.slider_drag);
    let track = crate::slider::slider(
        f32::from(value) / 30.,
        dragging,
        Rc::new(|fraction: f32, _: &mut Window, cx: &mut App| {
            let to = (fraction * 30.).round().clamp(0., 30.) as u8;
            set(cx, move |st| st.alternating_rows_strength = to);
        }),
    )
    .w(theme::scaled_px(240.));
    sub_row(
        t!("settings.unique_stripe"),
        div()
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(track)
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

/// Video player launched by Space on a video (mpv by default).
pub(super) fn video_player(p: &Page<'_>, cx: &mut Context<SettingsPanel>) -> AnyElement {
    let input = &p.panel.video_input;
    let focused = input.focus_handle(cx).is_focused(p.window);
    card(
        Icon::PlayBadge,
        t!("settings.unique_video_player"),
        Some(t!("settings.unique_video_player_desc")),
        command_field((input, focused)),
    )
}

/// Wording of the stripe strength for reset rows.
pub(super) fn stripe_words(s: &crate::settings::Settings) -> Cow<'static, str> {
    Cow::Owned(format!("{}%", s.alternating_rows_strength.min(30)))
}
