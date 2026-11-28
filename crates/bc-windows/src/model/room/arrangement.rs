// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/RoomArrangement.swift`,
// `Tinycast/Features/WindowManagement/Model/RoomWindowMatcher.swift` and
// `Tinycast/Features/WindowManagement/Model/RoomParking.swift`
// (Copyright (C) 2026 Abue Ammar), themselves adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28.

use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use super::engine;
use super::grid::{self, Cell};
use super::plan::RoomLiveWindow;
use super::record::{Room, RoomLayoutKind, RoomWindow};
use crate::model::geom::{Point, Rect, Size};
use crate::model::layout::plan::WindowLayoutScreen;
use crate::model::placement as placement_engine;

/// Reads an arrangement made by hand: the layout it is closest to, and who sits where.
pub mod arrangement {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    pub struct Reading {
        pub kind: RoomLayoutKind,
        /// Window indices in room order for that layout, the main window first.
        pub order: Vec<usize>,
        /// The furthest any window sits from its spot, averaged over its four edges.
        pub distance: f64,
        /// Each window's cell, in `order`, when the reading is `Custom`.
        pub cells: Option<Vec<Cell>>,
    }

    /// Every window within this many pixels of its spot reads as that layout.
    pub const TOLERANCE: f64 = 40.0;

    pub fn read(frames: &[Rect], visible: Rect, gap: f64, minimums: &[Size]) -> Reading {
        let count = frames.len();
        if count <= 1 {
            let kind = if count == 1 { RoomLayoutKind::Focus } else { RoomLayoutKind::Saved };
            return Reading { kind, order: (0..count).collect(), distance: 0.0, cells: None };
        }
        let mut best = Reading { kind: RoomLayoutKind::Saved, order: (0..count).collect(), distance: f64::INFINITY, cells: None };
        for kind in [RoomLayoutKind::Focus, RoomLayoutKind::Stack, RoomLayoutKind::Columns, RoomLayoutKind::Grid] {
            let spots = engine::frames(count, kind, visible, gap, minimums);
            let mut used = HashSet::new();
            let mut order = vec![];
            let mut worst: f64 = 0.0;
            for spot in &spots {
                let Some(nearest) = (0..count)
                    .filter(|i| !used.contains(i))
                    .min_by(|&a, &b| distance(frames[a], *spot).total_cmp(&distance(frames[b], *spot)))
                else {
                    break;
                };
                used.insert(nearest);
                order.push(nearest);
                worst = worst.max(distance(frames[nearest], *spot));
            }
            // Every window must fit, or three neat thirds would hide a ⅔ + ⅓ row beneath.
            if worst < best.distance {
                best = Reading { kind, order, distance: worst, cells: None };
            }
        }
        if best.distance <= TOLERANCE {
            return best;
        }
        if let Some(cells) = grid::cells(frames, visible, gap) {
            return Reading { kind: RoomLayoutKind::Custom, order: (0..count).collect(), distance: best.distance, cells: Some(cells) };
        }
        Reading { kind: RoomLayoutKind::Saved, order: (0..count).collect(), distance: best.distance, cells: None }
    }

    /// `room` rebuilt from open windows, then `kept`: the members no open window filled.
    #[allow(clippy::too_many_arguments)]
    pub fn learn(
        room: &Room,
        windows: &[RoomLiveWindow],
        kept: &[RoomWindow],
        screen: &WindowLayoutScreen,
        spans_displays: bool,
        gap: f64,
        minimums: &[Size],
        keeps_order: bool,
    ) -> (Room, Reading) {
        let visible = screen.screen.visible_frame;
        let frames: Vec<Rect> = windows.iter().map(|w| w.frame).collect();
        let mut reading = read(&frames, visible, gap, minimums);
        // Windows from several displays have no arrangement to read; the room lands on one.
        if spans_displays || (keeps_order && reading.kind == RoomLayoutKind::Saved) {
            reading = Reading { kind: RoomLayoutKind::Auto, order: (0..windows.len()).collect(), distance: reading.distance, cells: None };
        }
        let ordered: Vec<&RoomLiveWindow> =
            if keeps_order { windows.iter().collect() } else { reading.order.iter().map(|&i| &windows[i]).collect() };
        let mut learned: Vec<RoomWindow> = ordered
            .iter()
            .map(|w| RoomWindow {
                bundle_id: w.bundle_id.clone(),
                app_name: w.app_name.clone(),
                title: w.title.clone(),
                window_id: w.window_id,
                unit_frame: RoomWindow::unit_frame_of(w.frame, visible),
                cell: None,
            })
            .collect();
        if reading.kind == RoomLayoutKind::Custom
            && let Some(cells) = &reading.cells
            && cells.len() == learned.len()
        {
            for (window, cell) in learned.iter_mut().zip(cells) {
                window.cell = Some(*cell);
            }
        }
        let mut updated = room.clone();
        learned.extend(kept.iter().cloned());
        updated.windows = learned;
        updated.layouts_by_display.insert(screen.display.uuid.to_lowercase(), reading.kind);
        (updated, reading)
    }

