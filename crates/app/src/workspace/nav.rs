// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Back and forward across tabs (`core::timeline`). Each pane keeps its own folder history; the
//! timeline records the order of navigations (in any pane) and switches between tabs,
//! so back first undoes what happened in the current tab and, past its first folder, returns to
//! the tab you came from. "Within the current tab" in settings turns it off: back and forward
//! then only ever move the pane they act on.
//!
//! Alt+Left/Right, the mouse buttons and the panes' toolbar buttons all come through here when
//! the timeline is on (caught before the panes see them). So does a two-finger swipe on a
//! touchpad (#70).

use std::time::{Duration, Instant};

use arke_core::NavKind;
use arke_core::timeline::{Step, Timeline};
use gpui::{
    AnyElement, App, Context, DispatchPhase, EntityId, HitboxBehavior, ScrollDelta, ScrollEvent,
    Window, canvas, prelude::*,
};

use super::Workspace;
use crate::explorer::{GoBack, GoForward};
use crate::settings::{NavScope, SettingsStore};

#[derive(Default)]
pub(super) struct NavState {
    timeline: Timeline<EntityId>,
    /// What the window showed when last checked, to notice switches: the active pane, or with two
    /// sides what each of them showed.
    last_shown: [Option<EntityId>; 2],
    /// Back or forward is switching panes itself: not a new step.
    replaying: bool,
    swipe: Swipe,
    /// Modifier + wheel navigation's accumulated notches and last event.
    wheel: WheelNav,
    /// Sideways scrolling as it comes, for the log: what a touchpad sends for a swipe differs
    /// between drivers (#1635), so the first messages of each burst are written down.
    heard: Heard,
}

/// The burst of sideways scroll messages going on, as far as the log is concerned.
#[derive(Default)]
struct Heard {
    last: Option<Instant>,
    logged: u8,
}

/// Messages of a burst written to the log: the first says which kind the touchpad sends.
const HEARD_LOGGED: u8 = 1;

/// A two-finger swipe across the touchpad, as Windows reports it: through Direct Manipulation, as
/// a precision touchpad does, pixels with a start and an end (#1635); else horizontal wheel
/// messages in fractions of a notch, with no start or end, where messages closer than
/// [`SWIPE_GAP`] are one swipe. Inertia included, one swipe moves one step.
#[derive(Default)]
struct Swipe {
    /// Lines moved sideways so far, positive toward back.
    lines: f32,
    /// Lines moved up or down meanwhile (pixels only): a scroll mostly down the list that drifts
    /// sideways is no swipe.
    down: f32,
    last: Option<Instant>,
    done: bool,
}

/// A row of an open menu, held by a test (`Workspace::menu_row_for_test`).
#[cfg(test)]
pub(crate) struct MenuRow(pub(in crate::workspace) super::sidebar::SidebarAction);

/// Modifier+wheel navigation's accumulator: wheel events come in fractions of a notch on
/// precision touchpads, and the sensitivity setting decides how many notches one step needs.
#[derive(Default)]
struct WheelNav {
    /// Accumulated signed notches: positive up (forward), negative down (back).
    lines: f32,
    last: Option<Instant>,
}

/// Notches needed for one navigation step at sensitivity 1..=10. Level 5 is one notch, the
/// original feel; lower levels need several notches, higher ones a lighter touch.
const WHEEL_NAV_THRESHOLDS: [f32; 10] = [3.0, 2.5, 2.0, 1.5, 1.0, 0.75, 0.55, 0.4, 0.3, 0.2];
/// Pixels in one mouse-wheel notch, for pixel-based scroll deltas.
const WHEEL_NOTCH_PX: f32 = 120.;
/// A pause longer than this starts a new wheel burst, so stray old notches don't add up.
const WHEEL_GAP: Duration = Duration::from_millis(300);

