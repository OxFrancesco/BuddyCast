// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/UI/EmojiGridView.swift` (`EmojiGrid` and
// `EmojiGridSection`) (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the section model moves out of the view so the Rune UI and tests share it.

use std::collections::HashSet;

use crate::model::catalog::{EmojiCategory, EmojiCategoryFilter, EmojiEntry, EmojiGridColumns};
use crate::model::geometry::EmojiGridGeometry;
use crate::service::frequent::FrequentEmojiStore;
use crate::service::index::EmojiIndex;
use crate::service::pinned::PinnedEmojiStore;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GridSectionKind {
    Pinned,
    FrequentlyUsed,
    Category(EmojiCategory),
    Results,
}

impl GridSectionKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::FrequentlyUsed => "Frequently Used",
            Self::Category(category) => category.title(),
            Self::Results => "Results",
        }
    }
}

/// One titled run of grid cells; `start` is the flat selection index of its first cell.
#[derive(Clone, Debug)]
pub struct GridSection<'a> {
    pub kind: GridSectionKind,
    pub entries: Vec<&'a EmojiEntry>,
    pub start: usize,
}

/// Ranked results while searching, otherwise pinned, frequent and catalog sections in order.
/// Empty sections are left out.
pub fn grid_sections<'a>(
    query: &str,
    index: &'a EmojiIndex,
    frequent: &FrequentEmojiStore,
    pinned: &PinnedEmojiStore,
    filter: EmojiCategoryFilter,
    columns: EmojiGridColumns,
) -> Vec<GridSection<'a>> {
    let mut sections: Vec<GridSection<'a>> = Vec::new();
    let mut start = 0;
    let mut append = |kind, entries: Vec<&'a EmojiEntry>| {
        if entries.is_empty() {
            return;
        }
        let count = entries.len();
        sections.push(GridSection { kind, entries, start });
        start += count;
    };
    let visible_pins = || pinned.glyphs().iter().filter_map(|g| index.entry(g)).collect::<Vec<_>>();

    if query.trim().is_empty() {
        match filter {
            EmojiCategoryFilter::All => {
                append(GridSectionKind::Pinned, visible_pins());
                append(GridSectionKind::FrequentlyUsed, frequently_used(frequent, index, columns));
                for (category, entries) in index.category_sections() {
                    append(GridSectionKind::Category(category), entries);
                }
            }
            EmojiCategoryFilter::Pinned => append(GridSectionKind::Pinned, visible_pins()),
            EmojiCategoryFilter::FrequentlyUsed => {
                append(GridSectionKind::FrequentlyUsed, frequently_used(frequent, index, columns))
            }
            EmojiCategoryFilter::Category(category) => {
                append(GridSectionKind::Category(category), index.category_entries(category))
            }
        }
    } else {
        let results = index.search(query, frequent, EmojiIndex::DEFAULT_LIMIT);
        let filtered: Vec<&EmojiEntry> = match filter {
            EmojiCategoryFilter::All => results,
            EmojiCategoryFilter::Pinned => {
                let glyphs: HashSet<&str> = pinned.glyphs().iter().map(String::as_str).collect();
                results.into_iter().filter(|e| glyphs.contains(e.glyph.as_str())).collect()
            }
            EmojiCategoryFilter::FrequentlyUsed => {
                let glyphs: HashSet<&str> =
                    frequently_used(frequent, index, columns).into_iter().map(|e| e.glyph.as_str()).collect();
                results.into_iter().filter(|e| glyphs.contains(e.glyph.as_str())).collect()
            }
            EmojiCategoryFilter::Category(category) => {
                results.into_iter().filter(|e| e.category == category).collect()
            }
        };
        append(GridSectionKind::Results, filtered);
    }
    sections
}

/// Two rows of the latest emoji, counted over the catalog so a glyph it lacks takes no cell.
pub fn frequently_used<'a>(
    frequent: &FrequentEmojiStore,
    index: &'a EmojiIndex,
    columns: EmojiGridColumns,
) -> Vec<&'a EmojiEntry> {
    frequent.records().iter().filter_map(|r| index.entry(&r.glyph)).take(columns.count() * 2).collect()
}

/// Navigation over the sections as laid out at `columns`.
pub fn geometry(sections: &[GridSection<'_>], columns: EmojiGridColumns) -> EmojiGridGeometry {
    EmojiGridGeometry::new(sections.iter().map(|s| s.entries.len()).collect(), columns.count())
}
