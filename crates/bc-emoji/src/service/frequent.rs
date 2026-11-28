// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/Service/FrequentEmojiStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// stored under `$XDG_STATE_HOME/buddycast`; the JSON keeps Tinycast's format, dates included.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::write_atomic;

/// Seconds from the Unix epoch to 2001-01-01, Foundation's reference date.
const REFERENCE_DATE_OFFSET: f64 = 978_307_200.0;

/// One emoji's usage tally, keyed on the base (untoned) glyph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrequentEmoji {
    pub glyph: String,
    pub count: u64,
    /// Seconds since 2001-01-01 UTC, the way Swift's `JSONEncoder` writes a `Date`.
    pub last_used: f64,
}

impl FrequentEmoji {
    pub fn new(glyph: impl Into<String>, count: u64, last_used: SystemTime) -> Self {
        Self { glyph: glyph.into(), count, last_used: reference_seconds(last_used) }
    }

    pub fn last_used_time(&self) -> SystemTime {
        let unix = self.last_used + REFERENCE_DATE_OFFSET;
        if unix >= 0.0 {
            UNIX_EPOCH + Duration::from_secs_f64(unix)
        } else {
            UNIX_EPOCH - Duration::from_secs_f64(-unix)
        }
    }
}

fn reference_seconds(time: SystemTime) -> f64 {
    let unix = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(e) => -e.duration().as_secs_f64(),
    };
    unix - REFERENCE_DATE_OFFSET
}

static NEXT_STORE_ID: AtomicU64 = AtomicU64::new(0);

/// Capped emoji history and usage counts, persisted together for the grid and search.
/// `records` is newest use first.
#[derive(Debug)]
pub struct FrequentEmojiStore {
    path: PathBuf,
    records: Vec<FrequentEmoji>,
    revision: u64,
    /// Names this store in search memo keys, as Swift's `ObjectIdentifier` does.
    id: u64,
    /// Search re-reads `top()` across queries, so this sorts once per tally.
    sorted: Mutex<Option<(u64, Vec<String>)>>,
}

impl FrequentEmojiStore {
    pub const CAP: usize = 300;
    pub const FILE_NAME: &str = "emoji-frequency.json";

    /// The store at `$XDG_STATE_HOME/buddycast/emoji-frequency.json`.
    pub fn open_default() -> Self { Self::open(bc_core::paths::state().join(Self::FILE_NAME)) }

    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let records = history(stored(&path));
        Self {
            path,
            records,
            revision: 0,
            id: NEXT_STORE_ID.fetch_add(1, Ordering::Relaxed),
            sorted: Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path { &self.path }

    pub fn records(&self) -> &[FrequentEmoji] { &self.records }

    /// Bumped on every change, so callers can key caches on it.
    pub fn revision(&self) -> u64 { self.revision }

    pub(crate) fn id(&self) -> u64 { self.id }

    /// Adopts a history another process wrote.
    pub fn reload(&mut self) {
        let stored = history(stored(&self.path));
        if stored == self.records {
            return;
        }
        self.records = stored;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Tallies one use of `glyph` (the base, untoned form) and moves it to the front.
    pub fn record(&mut self, glyph: &str) -> std::io::Result<()> {
        self.revision = self.revision.wrapping_add(1);
        let now = reference_seconds(SystemTime::now());
        if let Some(index) = self.records.iter().position(|r| r.glyph == glyph) {
            let mut entry = self.records.remove(index);
            entry.count += 1;
            entry.last_used = now;
            self.records.insert(0, entry);
        } else {
            self.records.insert(0, FrequentEmoji { glyph: glyph.to_string(), count: 1, last_used: now });
        }
        self.records.truncate(Self::CAP);
        self.persist()
    }

    /// Restores a backup's tallies.
    pub fn replace(&mut self, imported: Vec<FrequentEmoji>) -> std::io::Result<()> {
        self.revision = self.revision.wrapping_add(1);
        self.records = history(imported);
        self.persist()
    }

    /// Most-used glyphs (recency breaks ties), newest habits first.
    pub fn top(&self, n: usize) -> Vec<String> {
        let mut memo = self.sorted.lock().unwrap_or_else(|e| e.into_inner());
        if memo.as_ref().is_none_or(|(revision, _)| *revision != self.revision) {
            let mut sorted: Vec<&FrequentEmoji> = self.records.iter().collect();
            sorted.sort_by(|a, b| b.count.cmp(&a.count).then(b.last_used.total_cmp(&a.last_used)));
            *memo = Some((self.revision, sorted.into_iter().map(|r| r.glyph.clone()).collect()));
        }
        memo.as_ref().map(|(_, glyphs)| glyphs.iter().take(n).cloned().collect()).unwrap_or_default()
    }

    fn persist(&self) -> std::io::Result<()> {
        let data = serde_json::to_vec(&self.records)?;
        write_atomic(&self.path, &data)
    }
}

fn stored(path: &Path) -> Vec<FrequentEmoji> {
    std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

/// A backup can repeat a glyph; only its newest tally is kept, so each takes one grid cell.
fn history(tallies: Vec<FrequentEmoji>) -> Vec<FrequentEmoji> {
    let mut tallies: Vec<FrequentEmoji> =
        tallies.into_iter().filter(|t| !t.glyph.is_empty() && t.count > 0).collect();
    tallies.sort_by(|a, b| b.last_used.total_cmp(&a.last_used));
    let mut seen = std::collections::HashSet::new();
    tallies.retain(|t| seen.insert(t.glyph.clone()));
    tallies.truncate(FrequentEmojiStore::CAP);
    tallies
}
