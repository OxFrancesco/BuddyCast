// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/PaletteRowIndex.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! A screen's visible row order: the calculator card at index 0 when present, then each section.

/// What a flat selection index resolves to. Section headers aren't selectable and take no index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteRow {
    Calculator,
    Element { section: usize, offset: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PaletteRowIndex {
    pub has_calculator: bool,
    pub section_counts: Vec<usize>,
}

impl PaletteRowIndex {
    pub fn new(has_calculator: bool, section_counts: Vec<usize>) -> Self {
        Self { has_calculator, section_counts }
    }

    pub fn count(&self) -> usize {
        usize::from(self.has_calculator) + self.section_counts.iter().sum::<usize>()
    }

    pub fn clamped(&self, selection: isize) -> usize {
        let count = self.count();
        if count == 0 { 0 } else { selection.clamp(0, count as isize - 1) as usize }
    }

    pub fn row(&self, index: isize) -> Option<PaletteRow> {
        let index = usize::try_from(index).ok().filter(|i| *i < self.count())?;
        if self.has_calculator && index == 0 {
            return Some(PaletteRow::Calculator);
        }
        let mut offset = if self.has_calculator { index - 1 } else { index };
        for (section, count) in self.section_counts.iter().enumerate() {
            if offset < *count {
                return Some(PaletteRow::Element { section, offset });
            }
            offset -= count;
        }
        None
    }

    /// The inverse of [`row`](Self::row): where a screen puts the highlight after its list moves.
    pub fn index(&self, section: usize, offset: usize) -> Option<usize> {
        let count = *self.section_counts.get(section)?;
        if offset >= count {
            return None;
        }
        let preceding: usize = self.section_counts[..section].iter().sum();
        Some(usize::from(self.has_calculator) + preceding + offset)
    }
}

#[cfg(test)]
mod tests {
    use super::PaletteRow::{Calculator, Element};
    use super::*;

    fn el(section: usize, offset: usize) -> Option<PaletteRow> {
        Some(Element { section, offset })
    }

    fn expect_round_trip(index: &PaletteRowIndex, label: &str) {
        for flat in 0..index.count() {
            match index.row(flat as isize) {
                Some(Element { section, offset }) => {
                    assert_eq!(index.index(section, offset), Some(flat), "{label}: {flat} round-trips")
                }
                Some(Calculator) => assert!(index.has_calculator && flat == 0, "{label}: the card is index 0"),
                None => panic!("{label}: {flat} resolves to a row"),
            }
        }
    }

    // PaletteSelectionTests, the row index.
    #[test]
    fn row_index() {
        let empty = PaletteRowIndex::new(false, vec![]);
        assert_eq!(empty.count(), 0, "an empty screen has no rows");
        assert_eq!(empty.row(0), None, "an empty screen resolves no index");
        assert_eq!(empty.clamped(0), 0, "the clamp holds at zero with no rows");
        assert_eq!(empty.clamped(7), 0, "an out-of-range selection clamps to zero with no rows");
        assert_eq!(empty.index(0, 0), None, "an empty screen has no section 0");

        let all_empty = PaletteRowIndex::new(false, vec![0, 0, 0]);
        assert_eq!(all_empty.count(), 0, "empty sections hold no rows");
        assert_eq!(all_empty.row(0), None, "empty sections resolve no index");

        let single = PaletteRowIndex::new(false, vec![3]);
        assert_eq!(single.row(0), el(0, 0), "index 0 is the first result");
        assert_eq!(single.row(1), el(0, 1), "index 1 is the second result");
        assert_eq!(single.row(2), el(0, 2), "index 2 is the last result");
        assert_eq!(single.row(3), None, "one past the end resolves to nothing");
        assert_eq!(single.row(-1), None, "a negative index resolves to nothing");
        expect_round_trip(&single, "single");

        let with_calc = PaletteRowIndex::new(true, vec![3]);
        assert_eq!(with_calc.count(), 4, "the card adds one row");
        assert_eq!(with_calc.row(0), Some(Calculator), "the calculator card occupies index 0");
        assert_eq!(with_calc.row(1), el(0, 0), "the first result follows the card");
        assert_eq!(with_calc.row(3), el(0, 2), "the last result sits after the card");
        assert_eq!(with_calc.row(4), None, "one past the end resolves to nothing");
        assert_eq!(with_calc.index(0, 0), Some(1), "the first result's flat index skips the card");
        expect_round_trip(&with_calc, "calculator");

        let calc_only = PaletteRowIndex::new(true, vec![]);
        assert_eq!(calc_only.row(0), Some(Calculator), "a lone calculator card is the whole list");
        assert_eq!(calc_only.clamped(9), 0, "the clamp lands on the card");

        let sections = PaletteRowIndex::new(false, vec![2, 1, 3]);
        assert_eq!(sections.row(1), el(0, 1), "the first section's last row");
        assert_eq!(sections.row(2), el(1, 0), "the second section starts right after");
        assert_eq!(sections.row(3), el(2, 0), "the third section starts after the second's one row");
        assert_eq!(sections.row(5), el(2, 2), "the final row of the last section");
        assert_eq!(sections.row(6), None, "one past the last section resolves to nothing");
        expect_round_trip(&sections, "sections");

        let gapped = PaletteRowIndex::new(false, vec![2, 0, 2]);
        assert_eq!(gapped.row(2), el(2, 0), "an empty section takes no index");
        assert_eq!(gapped.index(1, 0), None, "an empty section has no row 0");
        expect_round_trip(&gapped, "gapped");

        let launcher = PaletteRowIndex::new(true, vec![2, 1, 3]);
        assert_eq!(launcher.count(), 7, "the card plus six results");
        assert_eq!(launcher.row(0), Some(Calculator), "the card still leads");
        assert_eq!(launcher.row(3), el(1, 0), "a section crossing accounts for the card");
        assert_eq!(launcher.index(2, 2), Some(6), "the last row of the last section is the last index");
        expect_round_trip(&launcher, "launcher shape");

        let nine = PaletteRowIndex::new(false, vec![3, 12, 5, 2, 4, 6, 8, 1, 7]);
        assert_eq!(nine.count(), 48, "every section's rows are selectable, its header is not");
        assert_eq!(nine.row(0), el(0, 0), "a pinned favourite is the first row of the whole list");
        assert_eq!(nine.row(2), el(0, 2), "the last favourite still precedes Applications");
        assert_eq!(nine.row(3), el(1, 0), "Applications begins where Favorites ends");
        assert_eq!(nine.index(8, 6), Some(47), "the last command is the last index");
        assert_eq!(nine.index(9, 0), None, "there is no tenth section");
        expect_round_trip(&nine, "launcher nine sections");

        let no_favorites = PaletteRowIndex::new(false, vec![0, 12, 5, 2, 4, 6, 8, 1, 7]);
        assert_eq!(no_favorites.row(0), el(1, 0), "an empty Favorites section is stepped over");
        assert_eq!(no_favorites.index(8, 6), Some(44), "dropping three favourites moves every later row up");
        expect_round_trip(&no_favorites, "launcher without favourites");

        let hidden = PaletteRowIndex::new(false, vec![3, 12, 0, 2, 0, 6, 0, 1, 7]);
        assert_eq!(hidden.count(), 31, "a hidden category contributes no rows");
        assert_eq!(hidden.row(15), el(3, 0), "Quicklinks follows Applications once System Settings is hidden");
        expect_round_trip(&hidden, "launcher with hidden categories");

        let query = PaletteRowIndex::new(true, vec![9]);
        assert_eq!(query.count(), 10, "the card plus nine ranked matches");
        assert_eq!(query.row(1), el(0, 0), "the best-ranked match follows the card");
        assert_eq!(query.index(0, 8), Some(9), "the last match is the last index");
        for flat in 0..query.count() as isize {
            assert_eq!(query.row(flat) == Some(Calculator), flat == 0, "index {flat} is the card only at 0");
        }

        // ↑/↓ and ←/→ are plain steps through the flat order, clamped at both ends.
        for index in [&single, &with_calc, &sections, &gapped] {
            for flat in 0..index.count() as isize {
                assert_eq!(index.clamped(flat + 1), (flat + 1).min(index.count() as isize - 1) as usize);
                assert_eq!(index.clamped(flat - 1), (flat - 1).max(0) as usize);
                assert!(index.row(index.clamped(flat + 1) as isize).is_some(), "down from {flat} stays on a row");
            }
        }
    }
}
