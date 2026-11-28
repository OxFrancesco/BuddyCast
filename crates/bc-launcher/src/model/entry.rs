// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Service/AppIndex.swift` (`AppEntry`,
// `AppEntry.Kind`, `KindDescriptor` and the category lookup)
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the entry carries no URL or icon image; an application's stable key is its desktop-file id
// where Tinycast's is a bundle identifier. The Apple Shortcuts kind is dropped (docs/PORTING.md).

//! One row the launcher can rank, whatever feature produced it.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::LazyLock;

use super::command_id::SettingsPane;
use super::entry_naming::{self, SearchProfile, Sources};
use super::launcher_order::CategoryQuery;
use super::search_relevance::{Candidate, normalized};

/// The only thing that says what an entry is: one case per launcher section, visibility
/// category and Settings pane. A new category is a new case here and a new [`Slice`].
///
/// [`Slice`]: super::index::Slice
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Application,
    SystemSettings,
    Command,
    QuickAction,
    CustomCommand,
    Snippet,
    SystemAction,
    WindowCommand,
    WindowLayout,
    WindowRoom,
    Quicklink,
    ExtensionCommand,
    Meeting,
}

/// Fixed per kind: a new [`Kind`] fails to build until it names every field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindDescriptor {
    pub label: &'static str,
    pub section_title: &'static str,
    pub open_verb: &'static str,
    /// Only where Settings lists a per-item checkbox to put it back: a hide is never one-way.
    pub can_hide_from_search: bool,
    pub can_reveal_in_file_manager: bool,
    /// Only an application: a pane or a shortcut dropped on another app opens nothing there.
    pub can_drag_out: bool,
    pub is_symbol_icon: bool,
    /// Breaks a full tie, apps first.
    pub rank_priority: i32,
}

impl Kind {
    pub const ALL: [Kind; 13] = [
        Kind::Application, Kind::SystemSettings, Kind::Command, Kind::QuickAction, Kind::CustomCommand,
        Kind::Snippet, Kind::SystemAction, Kind::WindowCommand, Kind::WindowLayout, Kind::WindowRoom,
        Kind::Quicklink, Kind::ExtensionCommand, Kind::Meeting,
    ];

    /// The key a disabled category is stored under, Tinycast's spelling.
    pub fn raw_value(self) -> &'static str {
        match self {
            Kind::Application => "application",
            Kind::SystemSettings => "systemSettings",
            Kind::Command => "command",
            Kind::QuickAction => "quickAction",
            Kind::CustomCommand => "customCommand",
            Kind::Snippet => "snippet",
            Kind::SystemAction => "systemAction",
            Kind::WindowCommand => "windowCommand",
            Kind::WindowLayout => "windowLayout",
            Kind::WindowRoom => "windowRoom",
            Kind::Quicklink => "quicklink",
            Kind::ExtensionCommand => "extensionCommand",
            Kind::Meeting => "meeting",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.raw_value() == raw)
    }

    pub fn descriptor(self) -> KindDescriptor {
        let d = |label, section_title, open_verb, hide, reveal, drag, symbol, priority| KindDescriptor {
            label,
            section_title,
            open_verb,
            can_hide_from_search: hide,
            can_reveal_in_file_manager: reveal,
            can_drag_out: drag,
            is_symbol_icon: symbol,
            rank_priority: priority,
        };
        match self {
            Kind::Application => d("Application", "Applications", "Open Application", true, true, true, false, 4),
            Kind::SystemSettings => {
                d("System Setting", "System Settings", "Open System Setting", true, true, false, false, 1)
            }
            Kind::Command => d("Command", "Commands", "Run Command", true, false, false, true, 3),
            Kind::QuickAction => d("Quick Action", "Quick Actions", "Run Quick Action", true, false, false, true, 3),
            Kind::CustomCommand => {
                d("Custom Command", "Custom Commands", "Run Custom Command", false, false, false, true, 3)
            }
            Kind::Snippet => d("Snippet", "Snippets", "Paste Snippet", false, true, false, true, 3),
            Kind::SystemAction => {
                d("System Action", "System Actions", "Run System Action", true, false, false, true, 3)
            }
            Kind::WindowCommand => {
                d("Window Command", "Window Management", "Move Window", true, false, false, true, 3)
            }
            Kind::WindowLayout => d("Window Layout", "Window Layouts", "Arrange Windows", true, false, false, true, 3),
            Kind::WindowRoom => d("Room", "Rooms", "Enter Room", true, false, false, true, 3),
            Kind::Quicklink => d("Quicklink", "Quicklinks", "Open Quicklink", false, false, false, true, 2),
            // The label is per-entry, the owning extension's title; this is the fallback.
            Kind::ExtensionCommand => d("Extension", "Extensions", "Run Command", true, false, false, true, 3),
            Kind::Meeting => d("Meeting", "Meetings", "Join Meeting", false, false, false, true, 1),
        }
    }

    /// The category a query names exactly: `snippets`, `Window Command`.
    pub fn named(query: &CategoryQuery) -> Option<Kind> {
        CATEGORY_NAMES.iter().find(|(_, names)| names.iter().any(|n| n.text == query.name)).map(|(k, _)| *k)
    }

    /// The exact category, else every category the query starts a word of, three letters on.
    pub fn matching(query: &CategoryQuery) -> HashSet<Kind> {
        if let Some(kind) = Kind::named(query) {
            return HashSet::from([kind]);
        }
        CATEGORY_NAMES
            .iter()
            .filter(|(_, names)| names.iter().any(|n| query.matches(n)))
            .map(|(k, _)| *k)
            .collect()
    }
}

