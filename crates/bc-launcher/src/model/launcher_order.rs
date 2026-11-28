// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/LauncherOrder.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! The launcher's two orderings: the ranked list for a query and the usage order of the empty
//! list. Pure, so the tests rank the shipped code.

use std::collections::HashSet;

use super::collate::standard_compare;
use super::entry_naming::SearchProfile;
use super::launcher_match::{Outcome, SearchSensitivity, SearchText, match_text};
use super::launcher_ranking_store::LauncherUsage;
use super::search_relevance::{Candidate as FoldedCandidate, FuzzyQuery, Tier, fuzzy_match, normalized};

/// Folded once per pass, in both forms the fields compare against.
#[derive(Debug, Clone)]
pub struct Query {
    /// Titles, subtitles, keywords and search terms compare against the Latin reading.
    pub latin: SearchText,
    /// Alternate titles and aliases compare against the text as typed.
    pub typed: SearchText,
    pub term: String,
}

impl Query {
    pub fn new(raw: &str) -> Self {
        let trimmed = raw.trim();
        let latin = SearchText::new(trimmed, true);
        let typed = SearchText::new(trimmed, false);
        let term = typed.string();
        Self { latin, typed, term }
    }

    pub fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }
}

/// A query read as the name of a category: exact, or a prefix of a word three letters on.
#[derive(Debug, Clone)]
pub struct CategoryQuery {
    pub name: String,
    query: FuzzyQuery,
}

impl CategoryQuery {
    const PREFIX_LENGTH: usize = 3;

    pub fn new(raw: &str) -> Self {
        let name = normalized(&raw.split_whitespace().collect::<Vec<_>>().join(" "));
        let query = FuzzyQuery::new(&name);
        Self { name, query }
    }

    pub fn matches(&self, candidate: &FoldedCandidate) -> bool {
        if self.query.is_empty() {
            return false;
        }
        let Some(m) = fuzzy_match(&self.query, candidate) else { return false };
        match m.tier {
            Tier::Exact => true,
            Tier::Prefix | Tier::WordStart => m.query_length >= Self::PREFIX_LENGTH,
            Tier::Substring | Tier::Subsequence => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signals {
    pub alias: Option<SearchText>,
    pub usage: LauncherUsage,
    /// Which kind wins a full tie; higher first.
    pub priority: i32,
    pub title: String,
    /// Queries this entry wins until the user opens a rival more.
    pub boosted_terms: HashSet<String>,
}

pub fn ranked<Item: Clone>(
    items: &[Item],
    query: &Query,
    sensitivity: SearchSensitivity,
    limit: usize,
    profile: impl Fn(&Item) -> &SearchProfile,
    signals: impl Fn(&Item) -> Signals,
) -> Vec<Item> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, Candidate)> = items
        .iter()
        .enumerate()
        .filter_map(|(position, item)| {
            let signals = signals(item);
            let facts = Facts::new(profile(item), &signals, query, sensitivity)?;
            Some((position, Candidate { facts: Some(facts), signals, position }))
        })
        .collect();
    let length = query.latin.units.len();
    scored.sort_by(|a, b| order(&a.1, &b.1, length));
    scored.into_iter().take(limit).map(|(position, _)| items[position].clone()).collect()
}

/// The empty list: most frecent first, then aliased entries, then by kind and name.
pub fn by_usage<Item: Clone>(items: &[Item], signals: impl Fn(&Item) -> Signals) -> Vec<Item> {
    let mut candidates: Vec<Candidate> = items
        .iter()
        .enumerate()
        .map(|(position, item)| Candidate { facts: None, signals: signals(item), position })
        .collect();
    candidates.sort_by(|a, b| {
        let order = tiebreak(a, b);
        if order != 0 { order.cmp(&0) } else { a.position.cmp(&b.position) }
    });
    candidates.into_iter().map(|c| items[c.position].clone()).collect()
}

// One entry's match

struct Candidate {
    facts: Option<Facts>,
    signals: Signals,
    position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AliasHit {
    None,
    Prefix,
    Exact,
}

/// How a past search term relates to the query; `length` is the stored term's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TermHit {
    None,
    Exact(usize),
    Prefix(usize),
    Overbounds(usize),
}

impl TermHit {
    fn strength(self) -> i32 {
        match self {
            TermHit::None => 0,
            TermHit::Overbounds(_) => 1,
            TermHit::Prefix(_) => 2,
            TermHit::Exact(_) => 3,
        }
    }

