// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tests/WindowRoomTests.swift`
// (Copyright (C) 2026 Abue Ammar), itself adapted from Rooms by Sara Gordić (MIT,
// https://github.com/saragordic/rooms/blob/main/LICENSE). Modified for BuddyCast, 2026-11-28.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::model::geom::{Point, Rect, Size};
use crate::model::layout::{WindowLayoutDisplay, WindowLayoutScreen};
use crate::model::placement::Screen;
use crate::model::room::engine::{self, Area, PEEK, USABLE};
use crate::model::room::grid::{self, Cell};
use crate::model::room::*;
use crate::model::store_file::scratch;

use RoomLayoutKind as K;

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(x, y, w, h) }
fn sz(w: f64, h: f64) -> Size { Size::new(w, h) }

const GAP: f64 = 16.;
const AREA: Rect = Rect::new(0., 37., 1728., 1080.);
const LAPTOP: Rect = Rect::new(0., 33., 1728., 1000.);
const MONITOR: Rect = Rect::new(0., 25., 2560., 1390.);
const TYPICAL: [Size; 4] = [Size::ZERO, Size::new(360., 360.), Size::new(606., 454.), Size::new(600., 400.)];

fn canvas(v: Rect) -> Rect { Area::new(v, GAP).canvas }
fn frames(count: usize, kind: K, v: Rect) -> Vec<Rect> { engine::frames(count, kind, v, GAP, &[]) }
fn framesm(count: usize, kind: K, v: Rect, m: &[Size]) -> Vec<Rect> { engine::frames(count, kind, v, GAP, m) }

fn overlapping(frames: &[Rect]) -> bool {
    for i in 0..frames.len() {
        for j in i + 1..frames.len() {
            let s = frames[i].intersection(&frames[j]);
            if !s.is_null() && s.width > 0. && s.height > 0. {
                return true;
            }
        }
    }
    false
}

fn inside(frames: &[Rect], bx: Rect) -> bool { frames.iter().all(|f| bx.inset_by(-1., -1.).contains_rect(f)) }

fn screen(v: Rect, uuid: &str) -> WindowLayoutScreen {
    WindowLayoutScreen { display: WindowLayoutDisplay::new(uuid, uuid), screen: Screen { id: 1, frame: v, visible_frame: v } }
}

fn live(handle: i64, bundle: &str, title: &str, id: Option<u64>) -> RoomLiveWindow {
    RoomLiveWindow::new(handle, bundle, title, id, r(100., 100., 800., 600.))
}

fn live_at(handle: i64, bundle: &str, title: &str, id: Option<u64>, frame: Rect) -> RoomLiveWindow {
    RoomLiveWindow::new(handle, bundle, title, id, frame)
}

fn window(bundle: &str, title: &str, id: Option<u64>) -> RoomWindow {
    let mut w = RoomWindow::new(bundle, bundle, title);
    w.window_id = id;
    w
}

fn none() -> HashSet<u64> { HashSet::new() }

/// A deterministic sample of rooms: 1…6 windows mixing real apps' minimum sizes.
fn every_room(mut check: impl FnMut(Rect, Vec<Size>)) {
    let sizes = [sz(900., 600.), sz(606., 454.), sz(600., 400.), sz(360., 360.), Size::ZERO];
    for visible in [r(0., 33., 1728., 1084.), r(0., 25., 3360., 1385.)] {
        for count in 1..=6u64 {
            for seed in 0..60u64 {
                let mut value = seed * 7919 + count;
                let minimums = (0..count)
                    .map(|_| {
                        value = value.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        sizes[((value >> 33) % sizes.len() as u64) as usize]
                    })
                    .collect();
                check(visible, minimums);
            }
        }
    }
}

#[test]
fn tiling_basics() {
    let bx = canvas(AREA);
    assert_eq!(frames(1, K::Auto, AREA), vec![bx]);
    let focus = frames(3, K::Focus, AREA);
    assert_eq!(focus.len(), 3);
    assert!(focus[0].min_x() == bx.min_x() && focus[0].height == bx.height);
    assert!(focus[0].width > focus[1].width);
    assert_eq!(focus[1].min_x(), focus[2].min_x());
    assert_eq!(focus[2].min_y() - focus[1].max_y(), GAP);
    assert_eq!(focus[1].min_x() - focus[0].max_x(), GAP);
    assert!(!overlapping(&focus) && inside(&focus, bx));
    for kind in [K::Focus, K::Columns, K::Grid] {
        for count in 1..=8 {
            let f = frames(count, kind, AREA);
            assert_eq!(f.len(), count);
            assert!(!overlapping(&f), "{kind:?} {count} never overlaps");
            assert!(inside(&f, bx), "{kind:?} {count} stays inside");
        }
    }
    let g = frames(3, K::Grid, AREA);
    assert!(g[2].width > g[0].width && g[2].min_x() == g[0].min_x());
    for &kind in K::ALL {
        assert!(!engine::fits(0, kind, AREA, GAP, &[]));
        assert!(frames(0, kind, AREA).is_empty());
    }
    assert_eq!(engine::distribute(1000., 16., &[0., 0., 0.], &[1., 1., 1.]).iter().sum::<f64>(), 968.);
    assert_eq!(engine::distribute(1016., 16., &[0., 0.], &[0.6, 0.4]), vec![600., 400.]);
    assert_eq!(engine::distribute(1000., 16., &[0., 600.], &[0.6, 0.4]), vec![384., 600.]);
}

