// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tests/WindowSwitchTests.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use crate::model::switcher::*;

fn entry(handle: i64, app: &str, title: &str, minimized: bool, rank: i64) -> WindowSwitchEntry {
    WindowSwitchEntry {
        handle,
        app_name: app.into(),
        bundle_id: format!("com.example.{}", app.to_lowercase()),
        icon: None,
        title: title.into(),
        is_minimized: minimized,
        app_rank: rank,
    }
}

fn e(handle: i64) -> WindowSwitchEntry { entry(handle, "Safari", "Window", false, 0) }

fn ranked(entries: &[WindowSwitchEntry], query: &str) -> Vec<i64> {
    rank(entries, query, &basic_relevance).iter().map(|e| e.handle).collect()
}

#[test]
fn identity() { assert_eq!(e(7).id(), "7") }

#[test]
fn display_title() {
    assert_eq!(entry(0, "Safari", "Notes.md", false, 0).display_title(), "Notes.md");
    assert_eq!(entry(0, "Preview", "", false, 0).display_title(), "Preview");
    assert_eq!(entry(0, "Preview", "   ", false, 0).display_title(), "Preview");
}

#[test]
fn search_mapping() {
    let aliases = entry(0, "Safari", "Inbox", false, 0).search_fields();
    assert!(aliases.iter().any(|a| a.text == "Inbox" && a.role == SearchRole::Name));
    assert!(aliases.iter().any(|a| a.text == "Safari" && a.role == SearchRole::Owner));
}

#[test]
fn ordering() {
    let list = sorted(&[
        entry(0, "Mail", "Window", false, 2),
        entry(1, "Safari", "Window", true, 0),
        entry(2, "Safari", "Window", false, 0),
        entry(3, "Safari", "Window", false, 0),
        entry(4, "Zed", "Window", false, i64::MAX),
    ]);
    assert_eq!(list.iter().map(|e| e.handle).collect::<Vec<_>>(), [2, 3, 0, 4, 1]);
}

#[test]
fn ordering_is_total() {
    let entries: Vec<_> =
        (0..12).map(|i| entry(i, ["Mail", "Safari", "Zed"][i as usize % 3], "Window", i % 4 == 0, i % 3)).collect();
    let once = sorted(&entries);
    let mut reversed = entries.clone();
    reversed.reverse();
    let twice = sorted(&reversed);
    assert_eq!(once, twice);
    let mut handles: Vec<_> = once.iter().map(|e| e.handle).collect();
    handles.sort();
    assert_eq!(handles, (0..12).collect::<Vec<_>>());
    let split = once.iter().position(|e| e.is_minimized).unwrap_or(once.len());
    assert!(once[split..].iter().all(|e| e.is_minimized));
}

#[test]
fn switchable() {
    assert!(is_switchable(true, false, || true));
    assert!(is_switchable(true, true, || true));
    assert!(is_switchable(false, true, || true));
    assert!(!is_switchable(false, false, || true));
    assert!(!is_switchable(false, true, || false));
}

#[test]
fn ranking() {
    let entries = [entry(0, "Mail", "Drafts", false, 0), entry(1, "Safari", "Inbox", false, 0), entry(2, "Safari", "Inbox archive", false, 0)];
    assert_eq!(ranked(&entries, ""), [0, 1, 2]);
    assert_eq!(ranked(&entries, "Inbox").first(), Some(&1));
    assert_eq!(ranked(&entries, "Safari"), [1, 2]);
    assert!(ranked(&entries, "zzz").is_empty());
}

#[test]
fn ranking_limit() {
    let entries: Vec<_> = (0..(RESULT_LIMIT as i64 + 50)).map(|i| entry(i, "Safari", &format!("Tab {i}"), false, 0)).collect();
    assert_eq!(ranked(&entries, "").len(), RESULT_LIMIT);
    assert_eq!(ranked(&entries, "Tab").len(), RESULT_LIMIT);
}
