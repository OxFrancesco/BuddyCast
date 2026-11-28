// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowLayoutStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: a JSON file replaces the
// `UserDefaults` key.

//! The layout library. Authored data, so a bad record is cleaned rather than discarded.

use std::collections::HashSet;
use std::path::PathBuf;

use uuid::Uuid;

use super::record::{order, WindowLayout, WindowLayoutValidationError as E};
use crate::model::geom::trimmed;
use crate::model::library::{Library, OnChange};

pub struct WindowLayoutStore {
    library: Library<WindowLayout>,
}

impl WindowLayoutStore {
    pub fn open(path: PathBuf) -> Self {
        Self { library: Library::open(path, |a, b| order(&a.name, a.id, &b.name, b.id), sanitized, None) }
    }

    /// The store at its default home under the config directory.
    pub fn open_default() -> Self { Self::open(crate::model::store_file::default_paths::layouts()) }

    pub fn layouts(&self) -> &[WindowLayout] { &self.library.records }
    pub fn set_on_change(&mut self, callback: OnChange<WindowLayout>) { self.library.on_change = Some(callback) }
    pub fn reload(&mut self) { self.library.reload() }

    pub fn layout(&self, id: Uuid) -> Option<&WindowLayout> { self.layouts().iter().find(|l| l.id == id) }

    pub fn layout_for_entry_id(&self, entry_id: &str) -> Option<&WindowLayout> {
        WindowLayout::id_from_entry_id(entry_id).and_then(|id| self.layout(id))
    }

    pub fn add(&mut self, draft: WindowLayout) -> Result<WindowLayout, E> {
        let value = self.validated(draft)?;
        let mut updated = self.layouts().to_vec();
        updated.push(value.clone());
        self.library.commit(updated);
        Ok(value)
    }

    pub fn update(&mut self, draft: WindowLayout) -> Result<(), E> {
        let Some(index) = self.layouts().iter().position(|l| l.id == draft.id) else { return Ok(()) };
        let value = self.validated(draft)?;
        let mut updated = self.layouts().to_vec();
        updated[index] = value;
        self.library.commit(updated);
        Ok(())
    }

    /// A copy takes a new identity throughout, so it can't inherit the original's shortcut.
    pub fn duplicate(&mut self, id: Uuid) -> Result<Option<WindowLayout>, E> {
        let Some(original) = self.layout(id).cloned() else { return Ok(None) };
        let entries: Vec<_> = original.entries.iter().map(|e| e.copy()).collect();
        // Copies take fresh ids, so the frontmost mark follows its entry by position.
        let frontmost =
            original.entries.iter().position(|e| Some(e.id) == original.frontmost_entry_id).map(|i| entries[i].id);
        let copy = WindowLayout {
            id: Uuid::new_v4(),
            name: unique_name(&original.name, self.layouts()),
            icon_symbol: original.icon_symbol.clone(),
            uses_preferred_gap: original.uses_preferred_gap,
            entries,
            frontmost_entry_id: frontmost,
        };
        self.add(copy).map(Some)
    }

    pub fn remove(&mut self, id: Uuid) -> Option<WindowLayout> {
        let index = self.layouts().iter().position(|l| l.id == id)?;
        let mut updated = self.layouts().to_vec();
        let removed = updated.remove(index);
        self.library.commit(updated);
        Some(removed)
    }

    /// Replaces the whole library on backup import, cleaning rather than rejecting.
    pub fn replace(&mut self, incoming: Vec<WindowLayout>) -> usize { self.library.replace(incoming) }

    fn validated(&self, draft: WindowLayout) -> Result<WindowLayout, E> {
        let mut value = draft;
        value.name = trimmed(&value.name);
        value.icon_symbol = value.icon_symbol.as_deref().map(trimmed);
        value.sanitize_entries();
        if value.name.is_empty() {
            return Err(E::EmptyName);
        }
        if value.name.contains('\0') {
            return Err(E::InvalidCharacter);
        }
        if value.entries.is_empty() {
            return Err(E::NoEntries);
        }
        let folded = value.name.to_lowercase();
        if self.layouts().iter().any(|l| l.id != value.id && l.name.to_lowercase() == folded) {
            return Err(E::DuplicateName);
        }
        Ok(value)
    }
}

/// "Office" → "Office Copy" → "Office Copy 2", so a duplicate never fails validation.
fn unique_name(name: &str, existing: &[WindowLayout]) -> String {
    let taken: HashSet<String> = existing.iter().map(|l| l.name.to_lowercase()).collect();
    let base = format!("{name} Copy");
    if !taken.contains(&base.to_lowercase()) {
        return base;
    }
    let mut index = 2;
    while taken.contains(&format!("{base} {index}").to_lowercase()) {
        index += 1;
    }
    format!("{base} {index}")
}

fn sanitized(values: Vec<WindowLayout>) -> Vec<WindowLayout> {
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut result = vec![];
    for value in values {
        // Copy-and-clean rather than rebuild, so a new field can never be dropped on import.
        let mut cleaned = value;
        cleaned.name = trimmed(&cleaned.name);
        cleaned.icon_symbol = cleaned.icon_symbol.as_deref().map(trimmed);
        cleaned.sanitize_entries();
        if cleaned.name.is_empty() || cleaned.name.contains('\0') || cleaned.entries.is_empty() {
            continue;
        }
        if !ids.insert(cleaned.id) || !names.insert(cleaned.name.to_lowercase()) {
            continue;
        }
        result.push(cleaned);
    }
    result.sort_by(|a, b| order(&a.name, a.id, &b.name, b.id));
    result
}
