// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/Service/PinnedEmojiStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// stored under `$XDG_STATE_HOME/buddycast`; a failed save is the returned error instead of a
// callback, and the change stays in memory either way, as in Tinycast.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::write_atomic;

/// Ordered user favorites, persisted separately from learned usage so neither can rewrite the other.
#[derive(Debug)]
pub struct PinnedEmojiStore {
    path: PathBuf,
    glyphs: Vec<String>,
    revision: u64,
}

impl PinnedEmojiStore {
    /// The catalog is smaller; this only bounds a malformed or hand-edited file.
    pub const CAP: usize = 3_000;
    pub const FILE_NAME: &str = "emoji-pinned.json";

    /// The store at `$XDG_DATA_HOME/buddycast/emoji-pinned.json`: pins are user data, backed up.
    pub fn open_default() -> Self { Self::open(bc_core::paths::data().join(Self::FILE_NAME)) }

    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let glyphs = normalized(stored(&path));
        Self { path, glyphs, revision: 0 }
    }

    pub fn path(&self) -> &Path { &self.path }

    /// Pins in the order the user set.
    pub fn glyphs(&self) -> &[String] { &self.glyphs }

    pub fn revision(&self) -> u64 { self.revision }

    pub fn contains(&self, glyph: &str) -> bool { self.glyphs.iter().any(|g| g == glyph) }

    /// Adopts pins another process wrote, as a backup import does.
    pub fn reload(&mut self) {
        let stored = normalized(stored(&self.path));
        if stored != self.glyphs {
            self.glyphs = stored;
        }
    }

    /// Unpins a pinned glyph, or appends a new pin without moving the others.
    pub fn toggle(&mut self, glyph: &str) -> std::io::Result<()> {
        if glyph.is_empty() {
            return Ok(());
        }
        match self.glyphs.iter().position(|g| g == glyph) {
            Some(index) => {
                self.glyphs.remove(index);
            }
            None => self.glyphs.push(glyph.to_string()),
        }
        self.did_change()
    }

    /// Restores authored pins from a backup, preserving order while dropping invalid duplicates.
    pub fn replace(&mut self, imported: Vec<String>) -> std::io::Result<()> {
        self.glyphs = normalized(imported);
        self.did_change()
    }

    /// The caller names the neighbour: a stored pin the catalog cannot show is not one.
    pub fn swap(&mut self, glyph: &str, other: &str) -> std::io::Result<()> {
        let (Some(source), Some(destination)) = (
            self.glyphs.iter().position(|g| g == glyph),
            self.glyphs.iter().position(|g| g == other),
        ) else {
            return Ok(());
        };
        self.glyphs.swap(source, destination);
        self.did_change()
    }

    fn did_change(&mut self) -> std::io::Result<()> {
        self.revision = self.revision.wrapping_add(1);
        let data = serde_json::to_vec(&self.glyphs)?;
        write_atomic(&self.path, &data)
    }
}

fn stored(path: &Path) -> Vec<String> {
    std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

fn normalized(glyphs: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::with_capacity(glyphs.len().min(PinnedEmojiStore::CAP));
    for glyph in glyphs {
        if glyph.is_empty() || !seen.insert(glyph.clone()) {
            continue;
        }
        result.push(glyph);
        if result.len() == PinnedEmojiStore::CAP {
            break;
        }
    }
    result
}
