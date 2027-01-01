// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Managed mpv session for OpenList videos (#17, #19).
//!
//! A 139 mount's signed direct link expires after a short while; once it does mpv stalls or ends
//! with an error. This module keeps the mpv process, watches it over its JSON IPC pipe, and asks
//! OpenList for a fresh `/d` entry, then hands mpv the new link with `loadfile replace` and seeks
//! back to where playback was. The session only runs when the chosen player is mpv; every other
//! player, and the pipe form, keep the old direct-link flow in `remote_shell.rs`.
//!
//! Recovery rules (fixed defaults, no setting of its own):
//! - A stalled stream: `time-pos` does not move for 20 s while playing — not paused, not at EOF.
//! - Renewal is retried at most 3 times, backing off 1 s, 3 s, 5 s. After playback advances past
//!   the recovery point the failure count resets.
//! - Paused before renewal stays paused afterwards.
//! - Giving up after the retries: log it and show a tray notification; no dialog, no more retries.
//! - The session thread exits when mpv exits, finishes normally, or the user closes it; dropping
//!   the kept [`std::process::Child`] leaves mpv running but closes Arke's handle.

use std::fs::File;
use std::io::{BufRead, BufReader, Write as _};
use std::path::Path;
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use arke_core::remote::RemoteUrl;
use arke_remote::Remotes;
use flume::{Receiver, RecvTimeoutError};
use serde_json::{Value, json};

use crate::external::Command;
use crate::shell::{Shell, ShellError};

/// No movement of `time-pos` for this long while playing counts as a stalled stream.
const STALL: Duration = Duration::from_secs(20);
/// Fresh links are asked for at most this many times before the session stops retrying.
const MAX_FAILURES: usize = 3;
/// Backoff between the renewal attempts: 1 s, 3 s, 5 s.
const BACKOFF: [Duration; MAX_FAILURES] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(5),
];
/// How often the main loop re-checks the stalled state and the child exit.
const TICK: Duration = Duration::from_millis(500);
/// How long to wait for mpv's pipe to appear after the process starts.
const PIPE_WAIT: Duration = Duration::from_secs(10);
/// Wait for `file-loaded` after a `loadfile` before seeking back.
const LOAD_WAIT: Duration = Duration::from_secs(15);
/// Playback advancing this many seconds past the recovery point clears the failure count.
const RECOVER_ADVANCE: f64 = 10.0;
/// Pipe name prefix: `\\.\pipe\arke-openlist-video-<pid>-<n>`.
const PIPE_PREFIX: &str = r"\\.\pipe\arke-openlist-video-";

/// `observe_property` ids for the three watched properties.
const OBS_TIME: u64 = 1;
const OBS_PAUSE: u64 = 2;
const OBS_EOF: u64 = 3;

/// Whether the player is mpv (or `mpv.exe`): only mpv gets the managed IPC session.
pub(crate) fn is_mpv(program: &Path) -> bool {
    program
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("mpv") || n.eq_ignore_ascii_case("mpv.exe"))
}

/// Starts the managed session for `entry`: spawns `command` with the IPC pipe appended, then a
/// background thread watches mpv and renews the expired link. Returns once mpv has started.
///
/// On anything other than Windows the shell reports [`ShellError::Unsupported`], and the caller
/// falls back to the old direct-link flow.
pub(crate) fn start(
    shell: &dyn Shell,
    command: &Command,
    url: &RemoteUrl,
    remotes: Arc<Remotes>,
    entry: &str,
) -> Result<(), ShellError> {
    let pipe = pipe_name();
    let mut args = command.preview_args(Path::new(entry))?;
    args.push(format!(" --input-ipc-server={pipe}"));
    let child = shell.spawn_keep(&command.program, &args)?;
    log::info!(
        "openlist video: started managed mpv {} (pid {}, pipe {}), IPC watch begins on a background thread",
        command.program.display(),
        child.id(),
        pipe
    );

    let url = url.clone();
    crate::platform::spawn_thread("openlist-video", move || {
        let mut session = Session {
            child,
            pipe,
            remotes,
            url,
            last_pos: 0.0,
            last_change: Instant::now(),
            paused: false,
            eof: false,
            loaded: false,
            failures: 0,
            recover_pos: 0.0,
            recovering: false,
            rx: None,
        };
        session.run();
    });
    Ok(())
}

/// The pipe name for one session: process keeps two sessions from colliding, the counter keeps
/// two sessions of the same process apart.
fn pipe_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}{}-{}", PIPE_PREFIX, std::process::id(), n)
}

