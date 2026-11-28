// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowManagementFileFormat.swift`
// and `Tinycast/Features/Settings/Model/SettingsFileIdentity.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28: `serde_json::Value`
// (insertion-ordered) stands in for `SettingsFileJSON`.

//! Window management's lists as settings.json spells them, each record with its shortcut and alias.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::command::CommandId;
use super::custom_size::{CustomWindowSize, Dimension, Offset, Unit};
use super::geom::{Point, Rect};
use super::layout::{WindowLayout, WindowLayoutAnchor, WindowLayoutDisplay, WindowLayoutEntry};
use super::room::{Cell, Room, RoomLayoutKind, RoomWindow};

/// A version 8 UUID from SHA-256, so a record written by hand keeps one id across reloads.
pub fn derived_uuid(text: &str) -> Uuid {
    let hash = Sha256::digest(text.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0F) | 0x80;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    Uuid::from_bytes(bytes)
}

/// Each command's text, `None` for `null`; a wrong-typed one has no entry and keeps its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandTexts {
    pub texts: HashMap<CommandId, Option<String>>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decoded<R> {
    pub records: Vec<R>,
    /// By record, `None` for `null`; a missing or wrong-typed field has none and keeps its value.
    pub shortcuts: HashMap<Uuid, Option<String>>,
    pub aliases: HashMap<Uuid, Option<String>>,
    pub problems: Vec<String>,
}

impl<R> Default for Decoded<R> {
    fn default() -> Self { Self { records: vec![], shortcuts: HashMap::new(), aliases: HashMap::new(), problems: vec![] } }
}

// MARK: - Command shortcuts and aliases

/// Every command, unbound ones as `null`, so the file itself lists what can be bound.
pub fn command_shortcuts_json(shortcuts: &HashMap<CommandId, String>) -> Value {
    let mut map = Map::new();
    for id in CommandId::ALL {
        map.insert(id.raw().into(), text(shortcuts.get(id).map(String::as_str)));
    }
    Value::Object(map)
}

/// A command the object leaves out is unbound, the same as one set to `null`.
pub fn command_shortcuts(json: &Value) -> Option<CommandTexts> {
    command_texts(json, |k| format!("“{k}” needs a shortcut in quotes, or null"))
}

pub fn command_aliases_json(aliases: &HashMap<CommandId, String>) -> Value {
    let mut map = Map::new();
    for id in CommandId::ALL {
        if let Some(alias) = aliases.get(id) {
            map.insert(id.raw().into(), Value::String(alias.clone()));
        }
    }
    Value::Object(map)
}

pub fn command_aliases(json: &Value) -> Option<CommandTexts> {
    command_texts(json, |k| format!("“{k}” needs an alias in quotes, or null"))
}

fn command_texts(json: &Value, wrong_type: impl Fn(&str) -> String) -> Option<CommandTexts> {
    let members = json.as_object()?;
    let mut texts: HashMap<CommandId, Option<String>> = CommandId::ALL.iter().map(|id| (*id, None)).collect();
    let mut problems = vec![];
    for (key, value) in members {
        let Some(id) = CommandId::from_raw(key) else {
            problems.push(format!("no command is called “{key}”"));
            continue;
        };
        match value {
            Value::Null => {}
            Value::String(s) => {
                texts.insert(id, Some(s.clone()));
            }
            _ => {
                texts.remove(&id);
                problems.push(wrong_type(key));
            }
        }
    }
    Some(CommandTexts { texts, problems })
}

// MARK: - Custom sizes

pub fn custom_size_json(size: &CustomWindowSize, shortcut: Option<&str>, alias: Option<&str>) -> Value {
    json!({
        "id": size.id.hyphenated().to_string(),
        "name": size.name,
        "width": spelled(size.width),
        "height": spelled(size.height),
        "position": size.anchor.raw(),
        "offset": {"x": size.offset.x as f64, "y": size.offset.y as f64},
        "shortcut": text(shortcut),
        "alias": text(alias),
    })
}

pub fn custom_sizes(json: &Value) -> Option<Decoded<CustomWindowSize>> {
    let items = json.as_array()?;
    let mut decoded = Decoded::default();
    for (index, item) in items.iter().enumerate() {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            decoded.problems.push(format!("custom size {} needs a “name”", index + 1));
            continue;
        };
        let label = format!("custom size “{name}”");
        let (Some(width), Some(height)) = (dimension(item.get("width")), dimension(item.get("height"))) else {
            decoded
                .problems
                .push(format!("custom size “{name}” needs a “width” and “height”, as \"60%\" or \"900pt\""));
            continue;
        };
        let id = identity(item, "custom-size", name, &label, &mut decoded);
        let offset = point(item.get("offset"), &label, &mut decoded);
        let anchor = anchor(item.get("position"), &label, &mut decoded);
        decoded.records.push(CustomWindowSize {
            id,
            name: name.to_string(),
            width,
            height,
            anchor,
            offset: Offset::new(offset.x.round() as i64, offset.y.round() as i64),
        });
        texts(item, id, &label, &mut decoded);
    }
    Some(decoded)
}