#[test]
fn minimum_sizes() {
    let bx = canvas(AREA);
    let focus = framesm(3, K::Focus, AREA, &[Size::ZERO, Size::ZERO, sz(900., 600.)]);
    assert!(focus[2].width >= 900. && focus[1].width >= 900.);
    assert_eq!(focus[0].max_x() + GAP, focus[1].min_x());
    assert!(!overlapping(&focus) && inside(&focus, bx));
    let stacked = framesm(3, K::Focus, AREA, &[Size::ZERO, sz(0., 684.), Size::ZERO]);
    assert!(stacked[1].height >= 684. && stacked[2].min_y() - stacked[1].max_y() == GAP);
    let columns = framesm(3, K::Columns, AREA, &[sz(900., 0.), Size::ZERO, Size::ZERO]);
    assert!(columns[0].width >= 900. && (columns[1].width - columns[2].width).abs() <= 1.);
    for kind in [K::Focus, K::Columns, K::Grid] {
        assert_eq!(frames(5, kind, AREA), framesm(5, kind, AREA, &[Size::ZERO; 5]));
    }
    let heights = [Size::ZERO, sz(0., 360.), sz(0., 454.), sz(0., 400.)];
    let lf = framesm(4, K::Focus, LAPTOP, &heights);
    assert!(inside(&lf, canvas(LAPTOP)) && !overlapping(&lf));
    let small = r(0., 0., 1000., 600.);
    for kind in [K::Focus, K::Columns, K::Grid] {
        assert!(framesm(4, kind, small, &[sz(800., 500.); 4]).iter().all(|f| small.contains_rect(f)), "{kind:?}");
    }
    let known = [Size::ZERO, sz(360., 360.), sz(606., 454.), sz(0., 400.)];
    let mixed = framesm(4, K::Focus, LAPTOP, &known);
    assert!(inside(&mixed, canvas(LAPTOP)) && !overlapping(&mixed));
    assert!(mixed[0].width >= (canvas(LAPTOP).width - GAP) * 0.55);
    let unknown = [sz(360., 360.), Size::ZERO, sz(970., 600.)];
    for kind in [K::Focus, K::Columns, K::Grid] {
        if engine::fits(3, kind, LAPTOP, GAP, &unknown) {
            let f = framesm(3, kind, LAPTOP, &unknown);
            assert!(f[1].width >= USABLE.width - 1. && f[1].height >= USABLE.height - 1.);
        }
    }
    for count in 2..=8 {
        for kind in [K::Focus, K::Columns, K::Grid] {
            if engine::fits(count, kind, LAPTOP, GAP, &[]) {
                assert!(frames(count, kind, LAPTOP).iter().all(|f| f.width >= USABLE.width - 1. && f.height >= USABLE.height - 1.));
            }
        }
    }
}

