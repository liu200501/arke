// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The dark file-list gray palette: `%APPDATA%\Arke\gray_palette.json`.
//!
//! The file is `{"version":2,"active":0,"styles":[{"name":"","colors":{...}}, ...]}` with three
//! style slots, where a color is `#RRGGBB`. A missing key falls back to the theme's own derivation;
//! an invalid value or unknown key is ignored with a warning and the file is kept aside by
//! `json_store` before anything ever writes over it. Version 1 (`{"version":1,"colors":{...}}`) is
//! read and migrated into style 1. The file is read and written on the background threads
//! `json_store` runs, so the window never waits for `%APPDATA%`. On the web build the same JSON
//! lives in `localStorage` instead.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Global};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::json_store::{self, JsonFile, JsonStore, Parsed};
use crate::theme::{self, GRAY_PALETTE_SLOT_COUNT};

/// Version written to the file and understood when reading it.
pub(crate) const VERSION: u64 = 2;
/// How many complete style presets the palette keeps.
pub(crate) const STYLE_COUNT: usize = 3;
/// Longest custom style name kept, in characters.
pub(crate) const STYLE_NAME_LIMIT: usize = 24;
/// How long a burst of edits waits before becoming one write.
const SAVE_DELAY: Duration = Duration::from_millis(400);

/// The explicit overrides (`0xRRGGBB`) by slot; `None` uses the theme's fallback.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Palette {
    colors: [Option<u32>; GRAY_PALETTE_SLOT_COUNT],
    pub(crate) hover_border_dashed: bool,
    pub(crate) selected_border_dashed: bool,
}

impl Palette {
    pub(crate) fn color(&self, slot: usize) -> Option<u32> {
        self.colors.get(slot).copied().flatten()
    }

    /// The color drawn for `slot`: the explicit one, or today's derivation. The selected-column
    /// stripes follow the regular row stripes until they are given a color of their own.
    pub(crate) fn effective(&self, slot: usize) -> u32 {
        self.color(slot).unwrap_or_else(|| match slot {
            14 => self.effective(4),
            15 => self.effective(5),
            _ => theme::gray_palette_default_hex(slot),
        })
    }

    fn stored(&self, name: &str) -> StoredStyle {
        let mut colors = BTreeMap::new();
        for (slot, color) in self.colors.iter().enumerate() {
            if let Some(rgb) = color {
                colors.insert(
                    theme::GRAY_PALETTE_SLOTS[slot].to_owned(),
                    hex_of(*rgb),
                );
            }
        }
        StoredStyle {
            name: name.to_owned(),
            colors,
            hover_border_dashed: self.hover_border_dashed,
            selected_border_dashed: self.selected_border_dashed,
        }
    }

    /// Like [`Self::stored`], but spells out every slot's effective color (including defaults).
    fn stored_all(&self, name: &str) -> StoredStyle {
        let colors = theme::GRAY_PALETTE_SLOTS
            .iter()
            .enumerate()
            .map(|(slot, key)| ((*key).to_owned(), hex_of(self.effective(slot))))
            .collect();
        StoredStyle {
            name: name.to_owned(),
            colors,
            hover_border_dashed: self.hover_border_dashed,
            selected_border_dashed: self.selected_border_dashed,
        }
    }
}

/// One saved style preset: its optional custom name and its colors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Style {
    pub(crate) name: String,
    pub(crate) palette: Palette,
}

/// Three complete style presets and which one is active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Styles {
    styles: [Style; STYLE_COUNT],
    active: usize,
}

impl Default for Styles {
    fn default() -> Self {
        Self {
            styles: std::array::from_fn(|_| Style::default()),
            active: 0,
        }
    }
}

impl Styles {
    pub(crate) fn active(&self) -> usize {
        self.active
    }

    pub(crate) fn active_palette(&self) -> &Palette {
        &self.styles[self.active].palette
    }

    pub(crate) fn active_palette_mut(&mut self) -> &mut Palette {
        &mut self.styles[self.active].palette
    }

    pub(crate) fn active_colors(&self) -> [Option<u32>; GRAY_PALETTE_SLOT_COUNT] {
        self.styles[self.active].palette.colors
    }

