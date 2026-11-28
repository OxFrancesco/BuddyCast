// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Service/FavoritesStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the order is pure; file favorites (`file:///` keys) are kept but resolved by File Search.

//! The shared favorites order for launcher entries, files and folders.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::entry::Entry;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Favorites {
    keys: Vec<String>,
    revision: u64,
}

impl Favorites {
    pub fn new(keys: Vec<String>) -> Self {
        Self { keys, revision: 0 }
    }

    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_favorite(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key)
    }

    pub fn replace(&mut self, keys: Vec<String>) -> bool {
        self.keys = keys;
        self.bump()
    }

    pub fn remove(&mut self, removed: &HashSet<String>) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| !removed.contains(k));
        self.keys.len() != before && self.bump()
    }

    pub fn toggle(&mut self, key: &str) -> bool {
        match self.keys.iter().position(|k| k == key) {
            Some(index) => {
                self.keys.remove(index);
            }
            None => self.keys.push(key.to_string()),
        }
        self.bump()
    }

    /// The pair comes from the visible order, so hidden entries keep their slots.
    pub fn exchange(&mut self, first: &str, second: &str) -> bool {
        let a = self.keys.iter().position(|k| k == first);
        let b = self.keys.iter().position(|k| k == second);
        match (a, b) {
            (Some(a), Some(b)) if a != b => {
                self.keys.swap(a, b);
                self.bump()
            }
            _ => false,
        }
    }

    /// Splits `entries` into favorites (in stored order) and the rest (order preserved).
    pub fn ordered(&self, entries: Vec<Arc<Entry>>) -> (Vec<Arc<Entry>>, Vec<Arc<Entry>>) {
        if self.keys.is_empty() {
            return (Vec::new(), entries);
        }
        let mut by_key: HashMap<&str, &Arc<Entry>> = HashMap::new();
        for entry in &entries {
            by_key.entry(entry.preference_key()).or_insert(entry);
        }
        let favorites: Vec<Arc<Entry>> = self.keys.iter().filter_map(|k| by_key.get(k.as_str()).map(|e| (*e).clone())).collect();
        let keys: HashSet<&str> = self.keys.iter().map(String::as_str).collect();
        let rest = entries.iter().filter(|e| !keys.contains(e.preference_key())).cloned().collect();
        (favorites, rest)
    }

    fn bump(&mut self) -> bool {
        self.revision = self.revision.wrapping_add(1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::entry::Kind;
    use super::*;

    fn entry(id: &str) -> Arc<Entry> {
        Arc::new(Entry::new(id, id, Kind::Command))
    }

    #[test]
    fn order_toggle_and_exchange() {
        let mut favorites = Favorites::default();
        favorites.toggle("b");
        favorites.toggle("hidden");
        favorites.toggle("a");
        let (pinned, rest) = favorites.ordered(vec![entry("a"), entry("b"), entry("c")]);
        let names = |list: &[Arc<Entry>]| list.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        assert_eq!(names(&pinned), ["b", "a"], "favorites keep the stored order");
        assert_eq!(names(&rest), ["c"], "the rest keep theirs");
        favorites.exchange("b", "a");
        assert_eq!(favorites.keys(), ["a", "hidden", "b"], "an exchange leaves an unindexed key in its slot");
        favorites.toggle("hidden");
        assert_eq!(favorites.keys(), ["a", "b"], "a toggle removes a pinned key");
        assert!(!favorites.exchange("a", "missing"), "exchanging with a missing key changes nothing");
    }
}
