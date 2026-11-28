// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tests/WindowFileTests.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::collections::{BTreeMap, HashMap};

use serde_json::json;

use crate::model::command::CommandId::{self, *};
use crate::model::custom_size::{CustomWindowSize, Dimension, Offset, Unit};
use crate::model::file_format as f;
use crate::model::geom::{Point, Rect};
use crate::model::layout::{WindowLayout, WindowLayoutAnchor as A, WindowLayoutDisplay, WindowLayoutEntry};
use crate::model::room::{Cell, Room, RoomLayoutKind, RoomWindow};

#[test]
fn command_shortcuts() {
    let json = f::command_shortcuts_json(&HashMap::from([(LeftHalf, "ctrl+option+left".to_string())]));
    let members = json.as_object().unwrap();
    assert_eq!(members.len(), CommandId::ALL.len());
    assert_eq!(members.keys().next().map(String::as_str), Some(CommandId::ALL[0].raw()));
    assert_eq!(json["left-half"], "ctrl+option+left");
    assert_eq!(json["right-half"], serde_json::Value::Null);
    let decoded = f::command_shortcuts(&json).unwrap();
    assert_eq!(decoded.texts[&LeftHalf].as_deref(), Some("ctrl+option+left"));
    assert_eq!(decoded.texts[&RightHalf], None);
    assert!(decoded.problems.is_empty());
    let edited = f::command_shortcuts(&json!({"left-half": 1, "no-such-command": "cmd+k"})).unwrap();
    assert!(!edited.texts.contains_key(&LeftHalf));
    assert_eq!(edited.texts.get(&RightHalf), Some(&None));
    assert_eq!(edited.problems.len(), 2);
    assert!(f::command_shortcuts(&json!([])).is_none());
}

#[test]
fn command_aliases() {
    let json = f::command_aliases_json(&HashMap::from([(LeftHalf, "lh".to_string())]));
    assert_eq!(json.as_object().unwrap().keys().collect::<Vec<_>>(), ["left-half"]);
    assert_eq!(f::command_aliases(&json).unwrap().texts[&LeftHalf].as_deref(), Some("lh"));
    let edited = f::command_aliases(&json!({"left-half": true})).unwrap();
    assert!(!edited.texts.contains_key(&LeftHalf) && edited.problems.len() == 1);
}

