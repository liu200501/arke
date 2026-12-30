// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Local-network device discovery on Windows, without adding a protocol library.
//!
//! Only the /24 of each local RFC1918 / APIPA IPv4 address is touched: no other subnet, no
//! broadcast, and never the whole internet. Two light probes are used:
//! - TCP 445, Windows' SMB port, tells that a computer is up. It opens and closes the transport;
//!   it does not sign in, list shares, map a drive or keep a session. Shares are still listed
//!   only when the user expands the server in the sidebar, through `NetProbe::shares`. A reverse
//!   WinSock name lookup gives the computer's NetBIOS/DNS host name for its row label; when no
//!   name resolves, the row falls back to its IP.
//! - The OpenList fallback asks a few common ports for `GET /api/public/settings`. A 200 answer
//!   that carries the public OpenList settings keys is an OpenList service node. No credential
//!   is sent, no mounted path is listed and no request body is read past a small fingerprint.
//!
//! mDNS-SD multicast is deliberately not faked here: the standard library wrapped by this
//! codebase has TCP streams but exposes no UDP API in the crates checked in, and WinSock sends
//! no UDP FFI in the repository's own modules. A later adapter can feed `LanFind` from mDNS
//! without changing the app controller or the cache.
//!
//! Every call here blocks on the network and must run on a background thread. Concurrency is
//! bounded by `PROBES_AT_ONCE`, every probe has a short timeout, and `cancel` is consulted
//! between batches as well as before the cycle.

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A device kind the platform probe can report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanKinds {
    /// A host with TCP 445 open (an SMB computer).
    Computer,
    /// An OpenList service answering its public settings fingerprint.
    OpenList,
}

/// One discovery answer. Stable identity is made by the app from the kind, host and port; `name`
/// is the resolved host name, or the dotted IPv4 address when no name resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanFind {
    /// Which kind of node answered.
    pub kind: LanKinds,
    /// Dotted IPv4 address in the local subnet.
    pub host: String,
    /// The port that answered (445 for SMB, the OpenList HTTP port otherwise).
    pub port: u16,
    /// Device name for the sidebar row, never a UNC path or `host:port`.
    pub name: String,
}

/// Connect budget for one probe.
const PROBE_CONNECT: Duration = Duration::from_millis(220);
/// Whole HTTP answer budget after the connect.
const PROBE_ANSWER: Duration = Duration::from_millis(520);
/// At most this many probes run at once.
const PROBES_AT_ONCE: usize = 12;
/// Enough for the public-settings fingerprint; a larger answer is cut off.
const MAX_ANSWER: usize = 16 * 1024;
/// Select wait between tries on a non-blocking stream.
const WAIT_POLL: Duration = Duration::from_millis(40);
/// OpenList's default HTTP port first, then two common deployment ports.
const OPENLIST_PORTS: [u16; 3] = [5244, 8080, 8000];

/// Discovers local hosts and OpenList services on this computer's own local /24 subnets.
/// `openlist` turns the fallback ports on and off. `cancel` stops between probe batches. `None`
/// when this computer has no eligible local IPv4 interface to look from (a silent firewall or
/// missing network); the caller keeps the last snapshot then instead of clearing it. Runs on a
/// background thread.
pub fn discovry(openlist: bool, cancel: &AtomicBool) -> Option<Vec<LanFind>> {
    let locals = super::net::local_ipv4();
    let mut prefixes: Vec<[u8; 3]> = Vec::new();
    for ip in &locals {
        if !on_local_network(ip) {
            continue;
        }
        let prefix = [ip[0], ip[1], ip[2]];
        if !prefixes.contains(&prefix) {
            prefixes.push(prefix);
        }
    }
    prefixes.truncate(4);
    if prefixes.is_empty() {
        return None;
    }
    let mut asks: Vec<Ask> = Vec::new();
    for prefix in &prefixes {
        for d in 1..255u8 {
            let ip = [prefix[0], prefix[1], prefix[2], d];
            if locals.contains(&ip) {
                continue;
            }
            asks.push(Ask {
                ip,
                port: 445,
                kind: LanKinds::Computer,
            });
            if openlist {
                for port in OPENLIST_PORTS {
                    asks.push(Ask {
                        ip,
                        port,
                        kind: LanKinds::OpenList,
                    });
                }
            }
        }
    }
    let mut found: Vec<LanFind> = Vec::new();
    let mut at = 0;
    while at < asks.len() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let end = (at + PROBES_AT_ONCE).min(asks.len());
        let (tx, rx) = flume::unbounded::<(Ask, Option<LanFind>)>();
        let mut launched = 0;
        for i in at..end {
            let ask = asks[i];
            let tell = tx.clone();
            let spawned = std::thread::Builder::new()
                .name("lan-probe".into())
                .spawn(move || {
                    let hit = prope(&ask);
                    let _ = tell.send((ask, hit));
                });
            if spawned.is_ok() {
                launched += 1;
            }
        }
        for _ in 0..launched {
            if let Ok((_, Some(hit))) = rx.recv() {
                if !found
                    .iter()
                    .any(|f: &LanFind| f.kind == hit.kind && f.host == hit.host && f.port == hit.port)
                {
                    found.push(hit);
                }
            }
        }
        at = end;
    }
    Some(found)
}