    pub(crate) fn style(&self, index: usize) -> Option<&Style> {
        self.styles.get(index)
    }

    pub(crate) fn name(&self, index: usize) -> &str {
        self.styles.get(index).map_or("", |style| style.name.as_str())
    }

    pub(crate) fn set_active(&mut self, index: usize) -> bool {
        if index >= STYLE_COUNT || self.active == index {
            return false;
        }
        self.active = index;
        true
    }

    pub(crate) fn rename(&mut self, index: usize, name: String) -> bool {
        let Some(style) = self.styles.get_mut(index) else {
            return false;
        };
        let name: String = name
            .trim()
            .chars()
            .take(STYLE_NAME_LIMIT)
            .collect();
        if style.name == name {
            return false;
        }
        style.name = name;
        true
    }

    fn stored(&self) -> Stored {
        Stored {
            version: VERSION,
            active: self.active,
            styles: self
                .styles
                .iter()
                .map(|style| style.palette.stored(&style.name))
                .collect(),
        }
    }

    fn stored_all(&self) -> Stored {
        Stored {
            version: VERSION,
            active: self.active,
            styles: self
                .styles
                .iter()
                .map(|style| style.palette.stored_all(&style.name))
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct StoredStyle {
    name: String,
    colors: BTreeMap<String, String>,
    hover_border_dashed: bool,
    selected_border_dashed: bool,
}

#[derive(Serialize)]
pub(crate) struct Stored {
    version: u64,
    active: usize,
    styles: Vec<StoredStyle>,
}

/// What a read or import of the file made out of it, with warnings for what was ignored.
#[derive(Clone, Debug, Default)]
pub(crate) struct Load {
    pub(crate) styles: Styles,
    pub(crate) warnings: Vec<String>,
}

/// Parses one `#RRGGBB` code (any case) into `0xRRGGBB`.
pub(crate) fn parse_hex(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 7
        || bytes[0] != b'#'
        || !bytes[1..].iter().all(u8::is_ascii_hexdigit)
    {
        return None;
    }
    u32::from_str_radix(&trimmed[1..], 16).ok()
}

/// Formats `0xRRGGBB` as the canonical uppercase `#RRGGBB`.
pub(crate) fn hex_of(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0x00ff_ffff)
}

/// RGB (`0xRRGGBB`) to hue (0..360), saturation (0..1) and value (0..1).
pub(crate) fn rgb_to_hsv(rgb: u32) -> (f32, f32, f32) {
    let r = ((rgb >> 16) & 0xff) as f32 / 255.;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.;
    let b = (rgb & 0xff) as f32 / 255.;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= f32::EPSILON {
        0.
    } else if (max - r).abs() <= f32::EPSILON {
        60. * (((g - b) / delta) % 6.)
    } else if (max - g).abs() <= f32::EPSILON {
        60. * (((b - r) / delta) + 2.)
    } else {
        60. * (((r - g) / delta) + 4.)
    };
    let hue = if hue < 0. { hue + 360. } else { hue };
    let saturation = if max <= f32::EPSILON { 0. } else { delta / max };
    (hue, saturation, max)
}

/// Hue (0..360), saturation (0..1) and value (0..1) to RGB (`0xRRGGBB`).
pub(crate) fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> u32 {
    let h = hue.rem_euclid(360.);
    let s = saturation.clamp(0., 1.);
    let v = value.clamp(0., 1.);
    let c = v * s;
    let x = c * (1. - (((h / 60.) % 2.) - 1.).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.) as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let channel = |v: f32| ((v + m).clamp(0., 1.) * 255.).round() as u32;
    (channel(r) << 16) | (channel(g) << 8) | channel(b)
}

fn parse_colors(
    colors: Map<String, Value>,
    palette: &mut Palette,
    warnings: &mut Vec<String>,
    whole: &mut bool,
) {
    for (key, value) in colors {
        let Some(slot) = theme::gray_palette_slot(&key) else {
            warnings.push(format!("gray palette: ignoring unknown color key {key}"));
            *whole = false;
            continue;
        };
        match value.as_str().and_then(parse_hex) {
            Some(rgb) => palette.colors[slot] = Some(rgb),
            None => {
                warnings.push(format!(
                    "gray palette: ignoring invalid color {value} for {key} (expected #RRGGBB)"
                ));
                *whole = false;
            }
        }
    }
}

fn parse_legacy_colors(
    colors: Option<Value>,
    styles: &mut Styles,
    warnings: &mut Vec<String>,
    whole: &mut bool,
) {
    match colors {
        None => {}
        Some(Value::Object(colors)) => {
            parse_colors(colors, &mut styles.styles[0].palette, warnings, whole);
        }
        Some(other) => {
            warnings.push(format!(
                "gray palette: ignoring colors ({other}); expected an object"
            ));
            *whole = false;
        }
    }
}

fn parse_style(
    value: Value,
    index: usize,
    styles: &mut Styles,
    warnings: &mut Vec<String>,
    whole: &mut bool,
) {
    let Value::Object(mut style) = value else {
        warnings.push(format!(
            "gray palette: ignoring style {} ({value}); expected an object",
            index + 1
        ));
        *whole = false;
        return;
    };
    match style.remove("name") {
        None | Some(Value::Null) => {}
        Some(Value::String(name)) => {
            styles.rename(index, name);
        }
        Some(other) => {
            warnings.push(format!(
                "gray palette: ignoring style {} name ({other}); expected a string",
                index + 1
            ));
            *whole = false;
        }
    }
    match style.remove("colors") {
        None => {}
        Some(Value::Object(colors)) => {
            parse_colors(
                colors,
                &mut styles.styles[index].palette,
                warnings,
                whole,
            );
        }
        Some(other) => {
            warnings.push(format!(
                "gray palette: ignoring style {} colors ({other}); expected an object",
                index + 1
            ));
            *whole = false;
        }
    }
    for (key, field) in [
        ("hover_border_dashed", 0usize),
        ("selected_border_dashed", 1usize),
    ] {
        match style.remove(key) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(on)) => {
                if field == 0 {
                    styles.styles[index].palette.hover_border_dashed = on;
                } else {
                    styles.styles[index].palette.selected_border_dashed = on;
                }
            }
            Some(other) => {
                warnings.push(format!(
                    "gray palette: ignoring style {} {key} ({other}); expected true or false",
                    index + 1
                ));
                *whole = false;
            }
        }
    }
    for key in style.keys() {
        warnings.push(format!(
            "gray palette: ignoring unknown field {key} in style {}",
            index + 1
        ));
        *whole = false;
    }
}

