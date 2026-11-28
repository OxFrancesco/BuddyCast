// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Service/AppIndex.swift` (publication order,
// `searchResults`, `orderedResults`, category listings, suggestions and signals)
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// split from the platform scan so it is pure; slices are set by whichever feature owns them,
// and the memo caches are dropped because a pass over a few hundred entries takes microseconds.

//! The launcher's rows in order: every feature's slice published in section order, ranked for
//! a query, or laid out as Favorites, Meetings, Suggestions and one section per kind.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use super::command_catalog;
use super::command_id::{CommandID, SettingsPane};
use super::alias_store::Aliases;
use super::entry::{Entry, Kind};
use super::favorite_slots;
use super::favorites_store::Favorites;
use super::launcher_match::{SearchSensitivity, SearchText};
use super::launcher_order::{self, CategoryQuery, Query, Signals};
use super::launcher_ranking_store::Snapshot;
use super::launcher_suggestions::{self, Traits};
use super::search_relevance::normalized;
use super::visibility_store::Visibility;

/// One feature's run of entries. The declaration order is the publication order, which is the
/// empty list's section order; the built-in commands follow the last slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slice {
    Meetings,
    Applications,
    SystemSettings,
    Extensions,
    Quicklinks,
    Snippets,
    SystemActions,
    WindowLayouts,
    WindowRooms,
    WindowCommands,
    CustomWindowSizes,
    CustomCommands,
    /// Custom Quick Actions, published right after the four built-in ones.
    CustomQuickActions,
}

/// The heading a row sits under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Favorites,
    Meetings,
    Suggestions,
    /// A typed query's ranked matches.
    Results,
    /// A kind's own section: the empty list's tail, or a category listing.
    Kind(Kind),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RankedItem {
    pub entry: Arc<Entry>,
    pub section: Section,
    /// The user's alias, drawn as a chip after the name.
    pub alias: Option<String>,
    /// The digit of a pinned favorite's ⌘-digit slot, empty query only.
    pub slot: Option<char>,
}

/// The rows in order, with the size of each leading section at their head.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Results {
    pub items: Vec<RankedItem>,
    pub favorite_count: usize,
    pub meeting_count: usize,
    pub suggestion_count: usize,
    /// For a typed query, how many leading rows are ranked matches.
    pub match_count: usize,
}

fn no_hot_key(_: &Entry) -> bool {
    false
}

/// What a caller decides per search.
pub struct SearchContext<'a> {
    pub sensitivity: SearchSensitivity,
    /// Settings › General › Search › Show suggestions.
    pub shows_suggestions: bool,
    pub limit: usize,
    /// Whether a global shortcut is bound to the entry; a bound entry is never suggested.
    pub has_hot_key: &'a dyn Fn(&Entry) -> bool,
}

impl Default for SearchContext<'static> {
    fn default() -> Self {
        Self { sensitivity: SearchSensitivity::default(), shows_suggestions: true, limit: 200, has_hot_key: &no_hot_key }
    }
}

/// The per-user state one pass reads.
pub struct Prefs<'a> {
    pub usage: &'a Snapshot,
    pub aliases: &'a Aliases,
    pub visibility: &'a Visibility,
    pub favorites: &'a Favorites,
}

/// An application whose key starts with this is BuddyCast itself, never suggested.
pub const OWN_APP_ID_PREFIX: &str = "buddycast";

#[derive(Debug, Clone)]
pub struct SearchIndex {
    slices: BTreeMap<Slice, Vec<Arc<Entry>>>,
    catalog: Vec<Arc<Entry>>,
    hidden_commands: HashSet<CommandID>,
    unlisted_commands: HashSet<CommandID>,
    entries: Vec<Arc<Entry>>,
    revision: u64,
}

