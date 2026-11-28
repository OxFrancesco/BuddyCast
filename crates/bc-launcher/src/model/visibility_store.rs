// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Service/VisibilityStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the sets are pure; hotkey gating takes the entry's kind and owner instead of `HotKeyAction`.

//! Hidden items and disabled categories. A category that is off runs nothing, so it gates
//! shortcuts as well as the list; hiding one item leaves its shortcut firing.

use std::collections::HashSet;

use super::entry::{Entry, Kind};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Visibility {
    hidden_item_keys: HashSet<String>,
    disabled_kinds: HashSet<String>,
    revision: u64,
}

impl Visibility {
    pub fn new(hidden_items: impl IntoIterator<Item = String>, disabled_kinds: impl IntoIterator<Item = String>) -> Self {
        Self {
            hidden_item_keys: hidden_items.into_iter().collect(),
            disabled_kinds: disabled_kinds.into_iter().collect(),
            revision: 0,
        }
    }

    pub fn hidden_item_keys(&self) -> &HashSet<String> {
        &self.hidden_item_keys
    }

    pub fn disabled_kinds(&self) -> &HashSet<String> {
        &self.disabled_kinds
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn replace(&mut self, hidden_items: Vec<String>, disabled_kinds: Vec<String>) -> bool {
        self.hidden_item_keys = hidden_items.into_iter().collect();
        self.disabled_kinds = disabled_kinds.into_iter().collect();
        self.bump()
    }

    /// Whether the entry appears in the launcher: its category and the item itself must be on.
    pub fn is_visible(&self, entry: &Entry) -> bool {
        self.is_category_enabled(entry) && self.is_item_visible(entry.preference_key())
    }

    /// An entry a feature pane owns answers to that feature's switch, so no category gates it.
    fn is_category_enabled(&self, entry: &Entry) -> bool {
        entry.settings_owner.is_some() || self.is_kind_enabled(entry.kind)
    }

    pub fn is_item_visible(&self, key: &str) -> bool {
        !self.hidden_item_keys.contains(key)
    }

    pub fn set_item_visible(&mut self, visible: bool, key: &str) -> bool {
        if self.is_item_visible(key) == visible {
            return false;
        }
        if visible {
            self.hidden_item_keys.remove(key);
        } else {
            self.hidden_item_keys.insert(key.to_string());
        }
        self.bump()
    }

    pub fn remove_item_keys(&mut self, keys: &[String]) -> bool {
        let before = self.hidden_item_keys.len();
        self.hidden_item_keys.retain(|k| !keys.contains(k));
        self.hidden_item_keys.len() != before && self.bump()
    }

    pub fn is_kind_enabled(&self, kind: Kind) -> bool {
        !self.disabled_kinds.contains(kind.raw_value())
    }

    pub fn set_kind_enabled(&mut self, enabled: bool, kind: Kind) -> bool {
        if self.is_kind_enabled(kind) == enabled {
            return false;
        }
        if enabled {
            self.disabled_kinds.remove(kind.raw_value());
        } else {
            self.disabled_kinds.insert(kind.raw_value().to_string());
        }
        self.bump()
    }

    /// The category switch is a master switch: apps, panes, system actions and unowned commands
    /// stop their chords with it. Kinds that carry their own feature switch are not gated here.
    pub fn allows_hot_key(&self, entry: &Entry) -> bool {
        match entry.kind {
            Kind::Application | Kind::SystemSettings | Kind::SystemAction => self.is_kind_enabled(entry.kind),
            Kind::Command if entry.settings_owner.is_none() => self.is_kind_enabled(Kind::Command),
            _ => true,
        }
    }

    fn bump(&mut self) -> bool {
        self.revision = self.revision.wrapping_add(1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::command_catalog::make_entry;
    use super::super::command_id::CommandID;
    use super::*;

    #[test]
    fn a_category_gates_rows_and_chords_and_an_item_only_its_row() {
        let mut visibility = Visibility::default();
        let mut app = Entry::new("/usr/share/applications/x.desktop", "X", Kind::Application);
        app.app_id = Some("x".into());
        visibility.set_item_visible(false, app.preference_key());
        assert!(!visibility.is_visible(&app), "a hidden item leaves the list");
        assert!(visibility.allows_hot_key(&app), "…and keeps its shortcut");
        visibility.set_kind_enabled(false, Kind::Application);
        assert!(!visibility.allows_hot_key(&app), "a disabled category stops its chords");
        visibility.set_kind_enabled(false, Kind::Command);
        let owned = make_entry(CommandID::ClipboardHistory, None);
        let unowned = make_entry(CommandID::About, None);
        assert!(visibility.is_visible(&owned), "a pane-owned command answers to its feature's switch");
        assert!(!visibility.is_visible(&unowned), "an unowned command answers to Enable Commands");
        assert!(!visibility.allows_hot_key(&unowned));
    }
}
