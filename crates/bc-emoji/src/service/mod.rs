// SPDX-License-Identifier: AGPL-3.0-or-later
//! Emoji effects: the search index, the persisted usage and pin stores, and the user's languages.

pub mod frequent;
pub mod grid;
pub mod index;
pub mod languages;
pub mod pinned;

use std::io::Write;
use std::path::Path;

/// Write through a sibling temp file and rename, so a crash never leaves half a file.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp-{}", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    let result = std::fs::File::create(&tmp)
        .and_then(|mut file| file.write_all(data).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}
