// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! OpenList as a network drive behind [`Remotes`].
//!
//! OpenList's API is JSON in a `{code,message,data}` envelope over POST (and PUT for an upload);
//! `/api/auth/login/hash` exchanges a user's SHA-256 salted passphrase for a bearer token which
//! goes in the `Authorization` header as it is. With a user name and no passphrase the guest
//! token (empty) is used; with no user name and a secret that secret is taken as a static token.
//!
//! The file tree uses the ordinary [`Remotes`] methods (list, stat, mkdir, rename, delete,
//! download, upload, read head, thumbnail), so copy in and out, moves, renames, new folders,
//! delete, previews and the clipboard work in the explorer as for the other servers. The server's
//! item facts (thumb address, duration in seconds, sign, hash map, encrypted name, mount space
//! and the folder's provider/readme/header/write rights) travel on each [`Entry`]'s `net`.

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use arke_core::remote::{RemoteUrl, Scheme};
use arke_core::{Entry, EntryKind, RemoteFolder, RemoteMeta, RemoteSpace};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use sha2::Digest as _;

use crate::dav::{Body, Progress, Request};
use crate::error::{RemoteError, RemoteResult};

use super::Remotes;

/// Salt OpenList's web client adds to a passphrase before SHA-256 (`utils/hash.ts`).
const HASH_SALT: &str = "https://github.com/alist-org/alist";
/// Largest thumbnailed answer read into memory (a thumbnail is a few KB; none is fetched whole).
const THUMS_MAX: usize = 4 * 1024 * 1024;

/// The `http(s)://host[:port]` origin OpenList's API and relative media addresses live at.
fn http_origin(url: &RemoteUrl) -> String {
    let scheme = if url.scheme == Scheme::OpenList {
        "http"
    } else {
        "https"
    };
    format!("{scheme}://{}", url.host_port())
}

/// A media address the server gave made absolute: `/d/...` on its own origin, `http(s)://...`
/// as it is.
fn resolve(url: &RemoteUrl, address: &str) -> String {
    let address = address.trim();
    if let Some(rest) = address.strip_prefix("//") {
        let scheme = if url.scheme == Scheme::OpenList {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{rest}")
    } else if address.starts_with('/') {
        format!("{}{address}", http_origin(url))
    } else {
        address.to_owned()
    }
}

/// Whether `address` is on `url`'s own OpenList origin (same transport, host and port). Only
/// that origin is ever sent the token; a storage server's signed address is not.
fn same_origin(url: &RemoteUrl, address: &str) -> bool {
    let Some(parsed) = RemoteUrl::parse_input(address) else {
        return false;
    };
    let transport_matches = matches!(
        (url.scheme, parsed.scheme),
        (Scheme::OpenList, Scheme::Dav) | (Scheme::OpenLists, Scheme::Davs)
    );
    transport_matches
        && parsed.user.is_none()
        && parsed.host == url.host
        && parsed.port == url.port
}

/// Characters left as they are in a URL path segment: RFC 3986 unreserved, as
/// [`crate::dav`]'s segment set. Everything else is percent-encoded, mirroring OpenList's
/// `utils.EncodePath` with the `all` flag: split on `/`, escape each segment (`url.PathEscape`),
/// keep the `/` separators.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The VFS path encoded for an OpenList `/d` URL: `/` kept, each segment percent-encoded.
fn encode_d_path(path: &str) -> String {
    let mut out = String::new();
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        out.push('/');
        out.extend(utf8_percent_encode(segment, SEGMENT));
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// The `sign` query value encoded for an OpenList `/d` URL, as the server's
/// `url.QueryEscape` does: unreserved characters left bare, the rest percent-encoded.
fn encode_sign(sign: &str) -> String {
    utf8_percent_encode(sign, SEGMENT).to_string()
}

fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

fn u64_value(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_f64().map(|n| n as u64))
        .unwrap_or(0)
}

fn u64_of(value: &Value, key: &str) -> u64 {
    value.get(key).map_or(0, u64_value)
}

fn f64_of(value: &Value, key: &str) -> f64 {
    value.get(key).map_or(0., |v| {
        v.as_f64()
            .or_else(|| v.as_u64().map(|n| n as f64))
            .unwrap_or(0.)
    })
}

fn bool_of(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool) == Some(true)
}

/// A JSON value as text for showing: strings as they are, anything else as its JSON.
fn shown_value(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| serde_json::to_string(value).unwrap_or_default())
}

/// A server time (`modified`, `created`): RFC-3339/ISO text, Unix seconds or milliseconds.
fn parse_time_text(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(number) = text.parse::<u64>() {
        let secs = if number > 100_000_000_000 {
            number / 1000
        } else {
            number
        };
        return Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    }
    // OpenList is Go: its JSON times are RFC-3339 with `Z` or an offset and often fractional
    // seconds. A bare civil date-time (what older versions wrote) is read as UTC below.
    if text.starts_with("0001-01-01") {
        return None;
    }
    if let Ok(timestamp) = text.parse::<jiff::Timestamp>() {
        return Some(timestamp.into());
    }
    let civil: jiff::civil::DateTime = text.parse().ok()?;
    let timestamp = civil.to_zoned(jiff::tz::TimeZone::UTC).ok()?.timestamp();
    Some(timestamp.into())
}

fn time_of(value: &Value, key: &str) -> Option<SystemTime> {
    let field = value.get(key)?;
    if let Some(text) = field.as_str() {
        parse_time_text(text)
    } else {
        let number = field
            .as_u64()
            .or_else(|| field.as_f64().map(|n| n as u64))?;
        let secs = if number > 100_000_000_000 {
            number / 1000
        } else {
            number
        };
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
    }
}

/// The folder facts out of a `/api/fs/list` `data` object (or a `/api/fs/get` one, which carries
/// the provider and texts but not the write switches).
fn parse_folder(data: &Value) -> Arc<RemoteFolder> {
    let tools: Vec<String> = data
        .get("direct_upload_tools")
        .and_then(|v| v.as_array())
        .map_or_default(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        });
    Arc::new(RemoteFolder {
        provider: text_of(data, "provider"),
        readme: text_of(data, "readme"),
        header: text_of(data, "header"),
        write: bool_of(data, "write"),
        write_content_bypass: bool_of(data, "write_content_bypass"),
        direct_upload_tools: tools,
        has_thumbnails: bool_of(data, "has_thumbnails"),
        total: u64_of(data, "total"),
        raw: serde_json::to_string(data).unwrap_or_default(),
    })
}

