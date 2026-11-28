// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/Service/EmojiIndex.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// keyword packs come from the embedded data instead of the app bundle, and loading is
// synchronous; run it off the UI thread if needed.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::model::catalog::{self, EmojiCategory, EmojiEntry};
use crate::model::data;
use crate::model::fuzzy::{self, Candidate, Query, Tier};
use crate::service::frequent::FrequentEmojiStore;

/// An entry's text folded once at load, so a keystroke folds only the query.
#[derive(Debug)]
struct FoldedEntry {
    name: Candidate,
    keywords: Candidate,
    keyword_list: Vec<Candidate>,
}

impl FoldedEntry {
    fn new(entry: &EmojiEntry) -> Self {
        Self {
            name: Candidate::new(&entry.name),
            keywords: Candidate::new(&entry.keywords),
            keyword_list: entry.keywords.split(',').filter(|k| !k.is_empty()).map(Candidate::new).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SearchKey {
    query: String,
    revision: u64,
    frequent_id: u64,
    frequent_revision: u64,
    limit: usize,
}

/// The parsed catalog: sections precomputed at load, search memoized one query deep.
#[derive(Debug, Default)]
pub struct EmojiIndex {
    entries: Vec<EmojiEntry>,
    /// Parallel to `entries`.
    folded: Vec<FoldedEntry>,
    /// Catalog indices per category, in category order; empty categories are left out.
    sections: Vec<(EmojiCategory, Vec<usize>)>,
    by_glyph: HashMap<String, usize>,
    /// Bumped on each load, so the memo key names the catalog it scored.
    revision: u64,
    memo: Mutex<Option<(SearchKey, Vec<usize>)>>,
}

impl EmojiIndex {
    /// Results the picker asks for by default.
    pub const DEFAULT_LIMIT: usize = 320;
    /// Just under half a tier, so an equal-quality name match always wins.
    const KEYWORD_PENALTY: i64 = 500;
    const FRECENCY_LIMIT: usize = 100;
    /// A complete leading name word: above an exact keyword, below the exact name.
    const LEADING_WORD_SCORE: i64 = 95_000;
    /// Scattered query words rank below every literal phrase, name-only words first.
    const NAME_WORDS_SCORE: i64 = 60_000;
    const MIXED_WORDS_SCORE: i64 = 50_000;

    /// The embedded catalog with the keyword packs for `languages` (see [`catalog::keyword_languages`]).
    /// English keywords always stay; pass [`crate::preferred_languages`] for the user's locale.
    pub fn new<S: AsRef<str>>(languages: &[S]) -> Self {
        let mut index = Self::default();
        index.load(data::RAW, languages);
        index
    }

    /// Replaces the catalog with `raw` records plus the packs for `languages`.
    pub fn load<S: AsRef<str>>(&mut self, raw: &str, languages: &[S]) {
        let packs = keyword_packs(languages);
        let parsed = catalog::parse(raw, &packs);
        self.folded = parsed.iter().map(FoldedEntry::new).collect();
        let mut grouped: HashMap<EmojiCategory, Vec<usize>> = HashMap::new();
        for (i, entry) in parsed.iter().enumerate() {
            grouped.entry(entry.category).or_default().push(i);
        }
        self.sections =
            EmojiCategory::ALL.into_iter().filter_map(|c| grouped.remove(&c).map(|e| (c, e))).collect();
        self.by_glyph = HashMap::with_capacity(parsed.len());
        for (i, entry) in parsed.iter().enumerate() {
            self.by_glyph.entry(entry.glyph.clone()).or_insert(i);
        }
        self.entries = parsed;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn is_loaded(&self) -> bool { !self.entries.is_empty() }

    /// Every entry, in catalog order.
    pub fn entries(&self) -> &[EmojiEntry] { &self.entries }

    pub fn entry(&self, glyph: &str) -> Option<&EmojiEntry> { self.by_glyph.get(glyph).map(|&i| &self.entries[i]) }

    /// The browse grid's catalog sections, in category order, skipping empty categories.
    pub fn category_sections(&self) -> Vec<(EmojiCategory, Vec<&EmojiEntry>)> {
        self.sections.iter().map(|(c, indices)| (*c, indices.iter().map(|&i| &self.entries[i]).collect())).collect()
    }

    /// One category's entries in catalog order.
    pub fn category_entries(&self, category: EmojiCategory) -> Vec<&EmojiEntry> {
        self.sections
            .iter()
            .find(|(c, _)| *c == category)
            .map(|(_, indices)| indices.iter().map(|&i| &self.entries[i]).collect())
            .unwrap_or_default()
    }

    /// Ranked fuzzy matches over names and keywords; an empty query returns nothing.
    pub fn search(&self, query: &str, frequent: &FrequentEmojiStore, limit: usize) -> Vec<&EmojiEntry> {
        let folded_query = fuzzy::normalized(query);
        let trimmed = folded_query.trim();
        let unwrapped = if trimmed.chars().count() > 2 && trimmed.starts_with(':') && trimmed.ends_with(':') {
            &trimmed[1..trimmed.len() - 1]
        } else {
            trimmed
        };
        let words: Vec<String> = unwrapped.split_whitespace().map(str::to_owned).collect();
        let q = words.join(" ");
        if q.is_empty() || limit == 0 {
            return Vec::new();
        }
        let key = SearchKey {
            query: q.clone(),
            revision: self.revision,
            frequent_id: frequent.id(),
            frequent_revision: frequent.revision(),
            limit,
        };
        let mut memo = self.memo.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached, indices)) = memo.as_ref()
            && *cached == key
        {
            return indices.iter().map(|&i| &self.entries[i]).collect();
        }

        let query = Query::new(&q);
        let terms: &[String] = if words.len() > 1 { &words } else { &[] };
        let mut frecency: HashMap<String, i64> = HashMap::new();
        for (offset, glyph) in frequent.top(Self::FRECENCY_LIMIT).into_iter().enumerate() {
            let bonus = (Self::FRECENCY_LIMIT - offset) as i64;
            let slot = frecency.entry(glyph).or_insert(bonus);
            *slot = (*slot).max(bonus);
        }
        let mut scored: Vec<(i64, usize)> = Vec::new();
        for (order, entry) in self.entries.iter().enumerate() {
            let Some(text_score) = Self::text_score(&query, terms, &self.folded[order]) else { continue };
            scored.push((text_score + frecency.get(&entry.glyph).copied().unwrap_or(0), order));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let indices: Vec<usize> = scored.into_iter().take(limit).map(|(_, order)| order).collect();
        let result = indices.iter().map(|&i| &self.entries[i]).collect();
        *memo = Some((key, indices));
        result
    }

    fn text_score(query: &Query, terms: &[String], folded: &FoldedEntry) -> Option<i64> {
        let mut name_only = true;
        for term in terms {
            if contains_word_start(term, &folded.name.text) {
                continue;
            }
            if term.contains(',') || !contains_word_start(term, &folded.keywords.text) {
                return None;
            }
            name_only = false;
        }

        let name_match = fuzzy::match_candidate(query, &folded.name);
        if let Some(m) = name_match
            && m.tier == Tier::Exact
        {
            return Some(m.score());
        }
        let mut best = name_match.map(|m| m.score());
        if let Some(m) = name_match
            && m.tier == Tier::Prefix
            && folded.name.character(m.query_length).is_some_and(fuzzy::is_separator)
        {
            best = Some(Self::LEADING_WORD_SCORE - m.candidate_length as i64);
        }
        if !terms.is_empty() {
            let ordered = match name_match {
                Some(m) if m.tier == Tier::Subsequence => m.score(),
                _ => 0,
            };
            let base = if name_only { Self::NAME_WORDS_SCORE } else { Self::MIXED_WORDS_SCORE };
            best = Some(best.unwrap_or(i64::MIN).max(base + ordered));
        }
        if folded.keyword_list.is_empty() || fuzzy::score(query, &folded.keywords).is_none() {
            return best;
        }
        for keyword in &folded.keyword_list {
            let Some(m) = fuzzy::match_candidate(query, keyword) else { continue };
            let score = m.score().min(Self::LEADING_WORD_SCORE) - Self::KEYWORD_PENALTY;
            best = Some(best.unwrap_or(i64::MIN).max(score));
            if m.tier == Tier::Exact {
                break;
            }
        }
        best
    }
}

/// The embedded packs for the user's languages, in preference order.
fn keyword_packs<S: AsRef<str>>(languages: &[S]) -> Vec<&'static str> {
    catalog::keyword_languages(&data::available_languages(), languages)
        .iter()
        .filter_map(|language| data::keyword_pack(language))
        .collect()
}

fn contains_word_start(term: &str, candidate: &str) -> bool {
    let mut start = 0;
    while let Some(found) = candidate[start..].find(term) {
        let at = start + found;
        match candidate[..at].chars().next_back() {
            None => return true,
            Some(previous) if !previous.is_alphanumeric() => return true,
            Some(_) => {}
        }
        start = at + candidate[at..].chars().next().map_or(1, char::len_utf8);
    }
    false
}