    fn is_exact(self) -> bool {
        matches!(self, TermHit::Exact(_))
    }

    fn is_prefix(self) -> bool {
        matches!(self, TermHit::Prefix(_))
    }

    /// A stored term this long or longer is specific enough to reorder a longer query.
    fn is_long_overbounds(self) -> bool {
        matches!(self, TermHit::Overbounds(length) if length >= OVERBOUNDS_FLOOR)
    }
}

/// `None` when the entry does not match at all.
struct Facts {
    alias: AliasHit,
    is_boosted: bool,
    title_exact: bool,
    /// The best of the title and alternate titles; an exact hit is `i64::MAX`.
    title: i64,
    title_prefix: bool,
    subtitle_exact: bool,
    subtitle: i64,
    term: TermHit,
}

impl Facts {
    fn new(profile: &SearchProfile, signals: &Signals, query: &Query, sensitivity: SearchSensitivity) -> Option<Self> {
        let latin_length = query.latin.units.len();
        let typed_length = query.typed.units.len();
        let alias = signals.alias.as_ref().map_or(AliasHit::None, |a| alias_hit(a, &query.typed));
        let is_boosted = signals.boosted_terms.contains(&query.term);
        let title_match = match_text(&query.latin, &profile.title);
        let mut alternate_titles: Vec<&SearchText> = profile.alternate_titles.iter().collect();
        if alias == AliasHit::None
            && let Some(text) = &signals.alias
        {
            alternate_titles.push(text);
        }
        let alternates: Vec<Option<Outcome>> =
            alternate_titles.iter().map(|a| match_text(&query.typed, a)).collect();
        let subtitle_match = profile.subtitle.as_ref().and_then(|s| match_text(&query.latin, s));

        let passes = |outcome: &Option<Outcome>, length: usize| {
            outcome.as_ref().is_some_and(|o| sensitivity.accepts(o, length))
        };
        let is_matching = alias != AliasHit::None
            || passes(&title_match, latin_length)
            || alternates.iter().any(|a| passes(a, typed_length))
            || passes(&subtitle_match, latin_length)
            || profile.keywords.iter().any(|k| passes(&match_text(&query.latin, k), latin_length));
        if !is_matching {
            return None;
        }

        let title_exact =
            title_match == Some(Outcome::Exact) || alternates.contains(&Some(Outcome::Exact));
        let title = alternates.iter().fold(value(&title_match), |best, a| best.max(value(a)));
        let title_prefix = profile.title.units.starts_with(&query.latin.units)
            || alternate_titles.iter().any(|a| a.units.starts_with(&query.typed.units));
        Some(Facts {
            alias,
            is_boosted,
            title_exact,
            title,
            title_prefix,
            subtitle_exact: subtitle_match == Some(Outcome::Exact),
            subtitle: value(&subtitle_match),
            term: term_hit(&signals.usage.search_terms, &query.latin.units),
        })
    }
}

/// A miss sorts below every alignment.
fn value(outcome: &Option<Outcome>) -> i64 {
    outcome.as_ref().map_or(i64::MIN, Outcome::value)
}

/// A prefix hit must leave some of the alias still untyped.
fn alias_hit(alias: &SearchText, query: &SearchText) -> AliasHit {
    let (a, q) = (&alias.units, &query.units);
    if a.len() > q.len() {
        return if a.starts_with(q) { AliasHit::Prefix } else { AliasHit::None };
    }
    if a == q { AliasHit::Exact } else { AliasHit::None }
}

/// Newest term first: an exact one wins outright, then the newest prefix.
fn term_hit(terms: &[String], query: &[u16]) -> TermHit {
    let mut best = TermHit::None;
    for term in terms.iter().rev() {
        let stored: Vec<u16> = term.encode_utf16().collect();
        if stored.is_empty() {
            continue;
        }
        if stored.len() > query.len() {
            if !stored.starts_with(query) {
                continue;
            }
            if !best.is_prefix() {
                best = TermHit::Prefix(stored.len());
            }
        } else if stored.len() == query.len() {
            if stored == query {
                return TermHit::Exact(stored.len());
            }
        } else if query.starts_with(&stored) {
            let extra = query.len() - stored.len();
            if extra > OVERBOUNDS_REACH {
                continue;
            }
            match best {
                TermHit::None => best = TermHit::Overbounds(stored.len()),
                TermHit::Overbounds(length) if stored.len() > length => {
                    best = TermHit::Overbounds(stored.len())
                }
                _ => {}
            }
        }
    }
    best
}

/// How many characters a query may run past a stored term and still be read as it.
const OVERBOUNDS_REACH: usize = 3;
const OVERBOUNDS_FLOOR: usize = 3;

// The comparator

fn order(a: &Candidate, b: &Candidate, length: usize) -> std::cmp::Ordering {
    let order = compare(a, b, length);
    if order != 0 { order.cmp(&0) } else { a.position.cmp(&b.position) }
}

/// Negative puts `a` first; the first rule that separates the two decides.
fn compare(a: &Candidate, b: &Candidate, length: usize) -> i32 {
    let (Some(x), Some(y)) = (&a.facts, &b.facts) else { return tiebreak(a, b) };
    if x.alias != y.alias && (x.alias == AliasHit::Exact || y.alias == AliasHit::Exact) {
        return if x.alias == AliasHit::Exact { -1 } else { 1 };
    }
    if x.is_boosted != y.is_boosted {
        let (boosted, other) = if x.is_boosted { (a, b) } else { (b, a) };
        let used = other.signals.usage.frecency;
        if !(used > 1.0 && used > boosted.signals.usage.frecency) {
            return if x.is_boosted { -1 } else { 1 };
        }
    }
    if length > 3 && (x.title_exact || y.title_exact) {
        if !(x.title_exact && y.title_exact) {
            return if x.title_exact { -1 } else { 1 };
        }
        return first(&[term_strength(x.term, y.term), frecency(a, b)]).unwrap_or_else(|| tiebreak(a, b));
    }
    if x.term.is_exact() || y.term.is_exact() {
        if !(x.term.is_exact() && y.term.is_exact()) {
            return if x.term.is_exact() { -1 } else { 1 };
        }
        return first(&[frecency(a, b)]).unwrap_or_else(|| tiebreak(a, b));
    }
    if x.subtitle_exact || y.subtitle_exact {
        if !(x.subtitle_exact && y.subtitle_exact) {
            return if x.subtitle_exact { -1 } else { 1 };
        }
        return first(&[frecency(a, b), descending(x.title, y.title)]).unwrap_or_else(|| tiebreak(a, b));
    }
    if (x.alias == AliasHit::Prefix) != (y.alias == AliasHit::Prefix) {
        return if x.alias == AliasHit::Prefix { -1 } else { 1 };
    }
    if x.term.is_prefix() != y.term.is_prefix() {
        return if x.term.is_prefix() { -1 } else { 1 };
    }
    if x.term != TermHit::None && y.term != TermHit::None {
        if x.term.is_prefix()
            && y.term.is_prefix()
            && let Some(order) = first(&[frecency(a, b)])
        {
            return order;
        }
        if let (TermHit::Overbounds(left), TermHit::Overbounds(right)) = (x.term, y.term)
            && left != right
            && (left >= OVERBOUNDS_FLOOR || right >= OVERBOUNDS_FLOOR)
        {
            return descending(left, right);
        }
        if x.term.is_long_overbounds() != y.term.is_long_overbounds() {
            return if x.term.is_long_overbounds() { -1 } else { 1 };
        }
    }
    if x.term.is_long_overbounds() && y.term == TermHit::None {
        return -1;
    }
    if y.term.is_long_overbounds() && x.term == TermHit::None {
        return 1;
    }
    first(&[
        descending(x.title.max(x.subtitle), y.title.max(y.subtitle)),
        frecency(a, b),
        descending(x.title, y.title),
        descending(x.title_prefix, y.title_prefix),
        descending(a.signals.priority, b.signals.priority),
    ])
    .unwrap_or_else(|| collate(a, b))
}

/// What decides two entries the query cannot tell apart.
fn tiebreak(a: &Candidate, b: &Candidate) -> i32 {
    let aliased = descending(a.signals.alias.is_some(), b.signals.alias.is_some());
    first(&[frecency(a, b), aliased, descending(a.signals.priority, b.signals.priority)])
        .unwrap_or_else(|| collate(a, b))
}

fn term_strength(x: TermHit, y: TermHit) -> i32 {
    if x.strength() != y.strength() {
        return descending(x.strength(), y.strength());
    }
    if let (TermHit::Overbounds(left), TermHit::Overbounds(right)) = (x, y) {
        return descending(left, right);
    }
    0
}

fn frecency(a: &Candidate, b: &Candidate) -> i32 {
    descending(a.signals.usage.frecency, b.signals.usage.frecency)
}

fn collate(a: &Candidate, b: &Candidate) -> i32 {
    match standard_compare(&a.signals.title, &b.signals.title) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Equal => 0,
    }
}

