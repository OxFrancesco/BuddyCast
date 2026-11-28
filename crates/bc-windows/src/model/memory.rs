// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowActionMemory.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: the restore point also
// remembers whether the window was tiled, so Restore can hand it back to the tiling layout.

//! Per-window cycle position and restore point. Pure: `now` is a parameter, in seconds.

use std::collections::HashMap;
use std::hash::Hash;

use super::command::CommandId;
use super::geom::Rect;

/// What the caller observed of the window just before a command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observed {
    pub frame: Rect,
    pub screen_id: i64,
    pub full_screen: bool,
    /// Hyprland: the window sat in the tiling layout rather than floating.
    pub tiled: bool,
}

impl Observed {
    pub fn new(frame: Rect, screen_id: i64) -> Self { Self { frame, screen_id, full_screen: false, tiled: false } }
    pub fn full_screen(mut self, value: bool) -> Self {
        self.full_screen = value;
        self
    }
    pub fn tiled(mut self, value: bool) -> Self {
        self.tiled = value;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// Where the window was before we first touched it.
    pub restore_frame: Rect,
    /// Restore re-enters fullscreen instead of placing `restore_frame`.
    pub restores_full_screen: bool,
    /// Restore hands the window back to the tiling layout.
    pub restores_tiled: bool,
    /// Where we *observed* it after our last write, not what we asked for. See `decide`.
    pub applied_frame: Rect,
    /// We left it fullscreen, so its fullscreen frame still counts as untouched.
    pub applied_full_screen: bool,
    /// `None` for a custom size, which never cycles and is never a tile.
    pub command: Option<CommandId>,
    pub tile: Option<CommandId>,
    pub step: i64,
    /// Where it landed; a press from any other display starts a new chain.
    pub screen_id: i64,
    pub origin_screen_id: i64,
    pub at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    /// Cycle position for this press, fed straight into `Input::step`.
    pub step: i64,
    /// The display the chain started on, which the display cycle counts `step` from.
    pub origin_screen_id: i64,
    pub restore_frame: Rect,
    pub restores_full_screen: bool,
    pub restores_tiled: bool,
    /// False on first sight: there is nothing to go back to, so Restore must do nothing.
    pub can_restore: bool,
    /// Set only while the window sits where a tile, or a display move of one, left it.
    pub last_tile_command: Option<CommandId>,
}

/// Tolerance for "still the frame we left it at": subpixel drift in, a real drag out.
pub const TOLERANCE: f64 = 2.0;

#[derive(Clone, Debug)]
pub struct WindowActionMemory<K: Hash + Eq + Clone> {
    /// Bounded so a long session over many windows can't grow this without limit.
    pub capacity: usize,
    /// When set, a cold cycle restarts from the half rather than continuing mid-sequence.
    pub cycle_timeout: Option<f64>,
    records: HashMap<K, Record>,
    /// Least-recently-used first.
    order: Vec<K>,
}

impl<K: Hash + Eq + Clone> Default for WindowActionMemory<K> {
    fn default() -> Self { Self::new(64, None) }
}

impl<K: Hash + Eq + Clone> WindowActionMemory<K> {
    pub fn new(capacity: usize, cycle_timeout: Option<f64>) -> Self {
        Self { capacity, cycle_timeout, records: HashMap::new(), order: Vec::new() }
    }

    pub fn len(&self) -> usize { self.records.len() }
    pub fn is_empty(&self) -> bool { self.records.is_empty() }

    pub fn record(&self, key: &K) -> Option<&Record> { self.records.get(key) }

    /// Resolves the cycle step and restore point; `commit` writes once the mover knows what landed.
    pub fn decide(
        &self,
        key: &K,
        command: Option<CommandId>,
        current: Observed,
        cycle_length: i64,
        now: f64,
    ) -> Decision {
        let fresh = |can_restore| Decision {
            step: 0,
            origin_screen_id: current.screen_id,
            restore_frame: current.frame,
            restores_full_screen: current.full_screen,
            restores_tiled: current.tiled,
            can_restore,
            last_tile_command: None,
        };
        // First sight: capture where it was, so Restore works for a never-moved window.
        let Some(record) = self.records.get(key) else { return fresh(false) };

        // Against the observed frame, never the requested one.
        let untouched = if current.full_screen {
            record.applied_full_screen
        } else {
            approximately_equal(current.frame, record.applied_frame)
        };
        if !untouched {
            return fresh(true);
        }

        let expired = self.cycle_timeout.is_some_and(|t| now - record.at > t);
        // A length of 1 covers both a non-cycling command and cycling switched off entirely.
        let continues =
            cycle_length > 1 && command == record.command && current.screen_id == record.screen_id && !expired;
        Decision {
            step: if continues { (record.step + 1) % cycle_length } else { 0 },
            origin_screen_id: if continues { record.origin_screen_id } else { current.screen_id },
            restore_frame: record.restore_frame,
            restores_full_screen: record.restores_full_screen,
            restores_tiled: record.restores_tiled,
            can_restore: true,
            last_tile_command: record.tile,
        }
    }

    /// Records what actually landed. `applied_frame` must be read back from the window.
    #[allow(clippy::too_many_arguments)]
    pub fn commit(
        &mut self,
        key: K,
        command: Option<CommandId>,
        tile: Option<CommandId>,
        decision: &Decision,
        applied_frame: Rect,
        screen_id: i64,
        now: f64,
        applied_full_screen: bool,
    ) {
        self.records.insert(
            key.clone(),
            Record {
                restore_frame: decision.restore_frame,
                restores_full_screen: decision.restores_full_screen,
                restores_tiled: decision.restores_tiled,
                applied_frame,
                applied_full_screen,
                command,
                tile,
                step: decision.step,
                screen_id,
                origin_screen_id: decision.origin_screen_id,
                at: now,
            },
        );
        self.touch(key);
    }

    /// Breaks the cycle chain while keeping the restore point, which is what fullscreen needs.
    pub fn forget_cycle(&mut self, key: &K, is_full_screen: bool) {
        if let Some(record) = self.records.get_mut(key) {
            record.step = 0;
            record.origin_screen_id = record.screen_id;
            record.applied_full_screen = is_full_screen;
        }
    }

    pub fn forget_where(&mut self, predicate: impl Fn(&K) -> bool) {
        self.records.retain(|k, _| !predicate(k));
        self.order.retain(|k| !predicate(k));
    }

    pub fn forget(&mut self, key: &K) {
        if self.records.remove(key).is_some() {
            self.order.retain(|k| k != key);
        }
    }

    fn touch(&mut self, key: K) {
        self.order.retain(|k| *k != key);
        self.order.push(key);
        while self.order.len() > self.capacity {
            let oldest = self.order.remove(0);
            self.records.remove(&oldest);
        }
    }
}

fn approximately_equal(a: Rect, b: Rect) -> bool {
    (a.min_x() - b.min_x()).abs() <= TOLERANCE
        && (a.min_y() - b.min_y()).abs() <= TOLERANCE
        && (a.w() - b.w()).abs() <= TOLERANCE
        && (a.h() - b.h()).abs() <= TOLERANCE
}