// MARK: - Layouts

pub fn layout_json(layout: &WindowLayout, shortcut: Option<&str>, alias: Option<&str>) -> Value {
    json!({
        "id": layout.id.hyphenated().to_string(),
        "name": layout.name,
        "icon": text(layout.icon_symbol.as_deref()),
        "usesGap": layout.uses_preferred_gap,
        "shortcut": text(shortcut),
        "alias": text(alias),
        "apps": layout.entries.iter().map(|e| entry_json(e, Some(e.id) == layout.frontmost_entry_id)).collect::<Vec<_>>(),
    })
}

fn entry_json(entry: &WindowLayoutEntry, frontmost: bool) -> Value {
    json!({
        "app": entry.bundle_id,
        "open": text(entry.argument.as_deref()),
        "display": {"id": entry.display.uuid, "name": entry.display.name},
        "width": entry.width_fraction,
        "height": entry.height_fraction,
        "position": entry.anchor.raw(),
        "offset": {"x": entry.offset.x, "y": entry.offset.y},
        "frontmost": frontmost,
    })
}

pub fn layouts(json: &Value) -> Option<Decoded<WindowLayout>> {
    let items = json.as_array()?;
    let mut decoded = Decoded::default();
    for (index, item) in items.iter().enumerate() {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            decoded.problems.push(format!("layout {} needs a “name”", index + 1));
            continue;
        };
        let label = format!("layout “{name}”");
        let id = identity(item, "layout", name, &label, &mut decoded);
        let mut frontmost = None;
        let mut entries: Vec<WindowLayoutEntry> = vec![];
        let apps = item.get("apps").and_then(Value::as_array).cloned().unwrap_or_default();
        for (position, app) in apps.iter().enumerate() {
            let display = app.get("display");
            let (Some(bundle_id), Some(display_id)) =
                (app.get("app").and_then(Value::as_str), display.and_then(|d| d.get("id")).and_then(Value::as_str))
            else {
                decoded.problems.push(format!("{label}: app {} needs an “app” and a “display.id”", position + 1));
                continue;
            };
            // Derived, not stored, so reading the same file twice yields the same layout.
            let entry_id = derived_uuid(&format!("{}:{}", id.hyphenated().to_string().to_uppercase(), entries.len()));
            let offset = point(app.get("offset"), &label, &mut decoded);
            let anchor = anchor(app.get("position"), &label, &mut decoded);
            entries.push(WindowLayoutEntry {
                id: entry_id,
                bundle_id: bundle_id.to_string(),
                argument: app.get("open").and_then(Value::as_str).map(String::from),
                display: WindowLayoutDisplay::new(
                    display_id,
                    display.and_then(|d| d.get("name")).and_then(Value::as_str).unwrap_or("Display"),
                ),
                width_fraction: app.get("width").and_then(Value::as_f64).unwrap_or(1.0),
                height_fraction: app.get("height").and_then(Value::as_f64).unwrap_or(1.0),
                anchor,
                offset,
            });
            if frontmost.is_none() && app.get("frontmost").and_then(Value::as_bool) == Some(true) {
                frontmost = Some(entry_id);
            }
        }
        decoded.records.push(WindowLayout {
            id,
            name: name.to_string(),
            icon_symbol: item.get("icon").and_then(Value::as_str).map(String::from),
            uses_preferred_gap: item.get("usesGap").and_then(Value::as_bool).unwrap_or(true),
            entries,
            frontmost_entry_id: frontmost,
        });
        texts(item, id, &label, &mut decoded);
    }
    Some(decoded)
}

// MARK: - Rooms

/// Recency and window addresses stay out of the file; the store puts them back.
pub fn room_json(room: &Room, shortcut: Option<&str>, alias: Option<&str>) -> Value {
    let by_display: Map<String, Value> =
        room.layouts_by_display.iter().map(|(k, v)| (k.clone(), Value::String(v.raw().into()))).collect();
    json!({
        "id": room.id.hyphenated().to_string(),
        "name": room.name,
        "layout": room.layout.raw(),
        "layoutsByDisplay": by_display,
        "shortcut": text(shortcut),
        "alias": text(alias),
        "windows": room.windows.iter().map(room_window_json).collect::<Vec<_>>(),
    })
}

fn room_window_json(w: &RoomWindow) -> Value {
    let f = w.unit_frame;
    json!({
        "app": w.bundle_id,
        "appName": w.app_name,
        "title": w.title,
        "frame": {"x": f.min_x(), "y": f.min_y(), "width": f.w(), "height": f.h()},
        "cell": w.cell.map(|c| json!({"column": c.column, "columns": c.columns, "row": c.row, "rows": c.rows})),
    })
}

