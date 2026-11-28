// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/SearchRelevance.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// Foundation's `folding(options:locale:)` is rebuilt from Unicode normalization tables.

//! The one text fold every search shares, the tiered matcher other searches use, and the
//! role-weighted relevance menu and window search rank by.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

/// The one fold every search shares: matching, learned-ranking keys and dedup all call it.
///
/// NFC precomposition, format scalars stripped, then case-, diacritic- and width-insensitive
/// with no locale. ASCII-ish text (nothing at or above U+00AD) skips straight to lowercase.
pub fn normalized(value: &str) -> String {
    if !value.chars().any(|c| c as u32 >= 0xAD) {
        return value.to_lowercase();
    }
    // Composed first, so a Korean or Vietnamese IME's decomposed input folds like typed text.
    let composed: String = value.nfc().filter(|c| !is_format(*c)).collect();
    fold(&composed)
}

/// `[.caseInsensitive, .diacriticInsensitive, .widthInsensitive]` with `locale: nil`.
/// Locale-independent: a Turkish fold maps "I" to "ı" and orphans every stored key.
pub fn fold(value: &str) -> String {
    let widened: String = value.chars().flat_map(width_fold).collect();
    let stripped: String = widened.nfd().filter(|c| canonical_combining_class(*c) == 0).collect();
    stripped.to_lowercase().nfc().collect()
}

/// Full-width ASCII and the ideographic space narrow; half-width kana and symbols widen.
fn width_fold(c: char) -> Vec<char> {
    let v = c as u32;
    match v {
        0x3000 => vec![' '],
        0xFF01..=0xFF5E => vec![char::from_u32(v - 0xFEE0).unwrap_or(c)],
        0xFF5F..=0xFFEE => std::iter::once(c).nfkc().collect(),
        _ => vec![c],
    }
}

/// Unicode general category Cf.
fn is_format(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Swift's `Character.isLetter || isNumber`, the word-boundary test both matchers share.
pub(crate) fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c.is_numeric()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    Exact,
    Prefix,
    WordStart,
    Substring,
    Subsequence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub tier: Tier,
    /// Characters into the candidate the hit begins; 0 for both anchored tiers.
    pub offset: usize,
    pub query_length: usize,
    pub candidate_length: usize,
    /// The subsequence walk's raw bonus total, and 0 for every literal tier.
    pub spread: i64,
}

impl Match {
    /// One ordering for a caller ranking a single field, with no role to weigh.
    pub fn score(&self) -> i64 {
        let length = self.candidate_length as i64;
        match self.tier {
            Tier::Exact => 100_000,
            Tier::Prefix => 90_000 - length,
            Tier::WordStart => 80_000 - length,
            Tier::Substring => 70_000 - length,
            Tier::Subsequence => self.spread,
        }
    }
}

/// A query folded once, so ranking doesn't re-fold it for every candidate field.
#[derive(Debug, Clone)]
pub struct FuzzyQuery {
    text: String,
    characters: Vec<char>,
}

impl FuzzyQuery {
    pub fn new(raw: &str) -> Self {
        let text = normalized(raw);
        let characters = text.chars().collect();
        Self { text, characters }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// A candidate folded once, for an index that matches the same text against every query.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Candidate {
    pub text: String,
    length: usize,
}

impl Candidate {
    pub fn new(raw: &str) -> Self {
        let text = normalized(raw);
        let length = text.chars().count();
        Self { text, length }
    }
}

/// The tier a query hits a candidate at, with the geometry [`shape`] reads.
pub fn fuzzy_match(query: &FuzzyQuery, candidate: &Candidate) -> Option<Match> {
    let q = &query.text;
    let c = &candidate.text;
    let length = candidate.length;
    let query_length = query.characters.len();
    let literal = |tier, offset| Match { tier, offset, query_length, candidate_length: length, spread: 0 };
    if q.is_empty() {
        return Some(Match { query_length: 0, ..literal(Tier::Exact, 0) });
    }
    if c == q {
        return Some(literal(Tier::Exact, 0));
    }
    if c.starts_with(q.as_str()) {
        return Some(literal(Tier::Prefix, 0));
    }
    if let Some(byte) = c.find(q.as_str()) {
        let offset = c[..byte].chars().count();
        let before = c[..byte].chars().next_back();
        let tier = if before.is_none_or(|b| !is_word_char(b)) { Tier::WordStart } else { Tier::Substring };
        return Some(literal(tier, offset));
    }
    let spread = subsequence_score(&query.characters, c)?;
    Some(Match { tier: Tier::Subsequence, offset: 0, query_length, candidate_length: length, spread })
}

/// Convenience over raw strings, folding both sides.
pub fn fuzzy_match_str(query: &str, candidate: &str) -> Option<Match> {
    fuzzy_match(&FuzzyQuery::new(query), &Candidate::new(candidate))
}

/// Score-only form, for callers that rank one field and don't band by match strength.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    fuzzy_match_str(query, candidate).map(|m| m.score())
}

