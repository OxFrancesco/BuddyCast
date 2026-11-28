// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/Room.swift`,
// `Tinycast/Features/WindowManagement/Model/RoomWindow.swift` and
// `Tinycast/Features/WindowManagement/Model/RoomLayoutKind.swift`
// (Copyright (C) 2026 Abue Ammar), themselves adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28:
// `windowID` is the Hyprland window address, `lastEnteredAt` is Unix seconds.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use super::grid::Cell;
use crate::model::geom::Rect;
use crate::model::layout::record::{order, plural};
use crate::model::placement as engine;

/// How a room arranges its windows on the display it lands on. `ALL` is Tab's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoomLayoutKind {
    /// Focus, Columns or Grid, whichever gives every window a comfortable size; Stack otherwise.
    #[default]
    Auto,
    Focus,
    Stack,
    Columns,
    Grid,
    Custom,
    Saved,
}

impl RoomLayoutKind {
    pub const ALL: &'static [RoomLayoutKind] =
        &[Self::Auto, Self::Focus, Self::Stack, Self::Columns, Self::Grid, Self::Custom, Self::Saved];

    pub fn raw(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Focus => "focus",
            Self::Stack => "stack",
            Self::Columns => "columns",
            Self::Grid => "grid",
            Self::Custom => "custom",
            Self::Saved => "saved",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> { Self::ALL.iter().copied().find(|k| k.raw() == raw) }

    pub fn title(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Focus => "Focus",
            Self::Stack => "Stack",
            Self::Columns => "Columns",
            Self::Grid => "Grid",
            Self::Custom => "Custom",
            Self::Saved => "As Arranged",
        }
    }
}

fn unit_rect() -> Rect { Rect::new(0.0, 0.0, 1.0, 1.0) }

/// One window a room holds, and what finds it again.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RoomWindow {
    /// The app's window class.
    #[serde(rename = "bundleID")]
    pub bundle_id: String,
    #[serde(rename = "appName")]
    pub app_name: String,
    /// What finds the window again once its address is gone, after its app relaunches.
    pub title: String,
    /// The compositor's address for it; it lasts only while the window stays open.
    #[serde(rename = "windowID", skip_serializing_if = "Option::is_none")]
    pub window_id: Option<u64>,
    /// Where it sits under `Saved`, as a fraction of the display's visible frame.
    #[serde(rename = "unitFrame")]
    pub unit_frame: Rect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<Cell>,
}

impl<'de> Deserialize<'de> for RoomWindow {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(rename = "bundleID")]
            bundle_id: String,
            #[serde(rename = "appName")]
            app_name: Option<String>,
            title: Option<String>,
            #[serde(rename = "windowID")]
            window_id: Option<u64>,
            #[serde(rename = "unitFrame")]
            unit_frame: Option<Rect>,
            cell: Option<Cell>,
        }
        let raw = Raw::deserialize(d)?;
        Ok(Self {
            app_name: raw.app_name.unwrap_or_else(|| raw.bundle_id.clone()),
            bundle_id: raw.bundle_id,
            title: raw.title.unwrap_or_default(),
            window_id: raw.window_id,
            unit_frame: raw.unit_frame.unwrap_or_else(unit_rect),
            cell: raw.cell,
        })
    }
}

impl RoomWindow {
    pub fn new(bundle_id: impl Into<String>, app_name: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            bundle_id: bundle_id.into(),
            app_name: app_name.into(),
            title: title.into(),
            window_id: None,
            unit_frame: unit_rect(),
            cell: None,
        }
    }

    /// Four decimal places, so a stored fraction reads cleanly and resolves to the same pixel.
    pub fn unit_frame_of(frame: Rect, visible: Rect) -> Rect {
        if !(visible.width > 0.0 && visible.height > 0.0) {
            return unit_rect();
        }
        let f = |v: f64| (v * 10_000.0).round() / 10_000.0;
        Rect::new(
            f((frame.min_x() - visible.min_x()) / visible.width),
            f((frame.min_y() - visible.min_y()) / visible.height),
            f(frame.w() / visible.width),
            f(frame.h() / visible.height),
        )
    }

    pub fn frame(&self, visible: Rect) -> Rect {
        engine::rounded(Rect::new(
            visible.min_x() + self.unit_frame.min_x() * visible.width,
            visible.min_y() + self.unit_frame.min_y() * visible.height,
            self.unit_frame.w() * visible.width,
            self.unit_frame.h() * visible.height,
        ))
    }
}

pub const ROOM_ENTRY_ID_PREFIX: &str = "window-room:";
pub const ROOM_SYMBOL: &str = "door.left.hand.open";

