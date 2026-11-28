// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/LauncherMatch.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! The root-search scorer: the best alignment of a query over one field's text.

use super::script_romanization;
use super::search_relevance::normalized;

/// Folded once per index change, never per keystroke.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SearchText {
    /// UTF-16, because the scorer walks it by index on every keystroke.
    pub units: Vec<u16>,
    /// Word starts no separator marks, such as a capital after a lowercase letter.
    pub humps: Vec<usize>,
}

impl SearchText {
    /// `transliterated` reads another script the way it is typed: `微信` as `wei xin`.
    pub fn new(raw: &str, transliterated: bool) -> Self {
        let latin = if transliterated { script_romanization::latin(raw) } else { None };
        let humps = if latin.is_none() { Self::humps_in(raw) } else { Vec::new() };
        let text = latin.unwrap_or_else(|| normalized(raw));
        Self { units: text.encode_utf16().collect(), humps }
    }

    pub fn from_units(units: Vec<u16>, humps: Vec<usize>) -> Self {
        Self { units, humps }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn string(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }

    /// Two texts as one phrase, so `brew search` reaches `Search` under `Brew`.
    pub fn joined(&self, other: &SearchText) -> SearchText {
        let mut units = self.units.clone();
        units.push(SPACE);
        units.extend_from_slice(&other.units);
        let mut humps = self.humps.clone();
        humps.extend(other.humps.iter().map(|h| h + self.units.len() + 1));
        SearchText { units, humps }
    }

    /// ASCII only: its fold keeps every index, where a non-ASCII fold can shift them.
    fn humps_in(raw: &str) -> Vec<usize> {
        let lower = |b: u8| b.is_ascii_lowercase();
        let upper = |b: u8| b.is_ascii_uppercase();
        let digit = |b: u8| b.is_ascii_digit();
        let mut humps = Vec::new();
        let (mut before_previous, mut previous) = (0u8, 0u8);
        for (offset, byte) in raw.bytes().enumerate() {
            if byte >= 0x80 {
                return Vec::new();
            }
            if (lower(previous) && upper(byte)) || (digit(previous) && (lower(byte) || upper(byte))) {
                humps.push(offset);
            } else if upper(before_previous) && upper(previous) && lower(byte) {
                // The capital before this lowercase letter ends an acronym and starts a word.
                humps.push(offset - 1);
            }
            (before_previous, previous) = (previous, byte);
        }
        humps
    }
}

pub const SPACE: u16 = 0x20;

/// Below this many letters the pre-check costs more than the alignment it would skip.
const PRECHECK_THRESHOLD: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Exact,
    /// `skipped` counts query separators with nothing to land on.
    Scored { score: i64, skipped: usize },
}

impl Outcome {
    pub fn value(&self) -> i64 {
        match self {
            Outcome::Exact => i64::MAX,
            Outcome::Scored { score, .. } => *score,
        }
    }
}

/// The best alignment of a query over a text, where a word start outscores any other letter.
pub fn match_text(query: &SearchText, target: &SearchText) -> Option<Outcome> {
    let q = &query.units;
    let t = &target.units;
    if q.is_empty() {
        return None;
    }
    if q == t {
        return Some(Outcome::Exact);
    }
    let letters = q.iter().filter(|u| !is_separator(**u)).count();
    if letters > t.len() {
        return None;
    }
    if letters > PRECHECK_THRESHOLD && !is_rough_subsequence(q, t) {
        return None;
    }
    align(q, t, &target.humps, letters)
}

pub fn is_separator(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x0A | 0x20 | 0x28 | 0x29 | 0x2D | 0x2E | 0x2F | 0x5B | 0x5D)
}

/// A query separator may skip ahead, so this only rules out a letter the text lacks.
fn is_rough_subsequence(q: &[u16], t: &[u16]) -> bool {
    let mut position = 0;
    for &unit in q {
        if is_separator(unit) {
            if position < t.len() && is_separator(t[position]) {
                position += 1;
            }
            continue;
        }
        match t[position.min(t.len())..].iter().position(|u| *u == unit) {
            Some(found) => position += found + 1,
            None => return false,
        }
    }
    true
}

