// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/LauncherRankingStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// times are Unix seconds in memory; the file keeps Foundation's seconds since 2001-01-01, so a
// table moves between Tinycast and BuddyCast unchanged. Writes are synchronous and atomic.

//! Learns what the user opens, and by which query, as bounded on-device frecency data.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::launcher_match::SearchText;

/// Seconds between the Unix epoch and Foundation's reference date, 2001-01-01.
const REFERENCE_DATE: f64 = 978_307_200.0;

/// One entry's usage: a decaying score, and the terms it was last opened by.
#[derive(Debug, Clone, PartialEq)]
pub struct LauncherVisit {
    /// When the decayed score falls back to 1, so a later anchor is always the higher score.
    pub anchor: f64,
    pub opened_at: f64,
    /// Distinct and folded, most recent last, at most [`LauncherRankingStore::TERM_LIMIT`].
    pub search_terms: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredVisit {
    anchor: f64,
    opened_at: f64,
    search_terms: Vec<String>,
}

impl From<&LauncherVisit> for StoredVisit {
    fn from(v: &LauncherVisit) -> Self {
        StoredVisit {
            anchor: v.anchor - REFERENCE_DATE,
            opened_at: v.opened_at - REFERENCE_DATE,
            search_terms: v.search_terms.clone(),
        }
    }
}

impl From<StoredVisit> for LauncherVisit {
    fn from(v: StoredVisit) -> Self {
        LauncherVisit {
            anchor: v.anchor + REFERENCE_DATE,
            opened_at: v.opened_at + REFERENCE_DATE,
            search_terms: v.search_terms,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LauncherUsage {
    /// 1 for an entry never opened, or opened too long ago to count.
    pub frecency: f64,
    /// Empty unless the entry was opened recently enough for its terms to steer a query.
    pub search_terms: Vec<String>,
}

impl LauncherUsage {
    pub fn unused() -> Self {
        Self { frecency: 1.0, search_terms: Vec::new() }
    }
}

pub type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

/// Each visit adds 100 to a score that halves every ten days and never drops below 1.
pub struct LauncherRankingStore {
    file: PathBuf,
    now: Clock,
    visits: HashMap<String, LauncherVisit>,
    /// Part of the index's cache key, moving after a visit or a reset.
    revision: u64,
}

impl LauncherRankingStore {
    pub const HALF_LIFE: f64 = 10.0 * 86_400.0;
    pub const VISIT_WEIGHT: f64 = 100.0;
    /// Past this since the last open, an entry's search terms stop steering the ranking.
    pub const TERM_WINDOW: f64 = 408.0 * 3_600.0;
    pub const TERM_LIMIT: usize = 3;
    /// `exp` overflows an `f64` just past this.
    const EXPONENT_CEILING: f64 = 709.78;
    /// Caps pasted input, so one visit cannot store a paragraph as a term.
    const QUERY_LIMIT: usize = 64;

    pub fn new(file: PathBuf, now: Clock) -> Self {
        let visits = Self::live(Self::stored(&file), now());
        Self { file, now, visits, revision: 0 }
    }

    /// Adopts a table another process wrote.
    pub fn reload(&mut self) {
        let stored = Self::live(Self::stored(&self.file), (self.now)());
        if stored != self.visits {
            self.visits = stored;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn stored(file: &PathBuf) -> HashMap<String, LauncherVisit> {
        std::fs::read(file)
            .ok()
            .and_then(|data| serde_json::from_slice::<HashMap<String, StoredVisit>>(&data).ok())
            .map(|table| table.into_iter().map(|(k, v)| (k, v.into())).collect())
            .unwrap_or_default()
    }

    pub fn visits(&self) -> &HashMap<String, LauncherVisit> {
        &self.visits
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_empty(&self) -> bool {
        self.visits.is_empty()
    }

    /// `query` is `None` when the text was no search for the entry, like a category word.
    pub fn visit(&mut self, item_key: &str, query: Option<&str>) {
        if item_key.is_empty() {
            return;
        }
        let timestamp = (self.now)();
        let previous = self.visits.get(item_key);
        let score = previous.map_or(1.0, |p| Self::frecency(p.anchor, timestamp));
        let mut terms = previous.map(|p| p.search_terms.clone()).unwrap_or_default();
        if let Some(term) = query.map(Self::normalize)
            && !term.is_empty()
            && term.chars().count() <= Self::QUERY_LIMIT
        {
            terms.retain(|t| *t != term);
            terms.push(term);
            let excess = terms.len().saturating_sub(Self::TERM_LIMIT);
            terms.drain(..excess);
        }
        self.visits.insert(
            item_key.to_string(),
            LauncherVisit { anchor: Self::anchor(score, timestamp), opened_at: timestamp, search_terms: terms },
        );
        self.did_mutate();
    }

    /// Everything one ranking pass reads, with the clock read once for the whole pass.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot { visits: self.visits.clone(), now: (self.now)() }
    }

    pub fn has_ranking(&self, item_key: &str) -> bool {
        self.visits.contains_key(item_key)
    }

    pub fn reset(&mut self, item_key: &str) {
        if self.visits.remove(item_key).is_some() {
            self.did_mutate();
        }
    }

    pub fn reset_all(&mut self) {
        if !self.visits.is_empty() {
            self.visits.clear();
            self.did_mutate();
        }
    }

    /// Replaces the table wholesale from a backup, dropping what loading would.
    pub fn replace(&mut self, imported: HashMap<String, LauncherVisit>) {
        self.visits = Self::live(imported, (self.now)());
        self.did_mutate();
    }

    /// The form a query is matched in, so a term is stored as the ranking will compare it.
    pub fn normalize(query: &str) -> String {
        SearchText::new(query.trim(), true).string()
    }

    pub fn frecency(anchor: f64, timestamp: f64) -> f64 {
        let exponent = Self::decay() * (anchor - timestamp);
        exponent.min(Self::EXPONENT_CEILING).exp().max(1.0)
    }

    /// The anchor that puts the score at `score + VISIT_WEIGHT` right now.
    pub fn anchor(score: f64, timestamp: f64) -> f64 {
        timestamp + (score + Self::VISIT_WEIGHT).ln() / Self::decay()
    }

    pub fn usage(visit: Option<&LauncherVisit>, timestamp: f64) -> LauncherUsage {
        let Some(visit) = visit else { return LauncherUsage::unused() };
        let frecency = Self::frecency(visit.anchor, timestamp);
        let recent = frecency > 1.0 && timestamp - visit.opened_at < Self::TERM_WINDOW;
        LauncherUsage { frecency, search_terms: if recent { visit.search_terms.clone() } else { Vec::new() } }
    }

    fn decay() -> f64 {
        std::f64::consts::LN_2 / Self::HALF_LIFE
    }

    /// A passed anchor scores 1 with its terms gated off, which is exactly an entry never opened.
    fn live(table: HashMap<String, LauncherVisit>, timestamp: f64) -> HashMap<String, LauncherVisit> {
        table.into_iter().filter(|(k, v)| !k.is_empty() && v.anchor > timestamp).collect()
    }

    fn did_mutate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        let table: HashMap<&String, StoredVisit> = self.visits.iter().map(|(k, v)| (k, v.into())).collect();
        if let Ok(data) = serde_json::to_vec(&table) {
            let _ = write_atomic(&self.file, &data);
        }
    }
}

/// Write beside the target, then rename over it, so a reader never sees half a file.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".tmp-{}", std::process::id()));
    std::fs::write(&temp, data)?;
    std::fs::rename(&temp, path)
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub visits: HashMap<String, LauncherVisit>,
    pub now: f64,
}

impl Snapshot {
    pub fn usage(&self, item_key: &str) -> LauncherUsage {
        LauncherRankingStore::usage(self.visits.get(item_key), self.now)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    const DAY: f64 = 86_400.0;

    struct TestClock(Arc<AtomicU64>);

    impl TestClock {
        fn new(at: f64) -> Self {
            Self(Arc::new(AtomicU64::new(at.to_bits())))
        }
        fn get(&self) -> f64 {
            f64::from_bits(self.0.load(Ordering::SeqCst))
        }
        fn advance(&self, by: f64) {
            self.0.store((self.get() + by).to_bits(), Ordering::SeqCst);
        }
        fn clock(&self) -> Clock {
            let cell = self.0.clone();
            Box::new(move || f64::from_bits(cell.load(Ordering::SeqCst)))
        }
    }

    fn near(value: f64, expected: f64) -> bool {
        (value - expected).abs() < 0.001
    }

    // RankingTests, the query fold.
    #[test]
    fn query_fold() {
        assert_eq!(LauncherRankingStore::normalize(" wha \n"), "wha", "a term trims surrounding whitespace");
        assert_eq!(LauncherRankingStore::normalize("WhA"), "wha", "a term folds case");
        assert_eq!(LauncherRankingStore::normalize("Café"), "cafe", "a term folds diacritics");
        assert_eq!(LauncherRankingStore::normalize("ｃａｆｅ"), "cafe", "a term folds full-width input");
        assert_eq!(LauncherRankingStore::normalize("微信"), "wei xin", "a term is stored as the ranking reads it");
        assert_eq!(LauncherRankingStore::normalize("I"), "i", "a term folds without a locale");
    }

    // RankingTests, frecency, search terms, persistence and resets.
    #[test]
    fn ranking_store() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("launcher-ranking.json");
        let clock = TestClock::new(2_000_000_000.0);
        let mut store = LauncherRankingStore::new(file.clone(), clock.clock());
        let usage = |store: &LauncherRankingStore, key: &str| store.snapshot().usage(key);

        let safari = "com.apple.Safari";
        assert_eq!(usage(&store, safari), LauncherUsage::unused(), "an unvisited entry reads as never used");
        assert!(store.is_empty(), "an empty store says so");
        store.visit(safari, Some("saf"));
        assert!(near(usage(&store, safari).frecency, 101.0), "one visit scores 101");
        assert!(store.has_ranking(safari) && !store.is_empty(), "…and is remembered");
        clock.advance(10.0 * DAY);
        assert!(near(usage(&store, safari).frecency, 50.5), "ten days halve it");
        store.visit(safari, None);
        assert!(near(usage(&store, safari).frecency, 150.5), "a visit adds 100 to what is left");
        clock.advance(200.0 * DAY);
        assert_eq!(usage(&store, safari).frecency, 1.0, "a long silence floors it at 1");

        let now = clock.get();
        let order = [0.0, 3.0, 30.0].iter().all(|offset| {
            let early = LauncherVisit { anchor: now + 5.0 * DAY, opened_at: now, search_terms: vec![] };
            let late = LauncherVisit { anchor: now + 6.0 * DAY, opened_at: now, search_terms: vec![] };
            let at = now + offset * DAY;
            let a = LauncherRankingStore::usage(Some(&early), at).frecency;
            let b = LauncherRankingStore::usage(Some(&late), at).frecency;
            if *offset < 5.0 { b > a } else { a == b }
        });
        assert!(order, "a later anchor stays ahead until both floor");

        let slack = "com.tinyspeck.slackmacgap";
        store.visit(slack, Some(" Sa "));
        assert_eq!(usage(&store, slack).search_terms, ["sa"], "a visit keeps its folded term");
        for term in ["sl", "slack", "sa", "s"] {
            store.visit(slack, Some(term));
        }
        assert_eq!(usage(&store, slack).search_terms, ["slack", "sa", "s"], "only the newest three distinct terms stay");
        store.visit(slack, Some(""));
        store.visit(slack, Some(&"x".repeat(65)));
        assert_eq!(usage(&store, slack).search_terms, ["slack", "sa", "s"], "an empty or pasted query leaves the terms alone");
        clock.advance(18.0 * DAY);
        assert!(usage(&store, slack).search_terms.is_empty(), "terms stop counting after seventeen days");
        assert!(usage(&store, slack).frecency > 1.0, "…while the score still does");
        store.visit(slack, Some("sl"));
        assert_eq!(usage(&store, slack).search_terms, ["sa", "s", "sl"], "a fresh open brings the terms back");

        let reloaded = LauncherRankingStore::new(file.clone(), clock.clock());
        let (a, b) = (&reloaded.visits()[slack], &store.visits()[slack]);
        assert!(
            a.search_terms == b.search_terms && near(a.anchor, b.anchor) && near(a.opened_at, b.opened_at),
            "a visit survives a relaunch"
        );
        assert!(!reloaded.has_ranking(safari), "an entry whose score has floored is pruned on load");
        assert!(reloaded.has_ranking(slack), "…the live one stays");

        let revision = store.revision();
        store.reset(slack);
        assert!(!store.has_ranking(slack), "a reset forgets one entry");
        assert_ne!(store.revision(), revision, "…and moves the revision");
        let unchanged = store.revision();
        store.reset("missing");
        assert_eq!(store.revision(), unchanged, "resetting nothing leaves the revision");
        store.visit("a", None);
        store.visit("b", None);
        store.reset_all();
        assert!(store.is_empty(), "reset all empties the table");

        let now = clock.get();
        store.replace(HashMap::from([
            ("kept".to_string(), LauncherVisit { anchor: now + DAY, opened_at: now, search_terms: vec!["k".into()] }),
            ("stale".to_string(), LauncherVisit { anchor: now - DAY, opened_at: now - 90.0 * DAY, search_terms: vec![] }),
            (String::new(), LauncherVisit { anchor: now + DAY, opened_at: now, search_terms: vec![] }),
        ]));
        assert_eq!(store.visits().keys().collect::<Vec<_>>(), ["kept"], "an import keeps only live, keyed entries");
    }

    #[test]
    fn file_keeps_foundation_dates() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("launcher-ranking.json");
        let clock = TestClock::new(REFERENCE_DATE + 1_000.0);
        let mut store = LauncherRankingStore::new(file.clone(), clock.clock());
        store.visit("k", Some("q"));
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(json["k"]["openedAt"].as_f64(), Some(1_000.0));
        assert_eq!(json["k"]["searchTerms"][0], "q");
    }
}
