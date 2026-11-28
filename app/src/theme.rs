// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/DesignSystem/Theme.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// SwiftUI colours become Rune colours, and macOS text styles become fixed sizes.

//! The single source of design tokens. Every dark value is Tinycast's shipped literal.
//! Alphas are sRGB-authored, so every surface runs with `srgb_blend(true)`.

#![allow(dead_code)]

use rune::{Color, TextStyle};

pub mod spacing {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 10.0;
    pub const XL: f32 = 12.0;
    pub const DIALOG_INSET: f32 = 18.0;
    pub const XXL: f32 = 20.0;
    pub const XXXL: f32 = 28.0;
    pub const SECTION_HEADER_BOTTOM: f32 = 4.0;
    pub const SECTION_SPACING: f32 = 12.0;
    pub const EMOJI_SECTION_SPACING: f32 = 14.0;
}

pub mod radius {
    pub const PANEL: f32 = 26.0;
    pub const ROW: f32 = 10.0;
    pub const FORM_FIELD: f32 = 10.0;
    pub const EMOJI_CELL: f32 = 12.0;
    pub const MENU: f32 = 6.0;
    pub const MENU_ROW: f32 = 10.0;
    pub const BAR_CONTROL: f32 = 8.0;
    pub const MENU_PANEL: f32 = 16.0;
    pub const DIALOG: f32 = 20.0;
    pub const THUMBNAIL: f32 = 6.0;
    pub const CARD: f32 = 10.0;
    pub const CODE_BLOCK: f32 = 14.0;
    pub const KEY_CAP: f32 = 6.0;
    pub const TOOLTIP: f32 = 8.0;
}

pub mod size {
    pub const PANEL_WIDTH: f32 = 750.0;
    pub const PANEL_HEIGHT: f32 = 475.0;
    /// Fraction of the visible height above the palette's top edge; it grows downward.
    pub const PALETTE_TOP_MARGIN_FRACTION: f32 = 0.18;
    pub const HEADER_HEIGHT: f32 = 36.0;
    pub const HEADER_ICON_SLOT: f32 = 22.0;
    pub const HEADER_PADDING: f32 = 10.0;
    pub const COMPACT_HEIGHT: f32 = HEADER_HEIGHT + HEADER_PADDING * 2.0;
    pub const BOTTOM_BAR_HEIGHT: f32 = 52.0;
    pub const BAR_BUTTON_HEIGHT: f32 = 28.0;
    pub const ROW_ICON: f32 = 24.0;
    pub const RESULT_ROW_ICON: f32 = 26.0;
    pub const KEY_CAP: f32 = 18.0;
    pub const MENU_BUTTON: f32 = 36.0;
    pub const HAIRLINE: f32 = 1.0;
    pub const CLIPBOARD_LIST_WIDTH: f32 = 290.0;
    pub const MENU_WIDTH: f32 = 276.0;
    pub const ACTION_MENU_WIDTH: f32 = 320.0;
    pub const MENU_ICON: f32 = 20.0;
    pub const MENU_ROW_HEIGHT: f32 = MENU_ICON + super::spacing::MD * 2.0;
    pub const EMOJI_GRID_INSET: f32 = 16.0;
    pub const EMOJI_CELL: f32 = 56.0;
    pub const DIALOG_WIDTH: f32 = 420.0;
    pub const DIALOG_COMPACT_WIDTH: f32 = 290.0;
    pub const HUD_WIDTH: f32 = 200.0;
    pub const HUD_HEIGHT: f32 = 100.0;
    pub const HUD_MAX_WIDTH: f32 = 420.0;
    pub const HUD_EDGE_OFFSET: f32 = 48.0;
    /// A list row: the icon plus `md` insets above and below.
    pub const ROW_HEIGHT: f32 = RESULT_ROW_ICON + super::spacing::MD * 2.0;
}

pub mod duration {
    pub const MESSAGE_HUD: f32 = 2.4;
    pub const VOLUME_HUD: f32 = 1.6;
    pub const ENTER: f32 = 0.18;
    pub const EXIT: f32 = 0.12;
    pub const HOVER: f32 = 0.12;
    pub const TOOLTIP_DELAY: f32 = 0.4;
    pub const COPY_FEEDBACK: f32 = 1.2;
}

/// macOS text styles at their default sizes, which is what Tinycast's views ask for.
pub mod typography {
    use super::TextStyle;
    pub const SEARCH_FIELD: TextStyle = TextStyle::new(20.0, 400.0);
    pub const HEADER_ICON_SIZE: f32 = 18.0;
    /// `.body`
    pub const ROW_TITLE: TextStyle = TextStyle::new(13.0, 400.0);
    /// `.callout`
    pub const ROW_TRAILING: TextStyle = TextStyle::new(12.0, 400.0);
    /// `.subheadline.medium`
    pub const SECTION_HEADER: TextStyle = TextStyle::new(11.0, 500.0);
    /// `.headline`
    pub const PANEL_TITLE: TextStyle = TextStyle::new(13.0, 700.0);
    /// `.title`
    pub const CALC_RESULT: TextStyle = TextStyle::new(22.0, 400.0);
    /// `.caption`
    pub const KEY_CAP: TextStyle = TextStyle::new(10.0, 400.0);
    /// `.callout.medium`
    pub const BAR: TextStyle = TextStyle::new(12.0, 500.0);
    pub const MENU_ROW: TextStyle = TextStyle::new(13.0, 400.0);
    pub const MENU_SHORTCUT: TextStyle = TextStyle::new(12.0, 400.0);
    pub const CODE: TextStyle = TextStyle::new(12.0, 400.0).mono();
}