fn parse_map(mut file: Map<String, Value>) -> Parsed<Load> {
    let mut styles = Styles::default();
    let mut warnings = Vec::new();
    let mut whole = true;
    let version = file.remove("version");
    let version_number = match &version {
        None => None,
        Some(value) => value.as_u64(),
    };
    match version_number {
        Some(2) => {
            match file.remove("active") {
                None | Some(Value::Null) => {}
                Some(value) => match value.as_u64() {
                    Some(active) if (active as usize) < STYLE_COUNT => {
                        styles.active = active as usize;
                    }
                    _ => {
                        warnings.push(format!(
                            "gray palette: ignoring active style {value} (expected 0..{})",
                            STYLE_COUNT - 1
                        ));
                        whole = false;
                    }
                },
            }
            match file.remove("styles") {
                None => {}
                Some(Value::Array(items)) => {
                    let mut items = items.into_iter().enumerate();
                    for (index, item) in items.by_ref() {
                        if index >= STYLE_COUNT {
                            warnings.push(format!(
                                "gray palette: ignoring extra style {}",
                                index + 1
                            ));
                            whole = false;
                            continue;
                        }
                        parse_style(item, index, &mut styles, &mut warnings, &mut whole);
                    }
                }
                Some(other) => {
                    warnings.push(format!(
                        "gray palette: ignoring styles ({other}); expected an array"
                    ));
                    whole = false;
                }
            }
        }
        Some(1) | None => {
            // Version 1 had one set of colors; it becomes style 1.
            let colors = file.remove("colors");
            if version_number.is_none() && colors.is_none() && !file.is_empty() {
                warnings.push(format!(
                    "gray palette: unsupported fields without a version; reading known fields"
                ));
                whole = false;
            }
            parse_legacy_colors(colors, &mut styles, &mut warnings, &mut whole);
        }
        Some(other) => {
            warnings.push(format!(
                "gray palette: unsupported version {other} (expected {VERSION}); reading known colors"
            ));
            whole = false;
            if file.contains_key("styles") {
                if let Some(Value::Array(items)) = file.remove("styles") {
                    for (index, item) in items.into_iter().enumerate().take(STYLE_COUNT) {
                        parse_style(item, index, &mut styles, &mut warnings, &mut whole);
                    }
                }
                let _ = file.remove("active");
            } else {
                let colors = file.remove("colors");
                parse_legacy_colors(colors, &mut styles, &mut warnings, &mut whole);
            }
        }
    }
    if version_number.is_none()
        && let Some(value) = &version
    {
        warnings.push(format!(
            "gray palette: ignoring invalid version ({value}); reading known colors"
        ));
        whole = false;
    }
    for key in file.keys() {
        warnings.push(format!("gray palette: ignoring unknown field {key}"));
        whole = false;
    }
    for warning in &warnings {
        log::warn!("{warning}");
    }
    Parsed {
        value: Load { styles, warnings },
        whole,
    }
}

