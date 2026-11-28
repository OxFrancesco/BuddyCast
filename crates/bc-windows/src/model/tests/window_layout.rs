// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tests/WindowLayoutTests.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::model::custom_size::{
    CustomWindowSize, CustomWindowSizeStore, CustomWindowSizeValidationError as SizeError, Dimension, Offset, Unit,
};
use crate::model::geom::{Point, Rect, Size};
use crate::model::layout::geometry::{self, bx, describe, resolve};
use crate::model::layout::record::OFFSET_LIMIT;
use crate::model::layout::*;
use crate::model::placement::{self as engine, Axis, Screen};
use crate::model::store_file::scratch;

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(x, y, w, h) }

const MAIN: Screen = Screen { id: 1, frame: Rect::new(0., 0., 1440., 900.), visible_frame: Rect::new(0., 0., 1440., 900.) };
const RIGHT: Screen =
    Screen { id: 2, frame: Rect::new(1440., -300., 2560., 1440.), visible_frame: Rect::new(1440., -275., 2560., 1415.) };
const LEFT: Screen =
    Screen { id: 3, frame: Rect::new(-1920., -100., 1920., 1080.), visible_frame: Rect::new(-1920., -75., 1920., 1055.) };

fn display(i: i64) -> WindowLayoutDisplay { WindowLayoutDisplay::new(format!("UUID-{i}"), format!("Display {i}")) }
fn target(s: Screen, i: i64) -> WindowLayoutScreen { WindowLayoutScreen { display: display(i), screen: s } }

#[derive(Clone)]
struct E {
    bundle: &'static str,
    display: i64,
    w: f64,
    h: f64,
    anchor: WindowLayoutAnchor,
    offset: Point,
    argument: Option<&'static str>,
}

fn e() -> E {
    E { bundle: "com.example.app", display: 1, w: 1., h: 1., anchor: WindowLayoutAnchor::Center, offset: Point::ZERO, argument: None }
}

impl E {
    fn bundle(mut self, b: &'static str) -> Self {
        self.bundle = b;
        self
    }
    fn on(mut self, d: i64) -> Self {
        self.display = d;
        self
    }
    fn size(mut self, w: f64, h: f64) -> Self {
        self.w = w;
        self.h = h;
        self
    }
    fn at(mut self, a: WindowLayoutAnchor) -> Self {
        self.anchor = a;
        self
    }
    fn offset(mut self, x: f64, y: f64) -> Self {
        self.offset = Point::new(x, y);
        self
    }
    fn arg(mut self, a: &'static str) -> Self {
        self.argument = Some(a);
        self
    }
    fn build(self) -> WindowLayoutEntry {
        let mut entry = WindowLayoutEntry::new(self.bundle, display(self.display));
        entry.argument = self.argument.map(String::from);
        entry.width_fraction = self.w;
        entry.height_fraction = self.h;
        entry.anchor = self.anchor;
        entry.offset = self.offset;
        entry
    }
}

fn layout(name: &str, entries: Vec<WindowLayoutEntry>, gap: bool) -> WindowLayout {
    let mut l = WindowLayout::new(name, entries);
    l.uses_preferred_gap = gap;
    l
}

use WindowLayoutAnchor as A;

#[test]
fn record_identity() {
    let value = layout("Office", vec![e().build()], false);
    assert!(value.entry_id().starts_with("window-layout:"));
    assert_eq!(WindowLayout::id_from_entry_id(&value.entry_id()), Some(value.id));
    assert!(WindowLayout::id_from_entry_id(&format!("quicklink:{}", value.id)).is_none());
    assert!(WindowLayout::id_from_entry_id("window-layout:not-a-uuid").is_none());
    assert_eq!(value.symbol(), "rectangle.3.group");
    let mut custom = value.clone();
    custom.icon_symbol = Some("star".into());
    assert_eq!(custom.symbol(), "star");
    assert_eq!(layout("Office", vec![e().build(), e().build()], false).summary(), "2 windows");
    assert_eq!(layout("Office", vec![e().on(1).build(), e().on(2).build()], false).summary(), "2 windows · 2 displays");
    assert_eq!(layout("Office", vec![e().on(1).build(), e().on(1).build()], false).summary(), "2 windows");
    let a = WindowLayout::new("alpha", vec![e().build()]);
    let b = WindowLayout::new("Beta", vec![e().build()]);
    assert!(WindowLayout::precedes(&a, &b) && !WindowLayout::precedes(&b, &a));
}

