// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowLayoutDraft.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: a plain value the editor
// owns instead of an `@Observable` class.

//! One in-flight edit of a layout, gone when the editor closes.

use std::collections::HashSet;

use uuid::Uuid;

use super::anchor::{WindowLayoutAnchor, WindowLayoutDisplay};
use super::record::{WindowLayout, WindowLayoutEntry, LAYOUT_SYMBOL};

/// What the editor's steppers allow; the model itself accepts any fraction in 0…1.
pub const PERCENT_RANGE: (i64, i64) = (5, 100);
pub const OFFSET_RANGE: (i64, i64) = (-4000, 4000);

#[derive(Clone, Debug, PartialEq)]
pub struct WindowLayoutDraft {
    /// `None` for a new layout; kept so saving an edit keeps the id and every reference on it.
    pub existing_id: Option<Uuid>,
    pub is_capture: bool,
    pub name: String,
    pub icon_symbol: Option<String>,
    pub uses_preferred_gap: bool,
    entries: Vec<WindowLayoutEntry>,
    frontmost_entry_id: Option<Uuid>,
    /// Identity, never an index: removing an entry must not strand a field's binding.
    selected_entry_id: Option<Uuid>,
    selected_display_uuid: Option<String>,
}

impl WindowLayoutDraft {
    pub fn new(layout: Option<&WindowLayout>, is_capture: bool, displays: &[WindowLayoutDisplay]) -> Self {
        let entries = layout.map(|l| l.entries.clone()).unwrap_or_default();
        Self {
            existing_id: layout.map(|l| l.id),
            is_capture,
            name: layout.map(|l| l.name.clone()).unwrap_or_default(),
            icon_symbol: layout.and_then(|l| l.icon_symbol.clone()),
            uses_preferred_gap: layout.is_none_or(|l| l.uses_preferred_gap),
            frontmost_entry_id: layout.and_then(|l| l.frontmost_entry_id),
            selected_entry_id: entries.first().map(|e| e.id),
            selected_display_uuid: entries
                .first()
                .map(|e| e.display.uuid.clone())
                .or_else(|| displays.first().map(|d| d.uuid.clone())),
            entries,
        }
    }

    pub fn entries(&self) -> &[WindowLayoutEntry] { &self.entries }
    pub fn selected_entry_id(&self) -> Option<Uuid> { self.selected_entry_id }
    pub fn selected_display_uuid(&self) -> Option<&str> { self.selected_display_uuid.as_deref() }
    pub fn symbol(&self) -> &str { self.icon_symbol.as_deref().unwrap_or(LAYOUT_SYMBOL) }

    pub fn can_save(&self) -> bool { !self.name.trim().is_empty() && !self.entries.is_empty() }

    pub fn selected_entry(&self) -> Option<&WindowLayoutEntry> {
        self.entries.iter().find(|e| Some(e.id) == self.selected_entry_id)
    }

    pub fn is_selected_entry_frontmost(&self) -> bool {
        self.selected_entry_id.is_some() && self.frontmost_entry_id == self.selected_entry_id
    }

    /// Marking a second entry moves the mark, so a layout never names two.
    pub fn set_selected_entry_frontmost(&mut self, value: bool) {
        let Some(id) = self.selected_entry_id else { return };
        if value {
            self.frontmost_entry_id = Some(id);
        } else if self.frontmost_entry_id == Some(id) {
            self.frontmost_entry_id = None;
        }
    }

    pub fn entries_on_display(&self, uuid: &str) -> Vec<&WindowLayoutEntry> {
        self.entries.iter().filter(|e| e.display.uuid == uuid).collect()
    }

    /// Every display the editor must offer a tab for: the connected ones plus any an entry names.
    pub fn tabs(&self, connected: &[WindowLayoutDisplay]) -> Vec<WindowLayoutDisplay> {
        let mut seen: HashSet<String> = connected.iter().map(|d| d.uuid.clone()).collect();
        let mut result = connected.to_vec();
        for e in &self.entries {
            if seen.insert(e.display.uuid.clone()) {
                result.push(e.display.clone());
            }
        }
        result
    }