#[test]
fn auto_and_stack() {
    assert_eq!(frames(3, K::Auto, AREA), frames(3, K::Focus, AREA));
    assert_eq!(frames(4, K::Auto, AREA), frames(4, K::Grid, AREA));
    assert_eq!(frames(4, K::Auto, MONITOR), frames(4, K::Focus, MONITOR));
    assert_eq!(frames(6, K::Auto, MONITOR), frames(6, K::Grid, MONITOR));
    assert_eq!(engine::auto_kind(4, LAPTOP, GAP, &TYPICAL), K::Grid);
    assert_eq!(engine::auto_kind(4, MONITOR, GAP, &TYPICAL), K::Focus);
    assert_eq!(engine::auto_kind(2, LAPTOP, GAP, &[]), K::Focus);
    assert_eq!(engine::auto_kind(3, LAPTOP, GAP, &[sz(600., 400.), sz(480., 721.), sz(360., 360.)]), K::Columns);
    let big = sz(900., 600.);
    assert_eq!(engine::auto_kind(3, LAPTOP, GAP, &[big, big, big]), K::Stack);
    assert!(!engine::fits(2, K::Columns, LAPTOP, GAP, &[big, big]));
    let stack = framesm(4, K::Stack, LAPTOP, &TYPICAL);
    let bx = canvas(LAPTOP);
    let side = &stack[1..];
    assert!(inside(&stack, bx));
    assert!(stack[0].width >= (bx.width - GAP) * 0.6 - 1.);
    assert!(side.iter().all(|s| s.size() == side[0].size()));
    assert!(side[0].min_y() > side[1].min_y() && side[1].min_y() > side[2].min_y());
    assert_eq!(side[0].min_y() - side[1].min_y(), PEEK);
    assert!(side.iter().all(|s| s.height >= 454.));
    every_room(|visible, minimums| {
        for kind in [K::Focus, K::Columns, K::Grid] {
            if engine::fits(minimums.len(), kind, visible, GAP, &minimums) {
                let f = engine::frames(minimums.len(), kind, visible, GAP, &minimums);
                assert!(!overlapping(&f), "{kind:?} {minimums:?} on {}", visible.width);
                assert!(inside(&f, canvas(visible)));
            }
        }
        if engine::auto_kind(minimums.len(), visible, GAP, &minimums) != K::Stack {
            assert!(!overlapping(&engine::frames(minimums.len(), K::Auto, visible, GAP, &minimums)), "{minimums:?}");
        }
    });
}

#[test]
fn gap_convention() {
    let zero = engine::frames(2, K::Columns, AREA, 0., &[]);
    assert!(zero[0].min_x() == AREA.min_x() && zero[1].max_x() == AREA.max_x());
    assert_eq!(zero[1].min_x(), zero[0].max_x());
    assert!(zero[0].min_y() == AREA.min_y() && zero[0].max_y() == AREA.max_y());
    let gapped = engine::frames(2, K::Columns, AREA, 24., &[]);
    assert!(gapped[0].min_x() - AREA.min_x() == 24. && AREA.max_x() - gapped[1].max_x() == 24.);
    assert_eq!(gapped[1].min_x() - gapped[0].max_x(), 24.);
    let absurd = engine::frames(2, K::Columns, AREA, 10_000., &[]);
    assert!(absurd.iter().all(|f| f.width > 0. && AREA.contains_rect(f)));
    assert_eq!(engine::frames(2, K::Columns, AREA, f64::NAN, &[]), zero);
}

fn room_by_hand(v: Rect) -> Vec<Rect> {
    let (x, y, w, h) = (v.min_x(), v.min_y(), v.width, v.height);
    vec![
        r(x + 10., y + 12., w / 3. - 22., h / 2. - 20.),
        r(x + w / 3. + 4., y + 8., w / 3. - 14., h / 2. - 14.),
        r(x + 2. * w / 3. + 6., y + 14., w / 3. - 20., h / 2. - 22.),
        r(x + 12., y + h / 2. + 6., 2. * w / 3. - 24., h / 2. - 18.),
        r(x + 2. * w / 3. + 8., y + h / 2. + 10., w / 3. - 20., h / 2. - 22.),
    ]
}