fn descending<V: PartialOrd>(left: V, right: V) -> i32 {
    if left == right {
        0
    } else if left > right {
        -1
    } else {
        1
    }
}

fn first(orders: &[i32]) -> Option<i32> {
    orders.iter().copied().find(|o| *o != 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::entry_naming::tests::make;
    use super::super::launcher_ranking_store::{LauncherRankingStore, LauncherVisit};
    use super::*;

    #[derive(Clone)]
    pub(crate) struct Item {
        pub name: String,
        pub alternates: Vec<String>,
        pub subtitle: Option<String>,
        pub keywords: Vec<String>,
        pub alias: Option<String>,
        pub frecency: f64,
        /// Most recent last, as the store keeps them.
        pub terms: Vec<String>,
        pub priority: i32,
        pub boosted: Vec<String>,
        pub profile: SearchProfile,
    }

    impl Item {
        pub fn new(name: &str) -> Self {
            Item {
                name: name.into(),
                alternates: vec![],
                subtitle: None,
                keywords: vec![],
                alias: None,
                frecency: 1.0,
                terms: vec![],
                priority: 3,
                boosted: vec![],
                profile: SearchProfile::default(),
            }
            .built()
        }

        fn built(mut self) -> Self {
            let alternates: Vec<&str> = self.alternates.iter().map(String::as_str).collect();
            let keywords: Vec<&str> = self.keywords.iter().map(String::as_str).collect();
            self.profile = make(&self.name, &alternates, self.subtitle.as_deref(), &keywords);
            self
        }

        pub fn alternates(mut self, a: &[&str]) -> Self {
            self.alternates = a.iter().map(|s| s.to_string()).collect();
            self.built()
        }
        pub fn subtitle(mut self, s: &str) -> Self {
            self.subtitle = Some(s.into());
            self.built()
        }
        pub fn keywords(mut self, k: &[&str]) -> Self {
            self.keywords = k.iter().map(|s| s.to_string()).collect();
            self.built()
        }
        pub fn alias(mut self, a: &str) -> Self {
            self.alias = Some(a.into());
            self
        }
        pub fn frecency(mut self, f: f64) -> Self {
            self.frecency = f;
            self
        }
        pub fn terms(mut self, t: &[&str]) -> Self {
            self.terms = t.iter().map(|s| s.to_string()).collect();
            self
        }
        pub fn priority(mut self, p: i32) -> Self {
            self.priority = p;
            self
        }
        pub fn boosted(mut self, b: &[&str]) -> Self {
            self.boosted = b.iter().map(|s| s.to_string()).collect();
            self
        }

        pub fn signals(&self) -> Signals {
            Signals {
                alias: self.alias.as_deref().map(|a| SearchText::new(a, false)),
                usage: LauncherUsage { frecency: self.frecency, search_terms: self.terms.clone() },
                priority: self.priority,
                title: self.name.clone(),
                boosted_terms: self.boosted.iter().cloned().collect(),
            }
        }
    }

    fn rank(query: &str, items: &[Item]) -> Vec<String> {
        ranked(items, &Query::new(query), SearchSensitivity::High, 200, |i| &i.profile, Item::signals)
            .into_iter()
            .map(|i| i.name)
            .collect()
    }

    fn top(query: &str, items: &[Item]) -> Option<String> {
        rank(query, items).into_iter().next()
    }

    fn i(name: &str) -> Item {
        Item::new(name)
    }

    // FuzzTests `comparator`.
    #[test]
    fn comparator() {
        assert_eq!(top("fig", &[i("Fig"), i("Figma").alias("fig")]).as_deref(), Some("Figma"), "an exact alias beats an exact title");
        assert_eq!(
            top("chat", &[i("ChatGPT"), i("AI Chat").boosted(&["ai", "chat"])]).as_deref(),
            Some("AI Chat"),
            "a boosted term beats a stronger alignment"
        );
        assert_eq!(
            top("chat", &[i("ChatGPT").frecency(300.0), i("AI Chat").frecency(101.0).boosted(&["chat"])]).as_deref(),
            Some("ChatGPT"),
            "…until the other entry is the one the user opens more"
        );
        assert_eq!(
            top("notes", &[i("Search Notes").frecency(900.0).terms(&["notes"]), i("Notes")]).as_deref(),
            Some("Notes"),
            "past three letters an exact title beats any habit"
        );
        assert_eq!(
            top("not", &[i("Not"), i("Notes").frecency(200.0).terms(&["not"])]).as_deref(),
            Some("Notes"),
            "at three letters an exact search term beats an exact title"
        );
        assert_eq!(
            top("sa", &[i("Safari"), i("Slack").frecency(150.0).terms(&["sa"])]).as_deref(),
            Some("Slack"),
            "an exact search term beats a stronger alignment"
        );
        assert_eq!(
            top("brew", &[i("Brewer"), i("Search").subtitle("Brew")]).as_deref(),
            Some("Search"),
            "an exact subtitle lists an extension's commands first"
        );
        assert_eq!(top("sp", &[i("Spotify"), i("Arc").alias("spaces")]).as_deref(), Some("Arc"), "an alias prefix beats a stronger alignment");
        let appearance = i("Toggle System Appearance").alias("toggle light / dark");
        assert_eq!(rank("dark", &[i("Safari"), appearance.clone()]), ["Toggle System Appearance"], "a later word of an alias finds its entry");
        assert_eq!(
            rank("dark", &[appearance, i("Darkroom")]),
            ["Darkroom", "Toggle System Appearance"],
            "…ranked by its score, so a title prefix still wins"
        );
        assert!(rank("term", &[i("Ghostty").alias("myterm")]).is_empty(), "a mid-word alias hit stays under the sensitivity");
        assert_eq!(
            top("s", &[i("Slack").frecency(400.0), i("Safari").frecency(101.0).terms(&["safari"])]).as_deref(),
            Some("Safari"),
            "a term the query prefixes reaches back to shorter queries"
        );
        let fantastical = i("Fantastical").keywords(&["calendar"]).frecency(150.0).terms(&["cal"]);
        assert_eq!(
            top("cale", &[i("Calendar"), fantastical.clone()]).as_deref(),
            Some("Fantastical"),
            "a term a longer query runs past still counts, three letters or more"
        );
        let short = fantastical.terms(&["ca"]);
        assert_eq!(top("cale", &[i("Calendar"), short]).as_deref(), Some("Calendar"), "…but not from two");
        assert_eq!(
            top("chrome", &[i("Google Chrome").frecency(800.0), i("Chrome Remote Desktop")]).as_deref(),
            Some("Chrome Remote Desktop"),
            "the stronger alignment wins before usage"
        );
        assert_eq!(top("s", &[i("Safari"), i("Slack").frecency(200.0)]).as_deref(), Some("Slack"), "frecency breaks an equal alignment");
        assert_eq!(top("ma", &[i("Search").subtitle("Maps"), i("Maps")]).as_deref(), Some("Maps"), "a title hit beats the same score on a subtitle");
        assert_eq!(
            top("ap", &[i("AirPort Utility"), i("App Store")]).as_deref(),
            Some("App Store"),
            "a title the query starts beats the same score skipping to a later word"
        );
        assert_eq!(
            top("dev", &[i("Desk View").priority(4), i("Device Hub").priority(1)]).as_deref(),
            Some("Device Hub"),
            "…ahead of kind priority"
        );
        assert_eq!(
            top("ap", &[i("App Store"), i("AirPort Utility").frecency(200.0)]).as_deref(),
            Some("AirPort Utility"),
            "…but behind frecency"
        );
        assert_eq!(
            top("settings", &[i("Tinycast Settings").priority(3), i("System Settings").priority(4)]).as_deref(),
            Some("System Settings"),
            "an app wins the tie a Tinycast command ties it on"
        );
        assert_eq!(rank("item", &[i("Item 10"), i("Item 2")]), ["Item 2", "Item 10"], "names compare numerically last");
        assert_eq!(
            rank("ical", &[i("Calendar").keywords(&["iCal"]), i("iCal Import")]),
            ["iCal Import", "Calendar"],
            "a keyword finds an entry without ranking it"
        );
        assert_eq!(
            rank("sys", &[i("Utility").keywords(&["sysadmin"]), i("系统设置").alternates(&["System Settings"])]),
            ["系统设置", "Utility"],
            "an alternate title ranks, where a keyword only finds"
        );
        let usage: Vec<String> = by_usage(
            &[i("Zed"), i("Arc").alias("a"), i("Maps").frecency(300.0), i("Mail").priority(4)],
            Item::signals,
        )
        .into_iter()
        .map(|i| i.name)
        .collect();
        assert_eq!(usage, ["Maps", "Arc", "Mail", "Zed"], "the empty list reads frecency, then aliases, then kind, then name");
    }

    // FuzzTests `categories`.
    #[test]
    fn categories() {
        let names: Vec<FoldedCandidate> = ["Window Management", "Window Command", "Window Layouts", "Window Layout"]
            .iter()
            .map(|n| FoldedCandidate::new(n))
            .collect();
        let matching = |raw: &str| -> Vec<String> {
            let q = CategoryQuery::new(raw);
            names.iter().filter(|n| q.matches(n)).map(|n| n.text.clone()).collect()
        };
        for query in ["win", "window", "WINDOW", "ｗｉｎｄｏｗ", "wíndow", " \twindow\n"] {
            assert_eq!(matching(query).len(), names.len(), "'{query}' finds both window categories");
        }
        assert_eq!(matching("window man"), ["window management"], "a partial category phrase narrows to management");
        assert_eq!(matching("window \t\n man"), ["window management"], "category whitespace is folded once");
        assert_eq!(matching("manage"), ["window management"], "a later word finds its category");
        assert_eq!(matching("window com"), ["window command"], "a label finds the same category");
        assert_eq!(matching("lay"), ["window layouts", "window layout"], "a later layout word stays specific");
        for query in ["", " \t\n", "w", "wi", "ind", "wnd", "windowx", "window manager"] {
            assert!(matching(query).is_empty(), "'{query}' expands no categories");
        }
        assert!(CategoryQuery::new("AI").matches(&FoldedCandidate::new("AI")), "an exact short category is still valid");
        assert_eq!(
            CategoryQuery::new(" \nＳＹＳＴＥＭ\tSettings ").name,
            "system settings",
            "canonical category names share the launcher fold"
        );
    }

    // FuzzTests `denseIndex`.
    const NOW: f64 = 2_000_000_000.0;

    fn index() -> Vec<Item> {
        let apps = [
            "Screen Sharing", "Calculator", "Xcode", "Google Chrome", "AirPort Utility", "Notes", "微信",
            "网易云音乐", "Телеграм", "Café Noir",
        ];
        let mut index: Vec<Item> = apps.iter().map(|n| i(n).priority(4)).collect();
        index.extend([
            i("Safari").alternates(&["浏览器"]).priority(4),
            i("Slack").alternates(&["Work Chat"]).priority(4),
            i("System Settings").alternates(&["System Preferences", "Preferences", "Settings"]).priority(4),
            i("Calendar").alternates(&["iCal"]).priority(4),
            i("Contacts").alternates(&["Address Book"]).priority(4),
            i("Visual Studio Code").keywords(&["Code"]).priority(4),
            i("Game Center").priority(1),
            i("Sound").priority(1),
            i("Tinycast Settings"),
            i("Calculator History"),
            i("AI Chat").boosted(&["ai", "chat"]),
            i("Search Files"),
            i("Switch Windows"),
            i("Search Notes"),
            i("Show Notes"),
            i("Set Volume"),
            i("Search").subtitle("Brew"),
            i("Upgrade").subtitle("Brew"),
            i("Signature Block").alternates(&["sig"]),
        ]);
        index
    }

    /// One pick, replayed through the shipped store's own arithmetic.
    fn picking(name: &str, query: &str, days_ago: f64) -> Vec<Item> {
        let at = NOW - days_ago * 86_400.0;
        let visit = LauncherVisit {
            anchor: LauncherRankingStore::anchor(1.0, at),
            opened_at: at,
            search_terms: if query.is_empty() { vec![] } else { vec![LauncherRankingStore::normalize(query)] },
        };
        let usage = LauncherRankingStore::usage(Some(&visit), NOW);
        index()
            .into_iter()
            .map(|item| {
                if item.name != name {
                    return item;
                }
                let mut picked = item;
                picked.frecency = usage.frecency;
                picked.terms = usage.search_terms.clone();
                picked
            })
            .collect()
    }

    #[test]
    fn dense_index() {
        let index = index();
        let cases = [
            ("settings", "System Settings", "Apple's alternate name beats Tinycast Settings"),
            ("sett", "System Settings", "…and so does its prefix"),
            ("preferences", "System Settings", "an old name Apple still declares"),
            ("ical", "Calendar", "a vendor's old name for itself"),
            ("address book", "Contacts", "…two words long"),
            ("work chat", "Slack", "a renamed bundle, by the name on disk"),
            ("vsc", "Visual Studio Code", "initials of a three-word name"),
            ("code", "Visual Studio Code", "a last word, where Xcode only matches mid-word"),
            ("gc", "Google Chrome", "initials, over a pane sharing them"),
            ("calcu", "Calculator", "an app wins the tie with the command named after it"),
            ("ai", "AI Chat", "a boosted term over an app it ties"),
            ("notes", "Notes", "past three letters, an exact title wins"),
            ("cafe", "Café Noir", "an accent typed without it"),
            ("ｃａｆｅ", "Café Noir", "…full-width"),
            ("微信", "微信", "a Chinese name typed in Chinese"),
            ("weixin", "微信", "…as pinyin"),
            ("wx", "微信", "…as pinyin initials"),
            ("wyyyl", "网易云音乐", "…initials of a longer name"),
            ("telegram", "Телеграм", "a Cyrillic name typed in Latin"),
            ("sig", "Signature Block", "a snippet's keyword"),
            ("brew", "Search", "an extension's title lists its commands"),
            ("window", "Switch Windows", "an ordinary command still matches a category prefix"),
        ];
        for (query, expected, why) in cases {
            let ranked = rank(query, &index);
            assert_eq!(ranked.first().map(String::as_str), Some(expected), "'{query}' {why}: got {:?}", &ranked[..ranked.len().min(3)]);
        }
        assert!(!rank("ll", &index).contains(&"Safari".to_string()), "an alternate title mints no pinyin");
        assert!(!rank("olu", &index).contains(&"Set Volume".to_string()), "High keeps letter soup out");
        assert_eq!(top("sa", &picking("Slack", "sa", 0.0)).as_deref(), Some("Slack"), "a pick is learned for its query");
        assert_eq!(top("s", &picking("Slack", "sa", 0.0)).as_deref(), Some("Slack"), "…and recalled under a shorter one");
        assert_eq!(top("sa", &picking("Slack", "sa", 18.0)).as_deref(), Some("Safari"), "a stale habit stops steering");
        assert_eq!(
            top("ss", &picking("System Settings", "ss", 0.0)).as_deref(),
            Some("System Settings"),
            "initials win once used"
        );
        assert_eq!(top("c", &picking("Contacts", "", 0.0)).as_deref(), Some("Contacts"), "a launch from the empty list is use too");
    }
}
