// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Palette/RootPaletteView.swift`, `PaletteState.swift`,
// `Features/Launcher/UI/LauncherList.swift` and `SectionHeader.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the SwiftUI panel becomes a Rune layer-shell overlay.

//! The command palette: a borderless floating surface, blur under a scrim, a search header and
//! bottom bar floating over one list. See Tinycast's `docs/ui.md` and `docs/features/palette.md`.

pub mod rows;
pub mod sample;
mod view;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use std::collections::HashMap;

use rune::{Image, ImageCache, OverlayHandle, TextEdit, Waker};

pub use rows::{Row, RowIcon, Section};
pub use view::palette_view;

/// What a palette screen lists. Each mode is one screen, as Tinycast's `PaletteScreen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Launcher,
}

impl Mode {
    pub fn placeholder(self) -> &'static str {
        match self {
            Mode::Launcher => "Search for apps and commands…",
        }
    }
}

/// Supplies the rows for a query. Features plug in here.
pub trait Source: Send {
    fn sections(&mut self, query: &str) -> Vec<Section>;
    fn activate(&mut self, row: &Row, query: &str) -> Activation;
}

/// What activating a row asks of the palette.
pub enum Activation {
    /// Done; hide the palette, the way launching an app does.
    Hide,
    /// Keep the palette open.
    Stay,
}

pub struct Palette {
    pub mode: Mode,
    pub query: TextEdit,
    pub sections: Vec<Section>,
    /// The flat index into the selectable rows, which never counts section headers.
    pub selection: usize,
    pub dark: bool,
    pub source: Option<Box<dyn Source>>,
    pub icons: Option<ImageCache>,
    /// Each row's decoded icon, keyed by row id, requested once rather than per render.
    pub row_images: HashMap<String, Image>,
    /// Headless renders wait for icons, so a snapshot shows them.
    pub wait_for_icons: bool,
    pub overlay: Option<OverlayHandle<Palette>>,
    /// Shared with the control socket, so `toggle` knows whether the palette is up.
    pub visible: Arc<AtomicBool>,
}

impl Palette {
    pub fn new(source: Option<Box<dyn Source>>, visible: Arc<AtomicBool>) -> Self {
        let mut query = TextEdit::new("");
        query.focused = true;
        let mut palette = Palette {
            mode: Mode::Launcher,
            query,
            sections: Vec::new(),
            selection: 0,
            dark: true,
            source,
            icons: None,
            row_images: HashMap::new(),
            wait_for_icons: false,
            overlay: None,
            visible,
        };
        palette.refresh();
        palette
    }

    pub fn setup(&mut self, waker: Waker) {
        if self.icons.is_none() {
            self.icons = Some(ImageCache::new(waker));
        }
        self.load_icons();
    }

    /// Requests the icon of every listed row that has none yet.
    fn load_icons(&mut self) {
        let Some(cache) = &self.icons else { return };
        for row in self.sections.iter().flat_map(|s| s.rows.iter()) {
            if self.row_images.contains_key(&row.id) {
                continue;
            }
            if let RowIcon::Themed(names) = &row.icon {
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let image = cache.themed_icon(&names, None, crate::theme::size::RESULT_ROW_ICON, 2.0);
                if self.wait_for_icons {
                    let _ = image.wait();
                }
                self.row_images.insert(row.id.clone(), image);
            }
        }
    }

    pub fn row_count(&self) -> usize { self.sections.iter().map(|s| s.rows.len()).sum() }

    pub fn row(&self, index: usize) -> Option<&Row> { self.sections.iter().flat_map(|s| s.rows.iter()).nth(index) }

    /// Re-runs the search and lands the selection on the first row, as `RootPaletteView.land()`.
    pub fn refresh(&mut self) {
        let query = self.query.text.clone();
        self.sections = match self.source.as_mut() {
            Some(source) => source.sections(&query),
            None => Vec::new(),
        };
        self.selection = 0;
        self.load_icons();
    }

    pub fn move_selection(&mut self, step: isize) {
        let count = self.row_count();
        if count == 0 {
            return;
        }
        let next = self.selection as isize + step;
        self.selection = next.clamp(0, count as isize - 1) as usize;
    }

    pub fn activate_selection(&mut self) -> Activation {
        let Some(row) = self.row(self.selection).cloned() else { return Activation::Stay };
        match self.source.as_mut() {
            Some(source) => source.activate(&row, &self.query.text.clone()),
            None => Activation::Stay,
        }
    }

    /// Escape: clear a typed query first, then hide, as Tinycast does.
    pub fn escape(&mut self) -> bool {
        if !self.query.text.is_empty() {
            self.query.clear();
            self.refresh();
            return false;
        }
        true
    }

    pub fn hide(&mut self) {
        self.visible.store(false, Ordering::Relaxed);
        if let Some(overlay) = &self.overlay {
            overlay.release_keys();
            overlay.hide();
        }
    }

    /// Pop to root: every hide returns the palette to an empty launcher.
    pub fn reset(&mut self) {
        self.mode = Mode::Launcher;
        self.query.clear();
        self.query.focused = true;
        self.refresh();
    }
}