#[test]
fn grid_layouts() {
    let reading = room_arrangement::read(&room_by_hand(MONITOR), MONITOR, GAP, &[]);
    assert_eq!(reading.kind, K::Custom, "⅔ + ⅓ under three thirds is not mistaken for a grid");
    assert_eq!(
        reading.cells,
        Some(vec![Cell::new(0, 4, 0, 6), Cell::new(4, 4, 0, 6), Cell::new(8, 4, 0, 6), Cell::new(0, 8, 6, 6), Cell::new(8, 4, 6, 6)])
    );
    let cells = reading.cells.unwrap();
    let f = grid::frames(&cells, MONITOR, GAP, &[]).unwrap();
    assert!(f[1].min_x() - f[0].max_x() == GAP && f[2].min_x() - f[1].max_x() == GAP);
    assert_eq!(f[4].min_x() - f[3].max_x(), GAP);
    assert_eq!(f[3].min_y() - f[0].max_y(), GAP);
    assert!(f[3].min_x() == f[0].min_x() && f[3].max_x() == f[1].max_x());
    assert_eq!(f[4].max_x(), f[2].max_x());
    let moved = grid::frames(&cells, LAPTOP, GAP, &[]).unwrap_or_default();
    assert!(moved.len() == 5 && moved.iter().all(|m| LAPTOP.contains_rect(m)));

    let region = r(0., 0., 2366., 1331.);
    let thirds = [Cell::new(0, 4, 0, 12), Cell::new(4, 4, 0, 12), Cell::new(8, 4, 0, 12)];
    let widened = grid::frames(&thirds, region, GAP, &[sz(400., 300.), sz(900., 600.), sz(600., 400.)]).unwrap();
    assert!(widened[1].width >= 900. && widened[2].width >= 600. && widened[0].width >= 400.);
    assert!(widened[1].min_x() - widened[0].max_x() == GAP && widened[2].min_x() - widened[1].max_x() == GAP);
    let two = [Cell::new(0, 8, 0, 6), Cell::new(8, 4, 0, 6)];
    assert_eq!(grid::frames(&two, region, GAP, &[]), grid::frames(&two, region, GAP, &[Size::ZERO, Size::ZERO]));

    let holey = [Cell::new(7, 5, 0, 12), Cell::new(0, 7, 6, 6), Cell::new(0, 7, 0, 5)];
    let filled = grid::filling_holes(&holey);
    assert_eq!(filled.iter().map(|c| c.columns * c.rows).sum::<i64>(), 144);
    assert_eq!(filled[0], holey[0]);
    let loose = grid::filling_holes(&[Cell::new(1, 4, 1, 10), Cell::new(6, 5, 0, 11)]);
    assert_eq!(loose.iter().map(|c| c.columns * c.rows).sum::<i64>(), 144);
    let diagonal = grid::filling_holes(&[Cell::new(1, 1, 1, 1), Cell::new(0, 1, 0, 1)]);
    let rects: Vec<Rect> = diagonal.iter().map(|c| r(c.column as f64, c.row as f64, c.columns as f64, c.rows as f64)).collect();
    assert!(!rects[0].intersects(&rects[1]), "growing never crosses a diagonal neighbour");
    for bad in [Cell::new(-1, 4, 0, 12), Cell::new(0, 0, 0, 0), Cell::new(i64::MAX, i64::MAX, 0, 1)] {
        assert_eq!(grid::filling_holes(&[bad]), vec![bad]);
        assert!(grid::frames(&[bad], AREA, GAP, &[]).is_none());
    }
    assert!(grid::cells(&[Rect::INFINITE], AREA, GAP).is_none());
    assert!(grid::cells(&[r(f64::NAN, 0., 100., 100.)], AREA, GAP).is_none());
    assert!(grid::cells(&[AREA], Rect::INFINITE, GAP).is_none());
    assert!(grid::cells(&[r(1e30, 0., 100., 100.)], AREA, GAP).is_none());
}

fn custom_frames() -> Vec<Rect> { vec![r(100., 200., 700., 500.), r(900., 120., 1100., 1200.), r(300., 800., 500., 400.)] }

#[test]
fn arrangement_reading() {
    let exact = frames(3, K::Columns, MONITOR);
    let rough: Vec<Rect> = exact.iter().map(|f| f.offset_by(12., -9.).inset_by(6., 4.)).collect();
    let columns = room_arrangement::read(&rough, MONITOR, GAP, &[]);
    assert!(columns.kind == K::Columns && columns.order == vec![0, 1, 2]);
    let focus = frames(3, K::Focus, MONITOR);
    let swapped = room_arrangement::read(&[focus[1], focus[2], focus[0]], MONITOR, GAP, &[]);
    assert!(swapped.kind == K::Focus && swapped.order[0] == 2);
    assert_eq!(swapped.order.iter().copied().collect::<HashSet<_>>(), [0, 1, 2].into());
    let reading = room_arrangement::read(&custom_frames(), MONITOR, GAP, &[]);
    assert!(reading.kind == K::Custom && reading.order == vec![0, 1, 2] && reading.cells.as_ref().map(|c| c.len()) == Some(3));
    assert_eq!(room_arrangement::read(&frames(4, K::Stack, MONITOR), MONITOR, GAP, &[]).kind, K::Stack);
    let cascade: Vec<Rect> = (0..3).map(|i| r(100. + 40. * i as f64, 100. + 40. * i as f64, 900., 700.)).collect();
    assert_eq!(room_arrangement::read(&cascade, MONITOR, GAP, &[]).kind, K::Saved);
    assert_eq!(room_arrangement::read(&[AREA], AREA, GAP, &[]).kind, K::Focus);
}

