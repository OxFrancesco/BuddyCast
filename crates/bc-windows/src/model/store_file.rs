// SPDX-License-Identifier: AGPL-3.0-or-later
//! The JSON file a library lives in, standing in for Tinycast's `UserDefaults` key. Writes are
//! atomic (temp file + rename) so a crash never leaves half a library behind.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let data = std::fs::read(path).ok()?;
    serde_json::from_slice(&data).ok()
}

/// False when the bytes did not reach the disk.
pub(crate) fn write<T: Serialize + ?Sized>(path: &Path, value: &T) -> bool {
    let Ok(data) = serde_json::to_vec_pretty(value) else { return false };
    write_bytes(path, &data)
}

pub(crate) fn write_bytes(path: &Path, data: &[u8]) -> bool {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    write_in_place(path, data)
}

/// Like `write_bytes`, but never creates the folder: the caller wants to learn it is missing.
pub(crate) fn write_in_place(path: &Path, data: &[u8]) -> bool {
    let tmp = temp_path(path);
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.is_ok()
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".tmp-{}", std::process::id()));
    path.with_file_name(name)
}

/// Where the window-management libraries live by default: user-authored records under the
/// config directory, learned state under the state directory.
pub mod default_paths {
    use std::path::PathBuf;

    fn config_dir() -> PathBuf { bc_core::paths::config().join("window-management") }
    fn state_dir() -> PathBuf { bc_core::paths::state().join("window-management") }

    pub fn layouts() -> PathBuf { config_dir().join("layouts.json") }
    pub fn rooms() -> PathBuf { config_dir().join("rooms.json") }
    pub fn custom_sizes() -> PathBuf { config_dir().join("custom-sizes.json") }
    pub fn room_minimum_sizes() -> PathBuf { state_dir().join("room-minimum-sizes.json") }
    pub fn room_parking_ledger() -> PathBuf { state_dir().join("room-parking.json") }
}

#[cfg(test)]
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bc-windows-test-{}-{}", std::process::id(), uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}
