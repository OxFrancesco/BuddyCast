// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowLayoutPlan.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Everything running a layout will do, decided before a single compositor write. Pure.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::anchor::{WindowLayoutAnchor, WindowLayoutDisplay};
use super::geometry;
use super::record::{plural, WindowLayout};
use crate::model::geom::Rect;
use crate::model::placement::Screen;

/// A connected display: the identity an entry matches on, plus its live geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowLayoutScreen {
    pub display: WindowLayoutDisplay,
    pub screen: Screen,
}

/// One window the inventory found. A handle, not a compositor address: this layer stays pure.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowLayoutWindow {
    pub handle: i64,
    pub bundle_id: String,
    pub frame: Rect,
    /// Only ever used to make the binding order deterministic.
    pub title: String,
}

impl WindowLayoutWindow {
    pub fn new(handle: i64, bundle_id: impl Into<String>, frame: Rect) -> Self {
        Self { handle, bundle_id: bundle_id.into(), frame, title: String::new() }
    }
}

/// Why an entry produced no placement. Each is expected behaviour, not an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skip {
    DisplayDisconnected { name: String },
    /// The display reported no usable visible frame, so `resolve` refused.
    UnresolvableGeometry,
    /// An earlier entry already claims this app and argument; there is no window left to give.
    DuplicateTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Existing { handle: i64 },
    /// Open it, then take the window that appears.
    Launch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanPlacement {
    pub entry_id: Uuid,
    pub bundle_id: String,
    pub argument: Option<String>,
    pub source: Source,
    pub frame: Rect,
    pub screen_id: i64,
    pub anchor: WindowLayoutAnchor,
    /// The box to re-clamp into when an app refuses to shrink to `frame`.
    pub canvas: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skipped {
    pub entry_id: Uuid,
    pub reason: Skip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowLayoutPlan {
    /// In entry order, so a layout with two windows of one app always lands the same way.
    pub placements: Vec<PlanPlacement>,
    pub skipped: Vec<Skipped>,
    /// The layout's frontmost entry, kept only when it produced a placement to bring forward.
    pub frontmost_entry_id: Option<Uuid>,
}

impl WindowLayoutPlan {
    /// One open per launching placement; the plan already guarantees they are distinct.
    pub fn opens(&self) -> Vec<&PlanPlacement> { self.placements.iter().filter(|p| p.source == Source::Launch).collect() }

    /// The HUD's second clause.
    pub fn skipped_summary(&self) -> Option<String> {
        if self.skipped.is_empty() {
            return None;
        }
        let displays: HashSet<&str> = self
            .skipped
            .iter()
            .filter_map(|s| match &s.reason {
                Skip::DisplayDisconnected { name } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        if !displays.is_empty() && displays.len() == self.skipped.len() {
            return Some(format!("{} not connected", plural(displays.len(), "display", "displays")));
        }
        Some(format!("{} skipped", plural(self.skipped.len(), "entry", "entries")))
    }

    /// Deliberately blind to the feature switch: that guard lives in the caller, and only there.
    pub fn make(
        layout: &WindowLayout,
        screens: &[WindowLayoutScreen],
        windows: &[WindowLayoutWindow],
        preferred_gap: f64,
    ) -> Self {
        let gap = if layout.uses_preferred_gap { preferred_gap } else { 0.0 };
        let mut by_uuid: HashMap<String, &WindowLayoutScreen> = HashMap::new();
        for s in screens {
            by_uuid.entry(s.display.uuid.to_lowercase()).or_insert(s);
        }
        let mut available: HashMap<String, Vec<WindowLayoutWindow>> = HashMap::new();
        for w in sorted(windows) {
            available.entry(w.bundle_id.clone()).or_default().push(w);
        }
        let mut launched: HashSet<String> = HashSet::new();
        let mut placements = vec![];
        let mut skipped = vec![];

        for entry in &layout.entries {
            let Some(target) = by_uuid.get(&entry.display.uuid.to_lowercase()) else {
                skipped.push(Skipped {
                    entry_id: entry.id,
                    reason: Skip::DisplayDisconnected { name: entry.display.name.clone() },
                });
                continue;
            };
            let Some(frame) = geometry::resolve(entry, &target.screen, gap) else {
                skipped.push(Skipped { entry_id: entry.id, reason: Skip::UnresolvableGeometry });
                continue;
            };
            let candidates = available.entry(entry.bundle_id.clone()).or_default();
            let source = match (entry.argument.is_none(), nearest(frame, candidates)) {
                (true, Some(index)) => Source::Existing { handle: candidates.remove(index).handle },
                _ => {
                    // Opening the same app with the same argument twice yields one window, not two.
                    let key = format!("{}\0{}", entry.bundle_id, entry.argument.as_deref().unwrap_or(""));
                    if !launched.insert(key) {
                        skipped.push(Skipped { entry_id: entry.id, reason: Skip::DuplicateTarget });
                        continue;
                    }
                    Source::Launch
                }
            };
            placements.push(PlanPlacement {
                entry_id: entry.id,
                bundle_id: entry.bundle_id.clone(),
                argument: entry.argument.clone(),
                source,
                frame,
                screen_id: target.screen.id,
                anchor: entry.anchor,
                canvas: geometry::bx(&target.screen, gap),
            });
        }
        let frontmost = placements.iter().find(|p| Some(p.entry_id) == layout.frontmost_entry_id).map(|p| p.entry_id);
        Self { placements, skipped, frontmost_entry_id: frontmost }
    }
}

/// Nearest centre wins, so an already-correct desktop is a no-op and nothing swaps displays.
fn nearest(frame: Rect, windows: &[WindowLayoutWindow]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, w) in windows.iter().enumerate() {
        let distance = (w.frame.mid_x() - frame.mid_x()).abs() + (w.frame.mid_y() - frame.mid_y()).abs();
        if distance < best.map_or(f64::INFINITY, |b| b.1) {
            best = Some((index, distance));
        }
    }
    best.map(|b| b.0)
}

/// Reading order, so shuffling the inventory cannot change the plan.
fn sorted(windows: &[WindowLayoutWindow]) -> Vec<WindowLayoutWindow> {
    let mut list = windows.to_vec();
    list.sort_by(|a, b| {
        a.frame
            .min_y()
            .total_cmp(&b.frame.min_y())
            .then(a.frame.min_x().total_cmp(&b.frame.min_x()))
            .then_with(|| a.title.cmp(&b.title))
            .then(a.handle.cmp(&b.handle))
    });
    list
}