/// One managed session: the kept child, the IPC channel, and the playback state.
struct Session {
    child: Child,
    pipe: String,
    remotes: Arc<Remotes>,
    url: RemoteUrl,
    last_pos: f64,
    last_change: Instant,
    paused: bool,
    eof: bool,
    loaded: bool,
    failures: u8,
    recover_pos: f64,
    recovering: bool,
    rx: Option<Receiver<Value>>,
}

impl Session {
    fn run(&mut self) {
        let Some(file) = self.wait_pipe() else {
            log::error!("openlist video: mpv pipe {} never appeared", self.pipe);
            return;
        };
        let writer = match file.try_clone() {
            Ok(writer) => writer,
            Err(err) => {
                log::error!("openlist video: can't clone the pipe: {err}");
                return;
            }
        };
        let (tx, rx) = flume::bounded::<Value>(64);
        let reader = std::thread::Builder::new()
            .name("openlist-video-ipc".into())
            .spawn(move || read_lines(file, tx));
        self.rx = Some(rx.clone());
        self.subscribe(&writer);
        log::info!("openlist video: connected to mpv IPC pipe {}", self.pipe);

        // The reader thread is guaranteed to have ended only when the child exited or the
        // channel disconnected; on an early stop (normal finish, user close, gave up renewing
        // while mpv is still alive) it is blocked on the pipe, so dropping it here lets it end
        // naturally when mpv closes.
        let mut reader_ended = false;
        loop {
            if self.exited() {
                reader_ended = true;
                break;
            }
            match rx.recv_timeout(TICK) {
                Ok(value) => {
                    if !self.handle(&writer, &value) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    reader_ended = true;
                    break;
                }
            }
            if !self.recovering && self.stall_due() {
                if !self.recover(&writer) {
                    break;
                }
            }
        }

        // Drop the child handle, leaving mpv running; release the channel so the reader stops
        // if it was waiting on a send.
        drop(self.rx.take());
        if reader_ended {
            if let Ok(thread) = reader {
                thread.join().ok();
            }
        }
    }

