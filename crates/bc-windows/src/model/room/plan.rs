// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/RoomPlan.swift`
// (Copyright (C) 2026 Abue Ammar), itself adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28:
// no app on Linux plays Finder's part (the desktop that reappears whenever another app hides),
// so `PARKS_INSTEAD_OF_HIDING` is empty.

use std::collections::{HashMap, HashSet};

use super::arrangement::{matcher, parking};
use super::engine;
use super::grid;
use super::record::{Room, RoomLayoutKind};
use crate::model::geom::{Rect, Size};
use crate::model::layout::plan::WindowLayoutScreen;
use crate::model::placement as placement_engine;

/// One window the sweep found. A handle, not a compositor address: this layer stays pure.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomLiveWindow {
    pub handle: i64,
    pub bundle_id: String,
    pub app_name: String,
    pub title: String,
    pub window_id: Option<u64>,
    pub frame: Rect,
    /// Hyprland: the window sits on a special (scratchpad) workspace.
    pub is_minimized: bool,
    pub is_app_hidden: bool,
    /// Front-to-back order; `i64::MAX` when it is not on screen.
    pub front_rank: i64,
}

impl RoomLiveWindow {
    pub fn new(handle: i64, bundle_id: impl Into<String>, title: impl Into<String>, window_id: Option<u64>, frame: Rect) -> Self {
        let bundle_id = bundle_id.into();
        Self {
            handle,
            app_name: bundle_id.clone(),
            bundle_id,
            title: title.into(),
            window_id,
            frame,
            is_minimized: false,
            is_app_hidden: false,
            front_rank: i64::MAX,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomPlacement {
    pub index: usize,
    pub handle: i64,
    pub frame: Rect,
}

/// Everything entering a room does on one display, decided before a single write. Pure.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomPlan {
    /// Room order, main window first: raised in reverse, it ends frontmost.
    pub placements: Vec<RoomPlacement>,
    pub missing: Vec<usize>,
    /// Other windows of the room's apps: they park, since hiding their app would hide the room too.
    pub parks: Vec<i64>,
    pub keeps: HashSet<String>,
}

/// The desktop's own app, which comes back whenever another hides, so its windows park instead.
pub const PARKS_INSTEAD_OF_HIDING: &[&str] = &[];

impl RoomPlan {
    /// Deliberately blind to the feature switch: that guard lives in the caller.
    pub fn make(
        room: &Room,
        windows: &[RoomLiveWindow],
        screen: &WindowLayoutScreen,
        gap: f64,
        minimums: &HashMap<String, Size>,
        claimed: &HashSet<u64>,
    ) -> Self {
        Self::make_with(room, windows, screen, gap, minimums, claimed, PARKS_INSTEAD_OF_HIDING)
    }

    /// `make`, naming the apps that park rather than hide.
    pub fn make_with(
        room: &Room,
        windows: &[RoomLiveWindow],
        screen: &WindowLayoutScreen,
        gap: f64,
        minimums: &HashMap<String, Size>,
        claimed: &HashSet<u64>,
        parks_instead_of_hiding: &[&str],
    ) -> Self {
        let assignment = matcher::assign(&room.windows, windows, claimed);
        let found: Vec<usize> = (0..room.windows.len()).filter(|i| assignment.contains_key(i)).collect();
        let sizes: Vec<Size> =
            found.iter().map(|&i| minimums.get(&room.windows[i].bundle_id).copied().unwrap_or(Size::ZERO)).collect();
        let frames = Self::frames(
            room,
            &found,
            room.layout_on_display(Some(&screen.display.uuid)),
            screen.screen.visible_frame,
            gap,
            &sizes,
        );
        let placements: Vec<RoomPlacement> = found
            .iter()
            .zip(frames)
            .filter_map(|(&index, frame)| {
                assignment.get(&index).map(|&w| RoomPlacement { index, handle: windows[w].handle, frame })
            })
            .collect();
        let placed: HashSet<i64> = placements.iter().map(|p| p.handle).collect();
        let room_apps: HashSet<&str> = placements.iter().map(|p| room.windows[p.index].bundle_id.as_str()).collect();
        let parks = windows
            .iter()
            .filter(|w| {
                !placed.contains(&w.handle)
                    && !w.is_minimized
                    && (room_apps.contains(w.bundle_id.as_str()) || parks_instead_of_hiding.contains(&w.bundle_id.as_str()))
            })
            .map(|w| w.handle)
            .collect();
        let mut keeps: HashSet<String> = room.windows.iter().map(|w| w.bundle_id.clone()).collect();
        keeps.extend(parks_instead_of_hiding.iter().map(|s| s.to_string()));
        Self {
            placements,
            missing: (0..room.windows.len()).filter(|i| !assignment.contains_key(i)).collect(),
            parks,
            keeps,
        }
    }

    /// Where the windows at `indices` go; a layout that no longer fits falls back to Auto.
    pub fn frames(
        room: &Room,
        indices: &[usize],
        kind: RoomLayoutKind,
        visible: Rect,
        gap: f64,
        minimums: &[Size],
    ) -> Vec<Rect> {
        let count = indices.len();
        let auto = || engine::frames(count, RoomLayoutKind::Auto, visible, gap, minimums);
        match kind {
            RoomLayoutKind::Saved => {
                let rects: Vec<Rect> = indices
                    .iter()
                    .map(|&i| {
                        placement_engine::clamped(parking::return_frame(room.windows[i].frame(visible), &[visible]), visible)
                    })
                    .collect();
                if rects.iter().all(|r| visible.contains_rect(r)) { rects } else { auto() }
            }
            RoomLayoutKind::Custom => {
                let cells: Vec<_> = indices.iter().filter_map(|&i| room.windows[i].cell).collect();
                if cells.len() != count || count != room.windows.len() {
                    return auto();
                }
                let Some(rects) = grid::frames(&cells, visible, gap, minimums) else { return auto() };
                let bx = engine::Area::new(visible, gap).canvas;
                if engine::is_clean(&rects, bx.inset_by(-1.0, -1.0)) { rects } else { auto() }
            }
            RoomLayoutKind::Focus | RoomLayoutKind::Columns | RoomLayoutKind::Grid => {
                if !engine::fits(count, kind, visible, gap, minimums) {
                    return auto();
                }
                engine::frames(count, kind, visible, gap, minimums)
            }
            RoomLayoutKind::Auto | RoomLayoutKind::Stack => engine::frames(count, kind, visible, gap, minimums),
        }
    }

    /// What Tab steps through here: every layout that fits and looks unlike the others.
    pub fn layout_choices(
        room: &Room,
        windows: &[RoomLiveWindow],
        screen: &WindowLayoutScreen,
        gap: f64,
        minimums: &HashMap<String, Size>,
        claimed: &HashSet<u64>,
    ) -> Vec<RoomLayoutKind> {
        let visible = screen.screen.visible_frame;
        let assignment = matcher::assign(&room.windows, windows, claimed);
        let present: Vec<usize> = (0..room.windows.len()).filter(|i| assignment.contains_key(i)).collect();
        let count = present.len();
        let current = room.layout_on_display(Some(&screen.display.uuid));
        if count <= 1 {
            return if current == RoomLayoutKind::Auto { vec![RoomLayoutKind::Auto] } else { vec![RoomLayoutKind::Auto, current] };
        }
        let sizes: Vec<Size> =
            present.iter().map(|&i| minimums.get(&room.windows[i].bundle_id).copied().unwrap_or(Size::ZERO)).collect();
        let auto = engine::frames(count, RoomLayoutKind::Auto, visible, gap, &sizes);
        let mut seen: Vec<Vec<Rect>> = vec![];
        let mut choices = vec![];
        for &kind in RoomLayoutKind::ALL {
            match kind {
                RoomLayoutKind::Custom => {
                    let complete = count == room.windows.len() && present.iter().all(|&i| room.windows[i].cell.is_some());
                    if complete && Self::frames(room, &present, RoomLayoutKind::Custom, visible, gap, &sizes) != auto {
                        choices.push(kind);
                    }
                }
                // Only Remember Arrangement makes one, so Tab never invents it.
                RoomLayoutKind::Saved => {
                    if current == RoomLayoutKind::Saved {
                        choices.push(kind);
                    }
                }
                _ => {
                    if !engine::fits(count, kind, visible, gap, &sizes) {
                        continue;
                    }
                    let rects = engine::frames(count, kind, visible, gap, &sizes);
                    if kind != RoomLayoutKind::Auto && seen.contains(&rects) {
                        continue;
                    }
                    seen.push(rects);
                    choices.push(kind);
                }
            }
        }
        // Stack's overlapping cards only when nothing tidier fits.
        let tidy = [RoomLayoutKind::Focus, RoomLayoutKind::Columns, RoomLayoutKind::Grid];
        if current != RoomLayoutKind::Stack && choices.iter().any(|c| tidy.contains(c)) {
            choices.retain(|c| *c != RoomLayoutKind::Stack);
        }
        choices
    }

    /// The choice after `current`, wrapping; `None` when only one layout fits, so Tab can say so.
    pub fn next_layout(current: RoomLayoutKind, choices: &[RoomLayoutKind], backwards: bool) -> Option<RoomLayoutKind> {
        if choices.len() <= 1 {
            return None;
        }
        let index = choices.iter().position(|c| *c == current).unwrap_or(0);
        Some(choices[(index + if backwards { choices.len() - 1 } else { 1 }) % choices.len()])
    }
}