/// One row per query character; a running maximum keeps a row linear in the text.
fn align(q: &[u16], t: &[u16], humps: &[usize], letters: usize) -> Option<Outcome> {
    const MIN: i64 = i64::MIN;
    let width = t.len() as i64;
    let mut previous = vec![MIN; t.len()];
    let mut current = vec![MIN; t.len()];
    // The first column the last kept row matched at; the next row starts after it.
    let mut anchor: i64 = -1;
    let (mut row_start, mut row_end) = (0i64, 0i64);
    let mut matched: i64 = 0;
    let mut skipped = 0;
    let letters = letters as i64;

    for &unit in q {
        let unit_is_separator = is_separator(unit);
        let lower = anchor + 1;
        // Matched separators count against letters still owed, so the bound can pass the end.
        let upper = width.min(width - (letters - 1 - matched));
        let mut first: i64 = -1;
        let mut gap_best = MIN;
        let mut column = lower;
        while column < upper {
            let c = column as usize;
            if anchor >= 0 && column - 2 >= anchor {
                gap_best = gap_best.max(previous[c - 2]);
            }
            let candidate = t[c];
            let same = candidate == unit;
            let both_separators = !same && unit_is_separator && is_separator(candidate);
            if !(same || both_separators) {
                current[c] = MIN;
                column += 1;
                continue;
            }
            let points = if both_separators {
                1
            } else if anchor < 0 && column == 0 {
                4
            } else {
                word_points(t, c, humps)
            };
            if anchor < 0 {
                current[c] = points;
            } else {
                let mut best = MIN;
                let adjacent = previous[c - 1];
                if adjacent != MIN {
                    best = adjacent + points;
                }
                if gap_best != MIN {
                    best = best.max(gap_best + points - 1);
                }
                current[c] = best;
            }
            if first < 0 {
                first = column;
            }
            column += 1;
        }
        if first >= 0 {
            anchor = first;
            matched += 1;
            row_start = lower;
            row_end = upper;
            std::mem::swap(&mut previous, &mut current);
        } else if unit_is_separator {
            skipped += 1;
        } else {
            return None;
        }
    }
    if anchor < 0 {
        return None;
    }
    let best = previous[row_start as usize..row_end as usize].iter().copied().max().unwrap_or(MIN);
    (best != MIN).then_some(Outcome::Scored { score: best, skipped })
}

fn word_points(t: &[u16], column: usize, humps: &[usize]) -> i64 {
    if (is_separator(t[column - 1]) && !is_separator(t[column])) || humps.contains(&column) { 3 } else { 2 }
}

/// How loose a fuzzy hit may be and still show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchSensitivity {
    Low,
    #[default]
    Medium,
    High,
}

impl SearchSensitivity {
    pub const ALL: [SearchSensitivity; 3] = [Self::Low, Self::Medium, Self::High];