/// One alpha ramp: white ink over the dark surface, black ink over the light one.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub dark: bool,
}

const fn ink(dark: bool, d: f32, l: f32) -> Color {
    if dark { Color { r: 1.0, g: 1.0, b: 1.0, a: d } } else { Color { r: 0.0, g: 0.0, b: 0.0, a: l } }
}

const fn rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

impl Colors {
    pub const fn new(dark: bool) -> Self { Self { dark } }

    pub const fn panel_scrim(self) -> Color {
        if self.dark { Color { r: 0.0, g: 0.0, b: 0.0, a: 0.40 } } else { Color { r: 1.0, g: 1.0, b: 1.0, a: 0.55 } }
    }
    pub const fn dialog_dimming(self) -> Color { Color { r: 0.0, g: 0.0, b: 0.0, a: 0.34 } }
    pub const fn selection(self) -> Color { ink(self.dark, 0.10, 0.09) }
    pub const fn row_hover(self) -> Color { ink(self.dark, 0.05, 0.045) }
    pub const fn emoji_cell(self) -> Color { ink(self.dark, 0.045, 0.04) }
    pub const fn menu_hover(self) -> Color { ink(self.dark, 0.10, 0.09) }
    pub const fn separator(self) -> Color { ink(self.dark, 0.10, 0.12) }
    pub const fn control_surface(self) -> Color { ink(self.dark, 0.10, 0.08) }
    pub const fn control_hover(self) -> Color { ink(self.dark, 0.16, 0.14) }
    pub const fn control_pressed(self) -> Color { ink(self.dark, 0.24, 0.20) }
    pub const fn border(self) -> Color { ink(self.dark, 0.20, 0.18) }
    pub const fn text_primary(self) -> Color { ink(self.dark, 1.0, 1.0) }
    pub const fn text_secondary(self) -> Color { ink(self.dark, 0.60, 0.60) }
    pub const fn text_tertiary(self) -> Color { ink(self.dark, 0.40, 0.42) }
    pub const fn menu_symbol(self) -> Color { ink(self.dark, 0.70, 0.70) }
    pub const fn note_text(self) -> Color { ink(self.dark, 0.90, 0.85) }
    pub const fn icon_placeholder(self) -> Color { ink(self.dark, 0.06, 0.06) }
    pub const fn card_fill(self) -> Color { ink(self.dark, 0.05, 0.04) }
    pub const fn card_stroke(self) -> Color { ink(self.dark, 0.10, 0.10) }
    pub const fn composer_send(self) -> Color { ink(self.dark, 0.92, 0.92) }
    /// Liquid Glass has no Linux counterpart; a floating control gets the compositor blur
    /// under this faint lift, so it reads as raised off the panel the way glass does.
    pub const fn glass_tint(self) -> Color { ink(self.dark, 0.08, 0.06) }
    pub const fn brand(self) -> Color { Color { r: 0.525, g: 0.231, b: 1.0, a: 1.0 } }
    /// macOS `systemBlue`, `systemRed`, `systemGreen`, `systemOrange` in each appearance.
    pub const fn primary_action(self) -> Color { if self.dark { rgb(0x0A84FF) } else { rgb(0x007AFF) } }
    pub const fn destructive(self) -> Color { if self.dark { rgb(0xFF453A) } else { rgb(0xFF3B30) } }
    pub const fn success(self) -> Color { if self.dark { rgb(0x30D158) } else { rgb(0x34C759) } }
    pub const fn warning(self) -> Color { if self.dark { rgb(0xFF9F0A) } else { rgb(0xFF9500) } }
}

/// The saturated tiles behind built-in command glyphs. Fixed in both appearances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconTint {
    Gray, Graphite, Blue, Cyan, Mint, Green, Yellow, Orange, Red, Pink, Purple, Indigo, Brown,
}

impl IconTint {
    /// Top and bottom of the tile's vertical gradient.
    pub const fn fill(self) -> (Color, Color) {
        match self {
            IconTint::Gray => (rgb(0xA9A9AF), rgb(0x77777D)),
            IconTint::Graphite => (rgb(0x55555B), rgb(0x1F1F22)),
            IconTint::Blue => (rgb(0x4AA3FF), rgb(0x0B6BF5)),
            IconTint::Cyan => (rgb(0x5CC8F7), rgb(0x1B9BE0)),
            IconTint::Mint => (rgb(0x56D6C4), rgb(0x12B2A0)),
            IconTint::Green => (rgb(0x5FDD70), rgb(0x2DBB49)),
            IconTint::Yellow => (rgb(0xFFD43B), rgb(0xF5AB00)),
            IconTint::Orange => (rgb(0xFFAD42), rgb(0xFF8600)),
            IconTint::Red => (rgb(0xFF6A60), rgb(0xEE3B31)),
            IconTint::Pink => (rgb(0xFF6B87), rgb(0xF52E57)),
            IconTint::Purple => (rgb(0xC96BF7), rgb(0xA235DB)),
            IconTint::Indigo => (rgb(0x8583FF), rgb(0x5451E0)),
            IconTint::Brown => (rgb(0xC2A07A), rgb(0x96744F)),
        }
    }
}

pub const ICON_TILE_GLYPH_RATIO: f32 = 0.6;