pub fn rooms(json: &Value) -> Option<Decoded<Room>> {
    let items = json.as_array()?;
    let mut decoded = Decoded::default();
    for (index, item) in items.iter().enumerate() {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            decoded.problems.push(format!("room {} needs a “name”", index + 1));
            continue;
        };
        let label = format!("room “{name}”");
        let id = identity(item, "room", name, &label, &mut decoded);
        let mut windows = vec![];
        for (position, w) in item.get("windows").and_then(Value::as_array).cloned().unwrap_or_default().iter().enumerate() {
            let Some(bundle_id) = w.get("app").and_then(Value::as_str) else {
                decoded.problems.push(format!("{label}: window {} needs an “app”", position + 1));
                continue;
            };
            let mut window = RoomWindow::new(
                bundle_id,
                w.get("appName").and_then(Value::as_str).unwrap_or(bundle_id),
                w.get("title").and_then(Value::as_str).unwrap_or(""),
            );
            window.unit_frame = unit_frame(w.get("frame"));
            window.cell = cell(w.get("cell"));
            windows.push(window);
        }
        let mut layout = RoomLayoutKind::Auto;
        if let Some(spelled) = item.get("layout").and_then(Value::as_str) {
            match RoomLayoutKind::from_raw(spelled) {
                Some(kind) => layout = kind,
                None => decoded.problems.push(format!("{label}: no layout is called “{spelled}”")),
            }
        }
        let mut by_display = BTreeMap::new();
        if let Some(members) = item.get("layoutsByDisplay").and_then(Value::as_object) {
            for (key, value) in members {
                if let Some(kind) = value.as_str().and_then(RoomLayoutKind::from_raw) {
                    by_display.insert(key.to_lowercase(), kind);
                }
            }
        }
        let mut room = Room::new(name, windows);
        room.id = id;
        room.layout = layout;
        room.layouts_by_display = by_display;
        decoded.records.push(room);
        texts(item, id, &label, &mut decoded);
    }
    Some(decoded)
}

// MARK: - Fields

fn text(value: Option<&str>) -> Value { value.map_or(Value::Null, |s| Value::String(s.into())) }

fn spelled(d: Dimension) -> String { format!("{}{}", d.value, d.unit.suffix()) }

/// `"60%"` or `"900pt"`; a bare number reads as pixels, the unit a person means by one.
fn dimension(json: Option<&Value>) -> Option<Dimension> {
    let json = json?;
    if let Some(points) = json.as_f64() {
        return Some(Dimension::new(points.round() as i64, Unit::Points));
    }
    let spelled = json.as_str()?.trim().to_lowercase();
    for &unit in Unit::ALL {
        if let Some(number) = spelled.strip_suffix(unit.suffix()) {
            return number.trim().parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| Dimension::new(n.round() as i64, unit));
        }
    }
    None
}

/// The record's own id, or one its name always yields when the file was written without one.
fn identity<R>(item: &Value, kind: &str, name: &str, label: &str, decoded: &mut Decoded<R>) -> Uuid {
    let derived = derived_uuid(&format!("{kind}:{}", name.to_lowercase()));
    let Some(spelled) = item.get("id") else { return derived };
    match spelled.as_str().and_then(|s| Uuid::parse_str(s).ok()) {
        Some(id) => id,
        None => {
            decoded.problems.push(format!("{label}: “id” isn't a UUID, so one was derived from the name"));
            derived
        }
    }
}

fn anchor<R>(json: Option<&Value>, label: &str, decoded: &mut Decoded<R>) -> WindowLayoutAnchor {
    let Some(spelled) = json.and_then(Value::as_str) else { return WindowLayoutAnchor::Center };
    WindowLayoutAnchor::from_raw(spelled).unwrap_or_else(|| {
        decoded.problems.push(format!("{label}: no position is called “{spelled}”"));
        WindowLayoutAnchor::Center
    })
}

fn point<R>(json: Option<&Value>, label: &str, decoded: &mut Decoded<R>) -> Point {
    let Some(json) = json else { return Point::ZERO };
    match (json.get("x").and_then(Value::as_f64), json.get("y").and_then(Value::as_f64)) {
        (Some(x), Some(y)) => Point::new(x, y),
        _ => {
            decoded.problems.push(format!("{label}: “offset” needs numbers for “x” and “y”"));
            Point::ZERO
        }
    }
}

fn texts<R>(item: &Value, id: Uuid, label: &str, decoded: &mut Decoded<R>) {
    for field in ["shortcut", "alias"] {
        let target = match item.get(field) {
            None => continue,
            Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => {
                decoded.problems.push(format!("{label}: “{field}” needs quotes, or null"));
                continue;
            }
        };
        if field == "shortcut" { decoded.shortcuts.insert(id, target) } else { decoded.aliases.insert(id, target) };
    }
}

fn unit_frame(json: Option<&Value>) -> Rect {
    let n = |k: &str| json.and_then(|j| j.get(k)).and_then(Value::as_f64);
    match (n("x"), n("y"), n("width"), n("height")) {
        (Some(x), Some(y), Some(w), Some(h)) => Rect::new(x, y, w, h),
        _ => Rect::new(0.0, 0.0, 1.0, 1.0),
    }
}

fn cell(json: Option<&Value>) -> Option<Cell> {
    let i = |k: &str| json.and_then(|j| j.get(k)).and_then(Value::as_f64).filter(|v| v.fract() == 0.0).map(|v| v as i64);
    Some(Cell::new(i("column")?, i("columns")?, i("row")?, i("rows")?))
}