    fn distance(a: Rect, b: Rect) -> f64 {
        ((a.min_x() - b.min_x()).abs()
            + (a.min_y() - b.min_y()).abs()
            + (a.max_x() - b.max_x()).abs()
            + (a.max_y() - b.max_y()).abs())
            / 4.0
    }
}

/// Which open window fills which of a room's windows. Each open window is used at most once.
pub mod matcher {
    use super::*;

    /// Room window index → open window index. `claimed` windows go last: other rooms hold them.
    pub fn assign(windows: &[RoomWindow], live: &[RoomLiveWindow], claimed: &HashSet<u64>) -> HashMap<usize, usize> {
        let mut result: HashMap<usize, usize> = HashMap::new();
        let mut used: HashSet<usize> = HashSet::new();
        let mut pass = |accepts: &dyn Fn(&RoomWindow, &RoomLiveWindow) -> bool| {
            for (index, window) in windows.iter().enumerate() {
                if result.contains_key(&index) {
                    continue;
                }
                let found = (0..live.len())
                    .find(|&i| !used.contains(&i) && live[i].bundle_id == window.bundle_id && accepts(window, &live[i]));
                if let Some(m) = found {
                    result.insert(index, m);
                    used.insert(m);
                }
            }
        };
        let is_claimed = |w: &RoomLiveWindow| w.window_id.is_some_and(|id| claimed.contains(&id));
        pass(&|saved, open| saved.window_id.is_some() && saved.window_id == open.window_id);
        pass(&|saved, open| !saved.title.is_empty() && saved.title == open.title);
        // A title that only looks alike never takes another room's window.
        pass(&|saved, open| is_similar(&saved.title, &open.title) && !is_claimed(open));
        // Titles follow the current tab, so last comes any window of the app, a free one first.
        pass(&|_, open| !is_claimed(open));
        pass(&|_, _| true);
        result
    }

    /// Titles sharing a meaningful part: "Report — draft 3" and "Report — draft 4".
    pub fn is_similar(a: &str, b: &str) -> bool {
        let left: Vec<char> = folded(a).chars().collect();
        let right: Vec<char> = folded(b).chars().collect();
        if left.len() < 4 || right.len() < 4 {
            return false;
        }
        let (ls, rs): (String, String) = (left.iter().collect(), right.iter().collect());
        if ls.contains(&rs) || rs.contains(&ls) {
            return true;
        }
        let common = left.iter().zip(&right).take_while(|(x, y)| x == y).count();
        common >= 12.min(left.len().min(right.len()) * 2 / 3)
    }

    /// Case, diacritic and width insensitive, as Foundation's `folding(options:)` does.
    fn folded(text: &str) -> String {
        text.nfkd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
    }

    fn is_combining_mark(c: char) -> bool {
        matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
    }
}

/// Where a window waits while its room is elsewhere, and where it comes back to.
pub mod parking {
    use super::*;

    /// A 1-px sliver stays on `visible`; no corner may spill onto another display.
    pub fn origin(size: Size, visible: Rect, others: &[Rect]) -> Point {
        let corners = [
            Point::new(visible.max_x() - 1.0, visible.max_y() - 1.0),
            Point::new(visible.min_x() + 1.0 - size.width, visible.max_y() - 1.0),
            Point::new(visible.max_x() - 1.0, visible.min_y() + 1.0 - size.height),
            Point::new(visible.min_x() + 1.0 - size.width, visible.min_y() + 1.0 - size.height),
        ];
        let spill = |o: Point| -> f64 {
            let parked = Rect::from_origin_size(o, size);
            others.iter().map(|other| overlap_area(*other, parked)).sum()
        };
        corners
            .iter()
            .copied()
            .find(|&c| spill(c) == 0.0)
            .or_else(|| corners.iter().copied().min_by(|&a, &b| spill(a).total_cmp(&spill(b))))
            .unwrap_or(corners[0])
    }

    /// A way back on a connected display: one whose display is gone comes to the first, fitted.
    pub fn return_frame(frame: Rect, screens: &[Rect]) -> Rect {
        let Some(first) = screens.first() else { return frame };
        if screens.iter().any(|s| overlap_area(*s, frame) > 0.0) {
            return frame;
        }
        let size = Size::new(frame.w().min(first.width), frame.h().min(first.height));
        placement_engine::rounded(Rect::new(
            first.mid_x() - size.width / 2.0,
            first.mid_y() - size.height / 2.0,
            size.width,
            size.height,
        ))
    }

    fn overlap_area(a: Rect, b: Rect) -> f64 {
        let shared = a.intersection(&b);
        if shared.is_null() { 0.0 } else { shared.width * shared.height }
    }
}