/// Reads a palette from JSON text (the file's contents, an import, or `localStorage`).
pub(crate) fn parse_text(text: &str) -> Load {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match serde_json::from_str::<Map<String, Value>>(text) {
        Ok(map) => parse_map(map).value,
        Err(err) => {
            let warning = format!("gray palette: can't read JSON: {err}");
            log::warn!("{warning}");
            Load {
                styles: Styles::default(),
                warnings: vec![warning],
            }
        }
    }
}

fn stored_of(styles: &Styles) -> Stored {
    styles.stored()
}

/// Applies the active style's colors and border line styles to the theme.
fn apply_styles(styles: &Styles) -> bool {
    let palette = styles.active_palette();
    let colors_changed = theme::set_gray_palette(styles.active_colors());
    let borders_changed = theme::set_gray_border_styles(
        palette.hover_border_dashed,
        palette.selected_border_dashed,
    );
    colors_changed || borders_changed
}

/// `%APPDATA%\Arke\gray_palette.json`, next to the settings. The web build keeps it in
/// `localStorage` instead.
pub(crate) fn default_path() -> Option<PathBuf> {
    #[cfg(target_family = "wasm")]
    {
        None
    }
    #[cfg(not(target_family = "wasm"))]
    {
        crate::paths::roaming_file("gray_palette.json")
    }
}

/// The app-wide palette store, as an entity views can observe.
pub(crate) struct GrayPaletteStore {
    styles: Styles,
    warnings: Vec<String>,
    file: JsonFile<Stored>,
    revision: u64,
}

/// Holds the `GrayPaletteStore` entity, which Settings follows.
pub(crate) struct GlobalGrayPalette(Entity<GrayPaletteStore>);

impl Global for GlobalGrayPalette {}

impl JsonStore for GrayPaletteStore {
    const NAME: &'static str = "gray-palette";
    const SAVE_DELAY: Option<Duration> = Some(SAVE_DELAY);
    type Read = Load;
    type Written = Stored;

    fn parse(file: Map<String, Value>) -> Parsed<Load> {
        parse_map(file)
    }

    fn file(&mut self) -> &mut JsonFile<Stored> {
        &mut self.file
    }

    fn to_write(&self) -> Stored {
        stored_of(&self.styles)
    }

    fn was_read(&mut self, read: Load, cx: &mut Context<Self>) {
        self.styles = read.styles;
        self.warnings = read.warnings;
        self.revision += 1;
        let _ = apply_styles(&self.styles);
        json_store::loaded(self, cx);
    }
}

