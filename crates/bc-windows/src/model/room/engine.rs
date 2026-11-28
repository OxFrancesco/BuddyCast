// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/RoomLayoutEngine.swift`
// (Copyright (C) 2026 Abue Ammar), itself adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28.

//! Every frame a room layout produces.

use super::record::RoomLayoutKind;
use crate::model::geom::{Rect, Size};
use crate::model::placement as engine;

pub const COMFORTABLE: Size = Size::new(480.0, 360.0);
/// The least a tidy layout gives a window, so an unknown minimum is never squeezed to nothing.
pub const USABLE: Size = Size::new(320.0, 240.0);
pub const PEEK: f64 = 32.0;

/// The box windows tile inside, and the one gap every layout uses, both sanitized once.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub canvas: Rect,
    pub gap: f64,
}

impl Area {
    pub fn new(visible: Rect, gap: f64) -> Self {
        let gap = engine::sanitized_gap(gap, visible);
        Self { canvas: engine::canvas(visible, gap), gap }
    }
}

/// `minimums` holds one size per window, or none; no app is asked to go below its own.
pub fn frames(count: usize, kind: RoomLayoutKind, visible: Rect, gap: f64, minimums: &[Size]) -> Vec<Rect> {
    if count == 0 {
        return vec![];
    }
    let area = Area::new(visible, gap);
    let minimums = padded(minimums, count);
    match kind {
        // The room's own record resolves `Custom` and `Saved`; here they mean Auto.
        RoomLayoutKind::Auto | RoomLayoutKind::Custom | RoomLayoutKind::Saved => {
            let tidy = auto_kind(count, visible, gap, &minimums);
            frames(count, tidy, visible, gap, &minimums)
        }
        RoomLayoutKind::Stack => {
            stack(count, &area, &minimums).into_iter().map(|r| engine::clamped(r, area.canvas)).collect()
        }
        RoomLayoutKind::Focus | RoomLayoutKind::Columns | RoomLayoutKind::Grid => {
            let candidates = arrangements(count, kind, &area, &minimums);
            // Overlap beats off-screen: the least spilling candidate is pulled back on screen.
            let best = candidates
                .iter()
                .find(|c| works(c, area.canvas))
                .or_else(|| {
                    candidates.iter().min_by(|a, b| overflow(a, area.canvas).total_cmp(&overflow(b, area.canvas)))
                })
                .cloned()
                .unwrap_or_default();
            best.into_iter().map(|r| engine::clamped(r, area.canvas)).collect()
        }
    }
}

/// Whether `kind` places every window without overlap. Stack overlaps on purpose, so it fits.
pub fn fits(count: usize, kind: RoomLayoutKind, visible: Rect, gap: f64, minimums: &[Size]) -> bool {
    if count == 0 {
        return false;
    }
    match kind {
        RoomLayoutKind::Auto | RoomLayoutKind::Stack | RoomLayoutKind::Custom | RoomLayoutKind::Saved => true,
        _ => {
            let area = Area::new(visible, gap);
            arrangements(count, kind, &area, &padded(minimums, count)).iter().any(|c| works(c, area.canvas))
        }
    }
}

/// What Auto means here: the first tidy layout where every side window is comfortable.
pub fn auto_kind(count: usize, visible: Rect, gap: f64, minimums: &[Size]) -> RoomLayoutKind {
    if count <= 1 {
        return RoomLayoutKind::Focus;
    }
    let area = Area::new(visible, gap);
    let minimums = padded(minimums, count);
    let order = if count <= 4 {
        [RoomLayoutKind::Focus, RoomLayoutKind::Columns, RoomLayoutKind::Grid]
    } else {
        [RoomLayoutKind::Grid, RoomLayoutKind::Columns, RoomLayoutKind::Focus]
    };
    for kind in order {
        // Judged before any clamp, and Columns means one row: wrapping is what Grid is for.
        let fit = arrangements(count, kind, &area, &minimums).into_iter().find(|option| {
            let one_row = option.iter().all(|r| r.min_y() == option[0].min_y());
            (kind != RoomLayoutKind::Columns || one_row) && works(option, area.canvas)
        });
        let Some(fit) = fit else { continue };
        let roomy =
            fit.iter().skip(1).all(|r| r.width >= COMFORTABLE.width - 1.0 && r.height >= COMFORTABLE.height - 1.0);
        if roomy {
            return kind;
        }
    }
    RoomLayoutKind::Stack
}

/// Inside the box and overlapping nothing: a layout that can be used as it is.
pub fn is_clean(rects: &[Rect], bx: Rect) -> bool {
    if overflow(rects, bx) >= 1.0 {
        return false;
    }
    for i in 0..rects.len() {
        for j in i + 1..rects.len() {
            let shared = rects[i].intersection(&rects[j]);
            if !shared.is_null() && shared.width > 1.0 && shared.height > 1.0 {
                return false;
            }
        }
    }
    true
}