#[test]
fn custom_sizes() {
    let mut size = CustomWindowSize::new("Reading");
    size.width = Dimension::new(60, Unit::Percent);
    size.height = Dimension::new(900, Unit::Points);
    size.anchor = A::BottomLeft;
    size.offset = Offset::new(10, -20);
    let json = f::custom_size_json(&size, Some("hyper+r"), Some("rd"));
    assert!(json["width"] == "60%" && json["height"] == "900pt");
    assert_eq!(json["id"], size.id.hyphenated().to_string());
    let decoded = f::custom_sizes(&json!([json])).unwrap();
    assert_eq!(decoded.records, [size.clone()]);
    assert_eq!(decoded.shortcuts, HashMap::from([(size.id, Some("hyper+r".to_string()))]));
    assert_eq!(decoded.aliases, HashMap::from([(size.id, Some("rd".to_string()))]));

    let hand = json!([
        {"name": "Tall", "width": "50 %", "height": 800},
        {"name": "Wide", "width": "wide", "height": "50%"},
        {"name": "Odd", "width": "40%", "height": "40%", "position": "middle"}
    ]);
    let first = f::custom_sizes(&hand).unwrap();
    let second = f::custom_sizes(&hand).unwrap();
    assert_eq!(first.records[0].id, second.records[0].id);
    assert!(first.records[0].width == Dimension::new(50, Unit::Percent) && first.records[0].height == Dimension::new(800, Unit::Points));
    assert_eq!(first.records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Tall", "Odd"]);
    assert!(first.shortcuts.is_empty() && first.aliases.is_empty());
    assert!(first.records.last().unwrap().anchor == A::Center && first.problems.len() == 2);
}

#[test]
fn layouts() {
    let display = WindowLayoutDisplay::new("37D8832A-0000", "Built-in");
    let mut editor = WindowLayoutEntry::new("com.example.editor", display.clone());
    editor.argument = Some("~/Code".into());
    editor.width_fraction = 2.0 / 3.0;
    editor.anchor = A::Left;
    editor.offset = Point::new(4., -2.);
    let mut browser = WindowLayoutEntry::new("com.example.browser", display);
    browser.width_fraction = 1.0 / 3.0;
    browser.anchor = A::Right;
    let mut layout = WindowLayout::new("Coding", vec![editor, browser.clone()]);
    layout.icon_symbol = Some("star".into());
    layout.uses_preferred_gap = false;
    layout.frontmost_entry_id = Some(browser.id);
    let json = f::layout_json(&layout, None, None);
    assert_eq!(json["apps"][0]["display"]["id"], "37D8832A-0000");
    let decoded = f::layouts(&json!([json])).unwrap();
    let read = &decoded.records[0];
    assert!(read.id == layout.id && read.name == "Coding");
    assert!(read.icon_symbol.as_deref() == Some("star") && !read.uses_preferred_gap);
    assert_eq!(read.entries.iter().map(|e| e.bundle_id.as_str()).collect::<Vec<_>>(), ["com.example.editor", "com.example.browser"]);
    assert_eq!(read.entries[0].width_fraction, 2.0 / 3.0);
    assert_eq!(read.entries[0].argument.as_deref(), Some("~/Code"));
    assert_eq!(read.entries[0].offset, Point::new(4., -2.));
    assert_eq!(read.entries[1].anchor, A::Right);
    assert_eq!(read.frontmost_entry_id, Some(read.entries[1].id));
    assert_eq!(f::layouts(&json!([json])).unwrap().records, decoded.records);
    assert_eq!(decoded.shortcuts, HashMap::from([(layout.id, None)]));
    assert_eq!(decoded.aliases, HashMap::from([(layout.id, None)]));
    let broken = f::layouts(&json!([{"name": "Half", "apps": [{"app": "com.example.a"}]}])).unwrap();
    assert!(broken.records[0].entries.is_empty());
    assert_eq!(broken.problems.len(), 1);
}

#[test]
fn rooms() {
    let mut window = RoomWindow::new("com.example.notes", "Notes", "Draft");
    window.window_id = Some(42);
    window.unit_frame = Rect::new(0., 0., 0.6, 1.);
    window.cell = Some(Cell::new(0, 8, 0, 12));
    let mut room = Room::new("Writing", vec![window]);
    room.layout = RoomLayoutKind::Focus;
    room.layouts_by_display = BTreeMap::from([("abc".to_string(), RoomLayoutKind::Columns)]);
    room.last_entered_at = Some(100.);
    let json = f::room_json(&room, Some("ctrl+option+w"), Some("wr"));
    assert!(!json["windows"][0].as_object().unwrap().contains_key("windowID"));
    assert!(json.get("lastEnteredAt").is_none());
    let decoded = f::rooms(&json!([json])).unwrap();
    let mut expected = room.clone();
    expected.last_entered_at = None;
    expected.windows[0].window_id = None;
    assert_eq!(decoded.records, [expected]);
    assert_eq!(decoded.shortcuts, HashMap::from([(room.id, Some("ctrl+option+w".to_string()))]));
    assert_eq!(decoded.aliases, HashMap::from([(room.id, Some("wr".to_string()))]));
    let edited = f::rooms(&json!([
        {"name": "Later", "layout": "someday", "windows": [{"app": "a"}]},
        {"windows": []}
    ]))
    .unwrap();
    assert_eq!(edited.records[0].layout, RoomLayoutKind::Auto);
    assert_eq!(edited.records.len(), 1);
    assert_eq!(edited.problems.len(), 2);
    let typed = f::rooms(&json!([{"name": "Typed", "alias": 3}])).unwrap();
    assert!(typed.aliases.is_empty() && typed.problems.len() == 1);
}

#[test]
fn derived_identity_is_stable_v8() {
    let a = f::derived_uuid("layout:office");
    assert_eq!(a, f::derived_uuid("layout:office"));
    assert_eq!(a.get_version_num(), 8);
}
