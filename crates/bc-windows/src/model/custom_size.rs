// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/CustomWindowSize.swift` and
// `Tinycast/Features/WindowManagement/Model/CustomWindowSizeStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: a JSON file replaces the
// `UserDefaults` key. "Points" are logical pixels on Linux.

//! A user-defined window command: a name, a width and a height (pixels or percent), a position on
//! the layouts' 3×3 grid, and an offset.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::geom::{trimmed, Rect, Size};
use super::layout::anchor::WindowLayoutAnchor;
use super::layout::geometry::MINIMUM_LENGTH;
use super::layout::record::order;
use super::library::{Library, OnChange};
use super::placement::{self as engine, Placement, Screen};

pub const CUSTOM_SIZE_ENTRY_ID_PREFIX: &str = "window-size:";
pub const CUSTOM_SIZE_SYMBOL: &str = "macwindow.and.cursorarrow";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Points,
    Percent,
}

impl Unit {
    pub const ALL: &'static [Unit] = &[Unit::Points, Unit::Percent];

    /// Wider than any display for pixels, so a real size is never clipped at authoring.
    pub fn range(self) -> (i64, i64) {
        match self {
            Unit::Points => (1, 16_000),
            Unit::Percent => (1, 100),
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Unit::Points => "pt",
            Unit::Percent => "%",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dimension {
    pub value: i64,
    pub unit: Unit,
}

impl Dimension {
    pub fn new(value: i64, unit: Unit) -> Self {
        let (lo, hi) = unit.range();
        Self { value: value.clamp(lo, hi), unit }
    }

    pub fn label(&self) -> String {
        match self.unit {
            Unit::Points => format!("{} pt", self.value),
            Unit::Percent => format!("{}%", self.value),
        }
    }

    /// The length this asks for inside `available`, never zero and never past it.
    pub fn length(&self, available: f64) -> f64 {
        let requested = match self.unit {
            Unit::Points => self.value as f64,
            Unit::Percent => available * self.value as f64 / 100.0,
        };
        available.min(MINIMUM_LENGTH.max(requested))
    }

    pub fn converted(&self, unit: Unit, available: f64) -> Dimension {
        if unit == self.unit || !(available > 0.0) {
            return Dimension::new(self.value, unit);
        }
        let points = if unit == Unit::Percent { self.value as f64 } else { self.value as f64 * available / 100.0 };
        let converted = if unit == Unit::Percent { points / available * 100.0 } else { points };
        Dimension::new(converted.round() as i64, unit)
    }
}

/// Pixels, applied on top of the anchor; +Y is down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Offset {
    pub x: i64,
    pub y: i64,
}

impl Offset {
    pub const RANGE: (i64, i64) = (-4000, 4000);
    pub const ZERO: Offset = Offset { x: 0, y: 0 };

    pub fn new(x: i64, y: i64) -> Self {
        Self { x: x.clamp(Self::RANGE.0, Self::RANGE.1), y: y.clamp(Self::RANGE.0, Self::RANGE.1) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomWindowSize {
    pub id: Uuid,
    pub name: String,
    pub width: Dimension,
    pub height: Dimension,
    pub anchor: WindowLayoutAnchor,
    /// Absent in sizes stored before offsets existed.
    #[serde(default)]
    pub offset: Offset,
}

impl CustomWindowSize {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            width: Dimension::new(60, Unit::Percent),
            height: Dimension::new(60, Unit::Percent),
            anchor: WindowLayoutAnchor::Center,
            offset: Offset::ZERO,
        }
    }

    pub fn entry_id(&self) -> String { format!("{CUSTOM_SIZE_ENTRY_ID_PREFIX}{}", self.id.hyphenated()) }

    pub fn summary(&self) -> String {
        let base = format!("{} × {} · {}", self.width.label(), self.height.label(), self.anchor.title());
        if self.offset == Offset::ZERO {
            base
        } else {
            format!("{base} · Offset {}, {} pt", self.offset.x, self.offset.y)
        }
    }

    pub fn id_from_entry_id(entry_id: &str) -> Option<Uuid> {
        entry_id.strip_prefix(CUSTOM_SIZE_ENTRY_ID_PREFIX).and_then(|s| Uuid::parse_str(s).ok())
    }

    pub fn precedes(a: &Self, b: &Self) -> bool { order(&a.name, a.id, &b.name, b.id).is_lt() }

    /// Trimmed and clamped rather than rejected, so a bad import keeps the record.
    pub fn sanitized(&self) -> Self {
        Self {
            id: self.id,
            name: trimmed(&self.name),
            width: Dimension::new(self.width.value, self.width.unit),
            height: Dimension::new(self.height.value, self.height.unit),
            anchor: self.anchor,
            offset: Offset::new(self.offset.x, self.offset.y),
        }
    }

    /// The frame this size asks for on a display; `None` when the display has no room.
    pub fn frame(&self, visible: Rect, gap: f64) -> Option<Rect> {
        let canvas = engine::canvas(visible, engine::sanitized_gap(gap, visible));
        if !(canvas.width > 0.0 && canvas.height > 0.0) {
            return None;
        }
        let size = Size::new(self.width.length(canvas.width), self.height.length(canvas.height));
        // Offset before the clamp: the nudge is the user's intent, the clamp only a safety net.
        let placed = self.anchor.placement().place(size, canvas).offset_by(self.offset.x as f64, self.offset.y as f64);
        Some(engine::rounded(engine::clamped(placed, canvas)))
    }

    /// Where this size puts a window, on the display the window is already on.
    pub fn placement(&self, window_frame: Rect, screens: &[Screen], gap: f64) -> Option<Placement> {
        let host = engine::screen_containing(window_frame, screens)?;
        let frame = self.frame(host.visible_frame, gap)?;
        Some(Placement { frame, screen_id: host.id, anchor: self.anchor.placement(), resizes: true, tile: None })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomWindowSizeValidationError {
    EmptyName,
    DuplicateName,
    InvalidCharacter,
}

impl std::fmt::Display for CustomWindowSizeValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::EmptyName => "Enter a name for the size.",
            Self::DuplicateName => "A custom size with this name already exists.",
            Self::InvalidCharacter => "Names cannot contain null characters.",
        })
    }
}

impl std::error::Error for CustomWindowSizeValidationError {}

/// The custom-size library. Authored data, so a bad record is cleaned.
pub struct CustomWindowSizeStore {
    library: Library<CustomWindowSize>,
}

impl CustomWindowSizeStore {
    pub fn open(path: PathBuf) -> Self {
        Self { library: Library::open(path, |a, b| order(&a.name, a.id, &b.name, b.id), sanitized_sizes, None) }
    }