/// A pause longer than this starts a new swipe.
const SWIPE_GAP: Duration = Duration::from_millis(250);
/// How far a swipe goes before it counts, in wheel lines (a notch is three by default).
const SWIPE_LINES: f32 = 6.;
/// Pixels a touchpad's swipe counts as one wheel line: [`SWIPE_LINES`] is then 120 px.
const SWIPE_LINE_PX: f32 = 20.;

impl Workspace {
    /// Whether back and forward follow the timeline across tabs (the default).
    pub(super) fn across_tabs(cx: &mut App) -> bool {
        SettingsStore::global(cx).read(cx).settings.nav_scope == NavScope::AcrossTabs
    }

    fn pane_of(&self, id: EntityId) -> Option<(usize, usize)> {
        self.tabs.iter().enumerate().find_map(|(t, tab)| {
            tab.panes
                .iter()
                .position(|p| p.view.entity_id() == id)
                .map(|p| (t, p))
        })
    }

    /// Records a change of the tab shown as a step. Called wherever the active pane may change.
    pub(super) fn note_active(&mut self, cx: &mut Context<Self>) {
        self.note_shown();
        let now = self.active_view().entity_id();
        let mut last = self.nav.last_shown;
        // Only a change of tab is a step: moving between the two folders shown is not.
        let was_shown = last.contains(&Some(now));
        if self.sides.is_none() {
            last[1] = None;
        }
        let before = last[usize::from(self.right_in_use())].replace(now);
        self.nav.last_shown = last;
        if let Some(before) = before
            && !was_shown
            && !self.nav.replaying
            && self
                .pane_of(before)
                .is_some_and(|(tab, _)| tab != self.active)
        {
            self.nav.timeline.record_switch(before, now);
            self.sync_nav_buttons(cx);
        }
    }

    /// A navigation that `view`'s history recorded.
    pub(super) fn note_navigation(&mut self, view: EntityId, cx: &mut Context<Self>) {
        self.nav.timeline.record_nav(view);
        self.sync_nav_buttons(cx);
    }

    /// The tabs `ids` came with histories of their own (reopened, or from another window): their
    /// steps go on the timeline, or back and forward across tabs would not reach them. The side
    /// in use of the tab in front is stepped first.
    pub(super) fn note_kept_histories(&mut self, ids: &[u64], cx: &mut Context<Self>) {
        let front = self.tabs.get(self.active).map(|t| t.id);
        let mut tabs: Vec<_> = self.tabs.iter().filter(|t| ids.contains(&t.id)).collect();
        tabs.sort_by_key(|t| Some(t.id) == front);
        let mut panes = Vec::new();
        for tab in tabs {
            let mut sides: Vec<_> = tab.panes.iter().enumerate().collect();
            sides.sort_by_key(|&(side, _)| side == tab.active_pane);
            for (_, pane) in sides {
                let history = &pane.view.read(cx).history;
                panes.push((
                    pane.view.entity_id(),
                    history.depth(),
                    history.forward_depth(),
                ));
            }
        }
        self.nav.timeline.restore(&panes);
        self.sync_nav_buttons(cx);
    }

    /// `view` went back by itself (a page over it closed onto the folder it was opened from): the
    /// timeline's step for opening the page is undone with it, so Forward can redo both.
    pub(super) fn undo_nav_step(&mut self, view: EntityId, cx: &mut Context<Self>) {
        if self.nav.timeline.behind().next() == Some(&Step::Nav(view)) {
            self.nav.timeline.back();
            self.sync_nav_buttons(cx);
        }
    }

