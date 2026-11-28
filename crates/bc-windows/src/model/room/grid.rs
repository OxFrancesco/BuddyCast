// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/RoomGrid.swift`
// (Copyright (C) 2026 Abue Ammar), itself adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28.

//! A room's own arrangement as proportions of a 12 × 12 grid, drawn with the layouts' even gaps.

use serde::{Deserialize, Serialize};

use super::engine::{distribute, Area};
use crate::model::geom::{Rect, Size};
use crate::model::placement as engine;

pub const UNITS: i64 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cell {
    pub column: i64,
    pub columns: i64,
    pub row: i64,
    pub rows: i64,
}

impl Cell {
    pub const fn new(column: i64, columns: i64, row: i64, rows: i64) -> Self { Self { column, columns, row, rows } }
}

/// `None` when windows overlap or one is too small to place: a cascade is not a grid.
pub fn cells(frames: &[Rect], visible: Rect, gap: f64) -> Option<Vec<Cell>> {
    if visible.is_null() || visible.is_infinite() {
        return None;
    }
    let bx = Area::new(visible, gap).canvas;
    if !(bx.width.is_finite() && bx.height.is_finite() && bx.width > 0.0 && bx.height > 0.0) {
        return None;
    }
    let snap = |value: f64, origin: f64, length: f64| -> i64 {
        ((value - origin) / length * UNITS as f64).round().clamp(0.0, UNITS as f64) as i64
    };
    let mut result = vec![];
    for frame in frames {
        if frame.is_null()
            || frame.is_infinite()
            || ![frame.min_x(), frame.max_x(), frame.min_y(), frame.max_y()].iter().all(|v| v.is_finite())
        {
            return None;
        }
        let column = snap(frame.min_x(), bx.min_x(), bx.width);
        let end = snap(frame.max_x(), bx.min_x(), bx.width);
        let row = snap(frame.min_y(), bx.min_y(), bx.height);
        let bottom = snap(frame.max_y(), bx.min_y(), bx.height);
        if !(end > column && bottom > row) {
            return None;
        }
        result.push(Cell::new(column, end - column, row, bottom - row));
    }
    for i in 0..result.len() {
        for j in i + 1..result.len() {
            if overlaps(result[i], result[j]) {
                return None;
            }
        }
    }
    Some(filling_holes(&result))
}

/// Grows each window into empty grid space beside it, so no hole survives loose dragging.
pub fn filling_holes(cells: &[Cell]) -> Vec<Cell> {
    if !is_valid(cells) {
        return cells.to_vec();
    }
    let mut cells = cells.to_vec();
    let is_free = |cells: &[Cell], column: i64, row: i64, except: usize| -> bool {
        if !(0..UNITS).contains(&column) || !(0..UNITS).contains(&row) {
            return false;
        }
        !cells.iter().enumerate().any(|(other, c)| {
            other != except
                && column >= c.column
                && column < c.column + c.columns
                && row >= c.row
                && row < c.row + c.rows
        })
    };
    let mut grew = true;
    while grew {
        grew = false;
        for index in 0..cells.len() {
            let cell = cells[index];
            let rows = cell.row..cell.row + cell.rows;
            if rows.clone().all(|r| is_free(&cells, cell.column - 1, r, index)) {
                cells[index].column -= 1;
                cells[index].columns += 1;
                grew = true;
            }
            if rows.clone().all(|r| is_free(&cells, cell.column + cell.columns, r, index)) {
                cells[index].columns += 1;
                grew = true;
            }
            // The columns just grown count too, or a corner could be taken twice.
            let columns = cells[index].column..cells[index].column + cells[index].columns;
            if columns.clone().all(|c| is_free(&cells, c, cell.row - 1, index)) {
                cells[index].row -= 1;
                cells[index].rows += 1;
                grew = true;
            }
            if columns.clone().all(|c| is_free(&cells, c, cell.row + cell.rows, index)) {
                cells[index].rows += 1;
                grew = true;
            }
        }
    }
    cells
}

/// `None` for cells that are not a grid. A window that will not shrink widens its columns.
pub fn frames(cells: &[Cell], visible: Rect, gap: f64, minimums: &[Size]) -> Option<Vec<Rect>> {
    if !is_valid(cells) {
        return None;
    }
    let area = Area::new(visible, gap);
    let bx = area.canvas;
    let gap = area.gap;
    let minimums = if minimums.len() == cells.len() { minimums.to_vec() } else { vec![Size::ZERO; cells.len()] };
    let cells = filling_holes(cells);
    let mut column_minimums = vec![0.0f64; UNITS as usize];
    let mut row_minimums = column_minimums.clone();
    for (cell, minimum) in cells.iter().zip(&minimums) {
        let per_column = (minimum.width - gap * (cell.columns - 1) as f64) / cell.columns as f64;
        for c in cell.column..cell.column + cell.columns {
            column_minimums[c as usize] = column_minimums[c as usize].max(per_column);
        }
        let per_row = (minimum.height - gap * (cell.rows - 1) as f64) / cell.rows as f64;
        for r in cell.row..cell.row + cell.rows {
            row_minimums[r as usize] = row_minimums[r as usize].max(per_row);
        }
    }
    let even = vec![1.0; UNITS as usize];
    let widths = distribute(bx.width, gap, &column_minimums, &even);
    let heights = distribute(bx.height, gap, &row_minimums, &even);
    let edge = |sizes: &[f64], start: f64, index: i64| -> f64 {
        start + sizes[..index as usize].iter().sum::<f64>() + gap * index as f64
    };
    Some(
        cells
            .iter()
            .map(|cell| {
                let left = edge(&widths, bx.min_x(), cell.column);
                let right = edge(&widths, bx.min_x(), cell.column + cell.columns) - gap;
                let top = edge(&heights, bx.min_y(), cell.row);
                let bottom = edge(&heights, bx.min_y(), cell.row + cell.rows) - gap;
                engine::rounded(Rect::new(left, top, right - left, bottom - top))
            })
            .collect(),
    )
}

/// Inside the grid and non-empty, checked without overflow for any stored value.
pub fn is_valid(cells: &[Cell]) -> bool {
    cells.iter().all(|c| {
        (0..UNITS).contains(&c.column)
            && (0..UNITS).contains(&c.row)
            && c.columns > 0
            && c.columns <= UNITS - c.column
            && c.rows > 0
            && c.rows <= UNITS - c.row
    })
}

fn overlaps(a: Cell, b: Cell) -> bool {
    a.column < b.column + b.columns && b.column < a.column + a.columns && a.row < b.row + b.rows && b.row < a.row + a.rows
}