#[test]
fn learning() {
    let display = screen(MONITOR, "MONITOR");
    let f = frames(2, K::Columns, MONITOR);
    let windows = vec![live_at(0, "app.a", "A", Some(1), f[1]), live_at(1, "app.b", "B", Some(2), f[0])];
    let room = Room::new("Build", vec![window("app.gone", "Closed", Some(99))]);
    let zero = [Size::ZERO, Size::ZERO];
    let (remembered, reading) = room_arrangement::learn(&room, &windows, &room.windows, &display, false, GAP, &zero, false);
    assert_eq!(reading.kind, K::Columns);
    assert_eq!(remembered.windows.iter().map(|w| w.bundle_id.as_str()).collect::<Vec<_>>(), ["app.b", "app.a", "app.gone"]);
    assert_eq!(remembered.layout_on_display(Some("monitor")), K::Columns);
    assert_eq!(remembered.layout_on_display(Some("laptop")), K::Auto);
    let (relearned, _) =
        room_arrangement::learn(&remembered, &windows, &room.windows[..1], &display, false, GAP, &zero, false);
    assert_eq!(relearned.windows.len(), 3);
    let (picked, _) = room_arrangement::learn(&room, &windows, &[], &display, false, GAP, &zero, true);
    assert_eq!(picked.windows.iter().map(|w| w.bundle_id.as_str()).collect::<Vec<_>>(), ["app.a", "app.b"]);
    let cascade: Vec<_> =
        (0..2).map(|i| live_at(i, &format!("app.{i}"), "", None, r(100. + 40. * i as f64, 100., 900., 700.))).collect();
    assert_eq!(room_arrangement::learn(&room, &cascade, &[], &display, false, GAP, &[], true).1.kind, K::Auto);
    assert_eq!(room_arrangement::learn(&room, &windows, &[], &display, true, GAP, &[], false).1.kind, K::Auto);
    let custom = custom_frames();
    let lives: Vec<_> = custom.iter().enumerate().map(|(i, f)| live_at(i as i64, &format!("app.{i}"), "", None, *f)).collect();
    let (learned, _) = room_arrangement::learn(&room, &lives, &[], &display, false, GAP, &[], false);
    assert!(learned.windows[..3].iter().all(|w| w.cell.is_some()));
    assert_eq!(learned.windows[0].frame(MONITOR), custom[0], "a unit frame resolves back to the window");
}

#[test]
fn window_matching() {
    let by_id = matcher::assign(
        &[window("chrome", "Old title", Some(42))],
        &[live(0, "chrome", "Old title", Some(7)), live(1, "chrome", "Other", Some(42))],
        &none(),
    );
    assert_eq!(by_id, HashMap::from([(0, 1)]));
    let relaunched = matcher::assign(
        &[window("figma", "Design — Flows v3", Some(1)), window("figma", "Portfolio — Case studies", Some(2))],
        &[live(0, "figma", "Portfolio — Case studies", Some(90)), live(1, "figma", "Design — Flows v4", Some(91))],
        &none(),
    );
    assert_eq!(relaunched, HashMap::from([(0, 1), (1, 0)]));
    let three = matcher::assign(
        &[window("chrome", "A", None), window("chrome", "B", None), window("chrome", "C", None)],
        &[live(0, "chrome", "Z", Some(1)), live(1, "chrome", "B", Some(2))],
        &none(),
    );
    assert!(three.get(&1) == Some(&1) && three.len() == 2 && three.values().collect::<HashSet<_>>().len() == 2);
    assert!(matcher::assign(&[window("teams", "Chat", None)], &[live(0, "chrome", "Chat", Some(1))], &none()).is_empty());
    let saved = window("chrome", "Project A", Some(1));
    let other = live(0, "chrome", "Project B", Some(20));
    let free = live(1, "chrome", "New Tab", Some(30));
    let claimed = HashSet::from([20]);
    assert_eq!(matcher::assign(&[saved.clone()], &[other.clone(), free], &claimed), HashMap::from([(0, 1)]));
    assert_eq!(matcher::assign(&[saved], &[other], &claimed), HashMap::from([(0, 0)]));
    assert!(matcher::is_similar("Report — draft 3", "Report — draft 4"));
    assert!(matcher::is_similar("Café Notes", "cafe notes"));
    assert!(!matcher::is_similar("abc", "abc"));
    assert!(!matcher::is_similar("Inbox", "Calendar"));
}