#[test]
fn anchor_grid() {
    assert_eq!(A::ALL.len(), 9);
    let raws: std::collections::HashSet<_> = A::ALL.iter().map(|a| a.raw()).collect();
    assert_eq!(raws.len(), 9);
    let titles: std::collections::HashSet<_> = A::ALL.iter().map(|a| a.title()).collect();
    assert_eq!(titles.len(), 9);
    let b = MAIN.visible_frame;
    let size = Size::new(400., 300.);
    assert_eq!(A::TopLeft.placement().place(size, b).min_y(), b.min_y(), "top-left sits at the top edge");
    assert_eq!(A::TopLeft.placement().place(size, b).min_x(), b.min_x());
    assert_eq!(A::BottomRight.placement().place(size, b).max_y(), b.max_y());
    assert_eq!(A::Center.placement().place(size, b).mid_x(), b.mid_x());
    for &a in A::ALL {
        let p = a.placement();
        assert_eq!(A::named(p.horizontal, p.vertical), a);
    }
}

#[test]
fn resolver_exact_frames() {
    assert_eq!(resolve(&e().size(0.5, 1.).at(A::TopLeft).build(), &MAIN, 0.), Some(r(0., 0., 720., 900.)));
    assert_eq!(resolve(&e().size(0.5, 1.).at(A::TopRight).build(), &MAIN, 0.), Some(r(720., 0., 720., 900.)));
    assert_eq!(resolve(&e().build(), &MAIN, 0.), Some(MAIN.visible_frame));
    assert_eq!(resolve(&e().size(0.5, 0.5).build(), &MAIN, 0.), Some(r(360., 225., 720., 450.)));
    assert_eq!(resolve(&e().size(0.5, 0.5).at(A::BottomRight).build(), &MAIN, 0.), Some(r(720., 450., 720., 450.)));
}

#[test]
fn resolver_on_offset_displays() {
    for s in [MAIN, RIGHT, LEFT] {
        for &a in A::ALL {
            let frame = resolve(&e().size(0.5, 0.5).at(a).build(), &s, 0.).expect("resolves");
            assert!(s.visible_frame.contains_rect(&frame), "{} stays inside display {}", a.raw(), s.id);
            assert_eq!(frame.width, (s.visible_frame.width * 0.5).round());
        }
    }
}

#[test]
fn resolver_offsets() {
    assert_eq!(resolve(&e().size(0.5, 0.5).at(A::TopLeft).offset(40., 40.).build(), &MAIN, 0.), Some(r(40., 40., 720., 450.)));
    assert_eq!(
        resolve(&e().size(0.5, 0.5).at(A::BottomRight).offset(999., 999.).build(), &MAIN, 0.),
        Some(r(720., 450., 720., 450.))
    );
    assert_eq!(
        resolve(&e().size(0.5, 0.5).at(A::BottomRight).offset(-20., -20.).build(), &MAIN, 0.),
        Some(r(700., 430., 720., 450.))
    );
}

#[test]
fn resolver_degenerate_input() {
    for v in [0., -1., 2., f64::NAN, f64::INFINITY] {
        let frame = resolve(&e().size(v, v).build(), &MAIN, 0.).expect("a degenerate fraction still resolves");
        assert!(frame.width >= 1. && frame.height >= 1.);
        assert!(frame.width.is_finite() && frame.height.is_finite());
        assert!(MAIN.visible_frame.contains_rect(&frame));
    }
    for v in [f64::NAN, f64::INFINITY] {
        assert_eq!(resolve(&e().size(0.5, 0.5).offset(v, v).build(), &MAIN, 0.), Some(r(360., 225., 720., 450.)));
    }
    let empty = Screen { id: 9, frame: Rect::ZERO, visible_frame: Rect::ZERO };
    assert!(resolve(&e().build(), &empty, 0.).is_none());
}