impl GrayPaletteStore {
    /// Creates the app-wide store and reads its file on a background thread. `path` is `None` for
    /// memory only (tests, benchmarks). On the web build the palette comes from `localStorage`.
    pub(crate) fn init(path: Option<PathBuf>, cx: &mut App) -> Entity<Self> {
        #[cfg(target_family = "wasm")]
        let initial = {
            let _ = path;
            web_storage::read()
                .map(|text| parse_text(&text))
                .unwrap_or_default()
        };
        #[cfg(not(target_family = "wasm"))]
        let initial = {
            let _ = &path;
            Load::default()
        };
        let store = cx.new(|_| Self {
            styles: initial.styles,
            warnings: initial.warnings,
            file: JsonFile::default(),
            revision: 0,
        });
        cx.set_global(GlobalGrayPalette(store.clone()));
        #[cfg(target_family = "wasm")]
        {
            let _ = apply_styles(&store.read(cx).styles);
        }
        #[cfg(not(target_family = "wasm"))]
        json_store::open(&store, path, cx);
        store
    }

    /// The app-wide store; made in memory only when nothing set it up (unit and GPUI tests).
    pub(crate) fn global(cx: &mut App) -> Entity<Self> {
        match cx.try_global::<GlobalGrayPalette>() {
            Some(global) => global.0.clone(),
            None => Self::init(None, cx),
        }
    }

    /// The app-wide store as it is, without making one.
    pub(crate) fn get(cx: &App) -> Option<&Self> {
        Some(cx.try_global::<GlobalGrayPalette>()?.0.read(cx))
    }

    pub(crate) fn palette(&self) -> &Palette {
        self.styles.active_palette()
    }

    pub(crate) fn active_style(&self) -> usize {
        self.styles.active()
    }

    pub(crate) fn style_name(&self, index: usize) -> &str {
        self.styles.name(index)
    }

    /// Switches the active style preset and applies its colors immediately.
    pub(crate) fn set_active_style(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.styles.set_active(index) {
            return;
        }
        self.warnings.clear();
        self.save(cx);
        cx.notify();
    }

    /// Renames one style preset (empty falls back to its default localized label) and saves.
    pub(crate) fn rename_style(&mut self, index: usize, name: String, cx: &mut Context<Self>) {
        if !self.styles.rename(index, name) {
            return;
        }
        self.save(cx);
        cx.notify();
    }

    pub(crate) fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn color(&self, slot: usize) -> Option<u32> {
        self.styles.active_palette().color(slot)
    }

    pub(crate) fn hover_border_dashed(&self) -> bool {
        self.styles.active_palette().hover_border_dashed
    }

    pub(crate) fn selected_border_dashed(&self) -> bool {
        self.styles.active_palette().selected_border_dashed
    }

    /// Sets whether the active style draws the hovered-row outline dashed and saves.
    pub(crate) fn set_hover_border_dashed(&mut self, dashed: bool, cx: &mut Context<Self>) {
        let palette = self.styles.active_palette_mut();
        if palette.hover_border_dashed == dashed {
            return;
        }
        palette.hover_border_dashed = dashed;
        self.warnings.clear();
        self.save(cx);
        cx.notify();
    }

    /// Sets whether the active style draws the selected-row outline dashed and saves.
    pub(crate) fn set_selected_border_dashed(&mut self, dashed: bool, cx: &mut Context<Self>) {
        let palette = self.styles.active_palette_mut();
        if palette.selected_border_dashed == dashed {
            return;
        }
        palette.selected_border_dashed = dashed;
        self.warnings.clear();
        self.save(cx);
        cx.notify();
    }

    /// The HEX shown for `slot`: the explicit color or the theme's fallback.
    pub(crate) fn effective_hex(&self, slot: usize) -> String {
        hex_of(self.styles.active_palette().effective(slot))
    }

    /// The palette as the JSON file holds it, for the web build's text box and export.
    pub(crate) fn json_text(&self) -> String {
        serde_json::to_string_pretty(&stored_of(&self.styles)).unwrap_or_default()
    }

    /// Complete JSON for the active palette: every style and all 16 effective colors spelled out,
    /// including values still using the theme defaults. Valid for both copying and importing back.
    pub(crate) fn full_json_text(&self) -> String {
        serde_json::to_string_pretty(&self.styles.stored_all()).unwrap_or_default()
    }