#[test]
fn parking_corners() {
    let scr = r(0., 25., 1728., 1092.);
    let size = sz(800., 600.);
    assert_eq!(parking::origin(size, scr, &[]), Point::new(1727., 1116.));
    assert_eq!(parking::origin(size, scr, &[r(1728., 0., 2560., 1440.)]), Point::new(-799., 1116.));
    let laptop = r(0., 0., 1728., 1117.);
    let win = sz(1000., 700.);
    for other in [r(-823., -1418., 3360., 1418.), r(1728., 0., 2560., 1440.), r(0., 1117., 2560., 1440.), r(-2560., 0., 2560., 1440.)] {
        let parked = Rect::from_origin_size(parking::origin(win, laptop, &[other]), win);
        assert!(!parked.intersects(&other), "parking avoids a display at {other:?}");
        assert!(laptop.intersects(&parked));
    }
    let boxed = [r(1728., -2000., 3000., 5000.), r(-3000., -2000., 3000., 5000.)];
    assert!(laptop.intersects(&Rect::from_origin_size(parking::origin(win, laptop, &boxed), win)));
    assert!(laptop.contains_rect(&parking::return_frame(r(500., -1200., 2000., 900.), &[laptop])));
    let on = r(100., 100., 800., 600.);
    assert_eq!(parking::return_frame(on, &[laptop]), on);
}