#[test]
fn gap_arithmetic() {
    assert_eq!(resolve(&e().build(), &MAIN, 8.), Some(r(8., 8., 1424., 884.)));
    assert_eq!(bx(&MAIN, 0.), MAIN.visible_frame);
    for gap in [0., -1., f64::NAN] {
        assert_eq!(bx(&MAIN, gap), MAIN.visible_frame);
    }
    let huge = bx(&MAIN, 100_000.);
    assert!(huge.width > 0. && huge.height > 0.);
}

#[test]
fn describe_exact_anchors() {
    let b = MAIN.visible_frame;
    let size = Size::new(400., 300.);
    for &a in A::ALL {
        let c = describe(a.placement().place(size, b), &MAIN, 0.);
        assert_eq!(c.anchor, a);
        assert_eq!(c.offset, Point::ZERO);
        assert_eq!(c.width_fraction, size.width / b.width);
    }
}

fn entry_from(capture: geometry::Capture, d: i64) -> WindowLayoutEntry {
    let mut entry = e().size(capture.width_fraction, capture.height_fraction).at(capture.anchor).build();
    entry.offset = capture.offset;
    entry.display = display(d);
    entry
}

#[test]
fn round_trip() {
    let mut checked = 0;
    let mut problems = vec![];
    for s in [MAIN, RIGHT, LEFT] {
        for gap in [0., 8., 64.] {
            let b = bx(&s, gap);
            let mut frames = vec![b, Rect::from_origin_size(b.origin(), Size::new(1., 1.))];
            for &a in A::ALL {
                frames.push(a.placement().place(Size::new(400., 300.), b));
            }
            for dx in [0., 0.25, 0.5, 0.75, 1.] {
                for dy in [0., 0.25, 0.5, 0.75, 1.] {
                    let size = Size::new(517., 331.);
                    frames.push(r(
                        (b.min_x() + (b.width - size.width) * dx).round(),
                        (b.min_y() + (b.height - size.height) * dy).round(),
                        size.width,
                        size.height,
                    ));
                }
            }
            for frame in frames.into_iter().map(engine::rounded).filter(|f| b.contains_rect(f)) {
                checked += 1;
                let resolved = resolve(&entry_from(describe(frame, &s, gap), s.id), &s, gap);
                if resolved != Some(frame) {
                    problems.push(format!("{frame:?} on {} gap {gap} → {resolved:?}", s.id));
                }
            }
        }
    }
    assert!(checked > 200);
    assert!(problems.is_empty(), "{problems:#?}");
    let half = r(100.5, 200.5, 400., 300.);
    assert_eq!(resolve(&entry_from(describe(half, &MAIN, 0.), 1), &MAIN, 0.), Some(engine::rounded(half)));
}

#[test]
fn nearest_anchor_choice() {
    let b = MAIN.visible_frame;
    let size = Size::new(400., 300.);
    let c = describe(r(b.min_x() + 1., b.min_y(), size.width, size.height), &MAIN, 0.);
    assert_eq!(c.anchor, A::TopLeft);
    assert_eq!(c.offset, Point::new(1., 0.));
    let right = r(b.max_x() - size.width, b.mid_y() - size.height / 2., size.width, size.height);
    assert_eq!(describe(right, &MAIN, 0.).anchor, A::Right);
    for dy in (0..=600).step_by(50) {
        let f = r(b.min_x(), b.min_y() + dy as f64, size.width, size.height);
        assert_eq!(describe(f, &MAIN, 0.).anchor.placement().horizontal, Axis::Min);
    }
}

#[test]
fn plan_skips_absent_displays() {
    let value = layout("Office", vec![e().on(1).build(), e().on(2).build()], false);
    let plan = WindowLayoutPlan::make(&value, &[target(MAIN, 1)], &[], 0.);
    assert_eq!(plan.placements.len(), 1);
    assert_eq!(plan.skipped.len(), 1);
    assert_eq!(plan.skipped[0].reason, Skip::DisplayDisconnected { name: "Display 2".into() });
    assert_eq!(plan.skipped_summary().as_deref(), Some("1 display not connected"));
    let none = WindowLayoutPlan::make(&value, &[], &[], 0.);
    assert!(none.placements.is_empty());
    assert_eq!(none.skipped_summary().as_deref(), Some("2 displays not connected"));
}