    pub fn title(&self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    /// `query_length` is in the units the outcome was scored against.
    pub fn accepts(&self, outcome: &Outcome, query_length: usize) -> bool {
        let Outcome::Scored { score, skipped } = *outcome else { return true };
        let length = query_length as i64 - skipped as i64;
        match self {
            Self::Low => true,
            Self::Medium => score as f64 >= 1.5 * (length - 2) as f64 + 4.0,
            Self::High => score > 2 * length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn outcome(query: &str, target: &str) -> Option<Outcome> {
        match_text(&SearchText::new(query, true), &SearchText::new(target, true))
    }

    fn score(query: &str, target: &str) -> Option<i64> {
        match outcome(query, target) {
            Some(Outcome::Scored { score, .. }) => Some(score),
            _ => None,
        }
    }

    pub(crate) fn passes(query: &str, target: &str, sensitivity: SearchSensitivity) -> bool {
        outcome(query, target)
            .is_some_and(|o| sensitivity.accepts(&o, SearchText::new(query, true).units.len()))
    }

    // FuzzTests `scorer`.
    #[test]
    fn scorer() {
        let pinned = [
            ("s", "Safari", 4), ("s", "Clipboard History", 2), ("sa", "Safari", 6), ("sa", "Slack", 5),
            ("vsc", "Visual Studio Code", 8), ("gc", "Google Chrome", 6), ("ss", "System Settings", 6),
            ("settings", "System Settings", 17), ("settings", "Tinycast Settings", 17),
            ("sett", "System Settings", 9), ("chrome", "Google Chrome", 13),
            ("chrome", "Chrome Remote Desktop", 14), ("olu", "Set Volume", 6), ("code", "Xcode", 8),
            ("code", "Visual Studio Code", 9), ("sfr", "Safari", 6), ("notes", "Search Notes", 11),
            ("google chrome", "Google-Chrome", 28), ("vs code", "Visual Studio Code", 16),
        ];
        for (query, target, expected) in pinned {
            assert_eq!(score(query, target), Some(expected), "'{query}' scores {expected} on {target}");
        }
        assert_eq!(outcome("brew", "Brew"), Some(Outcome::Exact), "an equal name is exact");
        assert_eq!(outcome("xyz", "Safari"), None, "a missing letter never matches");
        assert_eq!(outcome("safarix", "Safari"), None, "a query longer than the name never matches");
        assert_eq!(outcome("", "Safari"), None, "an empty query matches nothing");
        assert_eq!(
            outcome("vs-code", "vscode"),
            Some(Outcome::Scored { score: 14, skipped: 1 }),
            "a query separator with nothing to land on is skipped"
        );
        assert_eq!(
            outcome("a--", "a---"),
            Some(Outcome::Scored { score: 8, skipped: 0 }),
            "matched separators never push a row past the name"
        );
        assert_eq!(score("p", "TablePlus"), Some(3), "a camelCase hump starts a word");
        assert_eq!(score("p", "1Password"), Some(3), "…as does a letter after a digit");
        assert_eq!(score("e", "HTMLEditor"), Some(3), "…and an acronym's last capital");
        assert_eq!(score("l", "HTMLEditor"), Some(2), "…never the capital before it");
        assert_eq!(
            SearchText::new("Search", true).joined(&SearchText::new("OrbStack", true)).humps,
            vec![10],
            "…and survives a join"
        );
        assert_eq!(score("s", "CaféStack"), Some(2), "…but not in a name the fold can shift");
    }

    // FuzzTests `sensitivity`.
    #[test]
    fn sensitivity() {
        use SearchSensitivity::*;
        assert!(!passes("olu", "Set Volume", High), "High turns away letter soup");
        assert!(passes("olu", "Set Volume", Medium), "…which Medium lets through");
        assert!(!passes("code", "Xcode", High), "High turns away a mid-word hit");
        assert!(passes("code", "Xcode", Medium), "…which Medium lets through");
        assert!(passes("pec", "Accessibility Inspector", SearchSensitivity::default()), "…and so does the default");
        assert!(passes("vsc", "Visual Studio Code", High), "High still finds initials");
        assert!(passes("chrome", "Google Chrome", High), "High still finds a later word");
        assert!(passes("stack", "OrbStack", High), "…and a camelCase one");
        assert!(passes("password", "1Password", High), "…one after a digit");
        assert!(passes("edit", "BBEdit", High), "…and one after an acronym");
        assert!(!passes("s", "Clipboard History", Medium), "one letter must start a word");
        assert!(passes("s", "Clipboard History", Low), "…and does when it does");
        assert!(High.accepts(&Outcome::Exact, 99), "an exact hit passes every level");
        assert!(passes("sfr", "Safari", Low), "Low accepts any alignment");
    }

    /// FuzzTests' seeded generator, so a failure reproduces on the next run.
    struct SplitMix64(u64);

    impl SplitMix64 {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    // FuzzTests `properties`.
    #[test]
    fn properties() {
        let names = [
            "Safari", "System Settings", "Visual Studio Code", "Google Chrome", "Clipboard History",
            "Search Emoji & Symbols", "Tinycast Settings", "Activity Monitor", "Wi-Fi", "Date & Time",
            "Move to Next Display", "1Password 7", "Set Volume to 25%", "微信", "Телеграм",
        ];
        let alphabet: Vec<char> = "abcdefghijklmnopqrstuvwxyz -.".chars().collect();
        let mut generator = SplitMix64(0x5EED_1234_ABCD_0001);
        let (mut nondeterministic, mut widened, mut strayed) = (0, 0, 0);
        for _ in 0..20_000 {
            let name = names[generator.below(names.len())];
            let length = 1 + generator.below(6);
            let query: String = (0..length).map(|_| alphabet[generator.below(alphabet.len())]).collect();
            let first = outcome(&query, name);
            if first != outcome(&query, name) {
                nondeterministic += 1;
            }
            // Extending a query can only narrow what it matches, once it holds a letter to match.
            if first.is_none()
                && query.chars().any(char::is_alphabetic)
                && outcome(&format!("{query}a"), name).is_some()
            {
                widened += 1;
            }
            let ceiling = 4 + 3 * (query.encode_utf16().count() as i64 - 1);
            if let Some(Outcome::Scored { score, .. }) = first
                && (score < 1 || score > ceiling)
            {
                strayed += 1;
            }
        }
        assert_eq!(nondeterministic, 0, "scoring is deterministic");
        assert_eq!(widened, 0, "typing more never widens a match");
        assert_eq!(strayed, 0, "a score stays within its alignment's bounds");
    }
}