fn subsequence_score(q: &[char], c: &str) -> Option<i64> {
    let mut qi = 0;
    let mut score = 0i64;
    let mut run = 0i64;
    let mut prev: i64 = -2;
    let mut previous: Option<char> = None;
    for (ci, ch) in c.chars().enumerate() {
        let ci = ci as i64;
        if qi < q.len() && ch == q[qi] {
            let mut bonus = 1;
            if ci == prev + 1 {
                run += 1;
                bonus += run * 3;
            } else {
                run = 0;
            }
            if ci == 0 {
                bonus += 12;
            } else if previous.is_some_and(|p| !is_word_char(p)) {
                bonus += 8;
            }
            score += bonus;
            prev = ci;
            qi += 1;
            if qi == q.len() {
                break;
            }
        }
        previous = Some(ch);
    }
    (qi == q.len()).then_some(score)
}

/// What a contiguous run from index 0 would score, so `spread` normalizes to a fraction.
pub fn reference_spread(query_length: usize) -> i64 {
    if query_length == 0 {
        return 1;
    }
    let n = query_length as i64;
    13 + (n - 1) + 3 * n * (n - 1) / 2
}

/// What provides the entry rather than what it is (`Owner`), or the name it goes by (`Name`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Owner,
    Name,
}

/// One string an entry can be found by; ranking reads `role` and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchAlias {
    pub text: String,
    pub role: Role,
}

impl SearchAlias {
    pub fn name(text: impl Into<String>) -> Self {
        Self { text: text.into(), role: Role::Name }
    }

    pub fn owner(text: impl Into<String>) -> Self {
        Self { text: text.into(), role: Role::Owner }
    }
}

/// `shape` orders inside one cell and can never leave it.
pub const SHAPE_SPAN: i64 = 99;

pub fn cell(role: Role, tier: Tier) -> Option<i64> {
    match (role, tier) {
        (Role::Name, Tier::Exact) => Some(6_500),
        (Role::Name, Tier::Prefix) => Some(3_000),
        (Role::Owner, Tier::Exact) => Some(2_500),
        (Role::Name, Tier::WordStart) => Some(2_400),
        (Role::Owner, Tier::Prefix) => Some(2_000),
        (Role::Name, Tier::Substring) => Some(1_800),
        (Role::Owner, Tier::WordStart) => Some(1_500),
        (Role::Owner, Tier::Substring) => Some(1_100),
        (Role::Name, Tier::Subsequence) => Some(1_000),
        // Every entry an owner provides shares its text, so a subsequence hit would flood.
        (Role::Owner, Tier::Subsequence) => None,
    }
}

/// Orders candidates inside one cell: how much of the name the query covered, and how early.
pub fn shape(m: &Match) -> i64 {
    if m.candidate_length == 0 {
        return 0;
    }
    let coverage = (m.query_length as f64 / m.candidate_length as f64).min(1.0);
    // Absolute, not proportional: a hit five characters in is equally deep in any name.
    let positional = if m.tier == Tier::Subsequence {
        (m.spread as f64 / reference_spread(m.query_length) as f64).min(1.0)
    } else {
        1.0 / (1.0 + m.offset as f64 / 4.0)
    };
    (SHAPE_SPAN as f64 * (0.6 * coverage + 0.4 * positional)).round() as i64
}

/// Base relevance from the strongest matching alias, or `None` when none matches.
pub fn quality(query: &FuzzyQuery, fields: &[SearchAlias]) -> Option<i64> {
    // Every entry is equally relevant to an empty query, so no alias claims a cell.
    if query.is_empty() {
        return Some(0);
    }
    fields
        .iter()
        .filter_map(|alias| {
            let m = fuzzy_match(query, &Candidate::new(&alias.text))?;
            Some(cell(alias.role, m.tier)? + shape(&m))
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    // FuzzTests `sharedFold`.
    #[test]
    fn shared_fold() {
        assert_eq!(fuzzy_match_str("chess", "Chess").unwrap().tier, Tier::Exact);
        assert_eq!(fuzzy_match_str("che", "Chess").unwrap().tier, Tier::Prefix);
        assert_eq!(fuzzy_match_str("chr", "Google Chrome").unwrap().tier, Tier::WordStart);
        assert_eq!(fuzzy_match_str("hes", "Chess").unwrap().tier, Tier::Substring);
        assert_eq!(fuzzy_match_str("css", "Chess").unwrap().tier, Tier::Subsequence);
        assert_eq!(normalized("ｃａｆｅ"), "cafe", "the fold is width-insensitive");
        // A Turkish fold would give "ı"; ours never consults a locale.
        assert_eq!(normalized("I"), "i", "the fold is locale-independent");
    }

    #[test]
    fn fold_strips_format_scalars_and_accents() {
        assert_eq!(normalized("\u{200E}Café"), "cafe");
        assert_eq!(normalized("Ｓｙｓｔｅｍ"), "system");
    }
}
