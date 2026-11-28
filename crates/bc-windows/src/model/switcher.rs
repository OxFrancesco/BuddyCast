// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowSwitcher/Model/WindowSwitchEntry.swift`,
// `Tinycast/Features/WindowSwitcher/Model/WindowSwitchOrder.swift`,
// `Tinycast/Features/WindowSwitcher/Model/WindowSwitchPolicy.swift` and
// `Tinycast/Features/WindowSwitcher/Model/WindowSwitchQuery.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: ranking takes the
// launcher's relevance function as a parameter, since this crate does not own search.

//! The window switcher's pure half: one row per window, the MRU order, and query ranking.

/// One open window the switcher offers. A handle, not a compositor address: this layer stays pure.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WindowSwitchEntry {
    /// The sweep's index for this window; the session maps it back to an address.
    pub handle: i64,
    pub app_name: String,
    /// The window class, which names the app's desktop entry and icon.
    pub bundle_id: String,
    /// A themed icon name or path for the app, when the sweep resolved one.
    pub icon: Option<String>,
    pub title: String,
    /// Hyprland: the window sits on a special (scratchpad) workspace.
    pub is_minimized: bool,
    /// Lower is nearer the front; `i64::MAX` when nothing ranks it.
    pub app_rank: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchRole {
    Name,
    Owner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchAlias {
    pub text: String,
    pub role: SearchRole,
}

impl WindowSwitchEntry {
    /// A string, because every palette list identifies its rows by one.
    pub fn id(&self) -> String { self.handle.to_string() }

    /// A document window with no title yet reads as its app rather than as a blank row.
    pub fn display_title(&self) -> &str { if self.title.trim().is_empty() { &self.app_name } else { &self.title } }

    /// The app name rides as owner, not as a name: every window of one app shares it.
    pub fn search_fields(&self) -> Vec<SearchAlias> {
        vec![
            SearchAlias { text: self.display_title().to_string(), role: SearchRole::Name },
            SearchAlias { text: self.app_name.clone(), role: SearchRole::Owner },
        ]
    }
}

/// The order an empty query shows: most recently used first, minimized windows last. Total, so
/// the sort is deterministic however the sweep enumerated windows.
pub fn sorted(entries: &[WindowSwitchEntry]) -> Vec<WindowSwitchEntry> {
    let mut list = entries.to_vec();
    list.sort_by(|l, r| {
        l.is_minimized
            .cmp(&r.is_minimized)
            .then(l.app_rank.cmp(&r.app_rank))
            .then_with(|| l.app_name.to_lowercase().cmp(&r.app_name.to_lowercase()))
            .then(l.handle.cmp(&r.handle))
    });
    list
}

/// Which windows a switch offers. On Hyprland every mapped client is a standard window, so the
/// sweep passes `true`; the rule stays for parity with Tinycast's harness.
pub fn is_switchable(is_standard_window: bool, is_minimized: bool, can_minimize: impl FnOnce() -> bool) -> bool {
    is_standard_window || (is_minimized && can_minimize())
}

pub const RESULT_LIMIT: usize = 200;

/// A match quality for a query against an entry's fields; higher is better, `None` is no match.
pub type Relevance<'a> = &'a dyn Fn(&str, &[SearchAlias]) -> Option<i64>;

/// Ties break on the incoming position, so equally good matches keep the recency order.
pub fn rank(entries: &[WindowSwitchEntry], query: &str, relevance: Relevance) -> Vec<WindowSwitchEntry> {
    let query = query.trim();
    if query.is_empty() {
        return entries.iter().take(RESULT_LIMIT).cloned().collect();
    }
    let mut scored: Vec<(usize, i64)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| relevance(query, &e.search_fields()).map(|q| (i, q)))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.into_iter().take(RESULT_LIMIT).map(|(i, _)| entries[i].clone()).collect()
}

/// A stand-in for the launcher's `SearchRelevance` until the app passes its own: exact beats
/// prefix beats word prefix beats substring, and a name match beats an owner match.
pub fn basic_relevance(query: &str, fields: &[SearchAlias]) -> Option<i64> {
    let q = query.to_lowercase();
    fields
        .iter()
        .filter_map(|field| {
            let text = field.text.to_lowercase();
            let base = if text == q {
                400
            } else if text.starts_with(&q) {
                300
            } else if text.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
                200
            } else if text.contains(&q) {
                100
            } else {
                return None;
            };
            Some(base + if field.role == SearchRole::Name { 50 } else { 0 })
        })
        .max()
}