    /// One selection with two views of it, so the tab and the entry picker can never disagree.
    pub fn select_entry(&mut self, entry_id: Uuid) {
        let Some(entry) = self.entries.iter().find(|e| e.id == entry_id) else { return };
        self.selected_display_uuid = Some(entry.display.uuid.clone());
        self.selected_entry_id = Some(entry_id);
    }

    pub fn select_display(&mut self, uuid: &str) {
        self.selected_display_uuid = Some(uuid.to_string());
        if self.selected_entry().map(|e| e.display.uuid.as_str()) != Some(uuid) {
            self.selected_entry_id = self.entries_on_display(uuid).first().map(|e| e.id);
        }
    }

    pub fn add_entry(&mut self, bundle_id: &str, display: WindowLayoutDisplay) {
        let entry = WindowLayoutEntry::new(bundle_id, display);
        let id = entry.id;
        self.entries.push(entry);
        self.select_entry(id);
    }

    pub fn remove_selected_entry(&mut self) {
        let Some(id) = self.selected_entry_id else { return };
        self.entries.retain(|e| e.id != id);
        if self.frontmost_entry_id == Some(id) {
            self.frontmost_entry_id = None;
        }
        self.selected_entry_id = self
            .selected_display_uuid
            .as_deref()
            .and_then(|d| self.entries_on_display(d).first().map(|e| e.id))
            .or_else(|| self.entries.first().map(|e| e.id));
    }

    pub fn set_argument(&mut self, argument: Option<&str>) {
        let value = argument.filter(|a| !a.is_empty()).map(str::to_string);
        self.update(|e| e.argument = value);
    }

    pub fn set_anchor(&mut self, anchor: WindowLayoutAnchor) { self.update(|e| e.anchor = anchor) }
    pub fn set_width_percent(&mut self, percent: i64) { self.update(|e| e.width_fraction = fraction(percent)) }
    pub fn set_height_percent(&mut self, percent: i64) { self.update(|e| e.height_fraction = fraction(percent)) }
    pub fn set_offset_x(&mut self, points: i64) {
        self.update(|e| e.offset.x = points.clamp(OFFSET_RANGE.0, OFFSET_RANGE.1) as f64)
    }
    pub fn set_offset_y(&mut self, points: i64) {
        self.update(|e| e.offset.y = points.clamp(OFFSET_RANGE.0, OFFSET_RANGE.1) as f64)
    }

    /// What the preview draws: unvalidated, so an unnamed draft still shows its windows.
    pub fn preview_layout(&self) -> WindowLayout {
        WindowLayout {
            id: self.existing_id.unwrap_or_else(Uuid::new_v4),
            name: self.name.clone(),
            icon_symbol: self.icon_symbol.clone(),
            uses_preferred_gap: self.uses_preferred_gap,
            entries: self.entries.clone(),
            frontmost_entry_id: self.frontmost_entry_id,
        }
    }

    /// What Save persists; the editor never assembles a record itself.
    pub fn layout(&self) -> WindowLayout {
        let mut value = self.preview_layout();
        value.name = self.name.trim().to_string();
        value
    }

    pub fn percent(fraction: f64) -> i64 {
        if !fraction.is_finite() {
            return 100;
        }
        ((fraction * 100.0).round() as i64).clamp(PERCENT_RANGE.0, PERCENT_RANGE.1)
    }

    fn update(&mut self, change: impl FnOnce(&mut WindowLayoutEntry)) {
        if let Some(entry) = self.entries.iter_mut().find(|e| Some(e.id) == self.selected_entry_id) {
            change(entry);
        }
    }
}

fn fraction(percent: i64) -> f64 { percent.clamp(PERCENT_RANGE.0, PERCENT_RANGE.1) as f64 / 100.0 }