#[test]
fn plan_binds_windows() {
    let value = layout(
        "Office",
        vec![e().size(0.5, 1.).at(A::TopLeft).build(), e().size(0.5, 1.).at(A::TopRight).build()],
        false,
    );
    let left = WindowLayoutWindow::new(1, "com.example.app", r(0., 0., 720., 900.));
    let right = WindowLayoutWindow::new(2, "com.example.app", r(720., 0., 720., 900.));
    let screens = [target(MAIN, 1)];
    let plan = WindowLayoutPlan::make(&value, &screens, &[left.clone(), right.clone()], 0.);
    assert_eq!(plan.placements.len(), 2);
    assert_eq!(plan.placements[0].source, Source::Existing { handle: 1 });
    assert_eq!(plan.placements[1].source, Source::Existing { handle: 2 });
    assert_eq!(WindowLayoutPlan::make(&value, &screens, &[right.clone(), left.clone()], 0.), plan);
    let cold = WindowLayoutPlan::make(&value, &screens, &[], 0.);
    assert_eq!(cold.opens().len(), 1);
    assert_eq!(cold.skipped[0].reason, Skip::DuplicateTarget);
    let partial = WindowLayoutPlan::make(&value, &screens, &[left.clone()], 0.);
    assert_eq!(partial.placements.iter().map(|p| p.source).collect::<Vec<_>>(), vec![Source::Existing { handle: 1 }, Source::Launch]);
    let arguments =
        layout("Office", vec![e().arg("~/Documents").build(), e().arg("~/Downloads").build(), e().arg("~/Documents").build()], false);
    let opened = WindowLayoutPlan::make(&arguments, &screens, &[left], 0.);
    assert_eq!(opened.opens().len(), 2);
    assert!(opened.skipped.len() == 1 && opened.skipped[0].reason == Skip::DuplicateTarget);
}

#[test]
fn plan_shape() {
    let plan = WindowLayoutPlan::make(&layout("Office", vec![e().build()], true), &[target(MAIN, 1)], &[], 16.);
    assert_eq!(plan.placements[0].screen_id, MAIN.id);
    assert_eq!(plan.placements[0].canvas, bx(&MAIN, 16.));
    let ignored = WindowLayoutPlan::make(&layout("Office", vec![e().build()], false), &[target(MAIN, 1)], &[], 16.);
    assert_eq!(ignored.placements[0].frame, MAIN.visible_frame);
    let mixed = WindowLayout::new(
        "Office",
        vec![WindowLayoutEntry::new("com.example.app", WindowLayoutDisplay::new("uuid-1", "Display 1"))],
    );
    assert_eq!(WindowLayoutPlan::make(&mixed, &[target(MAIN, 1)], &[], 0.).placements.len(), 1, "matching ignores case");
}

#[test]
fn plan_frontmost() {
    let first = e().on(1).build();
    let absent = e().bundle("com.example.other").on(2).build();
    let duplicate = e().build();
    let screens = [target(MAIN, 1)];
    let frontmost = |id: Option<Uuid>| {
        let mut l = WindowLayout::new("Office", vec![first.clone(), absent.clone(), duplicate.clone()]);
        l.frontmost_entry_id = id;
        WindowLayoutPlan::make(&l, &screens, &[], 0.).frontmost_entry_id
    };
    assert_eq!(frontmost(Some(first.id)), Some(first.id));
    assert_eq!(frontmost(None), None);
    assert_eq!(frontmost(Some(absent.id)), None);
    assert_eq!(frontmost(Some(duplicate.id)), None);
    assert_eq!(frontmost(Some(Uuid::new_v4())), None);
}

