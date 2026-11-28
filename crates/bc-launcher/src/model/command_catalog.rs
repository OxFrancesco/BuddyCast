// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/CommandCatalog.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! The built-in commands as launcher entries.

use super::collate::case_insensitive_compare;
use super::command_id::CommandID;
use super::entry::{Entry, Kind};

/// Sorted by name for the index invariant; query-driven commands are built where offered.
pub fn all() -> Vec<Entry> {
    let mut entries: Vec<Entry> =
        CommandID::ALL.iter().filter(|c| !c.is_query_driven()).map(|c| make_entry(*c, None)).collect();
    entries.sort_by(|a, b| case_insensitive_compare(&a.name, &b.name));
    entries
}

pub fn entries_owned_by(owner: super::command_id::SettingsPane) -> Vec<Entry> {
    owner.owned_commands().iter().map(|c| make_entry(*c, None)).collect()
}

pub fn command_for(entry: &Entry) -> Option<CommandID> {
    CommandID::from_raw(&entry.id)
}

/// A query-driven row answers one query, so learning or pinning it would misrank a URL.
pub fn is_query_driven(entry: &Entry) -> bool {
    command_for(entry).is_some_and(CommandID::is_query_driven)
}

pub fn kind_for(command: CommandID) -> Kind {
    if command.is_built_in_quick_action() { Kind::QuickAction } else { Kind::Command }
}

/// A command's row, built rather than looked up: `all` holds none of the query-driven ones.
pub fn make_entry(command: CommandID, subtitle: Option<String>) -> Entry {
    let mut entry = Entry::new(command.raw_value(), command.name(), kind_for(command));
    entry.settings_owner = command.owner();
    entry.subtitle = subtitle;
    entry.alternate_titles = vec![command.english_name().to_string()];
    entry.boosted_terms = command.boosted_terms().iter().map(|t| t.to_string()).collect();
    entry.suggestion_priority = command.suggestion_priority();
    entry
}
