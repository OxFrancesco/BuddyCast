// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowLayoutGeometry.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Resolves a layout entry to a frame and back again. Pure.

use super::anchor::{WindowLayoutAnchor, WindowLayoutDisplay};
use super::record::{WindowLayoutEntry, FRACTION_RANGE};
use crate::model::geom::{Point, Rect, Size};
use crate::model::placement::{self as engine, Axis, Screen};

/// Matches the engine's own floor: never write a zero-area frame.
pub const MINIMUM_LENGTH: f64 = 1.0;

/// The box an entry's fractions are of. A zero gap makes this the plain visible frame.
pub fn bx(screen: &Screen, gap: f64) -> Rect {
    engine::canvas(screen.visible_frame, engine::sanitized_gap(gap, screen.visible_frame))
}

/// The frame an entry asks for, or `None` when the display has no usable visible frame.
pub fn resolve(entry: &WindowLayoutEntry, screen: &Screen, gap: f64) -> Option<Rect> {
    let bx = bx(screen, gap);
    if !(bx.width > 0.0 && bx.height > 0.0) {
        return None;
    }
    let size = Size::new(
        length(bx.width * fraction(entry.width_fraction), bx.width),
        length(bx.height * fraction(entry.height_fraction), bx.height),
    );
    // Offset before the clamp: the nudge is the user's intent, the clamp only a safety net.
    let placed = entry.anchor.placement().place(size, bx).offset_by(nudge(entry.offset.x), nudge(entry.offset.y));
    Some(engine::rounded(engine::clamped(placed, bx)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capture {
    pub width_fraction: f64,
    pub height_fraction: f64,
    pub anchor: WindowLayoutAnchor,
    pub offset: Point,
}

/// The inverse of `resolve`: `resolve(describe(frame)) == frame` for any frame inside the box.
pub fn describe(frame: Rect, screen: &Screen, gap: f64) -> Capture {
    let bx = bx(screen, gap);
    if !(bx.width > 0.0 && bx.height > 0.0) {
        return Capture { width_fraction: 1.0, height_fraction: 1.0, anchor: WindowLayoutAnchor::Center, offset: Point::ZERO };
    }
    // Clamped before the ratio, so a stored fraction is always one `resolve` can reproduce.
    let size = Size::new(frame.w().min(bx.width), frame.h().min(bx.height));
    let horizontal = nearest_axis(frame.min_x(), bx.min_x(), bx.width, size.width);
    let vertical = nearest_axis(frame.min_y(), bx.min_y(), bx.height, size.height);
    let anchor = WindowLayoutAnchor::named(horizontal, vertical);
    let origin = anchor.placement().place(size, bx).origin();
    // Kept exact: rounding a centred half-pixel origin here would shift the window by one.
    Capture {
        width_fraction: size.width / bx.width,
        height_fraction: size.height / bx.height,
        anchor,
        offset: Point::new(frame.min_x() - origin.x, frame.min_y() - origin.y),
    }
}

pub fn entry(bundle_id: &str, display: WindowLayoutDisplay, frame: Rect, screen: &Screen) -> WindowLayoutEntry {
    // Gapless, so a later change to the gap cannot move every captured window.
    let capture = describe(frame, screen, 0.0);
    let mut entry = WindowLayoutEntry::new(bundle_id, display);
    entry.width_fraction = capture.width_fraction;
    entry.height_fraction = capture.height_fraction;
    entry.anchor = capture.anchor;
    entry.offset = capture.offset;
    entry
}

/// `place` derives each axis from its own axis alone, so the nearest of nine is 3 + 3.
fn nearest_axis(position: f64, box_min: f64, box_len: f64, len: f64) -> Axis {
    let free = box_len - len;
    // Centre first, so an exact tie keeps "stay centred" rather than pinning to an edge.
    let candidates = [(Axis::Center, box_min + free / 2.0), (Axis::Min, box_min), (Axis::Max, box_min + free)];
    let mut best = candidates[0];
    for c in &candidates[1..] {
        if (position - c.1).abs() < (position - best.1).abs() {
            best = *c;
        }
    }
    best.0
}

fn fraction(value: f64) -> f64 {
    if !value.is_finite() {
        return 1.0;
    }
    value.clamp(FRACTION_RANGE.0, FRACTION_RANGE.1)
}

fn length(value: f64, available: f64) -> f64 { available.min(MINIMUM_LENGTH.max(value)) }

fn nudge(value: f64) -> f64 { if value.is_finite() { value } else { 0.0 } }
