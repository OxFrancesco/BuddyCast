// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/SearchRelevance.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// only `FuzzyMatch`, the part emoji search uses; Foundation's string folding is rebuilt on
// Unicode normalization tables.

//! The fuzzy matcher every Tinycast search shares. Lengths and offsets count grapheme clusters,
//! as Swift's `Character` does, so scores match Tinycast's.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Exact,
    Prefix,
    WordStart,
    Substring,
    Subsequence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        match self.tier {
            Tier::Exact => 100_000,
            Tier::Prefix => 90_000 - self.candidate_length as i64,
            Tier::WordStart => 80_000 - self.candidate_length as i64,
            Tier::Substring => 70_000 - self.candidate_length as i64,
            Tier::Subsequence => self.spread,
        }
    }
}

/// A query folded once, so ranking doesn't re-fold it for every candidate field.
#[derive(Clone, Debug)]
pub struct Query {
    text: String,
    /// Grapheme clusters, folded once: the subsequence pass needs random access on every candidate.
    characters: Vec<String>,
}

impl Query {
    pub fn new(raw: &str) -> Self {
        let text = normalized(raw);
        let characters = text.graphemes(true).map(str::to_owned).collect();
        Self { text, characters }
    }

    pub fn is_empty(&self) -> bool { self.text.is_empty() }
}

/// A candidate folded once, for an index that matches the same text against every query.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub text: String,
    length: usize,
    /// Every grapheme is one `char`, so walks can skip segmentation.
    simple: bool,
}

impl Candidate {
    pub fn new(raw: &str) -> Self {
        let text = normalized(raw);
        let length = text.graphemes(true).count();
        let simple = length == text.chars().count();
        Self { text, length, simple }
    }

    /// The `n`th grapheme cluster, or `None` past the end.
    pub fn character(&self, n: usize) -> Option<&str> {
        if self.simple {
            self.text.char_indices().nth(n).map(|(i, c)| &self.text[i..i + c.len_utf8()])
        } else {
            self.text.graphemes(true).nth(n)
        }
    }
}

pub fn match_candidate(query: &Query, candidate: &Candidate) -> Option<Match> {
    let q = query.text.as_str();
    let c = candidate.text.as_str();
    let length = candidate.length;
    let query_length = query.characters.len();
    let literal = |tier, offset| Match { tier, offset, query_length, candidate_length: length, spread: 0 };
    if q.is_empty() {
        return Some(literal(Tier::Exact, 0));
    }
    if c == q {
        return Some(literal(Tier::Exact, 0));
    }
    if c.starts_with(q) {
        return Some(literal(Tier::Prefix, 0));
    }
    if let Some(at) = c.find(q) {
        let offset = if candidate.simple { c[..at].chars().count() } else { c[..at].graphemes(true).count() };
        let tier = if is_word_start(c, at) { Tier::WordStart } else { Tier::Substring };
        return Some(literal(tier, offset));
    }
    let spread = if candidate.simple {
        subsequence_score(&query.characters, c.char_indices().map(|(i, ch)| &c[i..i + ch.len_utf8()]))
    } else {
        subsequence_score(&query.characters, c.graphemes(true))
    }?;
    Some(Match { tier: Tier::Subsequence, offset: 0, query_length, candidate_length: length, spread })
}

/// Score-only form, for callers that rank one field and don't band by match strength.
pub fn score(query: &Query, candidate: &Candidate) -> Option<i64> {
    match_candidate(query, candidate).map(|m| m.score())
}

/// The one fold every search shares: matching, learned-ranking keys and dedup all call it.
pub fn normalized(value: &str) -> String {
    if !value.chars().any(|c| c as u32 >= 0xAD) {
        return value.to_lowercase();
    }
    // Composed first, so a Korean or Vietnamese IME's decomposed input folds like typed text.
    let composed: String = value.nfc().filter(|&c| !is_format(c)).collect();
    fold(&composed)
}

/// Foundation's `[.caseInsensitive, .diacriticInsensitive, .widthInsensitive]`, locale-free:
/// a Turkish fold maps "I" to "ı" and orphans every stored key.
fn fold(value: &str) -> String {
    let mut widened = String::with_capacity(value.len());
    for c in value.chars() {
        match c as u32 {
            0x3000 => widened.push(' '),
            0xFF01..=0xFF5E => widened.push(char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)),
            0xFF5F..=0xFFEF => widened.extend(std::iter::once(c).nfkc()),
            _ => widened.push(c),
        }
    }
    let stripped: String = widened.nfd().filter(|&c| !is_combining_mark(c)).nfc().collect();
    let mut out = String::with_capacity(stripped.len());
    for c in stripped.chars() {
        match c {
            'ß' | 'ẞ' => out.push_str("ss"),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// Unicode general category Cf (Format), as of Unicode 17.
fn is_format(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// Swift's `!isLetter && !isNumber`, read off a grapheme's first scalar.
pub fn is_separator(character: &str) -> bool {
    character.chars().next().is_none_or(|c| !c.is_alphanumeric())
}

fn is_word_start(s: &str, at: usize) -> bool {
    match s[..at].chars().next_back() {
        None => true,
        Some(before) => !before.is_alphanumeric(),
    }
}

/// Walks in place, carrying the previous character, as Tinycast's does.
fn subsequence_score<'a>(q: &[String], candidate: impl Iterator<Item = &'a str>) -> Option<i64> {
    let mut qi = 0;
    let mut score = 0i64;
    let mut run = 0i64;
    let mut prev: i64 = -2;
    let mut previous: Option<&str> = None;
    for (ci, ch) in candidate.enumerate() {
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
            } else if previous.is_some_and(is_separator) {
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