#[test]
fn planning() {
    let display = screen(AREA, "display-a");
    let room = Room::new("Build", vec![window("editor", "main.swift", Some(1)), window("browser", "Docs", Some(2)), window("gone", "", None)]);
    let mut old = live(4, "browser", "Old", Some(5));
    old.is_minimized = true;
    let windows = vec![
        live(0, "browser", "Docs", Some(2)),
        live(1, "browser", "Mail", Some(3)),
        live(2, "editor", "main.swift", Some(1)),
        live(3, "chat", "Team", Some(4)),
        old,
        live(5, "desktop", "Desktop", Some(6)),
    ];
    let mins = HashMap::new();
    // Tinycast parks Finder; the harness names the desktop app explicitly here.
    let plan = RoomPlan::make_with(&room, &windows, &display, GAP, &mins, &none(), &["desktop"]);
    assert_eq!(plan.placements.iter().map(|p| p.index).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(plan.placements.iter().map(|p| p.handle).collect::<Vec<_>>(), [2, 0]);
    assert_eq!(plan.placements.iter().map(|p| p.frame).collect::<Vec<_>>(), frames(2, K::Auto, AREA));
    assert_eq!(plan.missing, [2]);
    assert_eq!(plan.parks, [1, 5]);
    assert_eq!(plan.keeps, ["editor", "browser", "gone", "desktop"].map(String::from).into());
    let linux = RoomPlan::make(&room, &windows, &display, GAP, &mins, &none());
    assert_eq!(linux.parks, [1], "with no desktop app, only the room apps' other windows park");

    let mut columns = room.clone();
    columns.layouts_by_display.insert("display-a".into(), K::Columns);
    let per = RoomPlan::make(&columns, &windows, &display, GAP, &mins, &none());
    assert_eq!(per.placements.iter().map(|p| p.frame).collect::<Vec<_>>(), frames(2, K::Columns, AREA));
    let elsewhere = RoomPlan::make(&columns, &windows, &screen(AREA, "other"), GAP, &mins, &none());
    assert_eq!(
        elsewhere.placements.iter().map(|p| p.frame).collect::<Vec<_>>(),
        plan.placements.iter().map(|p| p.frame).collect::<Vec<_>>()
    );

    let mut saved = Room::new("Saved", vec![window("editor", "", Some(1))]);
    saved.layout = K::Saved;
    saved.windows[0].unit_frame = r(0.25, 0.25, 0.5, 0.5);
    let sp = RoomPlan::make(&saved, &windows, &display, GAP, &mins, &none());
    assert_eq!(sp.placements[0].frame, saved.windows[0].frame(AREA));
    saved.windows[0].unit_frame = r(0., 0., 2., 2.);
    assert_eq!(RoomPlan::make(&saved, &windows, &display, GAP, &mins, &none()).placements[0].frame, canvas(AREA));

    let mut custom = Room::new("Custom", vec![window("editor", "", Some(1)), window("gone", "", None)]);
    custom.layout = K::Custom;
    custom.windows[0].cell = Some(Cell::new(0, 6, 0, 12));
    custom.windows[1].cell = Some(Cell::new(6, 6, 0, 12));
    assert_eq!(RoomPlan::make(&custom, &windows, &display, GAP, &mins, &none()).placements[0].frame, canvas(AREA));

    let big = sz(1500., 900.);
    let mut focused = room.clone();
    focused.layout = K::Columns;
    let crowded = RoomPlan::make(
        &focused,
        &windows,
        &display,
        GAP,
        &HashMap::from([("editor".to_string(), big), ("browser".to_string(), big)]),
        &none(),
    );
    assert_eq!(crowded.placements.iter().map(|p| p.frame).collect::<Vec<_>>(), framesm(2, K::Auto, AREA, &[big, big]));
}

#[test]
fn layout_choices() {
    let display = screen(MONITOR, "display-a");
    let windows: Vec<_> = (0..3).map(|i| live(i, &format!("app.{i}"), "", Some(i as u64 + 1))).collect();
    let room = Room::new("Three", (0..3).map(|i| window(&format!("app.{i}"), "", Some(i as u64 + 1))).collect());
    let mins = HashMap::new();
    let choices = RoomPlan::layout_choices(&room, &windows, &display, GAP, &mins, &none());
    assert!(choices[0] == K::Auto && choices.len() > 1);
    assert!(!choices.contains(&K::Focus), "Focus hides while it looks exactly like Auto");
    assert!(!choices.contains(&K::Stack));
    assert!(!choices.contains(&K::Saved) && !choices.contains(&K::Custom));
    let mut seen: Vec<Vec<Rect>> = vec![];
    for &kind in choices.iter().filter(|k| **k != K::Auto) {
        let f = RoomPlan::frames(&room, &[0, 1, 2], kind, MONITOR, GAP, &[Size::ZERO; 3]);
        assert!(!seen.contains(&f), "{kind:?} looks unlike the other choices");
        seen.push(f);
    }
    let single = Room::new("One", vec![window("app.0", "", Some(1))]);
    assert_eq!(RoomPlan::layout_choices(&single, &windows, &display, GAP, &mins, &none()), [K::Auto]);
    let mut stacked = room.clone();
    stacked.layout = K::Stack;
    assert!(RoomPlan::layout_choices(&stacked, &windows, &display, GAP, &mins, &none()).contains(&K::Stack));
    assert_eq!(RoomPlan::next_layout(K::Auto, &[K::Auto, K::Focus, K::Grid], false), Some(K::Focus));
    assert_eq!(RoomPlan::next_layout(K::Auto, &[K::Auto, K::Focus, K::Grid], true), Some(K::Grid));
    assert_eq!(RoomPlan::next_layout(K::Columns, &[K::Auto, K::Focus], false), Some(K::Focus));
    assert_eq!(RoomPlan::next_layout(K::Auto, &[K::Auto], false), None);
}

#[test]
fn room_record() {
    let room: Room = serde_json::from_str(r#"{"name":"Research","windows":[{"bundleID":"com.example.notes"}]}"#).unwrap();
    assert!(room.layout == K::Auto && room.layouts_by_display.is_empty());
    assert!(room.windows[0].app_name == "com.example.notes" && room.windows[0].title.is_empty());
    let mut full = Room::new("Design", vec![window("figma", "Flows", Some(12))]);
    full.layout = K::Grid;
    full.layouts_by_display.insert("abc".into(), K::Stack);
    full.windows[0].cell = Some(Cell::new(0, 12, 0, 12));
    let data = serde_json::to_string(&full).unwrap();
    assert_eq!(serde_json::from_str::<Room>(&data).unwrap(), full);
    assert!(full.layout_on_display(Some("ABC")) == K::Stack && full.layout_on_display(None) == K::Grid);
    assert_eq!(Room::id_from_entry_id(&full.entry_id()), Some(full.id));
    assert!(Room::id_from_entry_id(&format!("window-layout:{}", full.id)).is_none());

    let entered = |name: &str, at: Option<f64>| {
        let mut r = Room::new(name, vec![]);
        r.last_entered_at = at;
        r
    };
    let older = entered("B", Some(10.));
    let newer = entered("A", Some(20.));
    let never = entered("0", None);
    let mut list = vec![older.clone(), never.clone(), newer.clone()];
    list.sort_by(Room::entered_more_recently);
    assert_eq!(list.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["A", "B", "0"]);
    let all = [older.clone(), never.clone(), newer.clone()];
    assert_eq!(Room::previous(Some(newer.id), &all).map(|r| r.name.as_str()), Some("B"));
    assert_eq!(Room::previous(None, &all).map(|r| r.name.as_str()), Some("A"));
    assert!(Room::previous(Some(newer.id), &[never, newer.clone()]).is_none());

    let mut learned = Room::new("Design", vec![window("figma", "", Some(12)), window("notes", "", Some(13))]);
    learned.last_entered_at = Some(30.);
    let mut edited = Room::new("Design Review", vec![window("figma", "", None), window("mail", "", None)]);
    edited.id = learned.id;
    let edited = edited.keeping_runtime(&learned);
    assert!(edited.name == "Design Review" && edited.last_entered_at == learned.last_entered_at);
    assert_eq!(edited.windows.iter().map(|w| w.window_id).collect::<Vec<_>>(), [Some(12), None]);
}

#[test]
fn store_crud() {
    use RoomValidationError as E;
    let path = scratch("rooms.json");
    let mut store = RoomStore::open(path.clone());
    let changes = Arc::new(Mutex::new(0));
    let counter = changes.clone();
    store.set_on_change(Box::new(move |_| *counter.lock().unwrap() += 1));
    assert!(store.rooms().is_empty());
    assert_eq!(store.add(Room::new("Empty", vec![])).unwrap_err(), E::NoWindows);
    assert_eq!(store.add(Room::new("  ", vec![window("a", "", None)])).unwrap_err(), E::EmptyName);
    let design = store.add(Room::new(" Design ", vec![window("figma", "", Some(1)), window(" ", "", None)])).unwrap();
    assert!(design.name == "Design" && design.windows.len() == 1);
    assert_eq!(store.add(Room::new("design", vec![window("a", "", None)])).unwrap_err(), E::DuplicateName);
    let build = store.add(Room::new("Build", vec![window("editor", "", Some(2))])).unwrap();
    assert_eq!(store.rooms().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Build", "Design"]);
    assert_eq!(*changes.lock().unwrap(), 2);
    assert_eq!(store.room_named(" BUILD ").map(|r| r.id), Some(build.id));
    assert_eq!(store.claimed_window_ids(Some(build.id)), HashSet::from([1]));
    store.set_layout(K::Columns, build.id, "DISPLAY");
    store.mark_entered(build.id, 100.);
    let reloaded = RoomStore::open(path);
    let mixed_path = scratch("rooms.json");
    std::fs::write(&mixed_path, r#"[{"name":"Kept","layout":"someday","windows":[{"bundleID":"a"}]},{"windows":[]}]"#).unwrap();
    let survivor = RoomStore::open(mixed_path);
    assert_eq!(survivor.rooms().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Kept"]);
    assert_eq!(survivor.rooms()[0].layout, K::Auto);
    assert_eq!(reloaded.room(build.id).unwrap().layout_on_display(Some("display")), K::Columns);
    assert_eq!(reloaded.room(build.id).unwrap().last_entered_at, Some(100.));
    assert!(store.remove(build.id).map(|r| r.name) == Some("Build".into()) && store.rooms().len() == 1);
    let imported = store.replace(vec![
        Room::new("One", vec![window("a", "", None)]),
        Room::new("one", vec![window("b", "", None)]),
        Room::new("Two", vec![]),
    ]);
    assert!(imported == 1 && store.rooms()[0].name == "One");
}

#[test]
fn minimum_size_store() {
    let path = scratch("minimums.json");
    let mut store = RoomMinimumSizeStore::open(path.clone());
    assert_eq!(store.size("app"), Size::ZERO);
    assert!(store.learn(sz(900., 0.), "app"));
    assert!(!store.learn(sz(800., 0.), "app"));
    assert!(store.learn(sz(0., 600.), "app"));
    assert!(!store.learn(sz(f64::INFINITY, 0.), "app"));
    assert_eq!(RoomMinimumSizeStore::open(path).size("app"), sz(900., 600.));
}

#[test]
fn parking_ledger() {
    let path = scratch("room-parking.json");
    let dir = path.parent().unwrap().to_path_buf();
    let mut ledger = RoomParkingLedger::open(path.clone());
    let first = LedgerEntry::new(5, "chrome", "X", r(1., 2., 3., 4.));
    assert!(ledger.is_empty());
    assert!(ledger.record(first.clone()));
    let mut again = first.clone();
    again.frame = r(5000., 5000., 3., 4.);
    assert!(ledger.record(again));
    assert_eq!(ledger.entry(5), Some(&first), "parking again keeps the first way back");
    assert_eq!(RoomParkingLedger::open(path.clone()).entries(), ledger.entries());
    ledger.keep_only(&HashSet::from(["mail".to_string()]));
    assert!(ledger.is_empty() && RoomParkingLedger::open(path.clone()).is_empty());
    ledger.record(first.clone());
    ledger.forget([5]);
    assert!(RoomParkingLedger::open(path.clone()).is_empty());
    let mut unwritable = RoomParkingLedger::open(dir.join("missing/room-parking.json"));
    assert!(!unwritable.record(first), "a ledger that cannot be written refuses the move");
    std::fs::write(&path, "{ not json").unwrap();
    assert!(RoomParkingLedger::open(path).is_empty());
    let kept = std::fs::read_dir(&dir)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("room-parking.unreadable-"))
        .count();
    assert_eq!(kept, 1, "the unreadable ledger is kept aside");
}