/// Splits `total` by `weights` in whole pixels, never below `minimums`, which may overflow.
pub fn distribute(total: f64, gap: f64, minimums: &[f64], weights: &[f64]) -> Vec<f64> {
    let count = minimums.len();
    if count == 0 {
        return vec![];
    }
    let available = total - gap * (count as f64 - 1.0);
    let mut fixed = vec![false; count];
    let mut sizes = vec![0.0; count];
    loop {
        let flexible_weight: f64 = (0..count).filter(|&i| !fixed[i]).map(|i| weights[i]).sum();
        let fixed_space: f64 = (0..count).filter(|&i| fixed[i]).map(|i| sizes[i]).sum();
        if !(flexible_weight > 0.0) {
            break;
        }
        let mut changed = false;
        for i in (0..count).filter(|&i| !fixed[i]) {
            sizes[i] = (available - fixed_space).max(0.0) * weights[i] / flexible_weight;
        }
        for i in 0..count {
            if !fixed[i] && sizes[i] < minimums[i] {
                sizes[i] = minimums[i];
                fixed[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Rounding each piece alone can make a row a pixel too wide, overlapping its last window.
    let mut rounded: Vec<f64> = sizes.iter().map(|s| s.floor()).collect();
    let mut spare = (available - rounded.iter().sum::<f64>()).floor() as i64;
    let mut by_remainder: Vec<usize> = (0..count).collect();
    // Stable, like Swift's sort on these small arrays in practice: ties keep index order.
    by_remainder.sort_by(|&a, &b| (sizes[b] - rounded[b]).total_cmp(&(sizes[a] - rounded[a])));
    for i in by_remainder {
        if spare <= 0 {
            break;
        }
        rounded[i] += 1.0;
        spare -= 1;
    }
    rounded
}

/// Rows of `columns` inside `rect`; a short last row stretches to the full width.
pub fn grid(count: usize, columns: usize, rect: Rect, gap: f64, minimums: &[Size]) -> Vec<Rect> {
    let rows = count.div_ceil(columns);
    let row_items: Vec<Vec<usize>> = (0..rows).map(|r| (r * columns..count.min((r + 1) * columns)).collect()).collect();
    let heights = distribute(
        rect.height,
        gap,
        &row_items.iter().map(|items| items.iter().map(|&i| minimums[i].height).fold(0.0, f64::max)).collect::<Vec<_>>(),
        &vec![1.0; rows],
    );
    let mut frames = vec![];
    let mut y = rect.min_y();
    for (row, items) in row_items.iter().enumerate() {
        let widths =
            distribute(rect.width, gap, &items.iter().map(|&i| minimums[i].width).collect::<Vec<_>>(), &vec![1.0; items.len()]);
        let mut x = rect.min_x();
        for width in widths {
            frames.push(Rect::new(x.round(), y.round(), width, heights[row]));
            x += width + gap;
        }
        y += heights[row] + gap;
    }
    frames
}

const HERO_SHARES: [f64; 2] = [0.6, 0.5];
const STACK_SHARES: [f64; 2] = [0.6, 0.4];

struct FocusOption {
    rects: Vec<Rect>,
    hero_width: f64,
    is_preferred: bool,
    is_reordered: bool,
    rank: usize,
}

/// Candidates in order of preference, each judged by `works` before anything is clamped.
fn arrangements(count: usize, kind: RoomLayoutKind, area: &Area, given: &[Size]) -> Vec<Vec<Rect>> {
    let minimums: Vec<Size> =
        given.iter().map(|m| Size::new(m.width.max(USABLE.width), m.height.max(USABLE.height))).collect();
    match kind {
        RoomLayoutKind::Focus => focus_arrangements(count, area, &minimums),
        RoomLayoutKind::Columns => {
            let preferred = count.min(4);
            std::iter::once(preferred)
                .chain((1..preferred).rev())
                .map(|c| grid(count, c, area.canvas, area.gap, &minimums))
                .collect()
        }
        _ => {
            let preferred = (count as f64).sqrt().ceil() as usize;
            [preferred, preferred + 1, preferred.saturating_sub(1).max(1)]
                .into_iter()
                .filter(|&c| c <= count)
                .map(|c| grid(count, c, area.canvas, area.gap, &minimums))
                .collect()
        }
    }
}

/// The main window left, the rest in the right column; the widest may move to the last row.
fn focus_arrangements(count: usize, area: &Area, minimums: &[Size]) -> Vec<Vec<Rect>> {
    let canvas = area.canvas;
    let gap = area.gap;
    if count <= 1 {
        return vec![vec![canvas]];
    }
    let side: Vec<usize> = (1..count).collect();
    let preferred_columns = if side.len() > 3 { 2 } else { 1 };
    let mut orders = vec![side.clone()];
    // Swift's `max(by:)` keeps the first of equal maxima.
    let widest = side.iter().copied().fold(None::<usize>, |best, i| match best {
        Some(b) if minimums[b].width < minimums[i].width => Some(i),
        Some(b) => Some(b),
        None => Some(i),
    });
    if let Some(widest) = widest
        && Some(&widest) != side.last()
        && minimums[widest].width > 0.0
    {
        let mut reordered: Vec<usize> = side.iter().copied().filter(|&i| i != widest).collect();
        reordered.push(widest);
        orders.push(reordered);
    }
    let mut options: Vec<FocusOption> = vec![];
    for share in HERO_SHARES {
        for columns in 1..=side.len().min(3) {
            for (order_index, order) in orders.iter().enumerate() {
                let side_width = row_minimum_width(order, columns, minimums, gap);
                let widths = distribute(canvas.width, gap, &[minimums[0].width, side_width], &[share, 1.0 - share]);
                let hero = Rect::new(canvas.min_x(), canvas.min_y(), widths[0], canvas.height);
                let column = Rect::new(hero.max_x() + gap, canvas.min_y(), widths[1], canvas.height);
                let order_minimums: Vec<Size> = order.iter().map(|&i| minimums[i]).collect();
                let cells = grid(order.len(), columns, column, gap, &order_minimums);
                let mut rects = vec![Rect::ZERO; count];
                rects[0] = hero;
                for (cell, &window) in order.iter().enumerate() {
                    rects[window] = cells[cell];
                }
                let rank = options.len();
                options.push(FocusOption {
                    rects,
                    hero_width: widths[0],
                    is_preferred: columns == preferred_columns && share == HERO_SHARES[0] && order_index == 0,
                    is_reordered: order_index > 0,
                    rank,
                });
            }
        }
    }
    // The usual layout first; after it, whatever keeps the main window largest.
    options.sort_by(|l, r| {
        use std::cmp::Ordering::*;
        if l.is_preferred != r.is_preferred {
            return if l.is_preferred { Less } else { Greater };
        }
        if (l.hero_width - r.hero_width).abs() > 1.0 {
            return r.hero_width.total_cmp(&l.hero_width);
        }
        if l.is_reordered != r.is_reordered {
            return if !l.is_reordered { Less } else { Greater };
        }
        l.rank.cmp(&r.rank)
    });
    options.into_iter().map(|o| o.rects).collect()
}

/// Focus with the side windows overlapping: the second is frontmost, every title bar in view.
fn stack(count: usize, area: &Area, minimums: &[Size]) -> Vec<Rect> {
    let canvas = area.canvas;
    if count <= 1 {
        return vec![canvas];
    }
    let side = &minimums[1..];
    let side_min = Size::new(
        side.iter().map(|s| s.width).fold(0.0, f64::max),
        side.iter().map(|s| s.height).fold(0.0, f64::max),
    );
    let widths = distribute(canvas.width, area.gap, &[minimums[0].width, side_min.width], &STACK_SHARES);
    let hero = Rect::new(canvas.min_x(), canvas.min_y(), widths[0], canvas.height);
    let behind = side.len() as f64 - 1.0;
    let peek = PEEK.min(((canvas.height - side_min.height) / behind.max(1.0)).floor().max(0.0));
    let height = canvas.height - peek * behind;
    let x = hero.max_x() + area.gap;
    std::iter::once(hero)
        .chain((0..side.len()).map(|i| Rect::new(x, canvas.min_y() + peek * (behind - i as f64), widths[1], height)))
        .collect()
}

fn row_minimum_width(order: &[usize], columns: usize, minimums: &[Size], gap: f64) -> f64 {
    order
        .chunks(columns)
        .map(|row| row.iter().map(|&i| minimums[i].width).sum::<f64>() + gap * (row.len() as f64 - 1.0))
        .fold(0.0, f64::max)
}

fn works(rects: &[Rect], bx: Rect) -> bool {
    overflow(rects, bx) < 1.0 && rects.iter().all(|r| r.width >= USABLE.width - 1.0 && r.height >= USABLE.height - 1.0)
}

fn overflow(rects: &[Rect], bx: Rect) -> f64 {
    rects
        .iter()
        .map(|r| {
            (bx.min_x() - r.min_x()).max(0.0)
                + (r.max_x() - bx.max_x()).max(0.0)
                + (bx.min_y() - r.min_y()).max(0.0)
                + (r.max_y() - bx.max_y()).max(0.0)
        })
        .sum()
}

fn padded(minimums: &[Size], count: usize) -> Vec<Size> {
    if minimums.len() == count { minimums.to_vec() } else { vec![Size::ZERO; count] }
}