/// Only RFC1918 private ranges and APIPA: a local interface address in one of these is on the
/// LAN this feature is allowed to look at. Anything else is left alone.
fn on_local_network(ip: &[u8; 4]) -> bool {
    (ip[0] == 10)
        || (ip[0] == 172 && ip[1] >= 16 && ip[1] <= 31)
        || (ip[0] == 192 && ip[1] == 168)
        || (ip[0] == 169 && ip[1] == 254)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ask {
    ip: [u8; 4],
    port: u16,
    kind: LanKinds,
}

/// One probe on its own thread.
fn prope(ask: &Ask) -> Option<LanFind> {
    let host = format!("{}.{}.{}.{}", ask.ip[0], ask.ip[1], ask.ip[2], ask.ip[3]);
    let addr = SocketAddr::new(IpAddr::from(ask.ip), ask.port);
    let mut stream = TcpStream::connect_timeout(&addr, PROBE_CONNECT).ok()?;
    match ask.kind {
        LanKinds::Computer => {
            // The transport answers: an SMB computer. It is closed at once, nothing is signed in.
            Some(LanFind {
                name: host_name(&ask.ip, &host),
                kind: LanKinds::Computer,
                host,
                port: 445,
            })
        }
        LanKinds::OpenList => {
            if prope_openlist(&mut stream, &host, ask.port) {
                Some(LanFind {
                    name: host.clone(),
                    kind: LanKinds::OpenList,
                    host,
                    port: ask.port,
                })
            } else {
                None
            }
        }
    }
}

/// Reverse-looks-up `ip` with WinSock's wide `GetNameInfoW`, asking for the short name and
/// requiring a real name (`NI_NOFQDN | NI_NAMEREQD`). Only called after a probe answered, so
/// reverse DNS is never spent on unused addresses. Falls back to the dotted IP on any failure,
/// and never returns text with a path separator, colon or control character.
fn host_name(ip: &[u8; 4], fallback: &str) -> String {
    use windows::Win32::Networking::WinSock::{
        AF_INET, GetNameInfoW, NI_NAMEREQD, NI_NOFQDN, SOCKADDR_IN, WSADATA, WSAStartup, socklen_t,
    };

    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let mut data = WSADATA::default();
        // SAFETY: data is a valid out pointer. WinSock stays started for the process.
        let started = unsafe { WSAStartup(0x0202, &raw mut data) };
        if started != 0 {
            log::debug!("WinSock did not start: error {started}");
        }
    });

    let addr = SOCKADDR_IN::from(std::net::SocketAddrV4::new(
        std::net::Ipv4Addr::from(*ip),
        0,
    ));
    let mut buf = [0u16; 256];
    // SAFETY: addr lives through the call, its size matches `SOCKADDR_IN`, and buf is a valid
    // mutable slice of 256 UTF-16 code units.
    let status = unsafe {
        GetNameInfoW(
            (&raw const addr).cast(),
            socklen_t(i32::try_from(std::mem::size_of::<SOCKADDR_IN>()).unwrap_or(16)),
            Some(&mut buf),
            None,
            i32::try_from(NI_NOFQDN | NI_NAMEREQD).unwrap_or(0),
        )
    };
    if status != 0 {
        return fallback.to_owned();
    }
    let end = buf.iter().position(|&unit| unit == 0).unwrap_or(buf.len());
    let name = String::from_utf16_lossy(&buf[..end]);
    let short = name.trim().trim_end_matches('.');
    let short = short.split('.').next().unwrap_or("");
    if short.is_empty()
        || short == fallback
        || short
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '/' | ':' | '@'))
    {
        return fallback.to_owned();
    }
    short.to_owned()
}