    /// Back (or forward) one step on the timeline. Steps of closed panes, and navigations the
    /// pane can no longer undo, are skipped.
    pub(super) fn step_timeline(
        &mut self,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        loop {
            let step = if back {
                self.nav.timeline.back()
            } else {
                self.nav.timeline.forward()
            };
            let Some(step) = step else {
                break;
            };
            match step {
                Step::Nav(id) => {
                    let Some((t, p)) = self.pane_of(id) else {
                        continue;
                    };
                    let view = self.tabs[t].panes[p].view.clone();
                    if !Self::pane_can(&view, back, cx) {
                        continue;
                    }
                    self.replay_activate(t, p, window, cx);
                    view.update(cx, |e, cx| {
                        if back {
                            e.go_back(&GoBack, window, cx);
                        } else {
                            e.go_forward(&GoForward, window, cx);
                        }
                    });
                    break;
                }
                Step::Switch { from, to } => {
                    let Some((t, p)) = self.pane_of(if back { from } else { to }) else {
                        continue;
                    };
                    self.replay_activate(t, p, window, cx);
                    break;
                }
            }
        }
        self.sync_nav_buttons(cx);
    }

    /// A sideways scroll anywhere in the window: a two-finger swipe on a precision touchpad goes
    /// back (fingers moving right) or forward, like a browser, once the list can't scroll that
    /// way itself. A mouse wheel tilted sideways sends whole notches and is left alone, and so is a
    /// finger on a touch screen, which selects or scrolls that way (#2409).
    pub(super) fn on_swipe(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.is_touch_scroll() {
            return;
        }
        match event.delta {
            ScrollDelta::Lines(d) if d.x != 0. => self.note_sideways(d.x, d.y, "lines", event),
            ScrollDelta::Pixels(d) if f32::from(d.x) != 0. => {
                self.note_sideways(f32::from(d.x), f32::from(d.y), "px", event);
            }
            _ => {}
        }
        // Sideways and down, in lines; `pixels`: a precision touchpad's, which says where its
        // gesture starts.
        let (x, y, pixels) = match event.delta {
            ScrollDelta::Lines(d) => (d.x, d.y, false),
            ScrollDelta::Pixels(d) => (
                f32::from(d.x) / SWIPE_LINE_PX,
                f32::from(d.y) / SWIPE_LINE_PX,
                true,
            ),
        };
        if !SettingsStore::global(cx).read(cx).settings.swipe_nav {
            return;
        }
        // A touchpad's gesture moving only down still counts against it being a swipe.
        if pixels && x == 0. {
            if event.touch_phase == gpui::TouchPhase::Started {
                self.nav.swipe = Swipe::default();
            }
            self.nav.swipe.down += y.abs();
            return;
        }
        if x == 0. || (!pixels && y != 0.) {
            return;
        }
        let now = Instant::now();
        let ongoing = if pixels {
            event.touch_phase != gpui::TouchPhase::Started
        } else {
            self.nav
                .swipe
                .last
                .is_some_and(|last| now.duration_since(last) < SWIPE_GAP)
        };
        if !ongoing {
            // A mouse wheel tilted sideways sends whole notches.
            if !pixels && x.fract() == 0. {
                return;
            }
            self.nav.swipe = Swipe::default();
        }
        let swipe = &mut self.nav.swipe;
        swipe.last = Some(now);
        swipe.down += y.abs();
        let back = x > 0.;
        let list_scrolls =
            self.page_focus(cx).is_none() && self.active_view().read(cx).can_scroll_sideways(back);
        let swipe = &mut self.nav.swipe;
        if list_scrolls || (swipe.lines != 0. && (swipe.lines > 0.) != back) {
            swipe.lines = 0.;
        }
        if list_scrolls {
            return;
        }
        swipe.lines += x;
        // Mostly sideways: a scroll down the list that drifts is none.
        let sideways = swipe.lines.abs() > 2. * swipe.down;
        if swipe.done || swipe.lines.abs() < SWIPE_LINES || !sideways {
            return;
        }
        swipe.done = true;
        log::info!(
            "swipe: {} after {:+.2} lines",
            if back { "back" } else { "forward" },
            swipe.lines
        );
        self.go_in_history(back, window, cx);
    }