#[test]
fn codable_round_trip() {
    let marked = e().bundle("com.example.other").on(2).arg("https://example.com").build();
    let mut value = WindowLayout::new(
        "Office",
        vec![e().size(0.25, 0.75).at(A::BottomLeft).offset(-8., 12.).build(), marked.clone()],
    );
    value.icon_symbol = Some("star".into());
    value.uses_preferred_gap = false;
    value.frontmost_entry_id = Some(marked.id);
    let data = serde_json::to_string(&value).unwrap();
    assert_eq!(serde_json::from_str::<WindowLayout>(&data).unwrap(), value);
    for &a in A::ALL {
        let data = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<A>(&data).unwrap(), a);
    }
    let minimal = r#"[{"name": "Bare", "entries": [{"bundleID": "com.example.app", "display": {"uuid": "UUID-1"}}]}]"#;
    let bare: Vec<WindowLayout> = serde_json::from_str(minimal).unwrap();
    let first = &bare[0];
    let only = &first.entries[0];
    assert!(first.uses_preferred_gap);
    assert!(first.frontmost_entry_id.is_none());
    assert!(only.width_fraction == 1. && only.height_fraction == 1.);
    assert_eq!(only.anchor, A::Center);
    assert_eq!(only.offset, Point::ZERO);
    assert_eq!(only.display.name, "Display");
}