impl Default for SearchIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchIndex {
    pub fn new() -> Self {
        let catalog = command_catalog::all().into_iter().map(|e| Arc::new(named(e))).collect();
        let mut index = Self {
            slices: BTreeMap::new(),
            catalog,
            hidden_commands: HashSet::new(),
            unlisted_commands: HashSet::new(),
            entries: Vec::new(),
            revision: 0,
        };
        index.publish();
        index
    }

    /// Every published entry, in section order.
    pub fn entries(&self) -> &[Arc<Entry>] {
        &self.entries
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Replaces one feature's entries, already in their display order. Names are built here.
    pub fn set_slice(&mut self, slice: Slice, entries: Vec<Entry>) -> bool {
        let entries: Vec<Arc<Entry>> = entries.into_iter().map(|e| Arc::new(named(e))).collect();
        if self.slices.get(&slice) == Some(&entries) {
            return false;
        }
        self.slices.insert(slice, entries);
        self.publish()
    }

    pub fn is_command_enabled(&self, command: CommandID) -> bool {
        !self.hidden_commands.contains(&command)
    }

    /// A disabled feature takes its commands out of the index entirely.
    pub fn set_commands_visible(&mut self, commands: &[CommandID], visible: bool) -> bool {
        let before = self.hidden_commands.clone();
        for command in commands {
            if visible {
                self.hidden_commands.remove(command);
            } else {
                self.hidden_commands.insert(*command);
            }
        }
        before != self.hidden_commands && self.publish()
    }

    /// Out of launcher search by a "Show in launcher" switch, yet still runnable by shortcut.
    pub fn set_commands_listed(&mut self, commands: &[CommandID], listed: bool) -> bool {
        let before = self.unlisted_commands.clone();
        for command in commands {
            if listed {
                self.unlisted_commands.remove(command);
            } else {
                self.unlisted_commands.insert(*command);
            }
        }
        before != self.unlisted_commands && self.publish()
    }

    fn publish(&mut self) -> bool {
        let visible_catalog: Vec<&Arc<Entry>> = self
            .catalog
            .iter()
            .filter(|e| {
                command_catalog::command_for(e)
                    .is_none_or(|c| !self.hidden_commands.contains(&c) && !self.unlisted_commands.contains(&c))
            })
            .collect();
        let mut updated: Vec<Arc<Entry>> = Vec::new();
        for (slice, entries) in &self.slices {
            if *slice == Slice::CustomQuickActions {
                continue;
            }
            updated.extend(entries.iter().cloned());
        }
        updated.extend(visible_catalog.iter().filter(|e| e.kind == Kind::QuickAction).map(|e| (*e).clone()));
        updated.extend(self.slices.get(&Slice::CustomQuickActions).into_iter().flatten().cloned());
        updated.extend(visible_catalog.iter().filter(|e| e.kind == Kind::Command).map(|e| (*e).clone()));
        if updated == self.entries {
            return false;
        }
        self.entries = updated;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// The launcher's rows for `query`: ranked matches lead so Return opens the best one, and a
    /// started category only appends. An empty query lays out the sectioned list.
    pub fn results(&self, query: &str, context: &SearchContext, prefs: &Prefs) -> Results {
        let q = query.trim();
        let (matched, match_count) = self.search_results(q, context, prefs);
        // Visibility stays downstream of the ranking, as Tinycast's memo keys require.
        let match_count = matched.iter().take(match_count).filter(|e| prefs.visibility.is_visible(e)).count();
        let visible: Vec<Arc<Entry>> = matched.into_iter().filter(|e| prefs.visibility.is_visible(e)).collect();
        let alias = |e: &Entry| prefs.aliases.alias(e.preference_key()).map(str::to_string);
        if !q.is_empty() {
            let items = visible
                .into_iter()
                .enumerate()
                .map(|(i, entry)| RankedItem {
                    section: if i < match_count { Section::Results } else { Section::Kind(entry.kind) },
                    alias: alias(&entry),
                    slot: None,
                    entry,
                })
                .collect();
            return Results { items, match_count, ..Results::default() };
        }

        let (favorites, rest) = prefs.favorites.ordered(visible.clone());
        let suggested =
            if context.shows_suggestions { self.suggestions(&rest, context, prefs) } else { Vec::new() };
        let shown: HashSet<&str> = favorites.iter().chain(&suggested).map(|e| e.id.as_str()).collect();
        let remaining: Vec<Arc<Entry>> = visible.iter().filter(|e| !shown.contains(e.id.as_str())).cloned().collect();
        let rest = self.by_usage(&remaining, prefs);
        // Above Suggestions: a meeting is worth opening only until it ends.
        let meetings: Vec<Arc<Entry>> = rest.iter().filter(|e| e.kind == Kind::Meeting).cloned().collect();
        let mut items: Vec<RankedItem> = Vec::new();
        for (i, entry) in favorites.iter().enumerate() {
            let slot = favorite_slots::digit_at(i as isize);
            items.push(RankedItem { entry: entry.clone(), section: Section::Favorites, alias: alias(entry), slot });
        }
        let row = |entry: &Arc<Entry>, section| RankedItem { entry: entry.clone(), section, alias: alias(entry), slot: None };
        items.extend(meetings.iter().map(|e| row(e, Section::Meetings)));
        items.extend(suggested.iter().map(|e| row(e, Section::Suggestions)));
        items.extend(rest.iter().filter(|e| e.kind != Kind::Meeting).map(|e| row(e, Section::Kind(e.kind))));
        Results {
            items,
            favorite_count: favorites.len(),
            meeting_count: meetings.len(),
            suggestion_count: suggested.len(),
            match_count: 0,
        }
    }

    /// Ranked matches and any started category's remainder, before visibility applies.
    fn search_results(&self, q: &str, context: &SearchContext, prefs: &Prefs) -> (Vec<Arc<Entry>>, usize) {
        if q.is_empty() {
            return (self.entries.clone(), 0);
        }
        let category = CategoryQuery::new(q);
        if let Some(kind) = Kind::named(&category) {
            return (self.category_listing(kind, &category.name, prefs), 0);
        }
        let ranked = launcher_order::ranked(
            &self.entries,
            &Query::new(q),
            context.sensitivity,
            context.limit,
            |e| &e.search,
            |e| signals(e, prefs),
        );
        let listed = self.category_remainder(&Kind::matching(&category), &ranked, prefs);
        let count = ranked.len();
        (ranked.into_iter().chain(listed).collect(), count)
    }

    /// Slice order is section order, so filtering keeps sections and selection aligned.
    fn category_listing(&self, kind: Kind, query: &str, prefs: &Prefs) -> Vec<Arc<Entry>> {
        let listed: Vec<Arc<Entry>> =
            self.entries.iter().filter(|e| e.kind == kind || normalized(&e.name) == query).cloned().collect();
        self.by_usage(&listed, prefs)
    }

    fn category_remainder(&self, kinds: &HashSet<Kind>, ranked: &[Arc<Entry>], prefs: &Prefs) -> Vec<Arc<Entry>> {
        if kinds.is_empty() {
            return Vec::new();
        }
        let matched: HashSet<&str> = ranked.iter().map(|e| e.id.as_str()).collect();
        let listed: Vec<Arc<Entry>> = self
            .entries
            .iter()
            .filter(|e| kinds.contains(&e.kind) && !matched.contains(e.id.as_str()))
            .cloned()
            .collect();
        self.by_usage(&listed, prefs)
    }

    /// Sorted within each contiguous kind run; meetings keep agenda order.
    fn by_usage(&self, entries: &[Arc<Entry>], prefs: &Prefs) -> Vec<Arc<Entry>> {
        let mut ordered = Vec::with_capacity(entries.len());
        for run in entries.chunk_by(|a, b| a.kind == b.kind) {
            if run[0].kind == Kind::Meeting {
                ordered.extend(run.iter().cloned());
            } else {
                ordered.extend(launcher_order::by_usage(run, |e| signals(e, prefs)));
            }
        }
        ordered
    }

    /// Meetings keep their own section, AI is never pushed, and BuddyCast opening itself goes nowhere.
    fn suggestions(&self, entries: &[Arc<Entry>], context: &SearchContext, prefs: &Prefs) -> Vec<Arc<Entry>> {
        let eligible: Vec<Arc<Entry>> = entries
            .iter()
            .filter(|e| {
                e.kind != Kind::Meeting
                    && e.settings_owner != Some(SettingsPane::Ai)
                    && !e.app_id.as_deref().is_some_and(|id| id.starts_with(OWN_APP_ID_PREFIX))
            })
            .cloned()
            .collect();
        launcher_suggestions::select(&eligible, prefs.usage.now, |e| Traits {
            signals: signals(e, prefs),
            installed_at: e.installed_at,
            has_hot_key: (context.has_hot_key)(e),
            priority: e.suggestion_priority,
        })
    }
}

/// Built once per index change, never per keystroke.
fn named(mut entry: Entry) -> Entry {
    entry.build_search_profile();
    entry
}

fn signals(entry: &Entry, prefs: &Prefs) -> Signals {
    Signals {
        alias: prefs.aliases.alias(entry.preference_key()).map(|a| SearchText::new(a, false)),
        usage: prefs.usage.usage(entry.preference_key()),
        priority: entry.kind.descriptor().rank_priority,
        title: entry.name.clone(),
        boosted_terms: entry.boosted_terms.iter().cloned().collect(),
    }
}

/// What a launch teaches the ranking: `None` records nothing (a query-driven row), and
/// `Some(None)` records the visit without the query, because a category word is no search for
/// the row: learning it would rank every window command under "win".
pub fn visit_for_launch(entry: &Entry, query: Option<&str>) -> Option<Option<String>> {
    if command_catalog::is_query_driven(entry) {
        return None;
    }
    Some(query.filter(|q| !Kind::matching(&CategoryQuery::new(q)).contains(&entry.kind)).map(str::to_string))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::super::launcher_ranking_store::{LauncherRankingStore, LauncherVisit};
    use super::*;

    fn app(name: &str, id: &str) -> Entry {
        let mut entry = Entry::new(format!("/apps/{id}.desktop"), name, Kind::Application);
        entry.app_id = Some(id.into());
        entry
    }

    struct World {
        usage: Snapshot,
        aliases: Aliases,
        visibility: Visibility,
        favorites: Favorites,
    }

    impl World {
        fn new() -> Self {
            Self {
                usage: Snapshot { visits: HashMap::new(), now: 2_000_000_000.0 },
                aliases: Aliases::default(),
                visibility: Visibility::default(),
                favorites: Favorites::default(),
            }
        }

        fn prefs(&self) -> Prefs<'_> {
            Prefs { usage: &self.usage, aliases: &self.aliases, visibility: &self.visibility, favorites: &self.favorites }
        }

        fn opened(&mut self, key: &str, query: &str) {
            let now = self.usage.now;
            self.usage.visits.insert(
                key.into(),
                LauncherVisit {
                    anchor: LauncherRankingStore::anchor(1.0, now),
                    opened_at: now,
                    search_terms: vec![LauncherRankingStore::normalize(query)],
                },
            );
        }
    }

    fn index() -> SearchIndex {
        let mut index = SearchIndex::new();
        index.set_slice(
            Slice::Applications,
            vec![app("Calculator", "org.gnome.Calculator"), app("Firefox", "firefox"), app("Files", "org.gnome.Nautilus")],
        );
        let window = |id: &str, name: &str| Entry::new(id, name, Kind::WindowCommand);
        index.set_slice(
            Slice::WindowCommands,
            vec![window("window:left-half", "Left Half"), window("window:maximize", "Maximize")],
        );
        index
    }

    fn names(results: &Results) -> Vec<&str> {
        results.items.iter().map(|i| i.entry.name.as_str()).collect()
    }

    #[test]
    fn publication_order_is_section_order() {
        let index = index();
        let kinds: Vec<Kind> = index.entries().iter().map(|e| e.kind).collect();
        let first_command = kinds.iter().position(|k| *k == Kind::Command).unwrap();
        assert_eq!(kinds[0], Kind::Application, "apps lead");
        assert!(kinds[..first_command].contains(&Kind::QuickAction), "the built-in quick actions precede the commands");
        assert!(kinds[first_command..].iter().all(|k| *k == Kind::Command), "commands close the list");
    }

    #[test]
    fn an_app_wins_the_tie_with_the_command_named_after_it() {
        let world = World::new();
        let results = index().results("calcu", &SearchContext::default(), &world.prefs());
        assert_eq!(names(&results)[..2], ["Calculator", "Calculator History"]);
        assert!(results.items[..results.match_count].iter().all(|i| i.section == Section::Results));
    }

    #[test]
    fn an_exact_category_lists_the_whole_kind_by_usage() {
        let mut world = World::new();
        world.opened("window:maximize", "max");
        let results = index().results("Window Management", &SearchContext::default(), &world.prefs());
        assert_eq!(names(&results), ["Maximize", "Left Half"], "usage order, under its own section");
        assert_eq!(results.match_count, 0);
        assert!(results.items.iter().all(|i| i.section == Section::Kind(Kind::WindowCommand)));
    }

    #[test]
    fn a_started_category_appends_after_the_ranked_matches() {
        let world = World::new();
        let results = index().results("win", &SearchContext::default(), &world.prefs());
        let ranked = &results.items[..results.match_count];
        assert!(ranked.iter().any(|i| i.entry.name == "Switch Windows"), "an ordinary command still ranks");
        let listed: Vec<&str> = results.items[results.match_count..].iter().map(|i| i.entry.name.as_str()).collect();
        assert!(listed.contains(&"Left Half") && listed.contains(&"Maximize"), "the category follows");
    }

    #[test]
    fn empty_list_sections() {
        let mut world = World::new();
        world.favorites.toggle("firefox");
        world.opened("org.gnome.Nautilus", "fi");
        world.visibility.set_item_visible(false, "org.gnome.Calculator");
        let results = index().results("", &SearchContext::default(), &world.prefs());
        assert_eq!(results.favorite_count, 1);
        assert_eq!(results.items[0].entry.name, "Firefox");
        assert_eq!(results.items[0].slot, Some('1'), "the first favorite owns ⌘1");
        assert_eq!(results.items[1].entry.name, "Files", "what the user opens is suggested");
        assert_eq!(results.items[1].section, Section::Suggestions);
        assert!(!names(&results).contains(&"Calculator"), "a hidden item leaves the list");
        let files = names(&results).iter().filter(|n| **n == "Files").count();
        assert_eq!(files, 1, "a suggested entry leaves its kind section");
        assert!(!results.items.iter().any(|i| i.section == Section::Suggestions && i.entry.name == "Quick AI"), "AI is never suggested");
    }

    #[test]
    fn launches_teach_the_query_unless_it_named_the_category() {
        let window = Entry::new("window:maximize", "Maximize", Kind::WindowCommand);
        assert_eq!(visit_for_launch(&window, Some("win")), Some(None), "a category word is not learned");
        assert_eq!(visit_for_launch(&window, Some("max")), Some(Some("max".into())));
        let browser = command_catalog::make_entry(CommandID::OpenInBrowser, None);
        assert_eq!(visit_for_launch(&browser, Some("github.com")), None, "a query-driven row learns nothing");
    }

    #[test]
    fn an_alias_rides_on_the_row() {
        let mut world = World::new();
        world.aliases.set_alias("ff", "firefox");
        let results = index().results("ff", &SearchContext::default(), &world.prefs());
        assert_eq!(results.items[0].entry.name, "Firefox", "an exact alias is rule 1");
        assert_eq!(results.items[0].alias.as_deref(), Some("ff"));
    }
}
