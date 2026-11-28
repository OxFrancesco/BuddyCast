// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Palette/RootPaletteView.swift`,
// `Features/Launcher/UI/LauncherList.swift`, `SectionHeader.swift`,
// `DesignSystem/KeyCapChip.swift` and `DesignSystem/BarButton.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use rune::{Align, Color, Cx, El, Key, KeyEvent, ScrollFade, ScrollSpec, SurfaceFit, SystemMaterial, Tx, col, el, icon, row, spacer, text, text_input};

use super::{Activation, Palette, Row, RowIcon};
use crate::icons;
use crate::theme::{Colors, ICON_TILE_GLYPH_RATIO, radius, size, spacing, typography};

pub fn palette_view(s: &Palette, _cx: &mut Cx<Palette>) -> El {
    let c = Colors::new(s.dark);
    let top_band = size::HEADER_HEIGHT + size::HEADER_PADDING * 2.0;

    // The results layer fills the panel; header and bottom bar float over it.
    let list = results(s, c, top_band);
    let header = header(s, c);
    let bar = bottom_bar(s, c);

    el().key("panel").w_full().h_full()
        .radius(radius::PANEL).continuous_corners().clip_rounded(radius::PANEL)
        .fill(c.panel_scrim())
        .system_material(SystemMaterial::Glass)
        .child(list)
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).child(header))
        .child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).child(bar))
}

fn header(s: &Palette, c: Colors) -> El {
    let field = text_input(&s.query, typography::SEARCH_FIELD)
        .key("search")
        .label(s.mode.placeholder())
        .single_line()
        .grow(1.0)
        .h(size::HEADER_HEIGHT)
        .align_y(Align::Center)
        .color(c.text_primary())
        .placeholder(s.mode.placeholder(), c.text_tertiary())
        .on_edit(|s: &mut Palette| &mut s.query)
        .on_input_change(|s: &mut Palette, _| s.refresh())
        .on_input_key(on_search_key)
        .on_submit(|s: &mut Palette, _tx| activate(s));
    row().w_full().h(size::COMPACT_HEIGHT).py(size::HEADER_PADDING).center_y()
        // Matches the rows' and section headers' own indent below.
        .child(el().w(spacing::MD * 2.0))
        .child(el().w(size::HEADER_ICON_SLOT).h(size::HEADER_HEIGHT).center()
            .child(icon(&icons::SEARCH, typography::HEADER_ICON_SIZE).color(c.text_secondary())))
        .child(el().w(spacing::XL))
        .child(field)
        .child(el().w(spacing::MD * 2.0))
}

fn on_search_key(s: &mut Palette, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Down => s.move_selection(1),
        Key::Up => s.move_selection(-1),
        Key::Escape => {
            if s.escape() {
                s.hide();
                s.reset();
            }
        }
        _ => return false,
    }
    tx.scroll_into_view(format!("row-{}", s.selection));
    true
}

fn activate(s: &mut Palette) {
    if let Activation::Hide = s.activate_selection() {
        s.hide();
        s.reset();
    }
}

fn results(s: &Palette, c: Colors, top_band: f32) -> El {
    let mut list = col().key("results").w_full().px(spacing::MD)
        .pt(top_band).pb(size::BOTTOM_BAR_HEIGHT);
    if s.row_count() == 0 {
        let message = if s.query.text.is_empty() { "" } else { "No results" };
        return el().w_full().h_full().center()
            .child(text(message).font(typography::ROW_TITLE).color(c.text_tertiary()));
    }
    let mut index = 0;
    for (n, section) in s.sections.iter().enumerate() {
        if section.rows.is_empty() {
            continue;
        }
        list = list.child(section_header(&section.title, n == 0, c));
        for r in &section.rows {
            list = list.child(result_row(s, r, index, c));
            index += 1;
        }
    }
    // The edge dissolve: rows soften as they pass under a bar instead of clipping at its edge.
    let fade = ScrollFade::strength(top_band + 32.0)
        .with_end(ScrollFade::strength(size::BOTTOM_BAR_HEIGHT + 28.0));
    col().key("results-scroll").w_full().h_full()
        .scroll(ScrollSpec::default())
        .scroll_fade(fade)
        .scroll_margin(spacing::MD)
        .child(list)
}

fn section_header(title: &str, first: bool, c: Colors) -> El {
    row().w_full().px(spacing::MD)
        .pt(if first { spacing::XS } else { spacing::SECTION_SPACING })
        .pb(spacing::SECTION_HEADER_BOTTOM)
        .child(text(title.to_string()).font(typography::SECTION_HEADER).color(c.text_secondary()).truncate())
}

