// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tinycast names its glyphs by SF Symbol, and the ported models keep those names as stable
//! icon keys. This maps each one to the Lucide glyph BuddyCast draws instead.

use rune::Icon;

macro_rules! table {
    ($($sf:literal => $lucide:literal,)*) => {
        /// The Lucide glyph for an SF Symbol name, or a neutral square for one not mapped yet.
        pub fn lucide(sf: &str) -> &'static Icon {
            match sf {
                $($sf => {
                    static ICON: Icon = Icon::svg($lucide, include_str!(concat!("../../assets/icons/lucide/", $lucide, ".svg")));
                    &ICON
                })*
                _ => {
                    static FALLBACK: Icon = Icon::svg("square", include_str!("../../assets/icons/lucide/square.svg"));
                    &FALLBACK
                }
            }
        }
    };
}

table! {
    // Window management
    "rectangle.lefthalf.filled" => "panel-left",
    "rectangle.righthalf.filled" => "panel-right",
    "rectangle.tophalf.filled" => "panel-top",
    "rectangle.bottomhalf.filled" => "panel-bottom",
    "rectangle.inset.topleading.filled" => "grid-2x2",
    "rectangle.inset.toptrailing.filled" => "grid-2x2",
    "rectangle.inset.bottomleading.filled" => "grid-2x2",
    "rectangle.inset.bottomtrailing.filled" => "grid-2x2",
    "rectangle.lefthalf.inset.filled" => "layout-panel-left",
    "rectangle.righthalf.inset.filled" => "layout-panel-left",
    "rectangle.leadingthird.inset.filled" => "columns-3",
    "rectangle.center.inset.filled" => "square-split-horizontal",
    "rectangle.trailingthird.inset.filled" => "columns-3",
    "arrow.up.left.and.arrow.down.right" => "maximize-2",
    "rectangle.inset.filled" => "maximize",
    "macwindow" => "app-window",
    "arrow.up.and.down" => "move-vertical",
    "arrow.left.and.right" => "move-horizontal",
    "rectangle.split.3x1" => "columns-3",
    "rectangle.split.3x1.fill" => "columns-3",
    "plus.magnifyingglass" => "zoom-in",
    "minus.magnifyingglass" => "zoom-out",
    "arrow.uturn.backward" => "undo-2",
    "arrow.left" => "arrow-left",
    "arrow.right" => "arrow-right",
    "arrow.up" => "arrow-up",
    "arrow.down" => "arrow-down",
    "arrow.left.to.line" => "arrow-left-to-line",
    "arrow.right.to.line" => "arrow-right-to-line",
    "arrow.up.to.line" => "arrow-up-to-line",
    "arrow.down.to.line" => "arrow-down-to-line",
    "rectangle.on.rectangle.angled" => "monitor-up",
    "arrow.up.left.and.arrow.down.right.square" => "fullscreen",
    "chevron.backward.2" => "chevrons-left",
    "chevron.forward.2" => "chevrons-right",
    // Shared
    "text.quote" => "text-quote",
    "link" => "link",
    "terminal.fill" => "square-terminal",
    "video.fill" => "video",
    "questionmark" => "circle-help",
}