    /// Waits until mpv has created the pipe (or exited first).
    fn wait_pipe(&mut self) -> Option<File> {
        let start = Instant::now();
        while start.elapsed() < PIPE_WAIT {
            if self.exited() {
                return None;
            }
            if let Ok(file) = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.pipe)
            {
                return Some(file);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    }

    fn exited(&mut self) -> bool {
        match self.child.try_wait() {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(err) => {
                log::error!("openlist video: can't read mpv exit: {err}");
                true
            }
        }
    }

    /// Subscribes to the properties the session watches.
    fn subscribe(&self, writer: &File) {
        let _ = send(writer, json!({"command": ["observe_property", OBS_TIME, "time-pos"]}));
        let _ = send(writer, json!({"command": ["observe_property", OBS_PAUSE, "pause"]}));
        let _ = send(writer, json!({"command": ["observe_property", OBS_EOF, "eof-reached"]}));
    }

    /// Handles one incoming message. Returns `false` when the session should end at once.
    fn handle(&mut self, writer: &File, value: &Value) -> bool {
        if let Some(event) = value.get("event").and_then(|v| v.as_str()) {
            match event {
                "file-loaded" => {
                    if !self.loaded {
                        log::info!("openlist video: mpv loaded the OpenList stream");
                    }
                    self.loaded = true;
                    self.last_change = Instant::now();
                }
                "end-file" => {
                    let reason = value
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    match reason {
                        "error" => {
                            if self.recovering {
                                return true;
                            }
                            return self.recover(writer);
                        }
                        // eof: finished normally; quit: the user closed mpv. Both end the session.
                        "eof" | "quit" => return false,
                        _ => {}
                    }
                }
                _ => {}
            }
            return true;
        }
        let Some(id) = value.get("id").and_then(|v| v.as_u64()) else {
            return true;
        };
        match id {
            OBS_TIME => {
                if let Some(pos) = value.get("data").and_then(|v| v.as_f64()) {
                    self.observe_pos(pos);
                }
            }
            OBS_PAUSE => {
                if let Some(paused) = value.get("data").and_then(|v| v.as_bool()) {
                    self.paused = paused;
                }
            }
            OBS_EOF => {
                if let Some(eof) = value.get("data").and_then(|v| v.as_bool()) {
                    self.eof = eof;
                }
            }
            _ => {}
        }
        true
    }

    /// Records a new playback position: an advance resets the stall timer, and enough advance
    /// after a renewal clears the failure count.
    fn observe_pos(&mut self, pos: f64) {
        if pos.is_nan() || pos < 0.0 {
            return;
        }
        if (pos - self.last_pos).abs() > 0.2 {
            self.last_change = Instant::now();
            if self.failures > 0 && pos >= self.recover_pos + RECOVER_ADVANCE {
                self.failures = 0;
            }
        }
        self.last_pos = pos;
    }

    /// Whether the stream has stalled: loaded, playing, not at EOF, and no position movement.
    fn stall_due(&self) -> bool {
        self.loaded && !self.paused && !self.eof && self.last_change.elapsed() >= STALL
    }

    /// Asks OpenList for a fresh `/d` entry, hands it to mpv, and seeks back. Returns `false`
    /// when the session should stop (renewal gave up or the pipe closed).
    fn recover(&mut self, writer: &File) -> bool {
        if self.recovering {
            return true;
        }
        self.recovering = true;
        let was_paused = self.paused;
        let position = self.last_pos.max(0.0);
        log::info!(
            "openlist video: renewing the link at {position:.1}s (paused {was_paused}, previous failures {})",
            self.failures
        );
        let mut ok = false;

        for attempt in 0..MAX_FAILURES {
            std::thread::sleep(BACKOFF[attempt]);
            let entry = match self.remotes.media_play_entry(&self.url) {                Ok(entry) => entry,
                Err(err) => {
                    self.failures = self.failures.saturating_add(1);
                    log::error!("openlist video: renew link failed (attempt {attempt}): {err}");
                    continue;
                }
            };
            if let Err(err) = send_loadfile(writer, &entry) {
                self.failures = self.failures.saturating_add(1);
                log::error!("openlist video: loadfile failed: {err}");
                continue;
            }
            let Some(rx) = self.rx.as_ref() else {
                self.recovering = false;
                return false;
            };
            match wait_file_loaded(rx, LOAD_WAIT) {
                Ok(()) => {
                    let _ = send_seek(writer, position);
                    if was_paused {
                        let _ = send_pause(writer, true);
                    }
                    log::info!(
                        "openlist video: renewed link loaded on attempt {}, seeking to {position:.1}s (paused {was_paused})",
                        attempt + 1
                    );
                    ok = true;
                    break;
                }
                Err(err) => {
                    self.failures = self.failures.saturating_add(1);
                    log::error!("openlist video: new link did not load: {err}");
                }
            }
        }

        self.recovering = false;
        if ok {
            self.recover_pos = position;
            self.last_change = Instant::now();
            self.eof = false;
            return true;
        }

        log::error!(
            "openlist video: link renewal gave up after {MAX_FAILURES} attempts; keeping mpv as is"
        );
        let title = t!("net.group_openlist").into_owned();
        let text = t!("net.openlist_renew_failed").into_owned();
        crate::platform::tray::notify(&title, &text);
        false
    }
}

/// Reads one JSON line per message off the pipe, until the pipe closes or a read fails.
fn read_lines(file: File, tx: flume::Sender<Value>) {
    let reader = BufReader::new(file);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(line) {
            if tx.send(value).is_err() {
                break;
            }
        }
    }
}

/// Waits for a `file-loaded` event on the reader channel. The main loop is blocked in recovery,
/// so draining the channel here can't race with it.
fn wait_file_loaded(rx: &Receiver<Value>, timeout: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        let remaining = timeout.saturating_sub(start.elapsed());
        match rx.recv_timeout(remaining) {
            Ok(value) => {
                if value.get("event").and_then(|v| v.as_str()) == Some("file-loaded") {
                    return Ok(());
                }
            }
            Err(RecvTimeoutError::Timeout) => return Err("timeout".to_owned()),
            Err(RecvTimeoutError::Disconnected) => return Err("pipe closed".to_owned()),
        }
    }
}

fn send(mut writer: &File, command: Value) -> std::io::Result<()> {
    let mut line = serde_json::to_string(&command).map_err(std::io::Error::other)?;
    line.push('\n');
    writer.write_all(line.as_bytes())
}

fn send_loadfile(writer: &File, url: &str) -> std::io::Result<()> {
    send(writer, json!({"command": ["loadfile", url, "replace"]}))
}

fn send_seek(writer: &File, position: f64) -> std::io::Result<()> {
    send(writer, json!({"command": ["seek", position, "absolute"]}))
}

fn send_pause(writer: &File, pause: bool) -> std::io::Result<()> {
    send(writer, json!({"command": ["set_property", "pause", pause]}))
}