    pub fn open_default() -> Self { Self::open(crate::model::store_file::default_paths::custom_sizes()) }

    pub fn sizes(&self) -> &[CustomWindowSize] { &self.library.records }
    pub fn set_on_change(&mut self, callback: OnChange<CustomWindowSize>) { self.library.on_change = Some(callback) }
    pub fn reload(&mut self) { self.library.reload() }

    pub fn size(&self, id: Uuid) -> Option<&CustomWindowSize> { self.sizes().iter().find(|s| s.id == id) }

    pub fn add(&mut self, draft: CustomWindowSize) -> Result<CustomWindowSize, CustomWindowSizeValidationError> {
        let value = self.validated(&draft)?;
        let mut updated = self.sizes().to_vec();
        updated.push(value.clone());
        self.library.commit(updated);
        Ok(value)
    }

    pub fn update(&mut self, draft: CustomWindowSize) -> Result<(), CustomWindowSizeValidationError> {
        let Some(index) = self.sizes().iter().position(|s| s.id == draft.id) else { return Ok(()) };
        let value = self.validated(&draft)?;
        let mut updated = self.sizes().to_vec();
        updated[index] = value;
        self.library.commit(updated);
        Ok(())
    }

    pub fn remove(&mut self, id: Uuid) -> Option<CustomWindowSize> {
        let index = self.sizes().iter().position(|s| s.id == id)?;
        let mut updated = self.sizes().to_vec();
        let removed = updated.remove(index);
        self.library.commit(updated);
        Some(removed)
    }

    /// Replaces the whole library on backup import, cleaning rather than rejecting.
    pub fn replace(&mut self, incoming: Vec<CustomWindowSize>) -> usize { self.library.replace(incoming) }

    fn validated(&self, draft: &CustomWindowSize) -> Result<CustomWindowSize, CustomWindowSizeValidationError> {
        let value = draft.sanitized();
        if value.name.is_empty() {
            return Err(CustomWindowSizeValidationError::EmptyName);
        }
        if value.name.contains('\0') {
            return Err(CustomWindowSizeValidationError::InvalidCharacter);
        }
        let folded = value.name.to_lowercase();
        if self.sizes().iter().any(|s| s.id != value.id && s.name.to_lowercase() == folded) {
            return Err(CustomWindowSizeValidationError::DuplicateName);
        }
        Ok(value)
    }
}

fn sanitized_sizes(values: Vec<CustomWindowSize>) -> Vec<CustomWindowSize> {
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut result = vec![];
    for value in values {
        let cleaned = value.sanitized();
        if cleaned.name.is_empty() || cleaned.name.contains('\0') {
            continue;
        }
        if !ids.insert(cleaned.id) || !names.insert(cleaned.name.to_lowercase()) {
            continue;
        }
        result.push(cleaned);
    }
    result.sort_by(|a, b| order(&a.name, a.id, &b.name, b.id));
    result
}
