// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowLayoutAnchor.swift` and
// `Tinycast/Features/WindowManagement/Model/WindowLayoutDisplay.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use serde::{Deserialize, Deserializer, Serialize};

use crate::model::placement::{Anchor, Axis};

/// The 3×3 position grid. Raw values are spelled out so renaming a case can't rename a stored one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WindowLayoutAnchor {
    #[serde(rename = "top-left")]
    TopLeft,
    #[serde(rename = "top")]
    Top,
    #[serde(rename = "top-right")]
    TopRight,
    #[serde(rename = "left")]
    Left,
    #[default]
    #[serde(rename = "center")]
    Center,
    #[serde(rename = "right")]
    Right,
    #[serde(rename = "bottom-left")]
    BottomLeft,
    #[serde(rename = "bottom")]
    Bottom,
    #[serde(rename = "bottom-right")]
    BottomRight,
}

impl WindowLayoutAnchor {
    pub const ALL: &'static [WindowLayoutAnchor] = &[
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Center,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
    ];

    pub fn raw(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::Top => "top",
            Self::TopRight => "top-right",
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::BottomLeft => "bottom-left",
            Self::Bottom => "bottom",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> { Self::ALL.iter().copied().find(|a| a.raw() == raw) }

    pub fn title(self) -> &'static str {
        match self {
            Self::TopLeft => "Top Left",
            Self::Top => "Top",
            Self::TopRight => "Top Right",
            Self::Left => "Left",
            Self::Center => "Center",
            Self::Right => "Right",
            Self::BottomLeft => "Bottom Left",
            Self::Bottom => "Bottom",
            Self::BottomRight => "Bottom Right",
        }
    }

    /// `Anchor::place` stays the only anchor arithmetic; this is just the spelling.
    pub fn placement(self) -> Anchor {
        let horizontal = match self {
            Self::TopLeft | Self::Left | Self::BottomLeft => Axis::Min,
            Self::Top | Self::Center | Self::Bottom => Axis::Center,
            Self::TopRight | Self::Right | Self::BottomRight => Axis::Max,
        };
        // `Min` is the top, since +Y points down.
        let vertical = match self {
            Self::TopLeft | Self::Top | Self::TopRight => Axis::Min,
            Self::Left | Self::Center | Self::Right => Axis::Center,
            Self::BottomLeft | Self::Bottom | Self::BottomRight => Axis::Max,
        };
        Anchor::new(horizontal, vertical)
    }

    /// The one place an axis pair maps back to a case, so the grid and `describe` agree.
    pub fn named(horizontal: Axis, vertical: Axis) -> Self {
        match (horizontal, vertical) {
            (Axis::Min, Axis::Min) => Self::TopLeft,
            (Axis::Center, Axis::Min) => Self::Top,
            (Axis::Max, Axis::Min) => Self::TopRight,
            (Axis::Min, Axis::Center) => Self::Left,
            (Axis::Center, Axis::Center) => Self::Center,
            (Axis::Max, Axis::Center) => Self::Right,
            (Axis::Min, Axis::Max) => Self::BottomLeft,
            (Axis::Center, Axis::Max) => Self::Bottom,
            (Axis::Max, Axis::Max) => Self::BottomRight,
        }
    }
}

/// Which screen an entry targets, identified so it survives a reboot and a reconnect. On
/// Hyprland the identity is the monitor's make/model/serial (its description), falling back to
/// the connector name for panels that report none.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct WindowLayoutDisplay {
    pub uuid: String,
    /// The monitor's name at authoring time, so an absent display can still name itself.
    pub name: String,
}

impl WindowLayoutDisplay {
    pub fn new(uuid: impl Into<String>, name: impl Into<String>) -> Self { Self { uuid: uuid.into(), name: name.into() } }
}

impl<'de> Deserialize<'de> for WindowLayoutDisplay {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            uuid: String,
            name: Option<String>,
        }
        let raw = Raw::deserialize(d)?;
        Ok(Self { uuid: raw.uuid, name: raw.name.unwrap_or_else(|| "Display".into()) })
    }
}