    /// Writes the first messages of a burst of sideways scrolling to the log ([`Heard`]):
    /// how far each went (`x`, and `y` if it went down too), in `unit`, a whole notch or not,
    /// with Shift or not. Logged whether or not it becomes a swipe.
    fn note_sideways(&mut self, x: f32, y: f32, unit: &str, event: &ScrollEvent) {
        let now = Instant::now();
        let heard = &mut self.nav.heard;
        if heard
            .last
            .is_none_or(|last| now.duration_since(last) >= SWIPE_GAP)
        {
            heard.logged = 0;
        }
        heard.last = Some(now);
        if heard.logged >= HEARD_LOGGED {
            return;
        }
        heard.logged += 1;
        let whole = if unit == "lines" && x.fract() == 0. {
            ", whole notches"
        } else {
            ""
        };
        let down = if y == 0. {
            String::new()
        } else {
            format!(", down {y:+.2}")
        };
        let shift = if event.modifiers.shift { ", Shift" } else { "" };
        log::info!("swipe: sideways {x:+.2} {unit}{whole}{down}{shift}");
    }

    /// Alt+wheel (or the modifier chosen in Settings) anywhere in the window: wheel down goes
    /// back, wheel up goes forward. It uses the same timeline as the toolbar buttons, mouse
    /// buttons and swipes, so it also works over Home and other pages that cover the pane. A
    /// capture listener keeps the wheel from scrolling the page or list under the pointer.
    pub(super) fn on_wheel_nav(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let settings = SettingsStore::global(cx);
        let guard = settings.read(cx);
        let modifier = guard.settings.wheel_nav_modifier;
        let sensitivity = guard.settings.wheel_nav_sensitivity.clamp(1, 10);
        drop(guard);
        let m = &event.modifiers;
        if m.number_of_modifiers() != 1
            || !match modifier {
                1 => m.control,
                2 => m.shift,
                3 => m.platform,
                _ => m.alt,
            }
        {
            self.nav.wheel = WheelNav::default();
            return false;
        }
        let dy = match event.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => f32::from(p.y) / WHEEL_NOTCH_PX,
        };
        if dy == 0. {
            self.nav.wheel = WheelNav::default();
            return false;
        }
        let now = Instant::now();
        let wheel = &mut self.nav.wheel;
        let same_direction = wheel.lines == 0. || (wheel.lines > 0.) == (dy > 0.);
        if !same_direction
            || wheel
                .last
                .is_none_or(|last| now.duration_since(last) > WHEEL_GAP)
        {
            wheel.lines = 0.;
        }
        wheel.last = Some(now);
        wheel.lines += dy;
        let threshold = WHEEL_NAV_THRESHOLDS[usize::from(sensitivity) - 1];
        if wheel.lines.abs() < threshold {
            return true;
        }
        // Wheel up is a positive delta in GPUI: Forward. Wheel down is Back.
        let back = wheel.lines < 0.;
        wheel.lines = 0.;
        self.go_in_history(back, window, cx);
        true
    }

    /// Full-window capture layer for [`Self::on_wheel_nav`]. Its hitbox is inserted before the
    /// window's popups and dialogs, so a menu or dialog over the window still takes the wheel.
    pub(super) fn render_wheel_nav_capture(cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let target = this;
                window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    let used = target.update(cx, |this, cx| this.on_wheel_nav(e, window, cx));
                    if used {
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    /// Back or forward from outside a pane (mouse buttons, swipes): follows the timeline or moves
    /// the active pane.
    pub(crate) fn go_in_history(
        &mut self,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::across_tabs(cx) {
            self.step_timeline(back, window, cx);
            return;
        }
        let view = self.active_view().clone();
        view.update(cx, |e, cx| {
            if back {
                e.go_back(&GoBack, window, cx);
            } else {
                e.go_forward(&GoForward, window, cx);
            }
        });
    }

    /// The menu of a back or forward button: the folders of `view`'s history, nearest first.
    /// With back and forward across tabs, when the button would first go to another tab, that
    /// comes first, so the top row is always what the button does. The rows that move the
    /// navigation group end it (R-6).
    pub(super) fn open_history_menu(
        &mut self,
        view: &gpui::Entity<crate::explorer::Explorer>,
        back: bool,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let pane = view.entity_id();
        let mut items: Vec<_> = self.timeline_entry(pane, back, cx).into_iter().collect();
        items.extend(
            view.read(cx)
                .history_menu(back)
                .into_iter()
                .enumerate()
                .map(|(ix, loc)| {
                    (
                        super::sidebar::location_name(&loc).into(),
                        super::sidebar::SidebarAction::HistoryJump {
                            pane,
                            back,
                            steps: ix + 1,
                            loc,
                        },
                    )
                }),
        );
        // Under the folders, where else the navigation group can go (R-6, #707): the menu opens
        // for that even with nothing to list.
        let item = if back {
            crate::layout::Item::Back
        } else {
            crate::layout::Item::Forward
        };
        items.extend(super::arrange::nav_rows(item, cx));
        // And hiding the button (#948), which the layout editor or the group's "Show hidden
        // items" brings back.
        items.extend(super::arrange::item_rows(item, &[]));
        if items.is_empty() {
            self.menu = None;
            cx.notify();
        } else {
            self.open_sidebar_menu(position, items, cx);
        }
    }

    /// Tooltip of the back (or forward) button of the active pane: names the folder it goes to
    /// ("Back to src (Alt+←)"). A button that is off, or whose folder isn't known, keeps the
    /// plain one.
    pub(super) fn nav_tip(&self, back: bool, cx: &mut App) -> String {
        let id = if back { "go_back" } else { "go_forward" };
        let plain = crate::commands::with_key(
            if back {
                t!("nav.back")
            } else {
                t!("nav.forward")
            },
            id,
            cx,
        );
        let view = self.active_view();
        if !view.read(cx).can_go(back) {
            return plain;
        }
        let pane = view.entity_id();
        let folder = self
            .timeline_entry(pane, back, cx)
            .map(|(name, _)| name.to_string())
            .or_else(|| {
                view.read(cx)
                    .history_next(back)
                    .map(|loc| super::sidebar::location_name(&loc))
            });
        folder.map_or(plain, |folder| {
            let label = if back {
                t!("nav.back_to", folder = folder)
            } else {
                t!("nav.forward_to", folder = folder)
            };
            crate::commands::with_key(label, id, cx)
        })
    }

    /// The step back (or forward) across tabs takes first, when it isn't one in `pane`'s own
    /// history: a menu row for the folder it goes to.
    fn timeline_entry(
        &self,
        pane: EntityId,
        back: bool,
        cx: &mut App,
    ) -> Option<(gpui::SharedString, super::sidebar::SidebarAction)> {
        if !Self::across_tabs(cx) {
            return None;
        }
        let step = self.next_step(back, cx)?;
        let (to, loc) = match step {
            Step::Nav(id) if id == pane => return None,
            Step::Nav(id) => {
                let (t, p) = self.pane_of(id)?;
                let view = self.tabs[t].panes[p].view.read(cx);
                (id, view.history_menu(back).into_iter().next()?)
            }
            Step::Switch { from, to } => {
                let id = if back { from } else { to };
                let (t, p) = self.pane_of(id)?;
                let view = self.tabs[t].panes[p].view.read(cx);
                let here = match view.page() {
                    Some(shown) => arke_core::Location::Page(shown),
                    None => arke_core::Location::Folder(view.display_path()?.to_path_buf()),
                };
                (id, here)
            }
        };
        Some((
            super::sidebar::location_name(&loc).into(),
            super::sidebar::SidebarAction::TimelineStep { back, to, loc },
        ))
    }

    /// The step back (or forward) on the timeline would take, skipping the ones it skips.
    fn next_step(&self, back: bool, cx: &App) -> Option<Step<EntityId>> {
        let usable = |step: &&Step<EntityId>| match **step {
            Step::Nav(id) => self
                .pane_of(id)
                .is_some_and(|(t, p)| Self::pane_can(&self.tabs[t].panes[p].view, back, cx)),
            Step::Switch { from, to } => self.pane_of(if back { from } else { to }).is_some(),
        };
        if back {
            self.nav.timeline.behind().find(usable).copied()
        } else {
            self.nav.timeline.ahead().find(usable).copied()
        }
    }

    /// The top row of a history menu that goes to another tab: steps back (or forward) once,
    /// if that still goes to the pane the row named.
    pub(super) fn timeline_step_to(
        &mut self,
        back: bool,
        to: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let goes_to = match self.next_step(back, cx) {
            Some(Step::Nav(id)) => Some(id),
            Some(Step::Switch { from, to }) => Some(if back { from } else { to }),
            None => None,
        };
        if goes_to == Some(to) {
            self.step_timeline(back, window, cx);
        }
    }

    /// Chose a folder in a history menu: goes there in one step. The history may have changed
    /// since the menu opened (a folder finished loading, Back with the keyboard): the folder is
    /// looked up again, and nothing happens if it is no longer on that side. The timeline's steps
    /// for the folders passed over are used up once the folder opens ([`Self::history_landed`]),
    /// so Back and Forward stay in line.
    pub(super) fn jump_in_history(
        &mut self,
        pane: EntityId,
        back: bool,
        steps: usize,
        target: &arke_core::Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((t, p)) = self.pane_of(pane) else {
            return;
        };
        let view = self.tabs[t].panes[p].view.clone();
        let Some(steps) = view.read(cx).history_steps_to(back, steps, target) else {
            return;
        };
        if !view.update(cx, |e, cx| e.go_to_history(back, steps, cx)) {
            return;
        }
        if (t, p) != (self.active, self.tabs[t].active_pane) {
            self.replay_activate(t, p, window, cx);
        }
        self.sync_nav_buttons(cx);
    }

    /// A pane arrived somewhere. After a jump from a history menu, the timeline's steps for the
    /// folders passed over are used up; a jump that never arrived (the folder is gone) leaves
    /// the timeline as it was. Its history menu, if open, would list stale folders: it closes.
    pub(super) fn history_landed(&mut self, pane: EntityId, kind: NavKind, cx: &mut Context<Self>) {
        if let NavKind::Jump { back, steps } = kind {
            self.nav.timeline.shift(pane, steps, back);
            self.sync_nav_buttons(cx);
        }
        if kind != NavKind::Refresh && self.menu_lists_history_of(pane) {
            self.menu = None;
            cx.notify();
        }
    }

    /// Chooses a row taken earlier with [`Self::menu_row_for_test`].
    #[cfg(test)]
    pub(crate) fn run_menu_row_for_test(
        &mut self,
        row: MenuRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_sidebar_action(row.0, window, cx);
    }

    fn pane_can(view: &gpui::Entity<crate::explorer::Explorer>, back: bool, cx: &App) -> bool {
        view.read(cx).can_go(back)
    }

    fn replay_activate(&mut self, t: usize, p: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.nav.replaying = true;
        self.activate_pane(t, p, window, cx);
        self.nav.replaying = false;
    }

    /// Whether back or forward has a step it can take.
    fn can_step(&self, back: bool, cx: &App) -> bool {
        self.next_step(back, cx).is_some()
    }

    /// The panes' back and forward buttons show what the timeline can do when it is on, and the
    /// pane's own history when it is off.
    pub(super) fn sync_nav_buttons(&self, cx: &mut Context<Self>) {
        let global =
            Self::across_tabs(cx).then(|| (self.can_step(true, cx), self.can_step(false, cx)));
        let views: Vec<_> = self
            .tabs
            .iter()
            .flat_map(|t| t.panes.iter().map(|p| p.view.clone()))
            .collect();
        for view in views {
            view.update(cx, |e, cx| {
                if e.global_nav != global {
                    e.global_nav = global;
                    cx.notify();
                }
            });
        }
    }
}
