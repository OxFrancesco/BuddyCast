// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Service/AliasStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the table is pure; `service::app_index` persists it after every change that reports one.

//! The user's per-entry aliases, keyed like favorites and ranking by `preference_key`.

use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aliases {
    aliases: HashMap<String, String>,
    revision: u64,
}

impl Aliases {
    pub fn new(aliases: HashMap<String, String>) -> Self {
        let mut table = Self::default();
        table.aliases = Self::usable(aliases);
        table
    }

    pub fn all(&self) -> &HashMap<String, String> {
        &self.aliases
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn alias(&self, entry_key: &str) -> Option<&str> {
        self.aliases.get(entry_key).map(String::as_str)
    }

    /// Stored as typed (trimming would eat the space mid-word), but blank still means none.
    pub fn set_alias(&mut self, alias: &str, entry_key: &str) -> bool {
        let value = (!alias.trim().is_empty()).then(|| alias.to_string());
        if self.aliases.get(entry_key) == value.as_ref() {
            return false;
        }
        match value {
            Some(value) => self.aliases.insert(entry_key.to_string(), value),
            None => self.aliases.remove(entry_key),
        };
        self.bump()
    }

    pub fn remove_keys(&mut self, keys: &[String]) -> bool {
        let before = self.aliases.len();
        self.aliases.retain(|k, _| !keys.contains(k));
        self.aliases.len() != before && self.bump()
    }

    /// An import obeys the same rule as typing: blank means none, or it lands unclearable.
    pub fn replace(&mut self, new: HashMap<String, String>) -> bool {
        self.aliases = Self::usable(new);
        self.bump()
    }

    fn usable(table: HashMap<String, String>) -> HashMap<String, String> {
        table.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect()
    }

    fn bump(&mut self) -> bool {
        self.revision = self.revision.wrapping_add(1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_means_none_and_typing_is_kept() {
        let mut aliases = Aliases::default();
        assert!(aliases.set_alias("toggle light / dark ", "k"));
        assert_eq!(aliases.alias("k"), Some("toggle light / dark "), "stored as typed");
        assert!(!aliases.set_alias("toggle light / dark ", "k"), "an unchanged alias moves nothing");
        assert!(aliases.set_alias("   ", "k"));
        assert_eq!(aliases.alias("k"), None, "blank clears it");
        aliases.replace(HashMap::from([("a".into(), " ".into()), ("b".into(), "x".into())]));
        assert_eq!(aliases.all().len(), 1, "an import drops blank aliases");
    }
}