    /// Sets one color (`0xRRGGBB`) on the active style and saves; the theme updates at once.
    pub(crate) fn set_color(&mut self, slot: usize, rgb: u32, cx: &mut Context<Self>) {
        if slot >= GRAY_PALETTE_SLOT_COUNT {
            return;
        }
        let rgb = rgb & 0x00ff_ffff;
        let palette = self.styles.active_palette_mut();
        if palette.colors[slot] == Some(rgb) {
            return;
        }
        palette.colors[slot] = Some(rgb);
        self.warnings.clear();
        self.save(cx);
        cx.notify();
    }

    /// Removes one slot's override from the active style so it falls back to the theme's
    /// derivation, and saves.
    pub(crate) fn reset_slot(&mut self, slot: usize, cx: &mut Context<Self>) {
        if slot >= GRAY_PALETTE_SLOT_COUNT {
            return;
        }
        if self.styles.active_palette_mut().colors[slot].take().is_none() {
            return;
        }
        self.warnings.clear();
        self.save(cx);
        cx.notify();
    }

    /// Removes every override on the active style ("Reset all"), and saves.
    pub(crate) fn reset_all(&mut self, cx: &mut Context<Self>) {
        let palette = self.styles.active_palette();
        let had = palette.colors.iter().any(Option::is_some)
            || palette.hover_border_dashed
            || palette.selected_border_dashed;
        let active = self.styles.active();
        self.styles.styles[active].palette = Palette::default();
        self.warnings.clear();
        if had || self.revision > 0 {
            self.save(cx);
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let _ = apply_styles(&self.styles);
        self.revision += 1;
        #[cfg(not(target_family = "wasm"))]
        json_store::changed(self, cx);
        #[cfg(target_family = "wasm")]
        {
            let _ = cx;
            web_storage::write(&self.json_text());
        }
    }

    fn apply_load(&mut self, load: Load) {
        self.styles = load.styles;
        self.warnings = load.warnings;
        self.revision += 1;
        let _ = apply_styles(&self.styles);
    }

    /// Reads the file again ("Reload JSON"): on a background thread on the desktop, from
    /// `localStorage` on the web build.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_family = "wasm")]
        {
            let load = web_storage::read()
                .map(|text| parse_text(&text))
                .unwrap_or_default();
            self.apply_load(load);
            cx.notify();
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let path = default_path();
            cx.spawn(async move |this, cx| {
                let load = cx
                    .background_executor()
                    .spawn(async move {
                        let Some(path) = path else {
                            return Load::default();
                        };
                        match std::fs::read_to_string(&path) {
                            Ok(text) => parse_text(&text),
                            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                                Load::default()
                            }
                            Err(err) => {
                                let warning = format!(
                                    "gray palette: can't read {}: {err}",
                                    path.display()
                                );
                                log::warn!("{warning}");
                                Load {
                                    styles: Styles::default(),
                                    warnings: vec![warning],
                                }
                            }
                        }
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.apply_load(load);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// "Open JSON file": makes sure the file exists with the current palette (never replacing an
    /// existing one, which may have been edited by hand) and opens it in the desktop's editor.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn open_file(&self, cx: &mut Context<Self>) {
        let Some(path) = default_path() else {
            return;
        };
        let json = self.json_text();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .spawn(async move {
                    if !path.exists() {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        if let Err(err) = std::fs::write(&path, json.as_bytes()) {
                            log::warn!("gray palette: can't write {}: {err}", path.display());
                            return;
                        }
                    }
                    open_in_default_app(&path);
                })
                .await;
        })
        .detach();
    }

    /// Applies JSON text from the web build's import box and keeps it in `localStorage`.
    #[cfg(target_family = "wasm")]
    pub(crate) fn import_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let load = parse_text(text);
        self.apply_load(load);
        self.save(cx);
        cx.notify();
    }
}

/// The palette as the theme should use it, from the app-wide store; called whenever the look is
/// applied. Returns whether the theme table changed.
pub(crate) fn apply(cx: &mut App) -> bool {
    cx.try_global::<GlobalGrayPalette>()
        .map(|global| apply_styles(&global.0.read(cx).styles))
        .unwrap_or_else(|| {
            let _ = theme::set_gray_border_styles(false, false);
            theme::set_gray_palette([None; GRAY_PALETTE_SLOT_COUNT])
        })
}

#[cfg(not(target_family = "wasm"))]
fn open_in_default_app(path: &std::path::Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(path)
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos", unix)))]
    let _ = path;
}

#[cfg(target_family = "wasm")]
mod web_storage {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = "
const KEY = 'arke.gray_palette';
export function arkeGrayPaletteRead() {
    try { return globalThis.localStorage ? globalThis.localStorage.getItem(KEY) : null; }
    catch (_) { return null; }
}
export function arkeGrayPaletteWrite(text) {
    try {
        if (globalThis.localStorage) globalThis.localStorage.setItem(KEY, text);
    } catch (_) {}
}
")]
    extern "C" {
        fn arkeGrayPaletteRead() -> Option<String>;
        fn arkeGrayPaletteWrite(text: &str);
    }

