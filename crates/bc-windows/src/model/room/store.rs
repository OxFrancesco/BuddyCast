// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/RoomStore.swift`,
// `Tinycast/Features/WindowManagement/Model/RoomMinimumSizeStore.swift` and
// `Tinycast/Features/WindowManagement/Model/RoomParkingLedger.swift`
// (Copyright (C) 2026 Abue Ammar), the last two adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28:
// JSON files replace `UserDefaults`; a ledger entry also remembers the workspace and tiling
// state a window had, since on Hyprland parking moves it to a special workspace.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::grid;
use super::record::{Room, RoomLayoutKind, RoomValidationError as E, RoomWindow};
use crate::model::geom::{trimmed, Rect, Size};
use crate::model::layout::record::order;
use crate::model::library::{Library, OnChange};
use crate::model::store_file;

/// The room library. Authored data, so a bad record is cleaned rather than discarded.
pub struct RoomStore {
    library: Library<Room>,
}

impl RoomStore {
    pub fn open(path: PathBuf) -> Self {
        Self { library: Library::open(path, |a, b| order(&a.name, a.id, &b.name, b.id), sanitized, Some(decode_lossy)) }
    }

    pub fn open_default() -> Self { Self::open(store_file::default_paths::rooms()) }

    pub fn rooms(&self) -> &[Room] { &self.library.records }
    pub fn set_on_change(&mut self, callback: OnChange<Room>) { self.library.on_change = Some(callback) }
    pub fn reload(&mut self) { self.library.reload() }

    pub fn room(&self, id: Uuid) -> Option<&Room> { self.rooms().iter().find(|r| r.id == id) }

    pub fn room_for_entry_id(&self, entry_id: &str) -> Option<&Room> {
        Room::id_from_entry_id(entry_id).and_then(|id| self.room(id))
    }

    pub fn room_named(&self, name: &str) -> Option<&Room> {
        let wanted = name.trim().to_lowercase();
        self.rooms().iter().find(|r| r.name.to_lowercase() == wanted)
    }

    /// Window addresses other rooms hold, so a room missing a window takes a free one first.
    pub fn claimed_window_ids(&self, excluding: Option<Uuid>) -> HashSet<u64> {
        self.rooms().iter().filter(|r| Some(r.id) != excluding).flat_map(|r| r.windows.iter().filter_map(|w| w.window_id)).collect()
    }

    pub fn add(&mut self, draft: Room) -> Result<Room, E> {
        let value = self.validated(draft)?;
        let mut updated = self.rooms().to_vec();
        updated.push(value.clone());
        self.library.commit(updated);
        Ok(value)
    }

    pub fn update(&mut self, draft: Room) -> Result<(), E> {
        let Some(index) = self.rooms().iter().position(|r| r.id == draft.id) else { return Ok(()) };
        let value = self.validated(draft)?;
        let mut updated = self.rooms().to_vec();
        updated[index] = value;
        self.library.commit(updated);
        Ok(())
    }

    pub fn remove(&mut self, id: Uuid) -> Option<Room> {
        let index = self.rooms().iter().position(|r| r.id == id)?;
        let mut updated = self.rooms().to_vec();
        let removed = updated.remove(index);
        self.library.commit(updated);
        Some(removed)
    }

    /// Replaces the whole library on backup import, cleaning rather than rejecting.
    pub fn replace(&mut self, incoming: Vec<Room>) -> usize { self.library.replace(incoming) }

    pub fn set_layout(&mut self, kind: RoomLayoutKind, id: Uuid, display_uuid: &str) {
        self.modify(id, |r| {
            r.layouts_by_display.insert(display_uuid.to_lowercase(), kind);
        });
    }

    pub fn mark_entered(&mut self, id: Uuid, at: f64) { self.modify(id, |r| r.last_entered_at = Some(at)) }

    fn modify(&mut self, id: Uuid, change: impl FnOnce(&mut Room)) {
        let Some(index) = self.rooms().iter().position(|r| r.id == id) else { return };
        let mut updated = self.rooms().to_vec();
        change(&mut updated[index]);
        self.library.commit(updated);
    }

    fn validated(&self, draft: Room) -> Result<Room, E> {
        let mut value = draft;
        value.name = trimmed(&value.name);
        value.windows = sanitized_windows(&value.windows);
        if value.name.is_empty() {
            return Err(E::EmptyName);
        }
        if value.name.contains('\0') {
            return Err(E::InvalidCharacter);
        }
        if value.windows.is_empty() {
            return Err(E::NoWindows);
        }
        let folded = value.name.to_lowercase();
        if self.rooms().iter().any(|r| r.id != value.id && r.name.to_lowercase() == folded) {
            return Err(E::DuplicateName);
        }
        Ok(value)
    }
}

/// Decodes one record on its own, so a bad one is dropped without taking the library with it.
fn decode_lossy(path: &Path) -> Vec<Room> {
    let Some(serde_json::Value::Array(items)) = store_file::read::<serde_json::Value>(path) else { return vec![] };
    items.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
}

