// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Platform/AppPaths.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// macOS Application Support and Caches become the XDG base directories.

//! Storage roots. Tinycast keyed them by bundle id; BuddyCast keys them by channel, so a dev
//! build (`BUDDYCAST_CHANNEL=dev`) never shares a stable build's files.

use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

/// `buddycast`, or `buddycast-<channel>` for another channel.
pub fn folder_name() -> String {
    match std::env::var("BUDDYCAST_CHANNEL") {
        Ok(c) if !c.is_empty() && c != "stable" => format!("buddycast-{c}"),
        _ => "buddycast".to_string(),
    }
}

fn root(var: &str, fallback: &str) -> PathBuf {
    let dir = xdg(var, fallback).join(folder_name());
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// User configuration: `$XDG_CONFIG_HOME/buddycast`.
pub fn config() -> PathBuf { root("XDG_CONFIG_HOME", ".config") }

/// Durable app data (Tinycast's Application Support): `$XDG_DATA_HOME/buddycast`.
pub fn data() -> PathBuf { root("XDG_DATA_HOME", ".local/share") }

/// Internal state that survives restarts but isn't user data: `$XDG_STATE_HOME/buddycast`.
pub fn state() -> PathBuf { root("XDG_STATE_HOME", ".local/state") }

/// Disposable caches: `$XDG_CACHE_HOME/buddycast`.
pub fn cache() -> PathBuf { root("XDG_CACHE_HOME", ".cache") }

/// Per-session runtime files such as the control socket: `$XDG_RUNTIME_DIR/buddycast`.
pub fn runtime() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join(folder_name());
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// The user-editable settings file, `$XDG_CONFIG_HOME/buddycast/settings.json`.
pub fn settings_file() -> PathBuf { config().join("settings.json") }

/// Snippets or Notes: the folder the user chose, else its home under [`data`].
pub fn content_folder(chosen: Option<&str>, name: &str) -> PathBuf {
    match chosen.filter(|c| is_folder_path(c)) {
        Some(c) => {
            let p = expand_tilde(c);
            std::fs::canonicalize(&p).unwrap_or(p)
        }
        None => data().join(name),
    }
}

/// How a chosen folder is stored: `None` for the default, else `~`-relative where it can be.
pub fn content_folder_setting(chosen: &Path, name: &str) -> Option<String> {
    let chosen = std::fs::canonicalize(chosen).unwrap_or_else(|_| chosen.to_path_buf());
    let standard = content_folder(None, name);
    let standard = std::fs::canonicalize(&standard).unwrap_or(standard);
    if chosen == standard {
        return None;
    }
    Some(abbreviate_tilde(&chosen))
}

/// Absolute, or under `~/`, so the same path means the same folder on every machine.
pub fn is_folder_path(path: &str) -> bool { path.starts_with('/') || path.starts_with("~/") }

pub fn expand_tilde(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if path == "~" => home(),
        None => PathBuf::from(path),
    }
}

pub fn abbreviate_tilde(path: &Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}
