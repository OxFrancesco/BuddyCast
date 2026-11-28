// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows for headless renders (`--scene sample`), so the palette can be checked without a
//! session's real apps.

use super::{Palette, Row, RowIcon, Section};
use crate::icons;
use crate::theme::IconTint;

fn app(id: &str, title: &str, icon: &str) -> Row {
    Row {
        id: id.into(),
        title: title.into(),
        subtitle: None,
        kind_label: "Application".into(),
        icon: RowIcon::Themed(vec![icon.into()]),
        alias: None,
        primary_action: "Open Application".into(),
    }
}

fn command(id: &str, title: &str, glyph: &'static rune::Icon, tint: IconTint, kind: &str) -> Row {
    Row {
        id: id.into(),
        title: title.into(),
        subtitle: None,
        kind_label: kind.into(),
        icon: RowIcon::Tile { glyph, tint },
        alias: None,
        primary_action: "Run Command".into(),
    }
}

pub fn fill(s: &mut Palette) {
    s.sections = vec![
        Section {
            title: "Suggestions".into(),
            rows: vec![
                app("firefox", "Firefox", "firefox"),
                Row { alias: Some("t".into()), ..app("kitty", "Kitty", "kitty") },
                command("clipboard", "Clipboard History", &icons::CLIPBOARD, IconTint::Blue, "Command"),
            ],
        },
        Section {
            title: "Commands".into(),
            rows: vec![
                command("emoji", "Emoji & Symbols", &icons::SMILE, IconTint::Yellow, "Command"),
                command("files", "Search Files", &icons::FILE_SEARCH, IconTint::Gray, "Command"),
                command("quicklinks", "Search Quicklinks", &icons::LINK, IconTint::Red, "Command"),
                command("calc", "Calculator History", &icons::CALCULATOR, IconTint::Orange, "Command"),
            ],
        },
        Section {
            title: "System Actions".into(),
            rows: vec![
                command("lock", "Lock Screen", &icons::LOCK, IconTint::Graphite, "System Action"),
                command("sleep", "Sleep", &icons::MOON, IconTint::Indigo, "System Action"),
                command("restart", "Restart", &icons::ROTATE_CCW, IconTint::Orange, "System Action"),
            ],
        },
    ];
    s.selection = 0;
}