fn sanitized(values: Vec<Room>) -> Vec<Room> {
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut result = vec![];
    for value in values {
        let mut cleaned = value;
        cleaned.name = trimmed(&cleaned.name);
        cleaned.windows = sanitized_windows(&cleaned.windows);
        if cleaned.name.is_empty() || cleaned.name.contains('\0') || cleaned.windows.is_empty() {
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

/// A window with no app is dropped; a bad frame or cell is reset rather than trusted.
fn sanitized_windows(windows: &[RoomWindow]) -> Vec<RoomWindow> {
    windows
        .iter()
        .filter_map(|w| {
            let mut cleaned = w.clone();
            cleaned.bundle_id = trimmed(&w.bundle_id);
            if cleaned.bundle_id.is_empty() {
                return None;
            }
            let f = w.unit_frame;
            let finite = [f.x, f.y, f.width, f.height].iter().all(|v| v.is_finite());
            if !finite || f.width <= 0.0 || f.height <= 0.0 {
                cleaned.unit_frame = Rect::new(0.0, 0.0, 1.0, 1.0);
            }
            if let Some(cell) = w.cell
                && !grid::is_valid(&[cell])
            {
                cleaned.cell = None;
            }
            Some(cleaned)
        })
        .collect()
}

/// The smallest size each app has refused to go below, learned by trying.
pub struct RoomMinimumSizeStore {
    path: PathBuf,
    sizes: BTreeMap<String, Size>,
}

impl RoomMinimumSizeStore {
    pub fn open(path: PathBuf) -> Self {
        let sizes = store_file::read(&path).unwrap_or_default();
        Self { path, sizes }
    }

    pub fn open_default() -> Self { Self::open(store_file::default_paths::room_minimum_sizes()) }

    pub fn sizes(&self) -> HashMap<String, Size> { self.sizes.iter().map(|(k, v)| (k.clone(), *v)).collect() }

    pub fn size(&self, bundle_id: &str) -> Size { self.sizes.get(bundle_id).copied().unwrap_or(Size::ZERO) }

    /// True when `size` raised what was known: only then is laying the room out again worth it.
    pub fn learn(&mut self, size: Size, bundle_id: &str) -> bool {
        if !(size.width.is_finite() && size.height.is_finite()) {
            return false;
        }
        let known = self.size(bundle_id);
        let raised = Size::new(known.width.max(size.width), known.height.max(size.height));
        if raised == known {
            return false;
        }
        self.sizes.insert(bundle_id.to_string(), raised);
        store_file::write(&self.path, &self.sizes);
        true
    }
}

/// Where each parked window belongs, on disk before it moves, so none is ever lost.
pub struct RoomParkingLedger {
    path: PathBuf,
    entries: BTreeMap<u64, LedgerEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LedgerEntry {
    #[serde(rename = "windowID")]
    pub window_id: u64,
    #[serde(rename = "bundleID")]
    pub bundle_id: String,
    pub title: String,
    pub frame: Rect,
    /// Hyprland: the workspace it came from, so parking can send it back there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// Hyprland: it sat in the tiling layout, so coming home re-tiles it.
    #[serde(default)]
    pub tiled: bool,
}

impl LedgerEntry {
    pub fn new(window_id: u64, bundle_id: impl Into<String>, title: impl Into<String>, frame: Rect) -> Self {
        Self { window_id, bundle_id: bundle_id.into(), title: title.into(), frame, workspace: None, tiled: false }
    }
}

impl RoomParkingLedger {
    pub fn open(path: PathBuf) -> Self {
        let entries = Self::load(&path);
        Self { path, entries }
    }

    pub fn open_default() -> Self { Self::open(store_file::default_paths::room_parking_ledger()) }

    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn entries(&self) -> &BTreeMap<u64, LedgerEntry> { &self.entries }
    pub fn entry(&self, window_id: u64) -> Option<&LedgerEntry> { self.entries.get(&window_id) }

    /// False when the way back is not on disk, and then the window must not move.
    pub fn record(&mut self, entry: LedgerEntry) -> bool {
        // Parking a parked window again must keep its first way back, not the parked frame.
        self.entries.entry(entry.window_id).or_insert(entry);
        self.save()
    }

    pub fn forget(&mut self, window_ids: impl IntoIterator<Item = u64>) {
        let before = self.entries.len();
        for id in window_ids {
            self.entries.remove(&id);
        }
        if self.entries.len() != before {
            self.save();
        }
    }

    pub fn keep_only(&mut self, bundle_ids: &HashSet<String>) {
        let before = self.entries.len();
        self.entries.retain(|_, e| bundle_ids.contains(&e.bundle_id));
        if self.entries.len() != before {
            self.save();
        }
    }

    /// Synchronous on purpose: the write must land before the window it protects moves.
    fn save(&self) -> bool {
        let list: Vec<&LedgerEntry> = self.entries.values().collect();
        let Ok(data) = serde_json::to_vec(&list) else { return false };
        store_file::write_in_place(&self.path, &data)
    }

    /// An unreadable ledger is the only record of where its windows belong, so it moves aside.
    fn load(path: &Path) -> BTreeMap<u64, LedgerEntry> {
        let Ok(data) = std::fs::read(path) else { return BTreeMap::new() };
        match serde_json::from_slice::<Vec<LedgerEntry>>(&data) {
            Ok(list) => {
                let mut map = BTreeMap::new();
                for e in list {
                    map.entry(e.window_id).or_insert(e);
                }
                map
            }
            Err(_) => {
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let aside = path.with_file_name(format!("{stem}.unreadable-{}.json", Uuid::new_v4()));
                let _ = std::fs::rename(path, aside);
                BTreeMap::new()
            }
        }
    }
}