/// A project you walk into: its windows, in order, and how they lay out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Room {
    pub id: Uuid,
    pub name: String,
    /// The first is the main window: it takes the largest spot and ends frontmost.
    pub windows: Vec<RoomWindow>,
    pub layout: RoomLayoutKind,
    /// A layout chosen on one display, keyed by its lowercased id; `layout` covers the rest.
    #[serde(rename = "layoutsByDisplay")]
    pub layouts_by_display: BTreeMap<String, RoomLayoutKind>,
    #[serde(rename = "lastEnteredAt", skip_serializing_if = "Option::is_none")]
    pub last_entered_at: Option<f64>,
}

impl<'de> Deserialize<'de> for Room {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            id: Option<Uuid>,
            name: String,
            windows: Option<Vec<RoomWindow>>,
            layout: Option<serde_json::Value>,
            #[serde(rename = "layoutsByDisplay")]
            layouts_by_display: Option<serde_json::Value>,
            #[serde(rename = "lastEnteredAt")]
            last_entered_at: Option<f64>,
        }
        let raw = Raw::deserialize(d)?;
        // A layout this build does not know resets to Auto rather than losing the room.
        let layout = raw.layout.as_ref().and_then(|v| v.as_str()).and_then(RoomLayoutKind::from_raw).unwrap_or_default();
        let layouts_by_display = raw
            .layouts_by_display
            .as_ref()
            .and_then(|v| v.as_object())
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().and_then(RoomLayoutKind::from_raw).map(|kind| (k.clone(), kind)))
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            id: raw.id.unwrap_or_else(Uuid::new_v4),
            name: raw.name,
            windows: raw.windows.unwrap_or_default(),
            layout,
            layouts_by_display,
            last_entered_at: raw.last_entered_at,
        })
    }
}

impl Room {
    pub fn new(name: impl Into<String>, windows: Vec<RoomWindow>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            windows,
            layout: RoomLayoutKind::Auto,
            layouts_by_display: BTreeMap::new(),
            last_entered_at: None,
        }
    }

    pub fn layout_on_display(&self, uuid: Option<&str>) -> RoomLayoutKind {
        uuid.and_then(|u| self.layouts_by_display.get(&u.to_lowercase()).copied()).unwrap_or(self.layout)
    }

    /// This room as written elsewhere, keeping what entering `learned` taught this machine.
    pub fn keeping_runtime(&self, learned: &Room) -> Room {
        let mut room = self.clone();
        room.last_entered_at = learned.last_entered_at;
        // A window's address goes back only to a window of the same app, so an edit can't mismatch.
        for (window, known) in room.windows.iter_mut().zip(&learned.windows) {
            if known.bundle_id == window.bundle_id {
                window.window_id = known.window_id;
            }
        }
        room
    }

    pub fn summary(&self) -> String { plural(self.windows.len(), "window", "windows") }

    pub fn entry_id(&self) -> String { format!("{ROOM_ENTRY_ID_PREFIX}{}", self.id.hyphenated()) }

    pub fn id_from_entry_id(entry_id: &str) -> Option<Uuid> {
        entry_id.strip_prefix(ROOM_ENTRY_ID_PREFIX).and_then(|s| Uuid::parse_str(s).ok())
    }

    pub fn precedes(a: &Self, b: &Self) -> bool { order(&a.name, a.id, &b.name, b.id).is_lt() }

    /// Most recently entered first, so the room you just left is one row away.
    pub fn entered_more_recently(a: &Self, b: &Self) -> std::cmp::Ordering {
        let left = a.last_entered_at.unwrap_or(f64::NEG_INFINITY);
        let right = b.last_entered_at.unwrap_or(f64::NEG_INFINITY);
        if left != right { right.total_cmp(&left) } else { order(&a.name, a.id, &b.name, b.id) }
    }

    /// The room to go back to: the one entered last, other than `current`.
    pub fn previous<'a>(current: Option<Uuid>, rooms: &'a [Room]) -> Option<&'a Room> {
        let mut candidates: Vec<&Room> =
            rooms.iter().filter(|r| Some(r.id) != current && r.last_entered_at.is_some()).collect();
        candidates.sort_by(|a, b| Room::entered_more_recently(a, b));
        candidates.first().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomValidationError {
    EmptyName,
    DuplicateName,
    NoWindows,
    InvalidCharacter,
}

impl std::fmt::Display for RoomValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::EmptyName => "Enter a name for the room.",
            Self::DuplicateName => "A room with this name already exists.",
            Self::NoWindows => "Choose at least one window for the room.",
            Self::InvalidCharacter => "Names cannot contain null characters.",
        })
    }
}

impl std::error::Error for RoomValidationError {}