/// The item facts out of one `content[]` object (or the item `/api/fs/get` returns).
fn parse_meta(item: &Value, folder: &Arc<RemoteFolder>) -> RemoteMeta {
    let hash_info = item
        .get("hash_info")
        .filter(|v| !v.is_null())
        .map(|v| serde_json::to_string(v).unwrap_or_default())
        .unwrap_or_default();
    let space = item
        .get("mount_details")
        .filter(|v| !v.is_null())
        .map(|d| {
            let mut driver = text_of(d, "driver_name");
            if driver.is_empty() {
                driver.clone_from(&folder.provider);
            }
            RemoteSpace {
                total: u64_of(d, "total_space"),
                free: u64_of(d, "free_space"),
                used: u64_of(d, "used_space"),
                driver,
            }
        });
    let kind_id = u64_of(item, "type");
    RemoteMeta {
        thumb: text_of(item, "thumb"),
        duration_secs: f64_of(item, "duration"),
        type_id: if kind_id > 255 { 255 } else { kind_id as u8 },
        sign: text_of(item, "sign"),
        encrypted_name: text_of(item, "encrypted_name"),
        hashinfo: text_of(item, "hashinfo"),
        hash_info,
        modified_text: item.get("modified").map_or_default(shown_value),
        created_text: item.get("created").map_or_default(shown_value),
        space,
        folder: Some(Arc::clone(folder)),
        raw: serde_json::to_string(item).unwrap_or_default(),
    }
}

/// One `content[]` object as an [`Entry`]. `None` when it has no usable name.
fn parse_item(item: &Value, folder: &Arc<RemoteFolder>) -> Option<Entry> {
    let name = text_of(item, "name");
    if name.is_empty() {
        return None;
    }
    let is_dir = bool_of(item, "is_dir");
    let kind = if is_dir {
        EntryKind::Dir
    } else {
        EntryKind::File
    };
    let size = if is_dir { 0 } else { u64_of(item, "size") };
    let entry = Entry::new(name, kind, size, time_of(item, "modified"), 0)
        .with_created(time_of(item, "created"))
        .with_net(Some(Arc::new(parse_meta(item, folder))));
    Some(entry)
}

