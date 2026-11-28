// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/UI/LauncherList.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! What one palette row shows. Features build these; the palette draws them.

use crate::theme::IconTint;

#[derive(Clone, Debug)]
pub enum RowIcon {
    /// A freedesktop icon name, or an absolute path to an image, tried in order.
    Themed(Vec<String>),
    /// A built-in glyph on a tinted tile, as Tinycast's `IconTile`.
    Tile { glyph: &'static rune::Icon, tint: IconTint },
    None,
}

#[derive(Clone, Debug)]
pub struct Row {
    /// Stable across queries, so selection and learned ranking can key on it.
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    /// The trailing kind label: "Application", "Command", "System Action".
    pub kind_label: String,
    pub icon: RowIcon,
    pub alias: Option<String>,
    /// The bottom bar's primary action label for this row: "Open Application", "Run Command".
    pub primary_action: String,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}