fn result_row(s: &Palette, r: &Row, index: usize, c: Colors) -> El {
    let selected = index == s.selection;
    let mut line = row().key(format!("row-{index}")).w_full().gap(spacing::LG)
        .px(spacing::MD).py(spacing::SM).radius(radius::ROW).continuous_corners().center_y()
        .fill(if selected { c.selection() } else { Color::TRANSPARENT })
        .child(row_icon(s, &r.id, &r.icon, size::RESULT_ROW_ICON))
        .child(text(r.title.clone()).font(typography::ROW_TITLE).color(c.text_primary()).truncate().shrink());
    if !selected {
        line = line.hover_fill(c.row_hover());
    }
    if let Some(sub) = &r.subtitle {
        line = line.child(text(sub.clone()).font(typography::ROW_TRAILING).color(c.text_secondary()).truncate().shrink());
    }
    if let Some(alias) = &r.alias {
        line = line.child(el().px(spacing::SM).py(spacing::XXS).radius(radius::MENU).fill(c.control_surface())
            .child(text(alias.clone()).font(typography::ROW_TRAILING).color(c.text_secondary())));
    }
    line.child(spacer())
        .child(text(r.kind_label.clone()).font(typography::ROW_TRAILING).color(c.text_secondary()))
        .on_press(move |s: &mut Palette| {
            s.selection = index;
            activate(s);
        })
}

fn row_icon(s: &Palette, row_id: &str, icon_spec: &RowIcon, side: f32) -> El {
    match icon_spec {
        RowIcon::Themed(_) => match s.row_images.get(row_id).filter(|i| i.size().is_some()) {
            Some(img) => el().size(side, side).pixels_fit(img.pixels(), SurfaceFit::Fit),
            None => el().size(side, side).radius(radius::THUMBNAIL).fill(Colors::new(s.dark).icon_placeholder()),
        },
        RowIcon::Tile { glyph, tint } => {
            let (top, bottom) = tint.fill();
            el().size(side, side).radius(side * 0.225).continuous_corners()
                .gradient(top, bottom)
                .center()
                .child(icon(glyph, side * ICON_TILE_GLYPH_RATIO).color(Color::WHITE))
        }
        RowIcon::None => el().size(side, side),
    }
}

fn key_cap(label: &str, c: Colors) -> El {
    el().h(size::KEY_CAP).min_w(size::KEY_CAP).px(spacing::XS).center()
        .radius(radius::KEY_CAP).continuous_corners()
        .border(1.0, c.border())
        .child(text(label.to_string()).font(typography::KEY_CAP).color(c.text_secondary()))
}

/// The shared bar control: bare label at rest, a hover capsule under the pointer.
fn bar_button(content: El, c: Colors) -> El {
    row().h(size::BAR_BUTTON_HEIGHT).px(spacing::MD).gap(spacing::SM).center_y()
        .radius(size::BAR_BUTTON_HEIGHT / 2.0)
        .hover_fill(c.row_hover())
        .child(content)
}

fn bottom_bar(s: &Palette, c: Colors) -> El {
    // Two short strokes, leading-aligned, on a glass circle.
    let strokes = col().w(14.0).gap(3.0).items_start()
        .child(el().size(14.0, 1.5).radius(0.75).fill(c.text_secondary()))
        .child(el().size(8.0, 1.5).radius(0.75).fill(c.text_secondary()));
    let menu_circle = el().key("app-menu").size(size::MENU_BUTTON, size::MENU_BUTTON)
        .radius(size::MENU_BUTTON / 2.0).fill(c.glass_tint()).system_material(SystemMaterial::Glass)
        .hover_fill(c.row_hover()).center()
        .child(strokes);
    let mut bar = row().w_full().h(size::BOTTOM_BAR_HEIGHT).px(spacing::MD).center_y()
        .child(menu_circle)
        .child(spacer());
    if let Some(selected) = s.row(s.selection) {
        let primary = bar_button(
            row().gap(spacing::SM).center_y()
                .child(text(selected.primary_action.clone()).font(typography::BAR).color(c.text_primary()))
                .child(key_cap("↵", c)),
            c,
        ).key("primary-action").on_press(|s: &mut Palette| activate(s));
        let actions = bar_button(
            row().gap(spacing::SM).center_y()
                .child(text("Actions").font(typography::BAR).color(c.text_secondary()))
                .child(row().gap(spacing::XXS).child(key_cap("Ctrl", c)).child(key_cap("K", c))),
            c,
        ).key("actions");
        bar = bar.child(row().key("action-group").gap(2.0).padding(spacing::XS).radius(100.0)
            .fill(c.glass_tint()).system_material(SystemMaterial::Glass)
            .child(primary).child(actions));
    }
    bar
}
