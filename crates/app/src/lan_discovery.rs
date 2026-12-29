// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The sidebar Network section's live discovery: local computers (SMB hosts) and OpenList service
//! nodes. The platform worker does only the bounded port probes (`platform/src/windows/lan.rs`);
//! this module owns the app-facing nodes, the background lifetime and the session cache.
//!
//! Lifetime: the Workspace drives `LanWatch::frame` while it draws; the worker runs only when the
//! window is active, the Network section is shown and expanded, and the setting is on. Losing
//! focus, collapsing/hiding the section, opening Settings' switch off, or closing the window sets
//! the cancel flag; the worker stops before its next batch and sends no stale snapshot. Nothing is
//! connected or mounted by discovery itself: a computer row is a UNC server root which the tree
//! expands through `NetProbe::shares` only when asked, and an OpenList row is a mountable node
//! whose URL is `openlist://host:port`, for the OpenList remote driver to take as its location.
//!
//! Cache: every complete scan is written into `SessionState::lan_devices`. A restart draws that
//! last snapshot at once while the new scan runs in the background; a later scan replaces it
//! wholesale, so devices that went away drop out. The cache lives in the session file, not in
//! settings, and no network resource is mapped or remembered by it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::{Context, Window};
use serde::{Deserialize, Serialize};

use crate::platform::{LanFind, LanKinds, discovry};
use crate::settings::{SettingsStore, SidebarSection};
use crate::workspace::Workspace;

/// What kind of local-network node a row is. The saved/recent Network rows are not these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LanKind {
    /// A computer / SMB host: its path is `\\host`; shares are listed only when expanded.
    #[default]
    Computer,
    /// An OpenList service: its path is the mount URL `openlist://host:port`.
    OpenList,
}

/// One device shown under the Network section. Kept in `session.json` as the last scan; `id` is
/// stable across scans (kind, address and port), and `path` is what a click opens or expands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LanDevice {
    /// Stable key: kind, lower-case host and port.
    pub(crate) id: String,
    /// Row text shown in the sidebar.
    pub(crate) label: String,
    /// Dotted IPv4 address.
    pub(crate) host: String,
    /// Port that answered.
    pub(crate) port: u16,
    /// Which group the row belongs in.
    pub(crate) kind: LanKind,
    /// UNC server root for a computer; the OpenList mount URL for a service.
    pub(crate) path: PathBuf,
}

/// How many 250 ms slices the worker sleeps between two full scans (30 seconds). The complete
/// scan time comes on top; probes themselves are bounded and cancellable.
const LAN_REFRESH_SLICES: u32 = 120;
const LAN_SLICE: Duration = Duration::from_millis(250);

/// The UI-side lifetime of one window's discovery worker. Kept in `Workspace`; no process-wide
/// mutable static, so two windows stop and start independently.
pub(crate) struct LanWatch {
    /// A worker and its UI receiver are alive. Remains true while a cancel is pending, until the
    /// receiver sees the worker's channel close, so a second worker cannot overlap the first.
    pub(crate) running: bool,
    /// Set to stop the running worker before its next probe batch.
    cancel: Option<Arc<AtomicBool>>,
    /// The OpenList setting the running worker was started with.
    openlist: bool,
}

impl LanWatch {
    pub(crate) const fn new() -> Self {
        Self {
            running: false,
            cancel: None,
            openlist: false,
        }
    }

    /// Called once per window frame. Starts discovery only when the window is active, the Network
    /// section is neither hidden nor collapsed, the whole sidebar is not collapsed to its rail,
    /// and the setting is on. Turning OpenList off (or on) restarts the worker quietly.
    pub(crate) fn frame(&mut self, window: &Window, cx: &mut Context<Workspace>) {
        let settings = SettingsStore::try_global(cx).map(|store| {
            let store = store.read(cx);
            let s = &store.settings;
            (
                s.lan_discovery,
                s.lan_openlist,
                s.is_hidden(SidebarSection::Network),
                s.is_collapsed(SidebarSection::Network),
                s.sidebar_collapsed,
            )
        });
        let Some((lan_on, openlist, hidden, collapsed, rail)) = settings else {
            self.stop();
            return;
        };
        let wanted = window.is_window_active()
            && lan_on
            && !hidden
            && !collapsed
            && !rail;
        if !wanted {
            self.stop();
            return;
        }
        if self.running {
            if self.openlist != openlist {
                self.stop();
            }
            return;
        }
        self.start(openlist, cx);
    }

