// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowLayout.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: `bundleID` names a
// window class (Hyprland's `class`) instead of a macOS bundle id; the stored key is unchanged.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::anchor::{WindowLayoutAnchor, WindowLayoutDisplay};
use crate::model::geom::{name_order, trimmed, Point};

/// A stored fraction is only ever a fraction; `WindowLayoutGeometry` owns the 1 px floor.
pub const FRACTION_RANGE: (f64, f64) = (0.0, 1.0);
/// Wider than any display, so a real nudge is never clipped and an absurd stored one is.
pub const OFFSET_LIMIT: f64 = 10_000.0;

fn one() -> f64 { 1.0 }
fn yes() -> bool { true }

/// One app on one display, sized as a fraction of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowLayoutEntry {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    /// The app's window class.
    #[serde(rename = "bundleID")]
    pub bundle_id: String,
    /// A file, folder, URL or deeplink to open the app with; `None` is a plain launch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<String>,
    pub display: WindowLayoutDisplay,
    #[serde(rename = "widthFraction", default = "one")]
    pub width_fraction: f64,
    #[serde(rename = "heightFraction", default = "one")]
    pub height_fraction: f64,
    #[serde(default)]
    pub anchor: WindowLayoutAnchor,
    /// Pixels, applied on top of the anchor.
    #[serde(default)]
    pub offset: Point,
}

impl WindowLayoutEntry {
    pub fn new(bundle_id: impl Into<String>, display: WindowLayoutDisplay) -> Self {
        Self {
            id: Uuid::new_v4(),
            bundle_id: bundle_id.into(),
            argument: None,
            display,
            width_fraction: 1.0,
            height_fraction: 1.0,
            anchor: WindowLayoutAnchor::Center,
            offset: Point::ZERO,
        }
    }

    /// The same entry under a fresh identity, for a duplicated layout.
    pub fn copy(&self) -> Self { Self { id: Uuid::new_v4(), ..self.clone() } }

    /// Clamped rather than rejected: a bad import loses a nudge, never the whole layout.
    pub fn sanitized(entries: &[WindowLayoutEntry]) -> Vec<WindowLayoutEntry> {
        entries
            .iter()
            .filter_map(|entry| {
                let mut cleaned = entry.clone();
                cleaned.bundle_id = trimmed(&entry.bundle_id);
                cleaned.argument = entry.argument.as_deref().and_then(cleaned_field);
                cleaned.display.uuid = trimmed(&entry.display.uuid);
                cleaned.width_fraction = clamp_fraction(entry.width_fraction);
                cleaned.height_fraction = clamp_fraction(entry.height_fraction);
                cleaned.offset = Point::new(clamp_offset(entry.offset.x), clamp_offset(entry.offset.y));
                (!cleaned.bundle_id.is_empty() && !cleaned.display.uuid.is_empty()).then_some(cleaned)
            })
            .collect()
    }
}

fn clamp_fraction(value: f64) -> f64 {
    if !value.is_finite() {
        return 1.0;
    }
    value.clamp(FRACTION_RANGE.0, FRACTION_RANGE.1)
}

fn clamp_offset(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(-OFFSET_LIMIT, OFFSET_LIMIT)
}

/// Trimmed, and `None` when that leaves nothing: an empty optional field means unset.
pub(crate) fn cleaned_field(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty() && !t.contains('\0')).then(|| t.to_string())
}

pub const LAYOUT_ENTRY_ID_PREFIX: &str = "window-layout:";
/// One glyph for every layout.
pub const LAYOUT_SYMBOL: &str = "rectangle.3.group";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowLayout {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub name: String,
    #[serde(rename = "iconSymbol", default, skip_serializing_if = "Option::is_none")]
    pub icon_symbol: Option<String>,
    /// Opts the layout into the global gap, the way the tiling commands use it.
    #[serde(rename = "usesPreferredGap", default = "yes")]
    pub uses_preferred_gap: bool,
    #[serde(default)]
    pub entries: Vec<WindowLayoutEntry>,
    /// The one entry whose window ends a run frontmost.
    #[serde(rename = "frontmostEntryID", default, skip_serializing_if = "Option::is_none")]
    pub frontmost_entry_id: Option<Uuid>,
}

impl WindowLayout {
    pub fn new(name: impl Into<String>, entries: Vec<WindowLayoutEntry>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            icon_symbol: None,
            uses_preferred_gap: true,
            entries,
            frontmost_entry_id: None,
        }
    }

    pub fn symbol(&self) -> &str { self.icon_symbol.as_deref().unwrap_or(LAYOUT_SYMBOL) }

    pub fn summary(&self) -> String {
        let mut displays: Vec<&str> = self.entries.iter().map(|e| e.display.uuid.as_str()).collect();
        displays.sort();
        displays.dedup();
        let windows = plural(self.entries.len(), "window", "windows");
        if displays.len() > 1 { format!("{windows} · {} displays", displays.len()) } else { windows }
    }

    pub fn entry_id(&self) -> String { format!("{LAYOUT_ENTRY_ID_PREFIX}{}", self.id.hyphenated()) }

    pub fn sanitize_entries(&mut self) {
        self.entries = WindowLayoutEntry::sanitized(&self.entries);
        if !self.entries.iter().any(|e| Some(e.id) == self.frontmost_entry_id) {
            self.frontmost_entry_id = None;
        }
    }

    pub fn id_from_entry_id(entry_id: &str) -> Option<Uuid> {
        entry_id.strip_prefix(LAYOUT_ENTRY_ID_PREFIX).and_then(|s| Uuid::parse_str(s).ok())
    }

    /// The one display order: case-insensitive name, then id.
    pub fn precedes(a: &Self, b: &Self) -> bool { order(&a.name, a.id, &b.name, b.id).is_lt() }
}

pub(crate) fn order(a: &str, a_id: Uuid, b: &str, b_id: Uuid) -> std::cmp::Ordering {
    name_order(a, b).then_with(|| a_id.hyphenated().to_string().cmp(&b_id.hyphenated().to_string()))
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowLayoutValidationError {
    EmptyName,
    DuplicateName,
    NoEntries,
    InvalidCharacter,
}

impl std::fmt::Display for WindowLayoutValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::EmptyName => "Enter a name for the layout.",
            Self::DuplicateName => "A window layout with this name already exists.",
            Self::NoEntries => "Add at least one app to the layout.",
            Self::InvalidCharacter => "Names cannot contain null characters.",
        })
    }
}

impl std::error::Error for WindowLayoutValidationError {}
