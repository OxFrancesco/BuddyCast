// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/Model/EmojiGridGeometry.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// indices are `usize`; a move that Swift would send below index 0 keeps the selection instead.

/// Flat-index navigation over sectioned rows; vertical moves keep the column across sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiGridGeometry {
    pub counts: Vec<usize>,
    pub columns: usize,
    starts: Vec<usize>,
}

impl EmojiGridGeometry {
    pub fn new(counts: Vec<usize>, columns: usize) -> Self {
        let mut starts = Vec::with_capacity(counts.len());
        let mut running = 0;
        for &count in &counts {
            starts.push(running);
            running += count;
        }
        Self { counts, columns: columns.max(1), starts }
    }

    fn section(&self, sel: usize) -> Option<usize> {
        let index = self.starts.iter().rposition(|&start| sel >= start)?;
        let count = self.counts[index];
        (count > 0 && sel < self.starts[index] + count).then_some(index)
    }

    pub fn down(&self, sel: usize) -> usize {
        let Some(s) = self.section(sel) else { return sel };
        let (start, count, columns) = (self.starts[s], self.counts[s], self.columns);
        let local = sel - start;
        let candidate = local + columns;
        if candidate < count {
            return start + candidate;
        }
        // A lower partial row in this section clamps to its last cell before spilling over.
        if local / columns < (count - 1) / columns {
            return start + count - 1;
        }
        if s + 1 >= self.counts.len() {
            return sel;
        }
        let next_count = self.counts[s + 1];
        if next_count == 0 {
            return sel;
        }
        self.starts[s + 1] + (local % columns).min(next_count - 1)
    }

    pub fn up(&self, sel: usize) -> usize {
        let Some(s) = self.section(sel) else { return sel };
        let columns = self.columns;
        let local = sel - self.starts[s];
        if local >= columns {
            return self.starts[s] + local - columns;
        }
        if s == 0 {
            return sel;
        }
        let previous_count = self.counts[s - 1];
        if previous_count == 0 {
            return sel;
        }
        let last_row_start = ((previous_count - 1) / columns) * columns;
        self.starts[s - 1] + (last_row_start + local % columns).min(previous_count - 1)
    }

    /// Keep the same visual slot after a pin disappears, falling back to the preceding last slot.
    pub fn selection_after_removing_pin(index: usize, remaining_count: usize) -> usize {
        index.min(remaining_count.saturating_sub(1))
    }

    /// Follow the selected glyph through a rewritten section, clamping when it drops out.
    pub fn selection<S: PartialEq>(sel: usize, section_start: usize, old: &[S], new: &[S]) -> usize {
        if sel < section_start {
            return sel;
        }
        let offset = sel - section_start;
        if offset >= old.len() {
            return (sel + new.len()).saturating_sub(old.len());
        }
        if let Some(moved) = new.iter().position(|g| *g == old[offset]) {
            return section_start + moved;
        }
        section_start + offset.min(new.len().saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tinycast `Tests/EmojiTests.swift`, grid geometry.
    #[test]
    fn navigation_keeps_the_column_across_sections() {
        let g = EmojiGridGeometry::new(vec![16, 10, 3], 8);
        assert_eq!(g.down(0), 8, "down within a full section keeps the column");
        assert_eq!(g.up(8), 0, "up within a full section keeps the column");
        assert_eq!(g.down(8), 16, "down from last row col 0 enters section 1 col 0");
        assert_eq!(g.down(15), 16 + 7, "down from col 7 keeps col 7 in the next section");
        assert_eq!(g.down(16 + 4), 16 + 9, "down onto a shorter partial row clamps to its end");
        assert_eq!(g.down(16), 16 + 8, "down within section 1 keeps the column");
        assert_eq!(g.down(16 + 9), 26 + 1, "down from partial-row col 1 keeps the column");
        assert_eq!(g.down(28), 28, "down from the last row is a no-op");
        assert_eq!(g.up(26), 16 + 8, "up from section 2 col 0 lands on section 1 last row col 0");
        assert_eq!(g.up(28), 16 + 9, "up from col 2 clamps into the shorter row above");
        assert_eq!(g.up(3), 3, "up from the first row is a no-op");
        assert_eq!(g.up(16 + 2), 10, "up from section 1 row 0 keeps the column into section 0");
        assert_eq!(g.up(16 + 7), 15, "up from section 1 col 7 clamps to section 0's last cell");
    }

    #[test]
    fn single_and_empty_grids_stay_in_bounds() {
        let single = EmojiGridGeometry::new(vec![5], 8);
        assert_eq!(single.down(2), 2, "single row: down is a no-op");
        assert_eq!(single.up(2), 2, "single row: up is a no-op");
        assert_eq!(EmojiGridGeometry::new(vec![], 8).down(0), 0, "empty grid is safe");
    }

    #[test]
    fn unpinning_keeps_the_visual_slot() {
        assert_eq!(
            EmojiGridGeometry::selection_after_removing_pin(1, 3),
            1,
            "unpin selects the neighbour that shifts into the removed slot"
        );
        assert_eq!(
            EmojiGridGeometry::selection_after_removing_pin(2, 2),
            1,
            "unpinning the last pin selects its preceding neighbour"
        );
        assert_eq!(
            EmojiGridGeometry::selection_after_removing_pin(0, 0),
            0,
            "unpinning the only pin leaves a safe empty selection"
        );
    }

    #[test]
    fn selection_follows_its_glyph_through_a_rewritten_section() {
        let history = ["a", "b", "x", "d"];
        assert_eq!(
            EmojiGridGeometry::selection(3, 1, &history, &["x", "a", "b", "d"]),
            1,
            "a used emoji takes the selection with it to the front"
        );
        assert_eq!(
            EmojiGridGeometry::selection(6, 1, &history, &["n", "a", "b", "x", "d"]),
            7,
            "a growing section shifts the cells after it"
        );
        assert_eq!(
            EmojiGridGeometry::selection(4, 1, &history, &["a", "b"]),
            2,
            "a shrinking section clamps a dropped glyph to its last cell"
        );
        assert_eq!(
            EmojiGridGeometry::selection::<&str>(0, 1, &history, &[]),
            0,
            "cells before the section keep their index"
        );
    }

    #[test]
    fn every_density_keeps_its_visual_column() {
        let six = EmojiGridGeometry::new(vec![12, 8], 6);
        assert_eq!(six.down(2), 8, "six-column navigation keeps its visual column");
        let ten = EmojiGridGeometry::new(vec![20], 10);
        assert_eq!(ten.down(7), 17, "ten-column navigation keeps its visual column");
    }
}