    /// Stops the worker before its next batch. Safe to call from the activation observer, from a
    /// render when the section goes away, and while no worker was started.
    pub(crate) fn stop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Release);
        }
    }

    fn start(&mut self, openlist: bool, cx: &mut Context<Workspace>) {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (tx, rx) = flume::unbounded::<Vec<LanDevice>>();
        let spawned = std::thread::Builder::new()
            .name("lan-discovery".into())
            .spawn(move || discovery_worker(tx, worker_cancel, openlist));
        if spawned.is_err() {
            return;
        }
        self.running = true;
        self.openlist = openlist;
        self.cancel = Some(cancel);
        cx.spawn(async move |this, cx| {
            while let Ok(found) = rx.recv_async().await {
                let _ = this.update(cx, |_, cx| {
                    let mut changed = false;
                    if let Some(store) = SettingsStore::try_global(cx) {
                        let store = store.read(cx);
                        changed = store.state.change_if(|st| {
                            if st.lan_devices == found {
                                return false;
                            }
                            st.lan_devices = found.clone();
                            true
                        });
                    }
                    if changed {
                        cx.notify();
                    }
                });
            }
            // The worker ended (cancelled or channel lost): it is now safe to start another.
            let _ = this.update(cx, |this, cx| {
                this.lan.running = false;
                this.lan.cancel = None;
                cx.notify();
            });
        })
        .detach();
    }
}

/// The one background thread per running window. It scans, publishes one snapshot, sleeps in
/// short slices checking cancellation, and repeats until stopped. A silent firewall, missing
/// host name or failed socket simply yields no findings; nothing is reported to the UI as an
/// error, so existing mapped drives, session shares and saved remote places stay as they are.
fn discovery_worker(tx: flume::Sender<Vec<LanDevice>>, cancel: Arc<AtomicBool>, openlist: bool) {
    while !cancel.load(Ordering::Relaxed) {
        let Some(finds) = discovry(openlist, cancel.as_ref()) else {
            // No local IPv4 interface: no permission or no network. Keep the last snapshot as it
            // was and try again next cycle, silently.
            if rest_canceled(cancel.as_ref()) {
                break;
            }
            continue;
        };
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut devices: Vec<LanDevice> = finds.into_iter().map(device_from).collect();
        devices.sort_by_cached_key(|d| arke_core::sort::NameKey::new(&d.id));
        if tx.send(devices).is_err() {
            break;
        }
        if rest_canceled(cancel.as_ref()) {
            break;
        }
    }
}

/// Sleeps the between-scan pause in short slices; `true` when cancelled.
fn rest_canceled(cancel: &AtomicBool) -> bool {
    for _ in 0..LAN_REFRESH_SLICES {
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        std::thread::sleep(LAN_SLICE);
    }
    cancel.load(Ordering::Relaxed)
}

/// A platform finding as the sidebar's node. The identity is lower-case and stable; a computer
/// is a UNC server root (expanded later through the existing share probe), an OpenList service
/// is the mount URL `openlist://host:port` that the core remote URL parses as its own OpenList
/// scheme; the remote driver lists it as a network drive when opened.
fn device_from(find: LanFind) -> LanDevice {
    let LanFind { kind, host, port } = find;
    match kind {
        LanKinds::Computer => LanDevice {
            id: format!("smb:{host}"),
            label: host.clone(),
            path: PathBuf::from(format!(r"\\{host}")),
            host,
            port,
            kind: LanKind::Computer,
        },
        LanKinds::OpenList => LanDevice {
            id: format!("openlist:{host}:{port}"),
            label: format!("OpenList - {host}:{port}"),
            path: PathBuf::from(format!("openlist://{host}:{port}")),
            host,
            port,
            kind: LanKind::OpenList,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer is only a server root, and a service keeps its stable id and URL.
    #[test]
    fn discovered_nodes_have_stable_ids_and_mount_paths() {
        let nas = device_from(LanFind {
            kind: LanKinds::Computer,
            host: "192.168.1.20".to_owned(),
            port: 445,
        });
        assert_eq!(nas.id, "smb:192.168.1.20");
        assert_eq!(nas.path, PathBuf::from(r"\\192.168.1.20"));
        assert_eq!(nas.kind, LanKind::Computer);

        let list = device_from(LanFind {
            kind: LanKinds::OpenList,
            host: "192.168.1.20".to_owned(),
            port: 5244,
        });
        assert_eq!(list.id, "openlist:192.168.1.20:5244");
        assert_eq!(list.path, PathBuf::from("openlist://192.168.1.20:5244"));
        assert_eq!(list.kind, LanKind::OpenList);
    }
}