/// One `/api/fs/search` answer: `(parent, entry)` pairs and the total the server reports.
fn parse_search_data(data: &Value) -> RemoteResult<(Vec<(String, Entry)>, u64)> {
    let content: &[Value] = match data.get("content") {
        Some(Value::Array(items)) => items.as_slice(),
        Some(Value::Null) | None => &[],
        Some(_) => {
            return Err(RemoteError::Server(
                "OpenList: search answer has no content".into(),
            ));
        }
    };
    let mut items = Vec::with_capacity(content.len());
    for item in content {
        let name = text_of(item, "name");
        if name.is_empty() {
            continue;
        }
        let is_dir = bool_of(item, "is_dir");
        let kind = if is_dir {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        let size = if is_dir { 0 } else { u64_of(item, "size") };
        let kind_id = u64_of(item, "type");
        let meta = RemoteMeta {
            type_id: if kind_id > 255 { 255 } else { kind_id as u8 },
            raw: serde_json::to_string(item).unwrap_or_default(),
            ..Default::default()
        };
        let entry =
            Entry::new(name, kind, size, None, 0).with_net(Some(Arc::new(meta)));
        items.push((text_of(item, "parent"), entry));
    }
    let total = data
        .get("total")
        .map(u64_value)
        .unwrap_or(items.len() as u64);
    Ok((items, total))
}

fn body_bytes(value: &Value) -> RemoteResult<Vec<u8>> {
    serde_json::to_vec(value)
        .map_err(|_| RemoteError::Server("OpenList: cannot write the request JSON".into()))
}

fn envelope_code(root: &Value) -> u64 {
    root.get("code").map_or(0, u64_value)
}

fn envelope_message(root: &Value) -> String {
    let message = text_of(root, "message");
    if message.is_empty() {
        "OpenList refused the request".to_owned()
    } else {
        message
    }
}

/// What an HTTP status means for an OpenList endpoint (business errors come as HTTP 200 with a
/// `code` in the envelope instead).
fn http_status(_method: &str, status: u16) -> RemoteResult<()> {
    match status {
        200..=299 => Ok(()),
        401 => Err(RemoteError::NeedsLogin),
        403 => Err(RemoteError::Denied),
        404 | 410 => Err(RemoteError::NotFound),
        405 => Err(RemoteError::Server(
            "OpenList answered HTTP 405 (method not allowed)".into(),
        )),
        other => Err(RemoteError::Server(format!("OpenList answered HTTP {other}"))),
    }
}

fn business_error(code: u64, message: String) -> RemoteError {
    let lower = message.to_ascii_lowercase();
    match code {
        401 => RemoteError::NeedsLogin,
        403 => {
            if lower.contains("exists") || lower.contains("already") {
                RemoteError::Exists
            } else {
                RemoteError::Denied
            }
        }
        404 | 410 => RemoteError::NotFound,
        _ => {
            // OpenList answers a missing object from a driver as code 500 with the driver's
            // message. Those are the usual spellings; anything else stays a server error.
            if lower.contains("not found")
                || lower.contains("no such file")
                || lower.contains("does not exist")
            {
                RemoteError::NotFound
            } else {
                RemoteError::Server(message)
            }
        }
    }
}

impl Remotes {
    /// Plain HTTP/OpenList carries a credential or token, so it is refused off this computer until
    /// the user allowed that location, exactly as Basic WebDAV over http.
    fn openlist_refuses_plain(&self, url: &RemoteUrl) -> bool {
        url.scheme.is_unencrypted()
            && !self.insecure_allowed(url)
            && !crate::dav::is_loopback(&url.host)
    }

    /// Sends one HTTP request to OpenList's origin. The token, when there is one, is the bare
    /// `Authorization` header value (`middlewares/auth.go`); redirects follow the same allowances
    /// the user gave the location as for WebDAV.
    fn openlist_send(
        &self,
        url: &RemoteUrl,
        method: &'static str,
        endpoint: &str,
        token: Option<&str>,
        content_type: Option<&str>,
        body: Body<'_>,
        out: &mut dyn Write,
        progress: Progress<'_>,
    ) -> RemoteResult<u16> {
        if self.openlist_refuses_plain(url) {
            return Err(RemoteError::Insecure);
        }
        let mut headers: Vec<(&'static str, String)> = Vec::new();
        if let Some(token) = token
            && !token.is_empty()
        {
            headers.push(("Authorization", token.to_owned()));
        }
        if let Some(content_type) = content_type {
            headers.push(("Content-Type", content_type.to_owned()));
        }
        headers.push(("Accept", "application/json, */*".to_owned()));
        self.transport.send(
            Request {
                method,
                url: format!("{}{endpoint}", http_origin(url)),
                headers,
                body,
                elsewhere: self.redirects_allowed(url),
            },
            out,
            progress,
        )
    }

    /// Signs in at `/api/auth/login/hash` with the passphrase of `url` (from this session or
    /// saved) hashed as OpenList's web client hashes it: SHA-256 of `passphrase-salt`, lowercase
    /// hex. `Ok("")` for a guest (a user name without a passphrase) or for a secret given without
    /// a user name, which is used as a static Authorization token itself.
    fn openlist_login(&self, url: &RemoteUrl) -> RemoteResult<String> {
        let Some(user) = &url.user else {
            return Ok(self.auth(url).secret.unwrap_or_default());
        };
        let Some(password) = self.auth(url).secret else {
            return Ok(String::new());
        };
        let salted = format!("{password}-{HASH_SALT}");
        let hashed = arke_core::format::hex(&sha2::Sha256::digest(salted.as_bytes()));
        let payload = json!({
            "username": user.to_owned(), "password": hashed, "otp_code": String::new()
        });
        let bytes = body_bytes(&payload)?;
        let mut out = Vec::new();
        let status = self.openlist_send(
            url,
            "POST",
            "/api/auth/login/hash",
            None,
            Some("application/json; charset=utf-8"),
            Body::Bytes(&bytes[..]),
            &mut out,
            &mut |_| true,
        )?;
        http_status("POST", status)?;
        let root: Value = serde_json::from_slice::<Value>(&out[..])
            .map_err(|_| RemoteError::Server("OpenList: unreadable login answer".into()))?;
        let code = envelope_code(&root);
        if code != 200 {
            let message = envelope_message(&root);
            return if code == 401 || code == 400 {
                Err(RemoteError::LoginFailed)
            } else {
                Err(RemoteError::Server(message))
            };
        }
        let token = root
            .get("data")
            .map_or_default(|data| text_of(data, "token"));
        if token.is_empty() {
            return Err(RemoteError::LoginFailed);
        }
        Ok(token)
    }

    /// The bearer token for `url`'s origin, signing in once and keeping it for the session.
    fn openlist_token(&self, url: &RemoteUrl) -> RemoteResult<String> {
        let origin = url.origin();
        if let Some(token) = self.openlist_tokens.lock().get(&origin).cloned() {
            return Ok(token);
        }
        let token = self.openlist_login(url)?;
        if !token.is_empty() {
            self.openlist_tokens.lock().insert(origin, token.clone());
        }
        Ok(token)
    }

    fn openlist_forget_token(&self, url: &RemoteUrl) {
        self.openlist_tokens.lock().remove(&url.origin());
    }

    /// One JSON API call. A token the server no longer accepts (HTTP or envelope 401) is dropped
    /// and the call is made once more with a fresh sign-in. Returns the whole envelope.
    fn openlist_api(
        &self,
        url: &RemoteUrl,
        method: &'static str,
        endpoint: &str,
        payload: Option<Vec<u8>>,
    ) -> RemoteResult<Value> {
        for attempt in 0..2 {
            let token = self.openlist_token(url)?;
            let mut out = Vec::new();
            let body = match &payload {
                Some(bytes) => Body::Bytes(&bytes[..]),
                None => Body::Empty,
            };
            let status = self.openlist_send(
                url,
                method,
                endpoint,
                Some(token.as_str()),
                match method {
                    "POST" | "PUT" => Some("application/json; charset=utf-8"),
                    _ => None,
                },
                body,
                &mut out,
                &mut |_| true,
            )?;
            if status == 401 && attempt == 0 && url.user.is_some() {
                self.openlist_forget_token(url);
                continue;
            }
            http_status(method, status)?;
            let root: Value = serde_json::from_slice::<Value>(&out[..])
                .map_err(|_| RemoteError::Server("OpenList: unreadable answer".into()))?;
            let code = envelope_code(&root);
            if code == 200 {
                return Ok(root);
            }
            if (code == 401 || code == 403) && attempt == 0 && url.user.is_some() {
                // An expired token, or a folder that wants a fresh sign-in.
                self.openlist_forget_token(url);
                if code == 401 {
                    continue;
                }
            }
            let message = envelope_message(&root);
            return match code {
                401 if url.user.is_some() => Err(RemoteError::LoginFailed),
                401 => Err(RemoteError::NeedsLogin),
                _ => Err(business_error(code, message)),
            };
        }
        Err(RemoteError::LoginFailed)
    }

    fn openlist_data<'a>(root: &'a Value) -> RemoteResult<&'a Value> {
        root.get("data")
            .filter(|data| !data.is_null())
            .ok_or(RemoteError::Server("OpenList: answer has no data".into()))
    }

    /// Searches below `parent` through OpenList's own index (`POST /api/fs/search`). `scope`: 0
    /// all, 1 folders, 2 files. Returns `(parent path, item)` pairs and the server's total count.
    /// Search nodes carry no thumb/duration; their raw JSON stays on `Entry::net` for properties.
    pub fn openlist_search(
        &self,
        url: &RemoteUrl,
        parent: &str,
        keywords: &str,
        scope: u8,
        page: u64,
        per_page: u64,
    ) -> RemoteResult<(Vec<(String, Entry)>, u64)> {
        let payload = json!({
            "parent": parent,
            "keywords": keywords,
            "scope": scope,
            "page": page.max(1),
            "per_page": per_page.max(1)
        });
        let bytes = body_bytes(&payload)?;
        let root = self.openlist_api(url, "POST", "/api/fs/search", Some(bytes))?;
        let data = Self::openlist_data(&root)?;
        parse_search_data(data)
    }

    /// Copies one item to another folder (or name) on the same OpenList server through
    /// `POST /api/fs/copy`; never downloads and uploads again. `overwrite` is only true when the
    /// user chose to replace the target in Arke's conflict dialog.
    pub fn openlist_copy(
        &self,
        from: &RemoteUrl,
        to: &RemoteUrl,
        overwrite: bool,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        if !from.scheme.is_openlist() || !from.same_origin(to) {
            return Err(RemoteError::Unsupported);
        }
        if from.path == to.path {
            return Err(RemoteError::Exists);
        }
        let Some(from_parent) = from.parent() else {
            return Err(RemoteError::Denied);
        };
        let Some(to_parent) = to.parent() else {
            return Err(RemoteError::Denied);
        };
        let Some(old_name) = from.name().map(str::to_owned) else {
            return Err(RemoteError::Denied);
        };
        let Some(new_name) = to.name().map(str::to_owned) else {
            return Err(RemoteError::Denied);
        };
        if old_name == new_name {
            self.openlist_copy_move_request(
                from,
                &from_parent.path,
                &to_parent.path,
                &old_name,
                overwrite,
                "/api/fs/copy",
                "copy",
                sink,
            )?;
        } else {
            // `/api/fs/copy` only takes names under the source directory. For a duplicate or a
            // renamed copy, copy into a temporary folder on the destination, rename it there, and
            // move it into place with OpenList's own move: no bytes go through this PC.
            let temp = self.openlist_temp_dir(&to_parent)?;
            let result: RemoteResult<()> = (|| {
                self.openlist_copy_move_request(
                    from,
                    &from_parent.path,
                    &temp.path,
                    &old_name,
                    false,
                    "/api/fs/copy",
                    "copy",
                    sink,
                )?;
                let inside = temp.join(&old_name);
                self.openlist_rename_named(&inside, &new_name, false)?;
                let staged = temp.join(&new_name);
                self.openlist_copy_move_request(
                    &staged,
                    &temp.path,
                    &to_parent.path,
                    &new_name,
                    overwrite,
                    "/api/fs/move",
                    "move",
                    sink,
                )?;
                Ok(())
            })();
            let _ = self.openlist_delete(&temp, &super::NoProgress);
            result?;
        }
        self.openlist_thumbnails.lock().clear();
        Ok(())
    }

    /// Moves one file or folder on the same OpenList server through `POST /api/fs/move`.
    /// OpenList's move handles a directory with everything below it and a batch of names.
    pub fn openlist_move(
        &self,
        from: &RemoteUrl,
        to: &RemoteUrl,
        overwrite: bool,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        if !from.scheme.is_openlist() || !from.same_origin(to) {
            return Err(RemoteError::Unsupported);
        }
        if from.path == to.path {
            return Ok(());
        }
        let Some(from_parent) = from.parent() else {
            return Err(RemoteError::Denied);
        };
        let Some(to_parent) = to.parent() else {
            return Err(RemoteError::Denied);
        };
        let Some(old_name) = from.name().map(str::to_owned) else {
            return Err(RemoteError::Denied);
        };
        let Some(new_name) = to.name().map(str::to_owned) else {
            return Err(RemoteError::Denied);
        };
        if from_parent.path == to_parent.path {
            self.openlist_rename_named(from, &new_name, overwrite)?;
        } else if old_name != new_name {
            // Rename in the source folder first, then move under the final name. This avoids a
            // same-named item already in the destination (the usual "keep both" case) blocking
            // the move. If the source folder already has the new name, fall back to moving the
            // old name and renaming in the destination.
            match self.openlist_rename_named(from, &new_name, false) {
                Ok(()) => {
                    let renamed = from_parent.join(&new_name);
                    let result = self.openlist_copy_move_request(
                        &renamed,
                        &from_parent.path,
                        &to_parent.path,
                        &new_name,
                        overwrite,
                        "/api/fs/move",
                        "move",
                        sink,
                    );
                    if result.is_err() {
                        let _ = self.openlist_rename_named(&renamed, &old_name, false);
                    }
                    result?;
                }
                Err(RemoteError::Exists) => {
                    self.openlist_copy_move_request(
                        from,
                        &from_parent.path,
                        &to_parent.path,
                        &old_name,
                        false,
                        "/api/fs/move",
                        "move",
                        sink,
                    )?;
                    let moved = to_parent.join(&old_name);
                    self.openlist_rename_named(&moved, &new_name, overwrite)?;
                }
                Err(err) => return Err(err),
            }
        } else {
            self.openlist_copy_move_request(
                from,
                &from_parent.path,
                &to_parent.path,
                &old_name,
                overwrite,
                "/api/fs/move",
                "move",
                sink,
            )?;
        }
        self.openlist_thumbnails.lock().clear();
        Ok(())
    }

    /// OpenList's aggregate move: moves every file in `from` and its subfolders into `to`
    /// (`POST /api/fs/recursive_move`). This is not the same as moving a folder itself; Arke's
    /// ordinary cut/paste and drag/drop of folders use [`Self::openlist_move`].
    pub fn openlist_recursive_move(
        &self,
        from: &RemoteUrl,
        to: &RemoteUrl,
        conflict_policy: &str,
    ) -> RemoteResult<()> {
        if !from.scheme.is_openlist() || !from.same_origin(to) {
            return Err(RemoteError::Unsupported);
        }
        let payload = json!({
            "src_dir": from.path.clone(),
            "dst_dir": to.path.clone(),
            "conflict_policy": conflict_policy
        });
        let bytes = body_bytes(&payload)?;
        self.openlist_api(from, "POST", "/api/fs/recursive_move", Some(bytes))?;
        self.openlist_thumbnails.lock().clear();
        Ok(())
    }

    fn openlist_rename_named(
        &self,
        from: &RemoteUrl,
        new_name: &str,
        overwrite: bool,
    ) -> RemoteResult<()> {
        let payload = json!({
            "path": from.path.clone(),
            "name": new_name,
            "overwrite": overwrite,
            "follow_seed": false
        });
        let bytes = body_bytes(&payload)?;
        self.openlist_api(from, "POST", "/api/fs/rename", Some(bytes))?;
        Ok(())
    }

    fn openlist_temp_dir(&self, parent: &RemoteUrl) -> RemoteResult<RemoteUrl> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        for _ in 0..8 {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = parent.join(&format!("arke-copy-tmp-{stamp}-{n}"));
            match self.openlist_mkdir(&dir) {
                Ok(()) => return Ok(dir),
                Err(RemoteError::Exists) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(RemoteError::Exists)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one copy/move request: origin, source and destination folder, name, overwrite and task kind"
    )]
    fn openlist_copy_move_request(
        &self,
        origin: &RemoteUrl,
        src_dir: &str,
        dst_dir: &str,
        name: &str,
        overwrite: bool,
        endpoint: &str,
        task_kind: &str,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        let payload = json!({
            "src_dir": src_dir,
            "dst_dir": dst_dir,
            "names": vec![name],
            "overwrite": overwrite,
            "skip_existing": false,
            "merge": false,
            "follow_seed": false
        });
        let bytes = body_bytes(&payload)?;
        let root = self.openlist_api(origin, "POST", endpoint, Some(bytes))?;
        let data = Self::openlist_data(&root)?;
        self.openlist_wait_tasks(origin, task_kind, data, sink)
    }

    /// `/api/fs/copy` and `/api/fs/move` may answer immediately or start background tasks. Wait
    /// for each task so the explorer relists only after the copy/move is really complete, and
    /// surface its failure (or a user cancel) as a native operation error.
    fn openlist_wait_tasks(
        &self,
        url: &RemoteUrl,
        task_kind: &str,
        data: &Value,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        let Some(tasks) = data.get("tasks").and_then(Value::as_array) else {
            return Ok(());
        };
        for task in tasks {
            let id = text_of(task, "id");
            if id.is_empty() {
                continue;
            }
            let endpoint = format!("/api/task/{task_kind}/info?tid={id}");
            let mut done = false;
            for _ in 0..1800 {
                if sink.cancelled() {
                    return Err(RemoteError::Cancelled);
                }
                let root = self.openlist_api(url, "POST", &endpoint, None)?;
                let info = Self::openlist_data(&root)?;
                match u64_of(info, "state") {
                    2 => {
                        done = true;
                        break;
                    }
                    4 => return Err(RemoteError::Cancelled),
                    7 => {
                        let message = text_of(info, "error");
                        return Err(if message.is_empty() {
                            RemoteError::Server("OpenList task failed".into())
                        } else {
                            RemoteError::Server(message)
                        });
                    }
                    _ => {}
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            if !done {
                return Err(RemoteError::Timeout);
            }
        }
        Ok(())
    }

    /// Renames several items of one folder in one request (`POST /api/fs/batch_rename`), as the
    /// explorer's multi-selection rename does for a local folder. Pairs are `(source, new name)`.
    pub fn openlist_batch_rename(
        &self,
        dir: &RemoteUrl,
        items: &[(String, String)],
    ) -> RemoteResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        if !dir.scheme.is_openlist() {
            return Err(RemoteError::Unsupported);
        }
        let rename_objects: Vec<Value> = items
            .iter()
            .map(|(src_name, new_name)| {
                json!({"src_name": src_name, "new_name": new_name})
            })
            .collect();
        let payload = json!({
            "src_dir": dir.path.clone(),
            "rename_objects": rename_objects
        });
        let bytes = body_bytes(&payload)?;
        self.openlist_api(dir, "POST", "/api/fs/batch_rename", Some(bytes))?;
        self.openlist_thumbnails.lock().clear();
        Ok(())
    }

    /// Lists one OpenList folder (`POST /api/fs/list`). `per_page` 0 asks the server for the whole
    /// folder (its `PageReq::Validate` takes anything under 1 as everything). The thumb address of
    /// every item is kept for [`Remotes::thumbnail`], so a grid never calls `fs/get` for one.
    pub(crate) fn openlist_list(&self, url: &RemoteUrl) -> RemoteResult<Vec<Entry>> {
        let payload = json!({
            "path": url.path.clone(),
            "password": String::new(),
            "page": 1u64,
            "per_page": 0u64,
            "refresh": false
        });
        let bytes = body_bytes(&payload)?;
        let root = self.openlist_api(url, "POST", "/api/fs/list", Some(bytes))?;
        let data = Self::openlist_data(&root)?;
        let folder = parse_folder(data);
        // Go writes a nil slice as null: an empty folder comes as `content: null`.
        let content: &[Value] = match data.get("content") {
            Some(Value::Array(items)) => items.as_slice(),
            Some(Value::Null) | None => &[],
            Some(_) => {
                return Err(RemoteError::Server(
                    "OpenList: list answer has no content".into(),
                ));
            }
        };
        let mut entries = Vec::new();
        let mut thumbs = self.openlist_thumbnails.lock();
        for item in content.iter() {
            if let Some(entry) = parse_item(item, &folder) {
                let thumb = entry
                    .net
                    .as_ref()
                    .map_or_default(|meta| meta.thumb.clone());
                let key = url.join(&entry.name).to_string();
                thumbs.insert(key, thumb);
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    /// One item (`POST /api/fs/get`). Besides the item itself the answer's `raw_url`, `related`,
    /// `provider` and texts are in its raw JSON on `net`.
    pub(crate) fn openlist_stat(&self, url: &RemoteUrl) -> RemoteResult<Entry> {
        let payload = json!({"path": url.path.clone(), "password": String::new()});
        let bytes = body_bytes(&payload)?;
        let root = self.openlist_api(url, "POST", "/api/fs/get", Some(bytes))?;
        let data = Self::openlist_data(&root)?;
        let folder = parse_folder(data);
        let is_dir = bool_of(data, "is_dir");
        let mut name = text_of(data, "name");
        if name.is_empty() {
            name = url.name().map_or_else(|| url.host.clone(), |n| n.to_owned());
        }
        let kind = if is_dir {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        let size = if is_dir { 0 } else { u64_of(data, "size") };
        let entry = Entry::new(name, kind, size, time_of(data, "modified"), 0)
            .with_created(time_of(data, "created"))
            .with_net(Some(Arc::new(parse_meta(data, &folder))));
        if let Some(thumb) = entry.net.as_ref().map(|meta| meta.thumb.clone()) {
            self.openlist_thumbnails
                .lock()
                .insert(url.to_string(), thumb);
        }
        Ok(entry)
    }

    /// The server's download address for a file: `/api/fs/get`'s `raw_url` (an absolute storage
    /// address, or `/p/...` or `/d/...` on the OpenList origin).
    pub(crate) fn openlist_raw_url(&self, url: &RemoteUrl) -> RemoteResult<String> {
        let payload = json!({"path": url.path.clone(), "password": String::new()});
        let bytes = body_bytes(&payload)?;
        let root = self.openlist_api(url, "POST", "/api/fs/get", Some(bytes))?;
        let data = Self::openlist_data(&root)?;
        let raw = text_of(data, "raw_url");
        if raw.is_empty() {
            return Err(RemoteError::Server("OpenList gave no download address".into()));
        }
        Ok(resolve(url, &raw))
    }

    /// The OpenList `/d` media entry for a video: what a player is handed so an expired signed link
    /// can be renewed again without closing the player (#17, #19).
    ///
    /// A `raw_url` already on the OpenList origin (a `/p/...` or `/d/...` address after the web
    /// proxy was enabled) is resolved as-is, unchanged. A third-party direct link is wrapped in
    /// OpenList's own `/d/<encoded VFS path>`; the `sign` the server returned is appended only when
    /// non-empty. OpenList leaves `sign` empty when no sign is required (`SignAll` off, the storage
    /// has `enable_sign` off and the object has no password cover), so omitting it here matches
    /// that real check (`server/middlewares/down.go` `needSign`).
    pub(crate) fn openlist_play_entry(&self, url: &RemoteUrl) -> RemoteResult<String> {
        let payload = json!({"path": url.path.clone(), "password": String::new()});
        let bytes = body_bytes(&payload)?;
        let root = self.openlist_api(url, "POST", "/api/fs/get", Some(bytes))?;
        let data = Self::openlist_data(&root)?;
        let raw = text_of(data, "raw_url");
        let sign = text_of(data, "sign");
        if !raw.is_empty() {
            let resolved = resolve(url, &raw);
            if same_origin(url, &resolved) {
                return Ok(resolved);
            }
        }
        // Third-party direct link (or the server gave no raw_url): hand the player the OpenList
        // `/d` redirect entry instead, so a later renewal goes back through OpenList.
        let mut out = format!("{}/d{}", http_origin(url), encode_d_path(&url.path));
        if !sign.is_empty() {
            out.push_str("?sign=");
            out.push_str(&encode_sign(&sign));
        }
        Ok(out)
    }

    /// Sends a GET to a media/download address. Only the OpenList origin gets the bearer token;
    /// a storage server the address leads to is never sent it.
    fn openlist_get(
        &self,
        url: &RemoteUrl,
        address: &str,
        out: &mut dyn Write,
        progress: Progress<'_>,
    ) -> RemoteResult<u16> {
        if self.openlist_refuses_plain(url) {
            return Err(RemoteError::Insecure);
        }
        let address = resolve(url, address);
        let same = same_origin(url, &address);
        let token = if same {
            Some(self.openlist_token(url)?)
        } else {
            None
        };
        let mut headers: Vec<(&'static str, String)> = Vec::new();
        if let Some(token) = &token
            && !token.is_empty()
        {
            headers.push(("Authorization", token.to_owned()));
        }
        let status = self.transport.send(
            Request {
                method: "GET",
                url: address,
                headers,
                body: Body::Empty,
                elsewhere: self.redirects_allowed(url),
            },
            out,
            progress,
        )?;
        Ok(status)
    }

    /// Up to `len` bytes from the start of a file, for text previews. The download is let go
    /// once enough arrived, so a large file is never fetched whole for its head.
    pub(crate) fn openlist_read_head(
        &self,
        url: &RemoteUrl,
        len: u64,
    ) -> RemoteResult<Vec<u8>> {
        let raw = self.openlist_raw_url(url)?;
        let limit = usize::try_from(len).unwrap_or(usize::MAX).max(1);
        let mut out = Vec::new();
        let mut cut = false;
        let mut progress = |got: u64| {
            if got as usize > limit {
                cut = true;
                false
            } else {
                true
            }
        };
        let status = self.openlist_get(url, &raw, &mut out, &mut progress);
        match status {
            Ok(status) => http_status("GET", status)?,
            Err(RemoteError::Cancelled) if cut => {}
            Err(err) => return Err(err),
        }
        out.truncate(limit);
        Ok(out)
    }

    /// Streams a file to `out`, in order, as it arrives; stops when `sink` cancels or says so.
    pub(crate) fn openlist_download(
        &self,
        url: &RemoteUrl,
        out: &mut dyn Write,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        if sink.cancelled() {
            return Err(RemoteError::Cancelled);
        }
        let raw = self.openlist_raw_url(url)?;
        let mut last = 0u64;
        let mut progress = |got: u64| {
            if got > last {
                sink.add_bytes(got - last);
                last = got;
            }
            !sink.cancelled()
        };
        let status = self.openlist_get(url, &raw, out, &mut progress)?;
        http_status("GET", status)
    }

    /// The server's own thumbnail bytes for an item (`content[].thumb`, or `thumb` from `fs/get`
    /// when no listing was read yet). Nothing of the item itself is read, and no frame is taken
    /// from a video: this is only the picture address the server gave, fetched with the token
    /// when it is on the OpenList origin. `Ok(None)` when the server has none for the item.
    pub(crate) fn openlist_thumbnail(
        &self,
        url: &RemoteUrl,
    ) -> RemoteResult<Option<Vec<u8>>> {
        let key = url.to_string();
        let cached = self.openlist_thumbnails.lock().get(&key).cloned();
        let thumb = match cached {
            Some(thumb) => thumb,
            None => {
                let payload = json!({"path": url.path.clone(), "password": String::new()});
                let bytes = body_bytes(&payload)?;
                let root = self.openlist_api(url, "POST", "/api/fs/get", Some(bytes))?;
                let data = Self::openlist_data(&root)?;
                let thumb = text_of(data, "thumb");
                self.openlist_thumbnails
                    .lock()
                    .insert(key, thumb.clone());
                thumb
            }
        };
        if thumb.is_empty() {
            return Ok(None);
        }
        let mut out = Vec::new();
        let status = self.openlist_get(url, &thumb, &mut out, &mut |_| true)?;
        http_status("GET", status)?;
        if out.len() > THUMS_MAX {
            return Err(RemoteError::TooLarge);
        }
        Ok(Some(out))
    }

    /// Makes a folder (`POST /api/fs/mkdir`). A name already taken is [`RemoteError::Exists`], as
    /// the explorer's folder copies expect.
    pub(crate) fn openlist_mkdir(&self, url: &RemoteUrl) -> RemoteResult<()> {
        if self.openlist_stat(url).is_ok() {
            return Err(RemoteError::Exists);
        }
        let payload = json!({"path": url.path.clone()});
        let bytes = body_bytes(&payload)?;
        self.openlist_api(url, "POST", "/api/fs/mkdir", Some(bytes))?;
        Ok(())
    }

    /// Renames on the same server (`/api/fs/rename`) or moves between folders of it
    /// (`/api/fs/move`, and a rename after it when the name changes too). Never overwrites.
    pub(crate) fn openlist_rename(
        &self,
        from: &RemoteUrl,
        to: &RemoteUrl,
    ) -> RemoteResult<()> {
        self.openlist_move(from, to, false, &super::NoProgress)
    }

    /// Deletes items (`POST /api/fs/remove`); a folder goes with everything in it, as OpenList's
    /// remove does. The explorer has confirmed already.
    pub(crate) fn openlist_delete(
        &self,
        url: &RemoteUrl,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        if sink.cancelled() {
            return Err(RemoteError::Cancelled);
        }
        let Some(name) = url.name().map(str::to_owned) else {
            return Err(RemoteError::Denied);
        };
        let Some(parent) = url.parent() else {
            return Err(RemoteError::Denied);
        };
        let payload = json!({
            "dir": parent.path.clone(),
            "names": vec![name],
            "follow_seed": false
        });
        let bytes = body_bytes(&payload)?;
        self.openlist_api(url, "POST", "/api/fs/remove", Some(bytes))?;
        // Forgotten thumb addresses: a later grid asks the server for fresh ones.
        self.openlist_thumbnails.lock().clear();
        sink.add_bytes(0);
        Ok(())
    }

    /// Uploads through `PUT /api/fs/put` with the path in `File-Path` (percent-encoded), as the
    /// web client sends it. The body is streamed from `reader`; no whole file is put in memory.
    pub(crate) fn openlist_upload(
        &self,
        url: &RemoteUrl,
        reader: &mut dyn Read,
        len: u64,
        sink: &dyn super::TransferSink,
    ) -> RemoteResult<()> {
        if self.openlist_refuses_plain(url) {
            return Err(RemoteError::Insecure);
        }
        let token = self.openlist_token(url)?;
        let mut headers: Vec<(&'static str, String)> = Vec::new();
        if !token.is_empty() {
            headers.push(("Authorization", token));
        }
        headers.push(("File-Path", crate::dav::encoded_path(&url.path)));
        headers.push(("Overwrite", "true".to_owned()));
        headers.push(("X-File-Size", len.to_string()));
        let mut last = 0u64;
        let mut progress = |sent: u64| {
            if sent > last {
                sink.add_bytes(sent - last);
                last = sent;
            }
            !sink.cancelled()
        };
        let mut out = Vec::new();
        let status = self.transport.send(
            Request {
                method: "PUT",
                url: format!("{}/api/fs/put", http_origin(url)),
                headers,
                body: Body::Stream { reader, len },
                elsewhere: self.redirects_allowed(url),
            },
            &mut out,
            &mut progress,
        )?;
        if status == 401 {
            self.openlist_forget_token(url);
            return Err(RemoteError::LoginFailed);
        }
        http_status("PUT", status)?;
        let root: Value = serde_json::from_slice::<Value>(&out[..])
            .map_err(|_| RemoteError::Server("OpenList: unreadable upload answer".into()))?;
        let code = envelope_code(&root);
        if code == 200 {
            return Ok(());
        }
        let message = envelope_message(&root);
        if code == 401 {
            self.openlist_forget_token(url);
            return if url.user.is_some() {
                Err(RemoteError::LoginFailed)
            } else {
                Err(RemoteError::NeedsLogin)
            };
        }
        Err(business_error(code, message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_addresses_are_made_absolute_on_the_openlist_origin() {
        let url = RemoteUrl::from_path(std::path::Path::new(
            "openlists://u@ol.example/drv/a.jpg",
        ))
        .unwrap();
        assert_eq!(
            resolve(&url, "/d/drv/a.jpg?sign=abc"),
            "https://ol.example/d/drv/a.jpg?sign=abc"
        );
        assert_eq!(
            resolve(&url, "https://cdn.example.net/a.jpg?sign=abc"),
            "https://cdn.example.net/a.jpg?sign=abc"
        );
        let plain = RemoteUrl::from_path(std::path::Path::new("openlist://ol.example:5244/drv"))
            .unwrap();
        assert_eq!(resolve(&plain, "/.thumbnails/a.webp"), "http://ol.example:5244/.thumbnails/a.webp");
    }

    /// The shape of a `/api/fs/list` answer: every mapped field reaches the entry, the folder
    /// facts are shared, and a field Arke has no name for stays in the raw JSON.
    #[test]
    fn an_item_carries_every_fact_the_server_listed() {
        let folder = parse_folder(&json!({
            "total": 9u64, "readme": "# docs", "header": "hi", "write": true,
            "write_content_bypass": false, "provider": "OpenList",
            "has_thumbnails": true, "direct_upload_tools": ["HttpDirect"],
            "unknown_folder_field": 7u64
        }));
        assert_eq!(folder.provider.as_str(), "OpenList");
        assert!(folder.write && folder.has_thumbnails && !folder.write_content_bypass);
        assert_eq!(folder.total, 9);
        assert_eq!(folder.direct_upload_tools, vec!["HttpDirect".to_owned()]);
        assert!(folder.raw.contains("unknown_folder_field"));
        let entry = parse_item(
            &json!({
                "name": "trip.mp4", "size": 1024u64, "is_dir": false,
                "modified": "2026-01-02T03:04:05", "created": "2026-01-01T00:00:00",
                "sign": "s1", "thumb": "/d/trip.mp4?sign=s1", "type": 2u64,
                "hashinfo": "SHA-256", "hash_info": {"sha256": "aa"},
                "duration": 93.5, "encrypted_name": "cipher.bin",
                "mount_details": {"total_space": 1000u64, "free_space": 400u64,
                    "used_space": 600u64, "driver_name": "115"},
                "not_mapped_yet": {"a": 1u64}
            }),
            &folder,
        )
        .unwrap();
        assert_eq!(&*entry.name, "trip.mp4");
        assert_eq!(entry.kind, EntryKind::File);
        assert_eq!((entry.size, entry.net_duration_millis()), (1024, Some(93_500)));
        assert!(entry.modified.is_some() && entry.created.is_some());
        let net = entry.net.as_ref().unwrap();
        assert_eq!(net.thumb.as_str(), "/d/trip.mp4?sign=s1");
        assert_eq!((net.sign.as_str(), net.encrypted_name.as_str()), ("s1", "cipher.bin"));
        assert_eq!(net.hashinfo.as_str(), "SHA-256");
        assert_eq!(net.hash_info.as_str(), r#"{"sha256":"aa"}"#);
        assert_eq!(net.type_id, 2);
        assert!(net.raw.contains("not_mapped_yet"));
        assert!(net.hash_info.contains("sha256"));
        let space = net.space.as_ref().unwrap();
        assert_eq!((space.total, space.free, space.used), (1000, 400, 600));
        assert_eq!(space.driver.as_str(), "115");
        assert_eq!(net.folder.as_ref().unwrap().readme.as_str(), "# docs");
        let dir = parse_item(
            &json!({"name": "photos", "size": 77u64, "is_dir": true, "type": 1u64}),
            &folder,
        )
        .unwrap();
        assert_eq!((dir.kind, dir.size), (EntryKind::Dir, 0), "folders have no byte size");
        assert_eq!(dir.net_duration_millis(), None);
        assert!(parse_item(&json!({"name": "", "is_dir": false}), &folder).is_none());
    }

    #[test]
    fn server_times_in_several_forms_are_understood() {
        let iso = parse_time_text("2026-01-02T03:04:05").unwrap();
        let expected = SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_323_045);
        assert_eq!(iso, expected);
        assert_eq!(
            parse_time_text("1767323045").unwrap(),
            expected,
            "Unix seconds"
        );
        assert_eq!(
            parse_time_text("1767323045000").unwrap(),
            expected,
            "Unix milliseconds"
        );
        assert_eq!(
            parse_time_text("2026-01-02T03:04:05.5Z").unwrap(),
            expected + Duration::from_millis(500),
            "RFC-3339 with an offset suffix"
        );
        assert_eq!(
            parse_time_text("2026-01-02T11:04:05+08:00").unwrap(),
            expected,
            "RFC-3339 with a time zone offset"
        );
        assert_eq!(parse_time_text("0001-01-01T00:00:00Z"), None);
        assert_eq!(parse_time_text(""), None);
        assert_eq!(parse_time_text("not a date"), None);
    }

    #[test]
    fn a_credential_stays_on_its_own_openlist_origin() {
        let secure = RemoteUrl::from_path(std::path::Path::new(
            "openlists://ol.example:8443/drv/a.jpg",
        ))
        .unwrap();
        assert!(same_origin(&secure, "https://ol.example:8443/drv/a.jpg?sign=s"));
        assert!(!same_origin(&secure, "https://ol.example:8443.evil.test/a.jpg"));
        assert!(!same_origin(&secure, "https://ol.example:9443/a.jpg"));
        assert!(!same_origin(&secure, "http://ol.example:8443/a.jpg"));
        assert!(!same_origin(&secure, "https://cdn.example.net/a.jpg"));
        let plain = RemoteUrl::from_path(std::path::Path::new(
            "openlist://ol.example/drv/a.jpg",
        ))
        .unwrap();
        assert!(same_origin(&plain, "http://ol.example:80/drv/a.jpg"));
    }

    #[test]
    fn server_errors_name_a_missing_or_taken_item() {
        assert!(matches!(
            business_error(500, "object not found".into()),
            RemoteError::NotFound
        ));
        assert!(matches!(
            business_error(403, "file [trip.mp4] exists".into()),
            RemoteError::Exists
        ));
        assert!(matches!(
            business_error(403, "permission denied".into()),
            RemoteError::Denied
        ));
        assert!(matches!(
            business_error(500, "driver exploded".into()),
            RemoteError::Server(_)
        ));
    }

    #[test]
    fn search_nodes_keep_their_parent_and_total() {
        let (items, total) = parse_search_data(&json!({
            "content": [
                {"parent": "/drive/sub", "name": "trip.mp4", "is_dir": false,
                 "size": 2048u64, "type": 2u64},
                {"parent": "/drive", "name": "photos", "is_dir": true, "type": 1u64}
            ],
            "total": 17u64
        }))
        .unwrap();
        assert_eq!(total, 17);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0.as_str(), "/drive/sub");
        assert_eq!(&*items[0].1.name, "trip.mp4");
        assert_eq!(items[0].1.size, 2048);
        assert_eq!(items[0].1.net.as_ref().unwrap().type_id, 2);
        assert_eq!(items[1].0.as_str(), "/drive");
        assert_eq!(items[1].1.kind, EntryKind::Dir);
        let (empty, total) = parse_search_data(&json!({"content": null, "total": 0u64})).unwrap();
        assert!(empty.is_empty() && total == 0);
    }

    struct Script {
        seen: parking_lot::Mutex<Vec<(String, String, Vec<u8>)>>,
        reply: parking_lot::Mutex<Vec<(u16, Vec<u8>)>>,
    }

    impl crate::dav::Transport for Script {
        fn send(
            &self,
            request: crate::dav::Request<'_>,
            out: &mut dyn std::io::Write,
            _: crate::dav::Progress<'_>,
        ) -> RemoteResult<u16> {
            let body = match request.body {
                crate::dav::Body::Bytes(bytes) => bytes.to_vec(),
                crate::dav::Body::Empty | crate::dav::Body::Stream { .. } => Vec::new(),
            };
            self.seen
                .lock()
                .push((request.method.to_owned(), request.url, body));
            let (status, bytes) = self.reply.lock().remove(0);
            std::io::Write::write_all(out, &bytes)?;
            Ok(status)
        }
    }

    fn remotes_with(replies: Vec<Value>) -> (Arc<Remotes>, Arc<Script>) {
        let script = Arc::new(Script {
            seen: parking_lot::Mutex::new(Vec::new()),
            reply: parking_lot::Mutex::new(
                replies
                    .into_iter()
                    .map(|value| (200, serde_json::to_vec(&value).unwrap()))
                    .collect(),
            ),
        });
        let transport: Arc<dyn crate::dav::Transport> = script.clone();
        let remotes = Remotes::new(crate::hub::RemotesConfig {
            known_hosts: None,
            cache_dir: std::env::temp_dir().join("arke-openlist-unit"),
            secrets: Arc::new(crate::creds::NoSecrets),
            transport,
            portable: Arc::new(crate::mtp::NoDevices),
        });
        (remotes, script)
    }

    #[test]
    fn search_and_same_server_copy_use_the_openlist_endpoints() {
        let (remotes, script) = remotes_with(vec![
            json!({"code": 200, "message": "success", "data": {
                "content": [{"parent": "/drive", "name": "trip.mp4", "is_dir": false,
                             "size": 9u64, "type": 2u64}],
                "total": 1u64
            }}),
            json!({"code": 200, "message": "success", "data": {
                "message": "Copy operations completed immediately"
            }}),
            json!({"code": 200, "message": "success", "data": null}),
        ]);
        let root = RemoteUrl::from_path(std::path::Path::new(
            "openlists://ol.example/drive",
        ))
        .unwrap();
        let (items, total) = remotes
            .openlist_search(&root, "/drive", "trip", 0, 1, 100)
            .unwrap();
        assert_eq!((items.len(), total), (1, 1));
        assert_eq!(&*items[0].1.name, "trip.mp4");
        let to = root.join("sub/trip.mp4");
        remotes
            .openlist_copy(&root.join("trip.mp4"), &to, false, &crate::hub::NoProgress)
            .unwrap();
        remotes
            .openlist_batch_rename(
                &root,
                &[("trip.mp4".to_owned(), "clip.mp4".to_owned())],
            )
            .unwrap();
        let seen = script.seen.lock();
        assert_eq!(seen.len(), 3);
        assert!(seen[0].1.ends_with("/api/fs/search"));
        let search: Value = serde_json::from_slice(&seen[0].2).unwrap();
        assert_eq!(search["parent"], "/drive");
        assert_eq!(search["keywords"], "trip");
        assert_eq!((search["scope"].as_u64(), search["page"].as_u64()), (Some(0), Some(1)));
        assert_eq!(search["per_page"].as_u64(), Some(100));
        assert!(seen[1].1.ends_with("/api/fs/copy"));
        let copy: Value = serde_json::from_slice(&seen[1].2).unwrap();
        assert_eq!(copy["src_dir"], "/drive");
        assert_eq!(copy["dst_dir"], "/drive/sub");
        assert_eq!(copy["names"], json!(["trip.mp4"]));
        assert_eq!(copy["overwrite"], false);
        assert!(seen[2].1.ends_with("/api/fs/batch_rename"));
        let batch: Value = serde_json::from_slice(&seen[2].2).unwrap();
        assert_eq!(batch["src_dir"], "/drive");
        assert_eq!(batch["rename_objects"][0]["src_name"], "trip.mp4");
        assert_eq!(batch["rename_objects"][0]["new_name"], "clip.mp4");
    }

    /// `/d` path encoding mirrors OpenList's `utils.EncodePath`: the `/` separators stay, each
    /// segment is escaped; spaces, `?`, `#`, `%` and non-ASCII UTF-8 are percent-encoded,
    /// unreserved letters and `- _ . ~` are left bare.
    #[test]
    fn d_path_encoding_keeps_slash_and_escapes_segments() {
        assert_eq!(encode_d_path("/a/b c.mp4"), "/a/b%20c.mp4");
        assert_eq!(encode_d_path("/a?b/c#d%20"), "/a%3Fb/c%23d%2520");
        assert_eq!(
            encode_d_path("/中文/报告.mp4"),
            "/%E4%B8%AD%E6%96%87/%E6%8A%A5%E5%91%8A.mp4"
        );
        assert_eq!(encode_d_path("/a_b.c~z.mp4"), "/a_b.c~z.mp4");
        assert_eq!(encode_d_path("/"), "/");
    }

    /// The `sign` query keeps unreserved characters and escapes the rest (`:`, `=`, `+` ...).
    #[test]
    fn sign_query_is_percent_encoded() {
        assert_eq!(encode_sign("abc-_.~"), "abc-_.~");
        assert_eq!(encode_sign("a:123"), "a%3A123");
        assert_eq!(encode_sign("x=y"), "x%3Dy");
    }
}