    pub(super) fn read() -> Option<String> {
        arkeGrayPaletteRead()
    }

    pub(super) fn write(text: &str) {
        arkeGrayPaletteWrite(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_read_only_as_six_hex_digits_after_a_hash() {
        assert_eq!(parse_hex("#a1b2c3"), Some(0xa1b2c3));
        assert_eq!(parse_hex(" #A1B2C3 "), Some(0xa1b2c3));
        assert_eq!(hex_of(0xa1b2c3), "#A1B2C3");
        for bad in ["a1b2c3", "#a1b2", "#a1b2c3d", "#a1b2gz", "", "#"] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_palette_reads_known_colors_and_ignores_the_rest() {
        let parsed = parse_map(
            serde_json::from_str::<Map<String, Value>>(
                r##"{
                    "version": 1,
                    "colors": {
                        "surface": "#1A1B1C",
                        "deep": "not a color",
                        "unknown": "#112233",
                        "row_odd": "#abcdef"
                    }
                }"##,
            )
            .unwrap(),
        );
        let load = parsed.value;
        assert!(!parsed.whole, "ignored entries must be kept aside before a write");
        assert_eq!(load.styles.active_palette().color(0), Some(0x1a1b1c));
        assert_eq!(
            load.styles.active_palette().color(1),
            None,
            "an invalid color falls back"
        );
        assert_eq!(load.styles.active_palette().color(4), Some(0xabcdef));
        assert_eq!(load.warnings.len(), 2);
        // A missing color is not a warning: it just uses the derived color.
        let missing = parse_map(
            serde_json::from_str::<Map<String, Value>>(r##"{"version":1,"colors":{}}"##).unwrap(),
        );
        assert!(missing.whole);
        assert!(missing.value.warnings.is_empty());
    }

    #[test]
    fn three_styles_keep_their_own_names_and_colors() {
        let parsed = parse_map(
            serde_json::from_str::<Map<String, Value>>(
                r##"{
                    "version": 2,
                    "active": 1,
                    "styles": [
                        {"name": "Night", "colors": {"surface": "#101010"}},
                        {"name": "Soft", "colors": {"row_selected": "#223344"}},
                        {"name": "Bright", "colors": {"selected_border": "#AABBCC"}}
                    ]
                }"##,
            )
            .unwrap(),
        );
        assert!(parsed.whole);
        let mut styles = parsed.value.styles;
        assert_eq!(styles.active(), 1);
        assert_eq!(styles.name(0), "Night");
        assert_eq!(styles.active_palette().color(7), Some(0x223344));
        assert_eq!(styles.style(2).unwrap().palette.color(12), Some(0xaabbcc));
        assert!(styles.set_active(2));
        assert_eq!(styles.active_colors()[12], Some(0xaabbcc));
        assert!(styles.rename(1, "  Custom  ".to_owned()));
        assert_eq!(styles.name(1), "Custom");
        let stored = stored_of(&styles);
        assert_eq!(stored.version, VERSION);
        assert_eq!(stored.styles.len(), STYLE_COUNT);
    }

    #[test]
    fn hsv_round_trips_colors() {
        for rgb in [0x000000, 0xffffff, 0x7f8081, 0xd97757, 0x2d8cff] {
            let (h, s, v) = rgb_to_hsv(rgb);
            assert_eq!(hsv_to_rgb(h, s, v), rgb);
        }
    }
}