/// Section title and singular label per kind, folded once.
static CATEGORY_NAMES: LazyLock<Vec<(Kind, Vec<Candidate>)>> = LazyLock::new(|| {
    Kind::ALL
        .into_iter()
        .map(|k| {
            let d = k.descriptor();
            (k, vec![Candidate::new(d.section_title), Candidate::new(d.label)])
        })
        .collect()
});

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    /// Always unique: a desktop file's path, or a `command:…`-style id.
    pub id: String,
    /// The display name.
    pub name: String,
    pub kind: Kind,
    /// An application's desktop-file id without `.desktop` (`org.mozilla.firefox`), Tinycast's
    /// bundle identifier. It keys favorites, aliases, ranking and hiding when present.
    pub app_id: Option<String>,
    /// Set when a feature pane, not this entry's category pane, lists its controls and gates it.
    pub settings_owner: Option<SettingsPane>,
    /// Secondary label beside the name, for an entry whose name alone can't say what it acts on.
    pub subtitle: Option<String>,
    /// Ranked like the name: a translation, a rename, an old name.
    pub alternate_titles: Vec<String>,
    /// Found by, never ranked by: a generic name, declared keywords.
    pub keywords: Vec<String>,
    /// What this entry comes from (an extension's title). Labels the row; ranks as a subtitle.
    pub owner_name: Option<String>,
    /// A freedesktop icon name or an absolute icon path.
    pub icon: Option<String>,
    /// Per-item symbol for kinds whose glyph is the user's choice.
    pub symbol_name: Option<String>,
    /// The file behind the entry, for kinds that can reveal it.
    pub path: Option<PathBuf>,
    /// Unix seconds when it landed on disk, so a fresh install can be suggested before its first open.
    pub installed_at: Option<f64>,
    /// Queries this entry wins until the user opens a rival more (AI Chat's `ai` and `chat`).
    pub boosted_terms: Vec<String>,
    /// Offered in Suggestions to someone with no history yet; higher first.
    pub suggestion_priority: Option<i32>,
    /// Built once per index change by [`Entry::build_search_profile`], never per keystroke.
    pub search: SearchProfile,
}

impl Default for Kind {
    fn default() -> Self {
        Kind::Command
    }
}

impl Entry {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: Kind) -> Self {
        Self { id: id.into(), name: name.into(), kind, ..Self::default() }
    }

    /// Stable identity for learned ranking, favorites, and other per-entry preferences.
    pub fn preference_key(&self) -> &str {
        self.app_id.as_deref().unwrap_or(&self.id)
    }

    pub fn naming(&self) -> Sources {
        let mut sources = Sources::new(self.name.clone());
        sources.alternate_titles = self.alternate_titles.clone();
        // The subtitle a row prints wins; the owner it replaced still finds the entry.
        sources.subtitle = self.subtitle.clone().or_else(|| self.owner_name.clone());
        sources.keywords = self.keywords.clone();
        if self.subtitle.is_some() {
            sources.keywords.extend(self.owner_name.clone());
        }
        sources
    }

    pub fn build_search_profile(&mut self) {
        self.search = entry_naming::profile(&self.naming());
    }

    pub fn add_alternate_title(&mut self, candidate: &str) {
        let key = normalized(candidate);
        let exists = std::iter::once(&self.name).chain(&self.alternate_titles).any(|n| normalized(n) == key);
        if !candidate.is_empty() && !exists {
            self.alternate_titles.push(candidate.to_string());
        }
    }

    pub fn kind_label(&self) -> &str {
        self.owner_name.as_deref().unwrap_or(self.kind.descriptor().label)
    }

    pub fn can_hide_from_search(&self) -> bool {
        self.kind.descriptor().can_hide_from_search
    }

    pub fn can_reveal_in_file_manager(&self) -> bool {
        self.kind.descriptor().can_reveal_in_file_manager
    }

    pub fn can_drag_out(&self) -> bool {
        self.kind.descriptor().can_drag_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_by_name() {
        assert_eq!(Kind::named(&CategoryQuery::new("Snippets")), Some(Kind::Snippet));
        assert_eq!(Kind::named(&CategoryQuery::new("snippet")), Some(Kind::Snippet));
        assert_eq!(
            Kind::matching(&CategoryQuery::new("win")),
            HashSet::from([Kind::WindowCommand, Kind::WindowLayout])
        );
        assert_eq!(Kind::matching(&CategoryQuery::new("window man")), HashSet::from([Kind::WindowCommand]));
        assert!(Kind::matching(&CategoryQuery::new("wi")).is_empty());
    }

    #[test]
    fn apps_win_the_ties() {
        assert!(Kind::Application.descriptor().rank_priority > Kind::Command.descriptor().rank_priority);
        assert!(Kind::Command.descriptor().rank_priority > Kind::Quicklink.descriptor().rank_priority);
        assert!(Kind::Quicklink.descriptor().rank_priority > Kind::Meeting.descriptor().rank_priority);
    }
}