/// Whether `stream` answers the public OpenList settings fingerprint on this port.
fn prope_openlist(stream: &mut TcpStream, host: &str, port: u16) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let request = format!(
        "GET /api/public/settings HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json, */*\r\nUser-Agent: Arke-lan-discovery\r\nConnection: close\r\n\r\n"
    );
    if !send_all(stream, request.as_bytes()) {
        return false;
    }
    let started = Instant::now();
    let mut answer: Vec<u8> = Vec::new();
    let mut buf = [0u8; 2048];
    while answer.len() < MAX_ANSWER {
        match read_some(stream, &mut buf, &started) {
            Some(0) => break,
            Some(n) => {
                for i in 0..n {
                    answer.push(buf[i]);
                }
            }
            None => break,
        }
    }
    let text = String::from_utf8_lossy(&answer);
    let okay = text.starts_with("HTTP/1.1 200") || text.starts_with("HTTP/1.0 200");
    okay && (text.contains("\"allow_mounted\"") || text.contains("\"allow_indexed\""))
}

/// Writes all of `bytes` before the answer budget runs out.
fn send_all(stream: &mut TcpStream, mut bytes: &[u8]) -> bool {
    let started = Instant::now();
    while !bytes.is_empty() {
        if started.elapsed() > PROBE_ANSWER {
            return false;
        }
        match stream.write(bytes) {
            Ok(0) => return false,
            Ok(n) => {
                bytes = &bytes[n..];
            }
            Err(err) if is_timeout(&err) => {
                if wait_ready(stream, Ready::ToWrite).is_err() {
                    return false;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

/// Reads what is there now; `None` at timeout, error or the budget's end. `Some(0)` is the
/// server closing the connection.
fn read_some(stream: &mut TcpStream, buf: &mut [u8], started: &Instant) -> Option<usize> {
    loop {
        if started.elapsed() > PROBE_ANSWER {
            return None;
        }
        match stream.read(buf) {
            Ok(n) => return Some(n),
            Err(err) if is_timeout(&err) => {
                wait_ready(stream, Ready::ToRead).ok()?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

fn is_timeout(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

#[derive(Clone, Copy)]
enum Ready {
    ToRead,
    ToWrite,
}

/// Waits for `stream` to be ready, at most [`WAIT_POLL`].
fn wait_ready(stream: &TcpStream, ready: Ready) -> std::io::Result<()> {
    use std::os::windows::io::AsRawSocket as _;
    use windows::Win32::Networking::WinSock::{FD_SET, SOCKET, SOCKET_ERROR, TIMEVAL, select};

    let socket = usize::try_from(stream.as_raw_socket()).map_err(std::io::Error::other)?;
    let mut set = FD_SET {
        fd_count: 1,
        ..FD_SET::default()
    };
    set.fd_array[0] = SOCKET(socket);
    let limit = TIMEVAL {
        tv_sec: 0,
        tv_usec: i32::try_from(WAIT_POLL.as_micros()).unwrap_or(40_000),
    };
    let set: *mut FD_SET = &raw mut set;
    let (incoming, outgoing) = match ready {
        Ready::ToRead => (Some(set), None),
        Ready::ToWrite => (None, Some(set)),
    };
    // SAFETY: the set and limit live through the call, and the socket is open: `stream` is
    // borrowed by the caller.
    let result = unsafe { select(0, incoming, outgoing, None, Some(&raw const limit)) };
    if result == SOCKET_ERROR {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only private local-network IPv4 ranges are eligible.
    #[test]
    fn only_local_networks_are_probed() {
        for ip in [
            [192, 168, 1, 20],
            [10, 0, 0, 8],
            [172, 16, 0, 1],
            [172, 31, 255, 254],
            [169, 254, 2, 9],
        ] {
            assert!(on_local_network(&ip), "{ip:?}");
        }
        for ip in [
            [127, 0, 0, 1],
            [172, 15, 0, 1],
            [172, 32, 0, 1],
            [8, 8, 8, 8],
            [192, 169, 1, 1],
            [0, 0, 0, 0],
        ] {
            assert!(!on_local_network(&ip), "{ip:?}");
        }
    }
}