#[test]
fn store_crud() {
    let mut store = WindowLayoutStore::open(scratch("layouts.json"));
    let entries = vec![e().build(), e().bundle("com.example.other").build()];
    let mut draft = WindowLayout::new("Office", entries.clone());
    draft.frontmost_entry_id = Some(entries[1].id);
    let office = store.add(draft).unwrap();
    assert_eq!(store.layouts().iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Office"]);
    assert_eq!(store.layout(office.id).unwrap().name, "Office");
    assert_eq!(store.layout_for_entry_id(&office.entry_id()).unwrap().id, office.id);
    let mut renamed = office.clone();
    renamed.name = "Desk".into();
    store.update(renamed).unwrap();
    assert_eq!(store.layouts()[0].name, "Desk");
    assert!(store.layout(office.id).is_some());
    let copy = store.duplicate(office.id).unwrap().unwrap();
    assert_ne!(copy.id, office.id);
    assert_eq!(copy.name, "Desk Copy");
    assert_ne!(copy.entries[0].id, office.entries[0].id);
    assert_eq!(copy.frontmost_entry_id, Some(copy.entries[1].id));
    assert_eq!(store.remove(copy.id).map(|l| l.id), Some(copy.id));
    assert_eq!(store.layouts().len(), 1);
    assert!(store.remove(Uuid::new_v4()).is_none());
    let changes = Arc::new(Mutex::new(0));
    let counter = changes.clone();
    store.set_on_change(Box::new(move |_| *counter.lock().unwrap() += 1));
    store.update(store.layouts()[0].clone()).unwrap();
    assert_eq!(*changes.lock().unwrap(), 0, "committing an unchanged record notifies nobody");
}

#[test]
fn store_validation() {
    use WindowLayoutValidationError as Err;
    let mut store = WindowLayoutStore::open(scratch("layouts.json"));
    for name in ["", "   "] {
        assert_eq!(store.add(layout(name, vec![e().build()], false)).unwrap_err(), Err::EmptyName);
    }
    assert_eq!(store.add(layout("Bad\0Name", vec![e().build()], false)).unwrap_err(), Err::InvalidCharacter);
    assert_eq!(store.add(layout("Empty", vec![], false)).unwrap_err(), Err::NoEntries);
    store.add(layout("Office", vec![e().build()], false)).unwrap();
    assert_eq!(store.add(layout("OFFICE", vec![e().build()], false)).unwrap_err(), Err::DuplicateName);
}

#[test]
fn store_sanitization() {
    let shared = Uuid::new_v4();
    let dropped = Uuid::new_v4();
    let with_id = |id, name: &str, entries| {
        let mut l = WindowLayout::new(name, entries);
        l.id = id;
        l
    };
    let mut bad = WindowLayoutEntry::new("  ", display(1));
    bad.id = dropped;
    let mut clamped = WindowLayout::new("Clamped", vec![e().size(9., -3.).offset(f64::NAN, 1e12).build(), bad]);
    clamped.frontmost_entry_id = Some(dropped);
    let hostile = vec![
        with_id(shared, "Office", vec![e().build()]),
        with_id(shared, "Second", vec![e().build()]),
        WindowLayout::new("office", vec![e().build()]),
        WindowLayout::new("  ", vec![e().build()]),
        WindowLayout::new("Empty", vec![]),
        clamped,
    ];
    let mut store = WindowLayoutStore::open(scratch("layouts.json"));
    assert_eq!(store.replace(hostile), 2);
    assert_eq!(store.layouts().iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Clamped", "Office"]);
    let clamped = store.layouts().iter().find(|l| l.name == "Clamped").unwrap();
    assert_eq!(clamped.entries.len(), 1);
    assert!(clamped.frontmost_entry_id.is_none());
    let only = &clamped.entries[0];
    assert_eq!(only.width_fraction, 1.);
    assert_eq!(only.height_fraction, 0.);
    assert_eq!(only.offset.x, 0.);
    assert_eq!(only.offset.y, OFFSET_LIMIT);
}

#[test]
fn store_persistence() {
    let path = scratch("layouts.json");
    let stored = {
        let mut store = WindowLayoutStore::open(path.clone());
        let mut draft = WindowLayout::new("Office", vec![e().size(0.5, 0.25).at(A::BottomRight).build()]);
        draft.icon_symbol = Some("star".into());
        draft.uses_preferred_gap = false;
        store.add(draft).unwrap()
    };
    let reopened = WindowLayoutStore::open(path);
    assert_eq!(reopened.layouts(), [stored]);
}

#[test]
fn store_reload() {
    let path = scratch("layouts.json");
    let mut writer = WindowLayoutStore::open(path.clone());
    let mut reader = WindowLayoutStore::open(path);
    let changes = Arc::new(Mutex::new(0));
    let counter = changes.clone();
    reader.set_on_change(Box::new(move |_| *counter.lock().unwrap() += 1));
    writer.add(layout("Office", vec![e().build()], false)).unwrap();
    reader.reload();
    assert_eq!(reader.layouts(), writer.layouts());
    reader.reload();
    assert_eq!(*changes.lock().unwrap(), 1);

    let size_path = scratch("sizes.json");
    let mut sizes = CustomWindowSizeStore::open(size_path.clone());
    let mut size_reader = CustomWindowSizeStore::open(size_path);
    sizes.add(custom("Wide")).unwrap();
    size_reader.reload();
    assert_eq!(size_reader.sizes(), sizes.sizes());
}

#[test]
fn fuzz_sweep() {
    let mut checked = 0;
    let mut problems = vec![];
    for s in [MAIN, RIGHT, LEFT] {
        for gap in [0., 2., 64., -1., f64::NAN, 1e6] {
            let b = bx(&s, gap);
            for &a in A::ALL {
                for fr in [0., 0.05, 0.5, 1., 2., -1., f64::NAN, f64::INFINITY] {
                    for off in [0., 40., -40., 1e9, f64::NAN] {
                        let mut item = e().size(fr, fr).at(a).offset(off, off).build();
                        item.display = display(s.id);
                        let label = format!("{}/{gap}/{}/{fr}/{off}", s.id, a.raw());
                        let Some(frame) = resolve(&item, &s, gap) else {
                            problems.push(format!("nil: {label}"));
                            continue;
                        };
                        checked += 1;
                        if ![frame.x, frame.y, frame.width, frame.height].iter().all(|v| v.is_finite()) {
                            problems.push(format!("non-finite: {label}"));
                        }
                        if frame.width < 1. || frame.height < 1. {
                            problems.push(format!("collapsed: {label}"));
                        }
                        if !b.inset_by(-0.5, -0.5).contains_rect(&frame) {
                            problems.push(format!("outside the box: {label}"));
                        }
                        if resolve(&item, &s, gap) != Some(frame) {
                            problems.push(format!("non-deterministic: {label}"));
                        }
                        let c = describe(frame, &s, gap);
                        let mut again = item.clone();
                        again.width_fraction = c.width_fraction;
                        again.height_fraction = c.height_fraction;
                        again.anchor = c.anchor;
                        again.offset = c.offset;
                        if resolve(&again, &s, gap) != Some(frame) {
                            problems.push(format!("drifts on describe/resolve: {label}"));
                        }
                        if c.width_fraction < 0. || c.width_fraction > 1. || !c.offset.x.is_finite() {
                            problems.push(format!("capture out of range: {label}"));
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 1000);
    assert!(problems.is_empty(), "{:#?}", &problems[..problems.len().min(10)]);
}

// MARK: - Custom sizes

fn custom(name: &str) -> CustomWindowSize {
    let mut s = CustomWindowSize::new(name);
    s.width = Dimension::new(1200, Unit::Points);
    s.height = Dimension::new(800, Unit::Points);
    s
}

fn sized(w: Dimension, h: Dimension, anchor: A, offset: Offset) -> CustomWindowSize {
    let mut s = custom("Wide");
    s.width = w;
    s.height = h;
    s.anchor = anchor;
    s.offset = offset;
    s
}

fn pt(v: i64) -> Dimension { Dimension::new(v, Unit::Points) }
fn pc(v: i64) -> Dimension { Dimension::new(v, Unit::Percent) }

#[test]
fn custom_size_record() {
    let value = sized(pt(1200), pt(800), A::Center, Offset::new(12, -34));
    assert!(value.entry_id().starts_with("window-size:"));
    assert_eq!(CustomWindowSize::id_from_entry_id(&value.entry_id()), Some(value.id));
    assert!(CustomWindowSize::id_from_entry_id(&WindowLayout::new("x", vec![]).entry_id()).is_none());
    assert_eq!(sized(pt(1200), pc(60), A::Center, Offset::ZERO).summary(), "1200 pt × 60% · Center");
    assert_eq!(sized(pt(1200), pt(800), A::Center, Offset::new(20, -10)).summary(), "1200 pt × 800 pt · Center · Offset 20, -10 pt");
    assert!(CustomWindowSize::precedes(&custom("alpha"), &custom("Beta")));
    let data = serde_json::to_value(&value).unwrap();
    assert_eq!(serde_json::from_value::<CustomWindowSize>(data.clone()).unwrap(), value);
    let mut legacy = data;
    legacy.as_object_mut().unwrap().remove("offset");
    assert_eq!(serde_json::from_value::<CustomWindowSize>(legacy).unwrap().offset, Offset::ZERO);
}

#[test]
fn custom_size_dimensions() {
    assert_eq!(pc(0).value, 1);
    assert_eq!(pc(250).value, 100);
    assert_eq!(pt(99_999).value, 16_000);
    assert_eq!(pt(-5).value, 1);
    assert_eq!(pt(1200).length(1000.), 1000.);
    assert_eq!(pc(1).length(50.), 1.);
    assert_eq!(pc(25).length(1440.), 360.);
    assert_eq!(pc(50).converted(Unit::Points, 1440.), pt(720));
    assert_eq!(pt(720).converted(Unit::Percent, 1440.), pc(50));
    assert_eq!(pt(3000).converted(Unit::Percent, 1440.), pc(100));
    assert_eq!(pc(40).converted(Unit::Percent, 1440.), pc(40));
    assert_eq!(pc(40).converted(Unit::Points, 0.), pt(40));
}

#[test]
fn custom_size_frames() {
    let v = MAIN.visible_frame;
    let z = Offset::ZERO;
    assert_eq!(custom("Wide").frame(v, 0.), Some(r(120., 50., 1200., 800.)));
    assert_eq!(sized(pc(50), pc(50), A::TopLeft, z).frame(v, 0.), Some(r(0., 0., 720., 450.)));
    assert_eq!(sized(pt(5000), pt(5000), A::Center, z).frame(v, 0.), Some(v));
    assert_eq!(sized(pc(50), pc(50), A::BottomRight, z).frame(v, 10.), Some(r(720., 450., 710., 440.)));
    assert_eq!(sized(pt(1000), pt(500), A::Right, z).frame(RIGHT.visible_frame, 0.), Some(r(3000., 183., 1000., 500.)));
    assert_eq!(sized(pt(1200), pt(800), A::Left, z).frame(LEFT.visible_frame, 0.), Some(r(-1920., 53., 1200., 800.)));
    assert_eq!(sized(pt(1200), pt(800), A::Center, Offset::new(30, -20)).frame(v, 0.), Some(r(150., 30., 1200., 800.)));
    assert_eq!(sized(pt(1200), pt(800), A::TopLeft, Offset::new(-50, 4000)).frame(v, 0.), Some(r(0., 100., 1200., 800.)));
    assert!(custom("Wide").frame(r(0., 0., 0., 900.), 0.).is_none());
    for &a in A::ALL {
        for gap in [0., 8., f64::NAN, 1e6] {
            let frame = sized(pt(1200), pt(800), a, z).frame(v, gap).expect("resolves");
            assert!(v.contains_rect(&frame) && frame.width >= 1. && frame.height >= 1.);
        }
    }
}

#[test]
fn custom_size_placement() {
    let screens = [MAIN, RIGHT];
    let window = r(2000., 100., 400., 300.);
    let p = sized(pt(1200), pt(800), A::TopRight, Offset::ZERO).placement(window, &screens, 0.).unwrap();
    assert_eq!(p.screen_id, RIGHT.id);
    assert!(p.resizes);
    assert_eq!(p.anchor, A::TopRight.placement());
    assert_eq!(p.frame, r(2800., -275., 1200., 800.));
    assert!(custom("Wide").placement(window, &[], 0.).is_none());
}

#[test]
fn custom_size_store() {
    let mut store = CustomWindowSizeStore::open(scratch("sizes.json"));
    let changes = Arc::new(Mutex::new(0));
    let counter = changes.clone();
    store.set_on_change(Box::new(move |_| *counter.lock().unwrap() += 1));
    let wide = store.add(custom("  Wide  ")).unwrap();
    assert_eq!(wide.name, "Wide");
    assert_eq!(store.size(wide.id), Some(&wide));
    assert_eq!(*changes.lock().unwrap(), 1);
    assert_eq!(store.add(custom("wide")).unwrap_err(), SizeError::DuplicateName);
    assert_eq!(store.add(custom("   ")).unwrap_err(), SizeError::EmptyName);
    assert_eq!(store.add(custom("Bad\0Name")).unwrap_err(), SizeError::InvalidCharacter);
    let mut edited = wide.clone();
    edited.name = "Narrow".into();
    edited.width = pc(40);
    store.update(edited.clone()).unwrap();
    assert_eq!(store.sizes(), [edited.clone()]);
    assert!(store.update(edited.clone()).is_ok(), "renaming to its own name is allowed");
    store.add(custom("Alpha")).unwrap();
    assert_eq!(store.sizes().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Alpha", "Narrow"]);
    assert_eq!(store.remove(edited.id), Some(edited.clone()));
    assert!(store.remove(edited.id).is_none());

    let mut out_of_range = custom("Imported");
    out_of_range.width.value = 0;
    out_of_range.height.value = 400;
    out_of_range.height.unit = Unit::Percent;
    out_of_range.offset.x = -99_999;
    let mut twin = CustomWindowSize::new("Twin");
    twin.id = out_of_range.id;
    let count = store.replace(vec![out_of_range, twin, custom(""), custom("imported")]);
    assert_eq!(count, 1);
    assert_eq!(store.sizes()[0].width.value, 1);
    assert_eq!(store.sizes()[0].height.value, 100);
    assert_eq!(store.sizes()[0].offset.x, -4000);
}

#[test]
fn custom_size_persistence() {
    let path = scratch("sizes.json");
    let stored = {
        let mut store = CustomWindowSizeStore::open(path.clone());
        store.add(sized(pc(70), pt(800), A::BottomLeft, Offset::ZERO)).unwrap()
    };
    assert_eq!(CustomWindowSizeStore::open(path).sizes(), [stored]);
}
