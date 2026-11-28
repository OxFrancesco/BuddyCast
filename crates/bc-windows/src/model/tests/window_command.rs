// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tests/WindowCommandTests.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::collections::HashSet;

use crate::model::command::{catalog, CommandId, CommandId::*, Group, Kind, WindowCycle, CYCLES_ON_REPEAT};
use crate::model::geom::Rect;
use crate::model::memory::{Observed, WindowActionMemory};
use crate::model::placement::{self as engine, Anchor, Axis, Input, Placement, Screen};

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(x, y, w, h) }

fn screen(id: i64, frame: Rect, visible: Rect) -> Screen { Screen { id, frame, visible_frame: visible } }

/// The reference display: origin at zero, evenly divisible by halves and thirds.
const MAIN: Screen = Screen { id: 1, frame: r_c(0., 0., 1440., 900.), visible_frame: r_c(0., 0., 1440., 900.) };

const fn r_c(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(x, y, w, h) }

const CLOCK: f64 = 1_000_000.0;

#[derive(Clone)]
struct Q {
    command: CommandId,
    on: Screen,
    window: Rect,
    gap: f64,
    step: i64,
    cycle: WindowCycle,
    restore: Option<Rect>,
    last_tile: Option<CommandId>,
    all: Option<Vec<Screen>>,
}

fn q(command: CommandId) -> Q {
    Q {
        command,
        on: MAIN,
        window: r(100., 100., 600., 400.),
        gap: 0.,
        step: 0,
        cycle: WindowCycle::Off,
        restore: None,
        last_tile: None,
        all: None,
    }
}

impl Q {
    fn on(mut self, s: Screen) -> Self {
        self.on = s;
        self
    }
    fn window(mut self, w: Rect) -> Self {
        self.window = w;
        self
    }
    fn gap(mut self, g: f64) -> Self {
        self.gap = g;
        self
    }
    fn step(mut self, s: i64) -> Self {
        self.step = s;
        self
    }
    fn cycle(mut self, c: WindowCycle) -> Self {
        self.cycle = c;
        self
    }
    fn sizes(self, step: i64) -> Self { self.step(step).cycle(WindowCycle::Sizes) }
    fn restore(mut self, rf: Rect) -> Self {
        self.restore = Some(rf);
        self
    }
    fn last_tile(mut self, t: CommandId) -> Self {
        self.last_tile = Some(t);
        self
    }
    fn all(mut self, s: &[Screen]) -> Self {
        self.all = Some(s.to_vec());
        self
    }
    fn placement(&self) -> Option<Placement> {
        let mut input = Input::new(self.command, self.window, self.all.clone().unwrap_or(vec![self.on]));
        input.gap = self.gap;
        input.step = self.step;
        input.cycle = self.cycle;
        input.restore_frame = self.restore;
        input.last_tile_command = self.last_tile;
        engine::placement(&input)
    }
    fn frame(&self) -> Option<Rect> { self.placement().map(|p| p.frame) }
    fn f(&self) -> Rect { self.frame().unwrap_or_else(|| panic!("{:?} produced no placement", self.command)) }
}

fn length(command: CommandId, cycle: WindowCycle, list: &[Screen]) -> i64 { engine::cycle_length(command, list, cycle) }

/// Presses `command` like the mover: each press starts from where the last one landed.
fn presses(command: CommandId, count: i64, from: Rect, list: &[Screen]) -> Vec<Placement> {
    let mut memory = WindowActionMemory::<i32>::default();
    let mut current = from;
    let mut landed = vec![];
    for _ in 0..count {
        let host = engine::screen_containing(current, list).unwrap();
        let decision = memory.decide(
            &1,
            Some(command),
            Observed::new(current, host.id),
            length(command, WindowCycle::Displays, list),
            CLOCK,
        );
        let mut input = Input::new(command, current, list.to_vec());
        input.step = decision.step;
        input.cycle = WindowCycle::Displays;
        input.origin_screen_id = Some(decision.origin_screen_id);
        let p = engine::placement(&input).unwrap();
        memory.commit(1, Some(command), None, &decision, p.frame, p.screen_id, CLOCK, false);
        current = p.frame;
        landed.push(p);
    }
    landed
}

/// Runs each step in order like the mover, with Keep aspect ratio as that step sets it.
fn sequence(steps: &[(CommandId, bool)], from: Rect, list: &[Screen]) -> Vec<Rect> {
    let mut memory = WindowActionMemory::<i32>::default();
    let mut current = from;
    let mut landed = vec![];
    for &(command, keeps) in steps {
        let host = engine::screen_containing(current, list).unwrap();
        let decision = memory.decide(&1, Some(command), Observed::new(current, host.id), 1, CLOCK);
        let mut input = Input::new(command, current, list.to_vec());
        input.last_tile_command = decision.last_tile_command;
        input.keeps_proportions = keeps;
        let p = engine::placement(&input).unwrap();
        memory.commit(1, Some(command), p.tile, &decision, p.frame, p.screen_id, CLOCK, false);
        current = p.frame;
        landed.push(p.frame);
    }
    landed
}

#[test]
fn catalog_matches() {
    let commands = catalog::all();
    assert_eq!(commands.len(), 39, "catalog contains all 39 agreed commands");
    assert_eq!(commands.iter().map(|c| c.id).collect::<Vec<_>>(), CommandId::ALL, "catalog covers every ID once");
    let names: HashSet<_> = commands.iter().map(|c| c.name.to_lowercase()).collect();
    assert_eq!(names.len(), commands.len(), "names are unique");
    assert!(commands.iter().all(|c| !c.name.is_empty() && !c.symbol.is_empty()));
    for c in &commands {
        assert_eq!(catalog::command_for_entry_id(&c.entry_id()), Some(*c), "{} round-trips its entry id", c.id.raw());
        assert_eq!(catalog::command(c.id), *c);
        assert!(c.entry_id().starts_with("window-command:"));
    }
    assert!(catalog::command_for_entry_id("window-command:unknown").is_none(), "unknown entry IDs are rejected");
    assert!(catalog::command_for_entry_id("system-action:sleep").is_none(), "system-action entry IDs are not claimed");

    let cycling: HashSet<_> = commands.iter().filter(|c| c.cycles_on_repeat).map(|c| c.id).collect();
    assert_eq!(cycling, [LeftHalf, RightHalf, TopHalf, BottomHalf, CenterHalf].into(), "only the five halves cycle");
    let move_only: HashSet<_> = commands.iter().filter(|c| !c.resizes).map(|c| c.id).collect();
    assert_eq!(
        move_only,
        [MoveLeft, MoveRight, MoveUp, MoveDown, MoveToLeftEdge, MoveToRightEdge, MoveToTopEdge, MoveToBottomEdge].into()
    );
    let of_kind = |k| commands.iter().filter(|c| c.kind == k).map(|c| c.id).collect::<HashSet<_>>();
    assert_eq!(of_kind(Kind::Fullscreen), [ToggleFullscreen].into());
    assert_eq!(of_kind(Kind::Restore), [Restore].into());
    assert_eq!(of_kind(Kind::Space), [PreviousSpace, NextSpace].into());
    for c in commands.iter().filter(|c| c.kind == Kind::Space) {
        assert!(q(c.id).window(MAIN.frame).placement().is_none(), "a space command resolves no placement");
    }

    let grouped = catalog::grouped();
    assert_eq!(grouped.iter().map(|g| g.1.len()).sum::<usize>(), commands.len(), "grouping loses no command");
    assert_eq!(grouped.iter().map(|g| g.0).collect::<Vec<_>>(), Group::ALL, "every group, in declaration order");
    let count = |g| grouped.iter().find(|x| x.0 == g).map(|x| x.1.len());
    assert_eq!(count(Group::Halves), Some(4));
    assert_eq!(count(Group::Quarters), Some(4));
    assert_eq!(count(Group::Fourths), Some(2));
    assert_eq!(count(Group::Thirds), Some(5));
    assert_eq!(count(Group::Sizing), Some(11));
    assert_eq!(count(Group::Moving), Some(10));
    assert_eq!(count(Group::Spaces), Some(2));

    assert!(engine::is_tile_command(LeftHalf) && engine::is_tile_command(CenterHalf));
    assert!(!engine::is_tile_command(Maximize) && !engine::is_tile_command(MoveLeft));
    assert!(q(ToggleFullscreen).frame().is_none(), "Toggle Fullscreen produces no placement");
}

#[test]
fn convention_lock() {
    assert_eq!(q(TopHalf).f().min_y(), MAIN.visible_frame.min_y(), "top half at visibleFrame.minY (+Y down)");
    assert_eq!(q(BottomHalf).f().max_y(), MAIN.visible_frame.max_y());
    assert_eq!(q(TopLeftQuarter).f().min_y(), MAIN.visible_frame.min_y());
}

#[test]
fn tiling() {
    assert_eq!(q(LeftHalf).f(), r(0., 0., 720., 900.));
    assert_eq!(q(RightHalf).f(), r(720., 0., 720., 900.));
    assert_eq!(q(TopHalf).f(), r(0., 0., 1440., 450.));
    assert_eq!(q(BottomHalf).f(), r(0., 450., 1440., 450.));
    assert_eq!(q(TopLeftQuarter).f(), r(0., 0., 720., 450.));
    assert_eq!(q(TopRightQuarter).f(), r(720., 0., 720., 450.));
    assert_eq!(q(BottomLeftQuarter).f(), r(0., 450., 720., 450.));
    assert_eq!(q(BottomRightQuarter).f(), r(720., 450., 720., 450.));

    let quarters = [q(TopLeftQuarter).f(), q(TopRightQuarter).f(), q(BottomLeftQuarter).f(), q(BottomRightQuarter).f()];
    assert_eq!(quarters.iter().fold(Rect::NULL, |a, b| a.union(b)), MAIN.visible_frame, "quarters union to the screen");
    for i in 0..4 {
        for j in i + 1..4 {
            assert!(quarters[i].intersection(&quarters[j]).is_empty(), "quarters never overlap");
        }
    }

    assert_eq!(q(FirstThreeFourths).f(), r(0., 0., 1080., 900.));
    assert_eq!(q(LastThreeFourths).f(), r(360., 0., 1080., 900.));
    assert_eq!(q(FirstThreeFourths).f().union(&q(LastThreeFourths).f()), MAIN.visible_frame);
    assert_eq!(q(FirstThreeFourths).f().intersection(&q(LastThreeFourths).f()), q(CenterHalf).f());

    assert_eq!(q(FirstThird).f(), r(0., 0., 480., 900.));
    assert_eq!(q(CenterThird).f(), r(480., 0., 480., 900.));
    assert_eq!(q(LastThird).f(), r(960., 0., 480., 900.));
    assert_eq!(q(FirstTwoThirds).f(), r(0., 0., 960., 900.));
    assert_eq!(q(LastTwoThirds).f(), r(480., 0., 960., 900.));
    assert_eq!(q(FirstThird).f().union(&q(LastTwoThirds).f()), MAIN.visible_frame);
    assert_eq!(q(FirstTwoThirds).f().union(&q(LastThird).f()), MAIN.visible_frame);

    assert_eq!(q(LeftHalf).sizes(1).f(), q(FirstThird).f(), "left half step 1 is a third");
    assert_eq!(q(LeftHalf).sizes(2).f(), q(FirstTwoThirds).f());
    assert_eq!(q(LeftHalf).sizes(3).f(), q(LeftHalf).f(), "step 3 wraps to the half");
    assert_eq!(q(RightHalf).sizes(1).f(), q(LastThird).f());
    assert_eq!(q(RightHalf).sizes(2).f(), q(LastTwoThirds).f());
    assert_eq!(q(TopHalf).sizes(1).f(), r(0., 0., 1440., 300.), "top half step 1 is a vertical third");
    assert_eq!(q(TopHalf).sizes(2).f(), r(0., 0., 1440., 600.));
    assert_eq!(q(BottomHalf).sizes(1).f(), r(0., 600., 1440., 300.));
    assert_eq!(q(BottomHalf).sizes(2).f(), r(0., 300., 1440., 600.));
    assert_eq!(q(CenterHalf).sizes(1).f(), q(CenterThird).f());
    assert_eq!(q(CenterHalf).sizes(2).f(), q(CenterTwoThirds).f());
    assert_eq!(q(CenterHalf).sizes(3).f(), q(CenterHalf).f());
    assert_eq!(q(CenterHalf).gap(10.).sizes(1).f(), q(CenterThird).gap(10.).f(), "shares the center third's gaps");

    for step in 0..=5 {
        assert_eq!(q(FirstThird).sizes(step).f(), q(FirstThird).f(), "non-cycling commands ignore step {step}");
        assert_eq!(q(Maximize).sizes(step).f(), q(Maximize).f());
        assert_eq!(q(LeftHalf).step(step).f(), q(LeftHalf).f(), "cycling off ignores step {step}");
    }
    assert_eq!(q(LeftHalf).sizes(-1).f(), q(FirstTwoThirds).f(), "negative steps normalize");
}

#[test]
fn non_divisible() {
    for width in [1441., 1000., 1367., 1366.] {
        let s = screen(9, r(0., 0., width, 901.), r(0., 0., width, 901.));
        let (first, center, last) = (q(FirstThird).on(s).f(), q(CenterThird).on(s).f(), q(LastThird).on(s).f());
        assert_eq!(first.max_x(), center.min_x(), "{width}: thirds share an edge");
        assert_eq!(center.max_x(), last.min_x());
        assert_eq!(first.union(&center).union(&last), s.visible_frame);
        let (left, right) = (q(LeftHalf).on(s).f(), q(RightHalf).on(s).f());
        assert_eq!(left.max_x(), right.min_x());
        assert_eq!(left.union(&right), s.visible_frame);
        assert!((left.width - right.width).abs() <= 1.);
        let (top, bottom) = (q(TopHalf).on(s).f(), q(BottomHalf).on(s).f());
        assert_eq!(top.max_y(), bottom.min_y());
        let (ff, lf) = (q(FirstThreeFourths).on(s).f(), q(LastThreeFourths).on(s).f());
        assert!((ff.width - lf.width).abs() <= 1.);
        assert!((ff.width - width * 0.75).abs() <= 1.);
        assert_eq!(ff.union(&lf), s.visible_frame);
    }
}

#[test]
fn portrait() {
    let portrait = screen(8, r(0., 0., 900., 1440.), r(0., 0., 900., 1440.));
    let stacked = [
        (FirstThird, r(0., 0., 900., 480.)),
        (CenterThird, r(0., 480., 900., 480.)),
        (LastThird, r(0., 960., 900., 480.)),
        (FirstTwoThirds, r(0., 0., 900., 960.)),
        (LastTwoThirds, r(0., 480., 900., 960.)),
        (CenterTwoThirds, r(0., 240., 900., 960.)),
        (CenterHalf, r(0., 360., 900., 720.)),
        (FirstThreeFourths, r(0., 0., 900., 1080.)),
        (LastThreeFourths, r(0., 360., 900., 1080.)),
    ];
    for (command, expected) in stacked {
        assert_eq!(q(command).on(portrait).f(), expected, "{} runs top to bottom", command.raw());
    }
    assert_eq!(q(LastThird).on(portrait).placement().unwrap().anchor, Anchor::new(Axis::Min, Axis::Max));
    assert_eq!(q(FirstThird).on(portrait).gap(10.).f().max_y() + 10., q(CenterThird).on(portrait).gap(10.).f().min_y());
    assert_eq!(q(LeftHalf).on(portrait).f(), r(0., 0., 450., 1440.), "side-named commands keep their side");
    assert_eq!(q(CenterHalf).on(portrait).sizes(1).f(), q(CenterThird).on(portrait).f());
    assert_eq!(q(CenterHalf).on(portrait).sizes(2).f(), q(CenterTwoThirds).on(portrait).f());

    let square = screen(9, r(0., 0., 1200., 1200.), r(0., 0., 1200., 1200.));
    assert_eq!(q(FirstThird).on(square).f(), r(0., 0., 400., 1200.));
    let side_dock = screen(10, r(0., 0., 1240., 1200.), r(80., 25., 1160., 1175.));
    assert_eq!(q(FirstThird).on(side_dock).f().height, 1175.);
    let bottom_dock = screen(11, r(0., 0., 1200., 1240.), r(0., 25., 1200., 1145.));
    assert_eq!(q(FirstThird).on(bottom_dock).f().width, 1200.);

    let rotated = screen(2, r(1440., 0., 900., 1440.), r(1440., 0., 900., 1440.));
    let trip = sequence(
        &[(FirstThird, true), (NextDisplay, true), (PreviousDisplay, true)],
        r(100., 100., 600., 400.),
        &[MAIN, rotated],
    );
    assert_eq!(trip[1], r(1440., 0., 900., 480.), "a remembered third follows the destination's orientation");
    assert_eq!(trip[2], trip[0], "a third keeps its shape across a round trip");
}

#[test]
fn off_origin_screens() {
    let high = screen(2, r(1920., -300., 2560., 1440.), r(1920., -300., 2560., 1440.));
    let w = r(2000., 0., 400., 300.);
    assert_eq!(q(LeftHalf).on(high).window(w).f(), r(1920., -300., 1280., 1440.));
    assert_eq!(q(TopHalf).on(high).window(w).f().min_y(), -300.);
    let low = screen(3, r(-1440., 200., 1440., 900.), r(-1440., 200., 1440., 900.));
    let w = r(-1000., 300., 400., 300.);
    assert_eq!(q(RightHalf).on(low).window(w).f(), r(-720., 200., 720., 900.));
    assert_eq!(q(Maximize).on(low).window(w).f(), low.visible_frame);
    let reserved = screen(4, r(0., 0., 1440., 900.), r(0., 25., 1440., 800.));
    assert_eq!(q(TopHalf).on(reserved).f(), r(0., 25., 1440., 400.));
    assert_eq!(q(Maximize).on(reserved).f(), reserved.visible_frame, "maximize never covers the bar");
}

#[test]
fn gaps() {
    assert_eq!(q(LeftHalf).gap(10.).f(), r(10., 10., 705., 880.));
    assert_eq!(q(RightHalf).gap(10.).f(), r(725., 10., 705., 880.));
    assert_eq!(q(LeftHalf).gap(10.).f().max_x() + 10., q(RightHalf).gap(10.).f().min_x());
    assert_eq!(q(TopHalf).gap(10.).f().max_y() + 10., q(BottomHalf).gap(10.).f().min_y());
    let quarters = [
        q(TopLeftQuarter).gap(10.).f(),
        q(TopRightQuarter).gap(10.).f(),
        q(BottomLeftQuarter).gap(10.).f(),
        q(BottomRightQuarter).gap(10.).f(),
    ];
    assert_eq!(quarters[0].max_x() + 10., quarters[1].min_x());
    assert_eq!(quarters[0].max_y() + 10., quarters[2].min_y());
    assert!(quarters.iter().all(|f| f.min_x() >= 10. && f.min_y() >= 10. && f.max_x() <= 1430. && f.max_y() <= 890.));
    assert_eq!(q(FirstThreeFourths).gap(10.).f(), r(10., 10., 1065., 880.));
    assert_eq!(q(LastThreeFourths).gap(10.).f(), r(365., 10., 1065., 880.));
    assert_eq!(q(FirstThird).gap(10.).f().max_x() + 10., q(CenterThird).gap(10.).f().min_x());
    assert_eq!(q(CenterThird).gap(10.).f().max_x() + 10., q(LastThird).gap(10.).f().min_x());
    assert_eq!(q(LeftHalf).gap(9.).f().max_x() + 9., q(RightHalf).gap(9.).f().min_x(), "an odd gap stays exact");
    assert_eq!(q(Maximize).gap(12.).f(), r(12., 12., 1416., 876.));
    for gap in [-5., 0., 10_000.] {
        let rect = q(LeftHalf).gap(gap).f();
        assert!(rect.width > 0. && rect.height > 0.);
        assert!(MAIN.visible_frame.contains_rect(&rect));
    }
    assert_eq!(q(LeftHalf).gap(-5.).f(), q(LeftHalf).f());
    assert_eq!(q(LeftHalf).gap(f64::NAN).f(), q(LeftHalf).f());
    assert_eq!(q(LeftHalf).gap(f64::INFINITY).f(), q(LeftHalf).f());
    assert_eq!(q(LeftHalf).gap(10_000.).f(), q(LeftHalf).gap(90.).f(), "an oversized gap is capped");
}

#[test]
fn sizing() {
    assert_eq!(q(Maximize).f(), MAIN.visible_frame);
    let almost = q(AlmostMaximize).f();
    assert_eq!(almost, r(72., 45., 1296., 810.));
    assert_eq!(q(AlmostMaximize).window(almost).f(), almost);
    assert!(almost.mid_x() == MAIN.visible_frame.mid_x() && almost.mid_y() == MAIN.visible_frame.mid_y());
    let reasonable = q(ReasonableSize).f();
    assert_eq!(reasonable, r(288., 180., 864., 540.));
    assert_eq!(q(ReasonableSize).window(reasonable).f(), reasonable);
    let small = screen(7, r(0., 0., 1280., 800.), r(0., 0., 1280., 800.));
    assert_eq!(q(ReasonableSize).on(small).f(), r(256., 160., 768., 480.));
    let large = screen(8, r(0., 0., 3840., 2160.), r(0., 0., 3840., 2160.));
    let capped = q(ReasonableSize).on(large).f();
    assert!(capped.width == 1025. && capped.height == 900.);
    assert!(large.visible_frame.contains_rect(&capped));
    assert!((capped.mid_x() - large.visible_frame.mid_x()).abs() <= 0.5);
    assert!((capped.mid_y() - large.visible_frame.mid_y()).abs() <= 0.5);

    let window = r(100., 200., 300., 400.);
    let tall = q(MaximizeHeight).window(window).f();
    assert!(tall.min_x() == 100. && tall.width == 300. && tall.min_y() == 0. && tall.height == 900.);
    let wide = q(MaximizeWidth).window(window).f();
    assert!(wide.min_y() == 200. && wide.height == 400. && wide.min_x() == 0. && wide.width == 1440.);
    let stray = r(-900., -900., 200., 150.);
    let stray_tall = q(MaximizeHeight).window(stray).f();
    assert!(stray_tall.min_x() == 0. && stray_tall.width == 200.);
    assert!(!stray_tall.intersection(&MAIN.visible_frame).is_null());
    let stray_wide = q(MaximizeWidth).window(stray).f();
    assert!(stray_wide.min_y() == 0. && stray_wide.height == 150.);
    assert!(!stray_wide.intersection(&MAIN.visible_frame).is_null());

    assert_eq!(q(Center).window(window).f(), r(570., 250., 300., 400.));
    assert_eq!(q(Center).window(q(Center).window(window).f()).f(), q(Center).window(window).f());
    let huge = r(-500., -500., 3000., 2000.);
    let centred = q(Center).window(huge).f();
    assert!(centred.width <= 1440. && centred.height <= 900.);
    assert!(MAIN.visible_frame.contains_rect(&centred));
    assert_eq!(q(CenterHalf).f(), r(360., 0., 720., 900.));
    assert_eq!(q(CenterTwoThirds).f(), r(240., 0., 960., 900.));
}

#[test]
fn larger_smaller() {
    let start = r(100., 100., 600., 400.);
    let larger = q(MakeLarger).window(start).f();
    assert!(larger.width > start.width && larger.height > start.height);
    assert_eq!(q(MakeSmaller).window(larger).f(), start, "larger then smaller is exact");
    let smaller = q(MakeSmaller).window(start).f();
    assert_eq!(q(MakeLarger).window(smaller).f(), start, "smaller then larger is exact");
    assert!(larger.mid_x() == start.mid_x() && larger.mid_y() == start.mid_y());
    assert!(smaller.mid_x() == start.mid_x() && smaller.mid_y() == start.mid_y());
    let mut shrinking = start;
    for _ in 0..40 {
        shrinking = q(MakeSmaller).window(shrinking).f();
    }
    assert!(shrinking.width > 0. && shrinking.height > 0.);
    assert_eq!(q(MakeSmaller).window(shrinking).f(), shrinking, "shrinking saturates");
    let mut growing = start;
    for _ in 0..40 {
        growing = q(MakeLarger).window(growing).f();
    }
    assert_eq!(growing, MAIN.visible_frame);
    assert_eq!(q(MakeLarger).window(growing).f(), growing);
    let mut gapped = start;
    for _ in 0..40 {
        gapped = q(MakeLarger).window(gapped).gap(12.).f();
    }
    assert_eq!(gapped, q(Maximize).gap(12.).f(), "growing respects the gap");
}

#[test]
fn nudges() {
    let start = r(300., 300., 600., 400.);
    for c in [MoveLeft, MoveRight, MoveUp, MoveDown] {
        assert_eq!(q(c).window(start).f().size(), start.size());
    }
    assert_eq!(q(MoveLeft).window(start).f(), r(228., 300., 600., 400.));
    assert_eq!(q(MoveUp).window(start).f(), r(300., 255., 600., 400.));
    assert_eq!(q(MoveRight).window(q(MoveLeft).window(start).f()).f(), start);
    assert_eq!(q(MoveDown).window(q(MoveUp).window(start).f()).f(), start);
    let mut sliding = start;
    for _ in 0..30 {
        sliding = q(MoveLeft).window(sliding).f();
    }
    assert_eq!(sliding.min_x(), 0.);
    assert_eq!(sliding.size(), start.size());
    assert_eq!(q(MoveLeft).window(sliding).f(), sliding);
    let over_wide = r(100., 100., 2000., 400.);
    let pinned = q(MoveLeft).window(over_wide).f();
    assert_eq!(pinned.min_x(), 0.);
    assert_eq!(pinned.size(), over_wide.size());
}

#[test]
fn edges() {
    let start = r(300., 300., 600., 400.);
    assert_eq!(q(MoveToLeftEdge).window(start).f(), r(0., 300., 600., 400.));
    assert_eq!(q(MoveToRightEdge).window(start).f(), r(840., 300., 600., 400.));
    assert_eq!(q(MoveToTopEdge).window(start).f(), r(300., 0., 600., 400.));
    assert_eq!(q(MoveToBottomEdge).window(start).f(), r(300., 500., 600., 400.));
    assert_eq!(q(MoveToLeftEdge).window(start).gap(12.).f(), r(12., 300., 600., 400.));
    assert_eq!(q(MoveToRightEdge).window(start).gap(12.).f(), r(828., 300., 600., 400.));
    assert_eq!(q(MoveToTopEdge).window(start).gap(12.).f(), r(300., 12., 600., 400.));
    assert_eq!(q(MoveToBottomEdge).window(start).gap(12.).f(), r(300., 488., 600., 400.));
    assert_eq!(q(MoveToLeftEdge).window(r(300., -500., 600., 400.)).f(), r(0., 0., 600., 400.));
    assert_eq!(q(MoveToRightEdge).window(r(100., 100., 2000., 400.)).f(), r(0., 100., 2000., 400.));
    assert!(q(MoveToRightEdge).window(Rect::ZERO).frame().is_none(), "a window with no area stays put");

    let right = screen(2, r(1440., 0., 2560., 1440.), r(1440., 0., 2560., 1440.));
    let on_right = r(2000., 300., 600., 400.);
    let both = [MAIN, right];
    let left_edge = q(MoveToLeftEdge).window(on_right).all(&both).placement().unwrap();
    assert_eq!(left_edge.screen_id, right.id);
    assert_eq!(left_edge.frame, r(1440., 300., 600., 400.));
    assert_eq!(q(MoveToRightEdge).window(on_right).all(&both).f(), r(3400., 300., 600., 400.));
}

#[test]
fn displays() {
    assert!(q(NextDisplay).frame().is_none());
    assert!(q(PreviousDisplay).frame().is_none());
    let left = MAIN;
    let right = screen(2, r(1440., 0., 2560., 1440.), r(1440., 0., 2560., 1440.));
    let both = [right, left];
    assert_eq!(engine::ordered(&both).iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2]);

    let left_half = q(LeftHalf).on(left).f();
    let on_right = q(NextDisplay).window(left_half).all(&both).f();
    assert_eq!(on_right, r(1440., 0., 1280., 1440.));
    assert!(right.visible_frame.contains_rect(&on_right));
    assert_eq!(q(PreviousDisplay).window(on_right).all(&both).f(), left_half);
    assert_eq!(engine::placement(&Input::new(PreviousDisplay, left_half, both.to_vec())).unwrap().screen_id, 2);
    assert_eq!(engine::placement(&Input::new(NextDisplay, on_right, both.to_vec())).unwrap().screen_id, 1);

    assert_eq!(
        q(NextDisplay).window(left_half).gap(10.).last_tile(LeftHalf).all(&both).f(),
        q(LeftHalf).on(right).gap(10.).f()
    );
    assert_eq!(
        q(NextDisplay).window(q(FirstThird).on(left).f()).last_tile(FirstThird).all(&both).f(),
        q(FirstThird).on(right).f()
    );
    let kept =
        sequence(&[(LeftHalf, true), (NextDisplay, false), (NextDisplay, true)], r(100., 100., 600., 400.), &both);
    assert_eq!(kept[2], r(0., 0., 405., 563.), "a move that kept points leaves no tile to re-derive");

    let max_left = q(Maximize).on(left).gap(16.).f();
    let max_right = q(NextDisplay).window(max_left).gap(16.).all(&both).f();
    assert_eq!(max_right, q(Maximize).on(right).gap(16.).f());
    assert_eq!(q(PreviousDisplay).window(max_right).gap(16.).all(&both).f(), max_left);

    let quarter = r(368., 233., 704., 434.);
    let scaled = q(NextDisplay).window(quarter).gap(16.).all(&both).f();
    assert_eq!(scaled, r(2088., 368., 1264., 704.));
    assert_eq!(q(PreviousDisplay).window(scaled).gap(16.).all(&both).f(), quarter);

    let moved = |command, window, wraps, keeps, last: Option<CommandId>| {
        let mut input = Input::new(command, window, both.to_vec());
        input.gap = 16.;
        input.last_tile_command = last;
        input.wraps_displays = wraps;
        input.keeps_proportions = keeps;
        engine::placement(&input).map(|p| p.frame)
    };
    assert!(moved(NextDisplay, scaled, false, true, None).is_none());
    assert!(moved(PreviousDisplay, quarter, false, true, None).is_none());
    assert_eq!(moved(NextDisplay, quarter, false, true, None), Some(scaled));
    assert_eq!(moved(NextDisplay, quarter, true, false, None), Some(r(1808., 233., 704., 434.)));
    assert_eq!(moved(PreviousDisplay, r(1456., 16., 2000., 1200.), true, false, None), Some(r(0., 0., 1440., 900.)));
    let left_half_gap = q(LeftHalf).on(left).gap(16.).f();
    assert_eq!(moved(NextDisplay, left_half_gap, true, false, Some(LeftHalf)).unwrap().size(), left_half_gap.size());

    assert_eq!(engine::screen_containing(r(1150., 0., 500., 100.), &both).unwrap().id, 1);
    assert_eq!(engine::screen_containing(r(1300., 0., 500., 100.), &both).unwrap().id, 2);
    assert!(engine::screen_containing(r(-5000., -5000., 100., 100.), &both).is_some());
}

#[test]
fn display_cycle() {
    use WindowCycle::*;
    let left = MAIN;
    let right = screen(2, r(1440., 0., 1440., 900.), r(1440., 0., 1440., 900.));
    let both = [right, left];
    let on_left = r(100., 100., 600., 400.);
    assert_eq!(length(LeftHalf, Off, &both), 1);
    assert_eq!(length(LeftHalf, Sizes, &both), 3);
    assert_eq!(length(LeftHalf, Displays, &both), 4);
    assert_eq!(length(Maximize, Displays, &both), 1);
    assert_eq!(length(CenterHalf, Sizes, &both), 3);
    assert_eq!(length(CenterHalf, Displays, &both), 1);
    assert_eq!(length(LeftHalf, Displays, &[MAIN]), 1);

    let dq = |c, step| q(c).window(on_left).step(step).cycle(Displays).all(&both).f();
    let expected = [q(LeftHalf).on(left).f(), q(RightHalf).on(right).f(), q(LeftHalf).on(right).f(), q(RightHalf).on(left).f()];
    for (step, want) in expected.iter().enumerate() {
        assert_eq!(dq(LeftHalf, step as i64), *want, "left half display step {step}");
    }
    assert_eq!(dq(LeftHalf, 4), expected[0]);
    assert_eq!(dq(LeftHalf, -1), expected[3]);
    let mirror = [q(RightHalf).on(left).f(), q(LeftHalf).on(right).f(), q(RightHalf).on(right).f(), q(LeftHalf).on(left).f()];
    for (step, want) in mirror.iter().enumerate() {
        assert_eq!(dq(RightHalf, step as i64), *want, "right half display step {step}");
    }
    assert_eq!(dq(TopHalf, 1), q(BottomHalf).on(right).f());
    assert_eq!(dq(BottomHalf, 1), q(TopHalf).on(right).f());
    for step in 0..3 {
        assert_eq!(q(LeftHalf).window(on_left).sizes(step).all(&both).f(), q(LeftHalf).on(left).sizes(step).f());
    }
    for step in 0..4 {
        assert_eq!(dq(CenterHalf, step), q(CenterHalf).on(left).f());
    }

    let on_right = r(1540., 100., 600., 400.);
    let walked: Vec<_> = presses(LeftHalf, 5, on_right, &both).iter().map(|p| p.frame).collect();
    let walk = [
        q(LeftHalf).on(right).f(),
        q(RightHalf).on(left).f(),
        q(LeftHalf).on(left).f(),
        q(RightHalf).on(right).f(),
        q(LeftHalf).on(right).f(),
    ];
    assert_eq!(walked, walk, "left half from the right display");

    let mut input = Input::new(LeftHalf, on_left, both.to_vec());
    input.step = 1;
    input.cycle = Displays;
    input.origin_screen_id = Some(99);
    assert_eq!(engine::placement(&input).unwrap().frame, expected[1], "an unplugged origin counts from the host");

    for start in [on_left, on_right] {
        for c in [LeftHalf, RightHalf] {
            let lap = presses(c, length(c, Displays, &both), start, &both);
            let frames: Vec<_> = lap.iter().map(|p| p.frame).collect();
            for i in 0..frames.len() {
                for j in i + 1..frames.len() {
                    assert_ne!(frames[i], frames[j], "{} visits four distinct slots", c.raw());
                }
            }
            assert_eq!(lap.iter().map(|p| p.screen_id).collect::<HashSet<_>>(), [1, 2].into());
        }
    }

    let narrow = screen(3, r(1440., 0., 200., 900.), r(1440., 0., 200., 900.));
    assert_eq!(
        q(LeftHalf).window(on_left).gap(100.).step(2).cycle(Displays).all(&[left, narrow]).f(),
        q(LeftHalf).on(narrow).gap(100.).f(),
        "the destination display sanitises the gap"
    );
    for &c in CommandId::ALL.iter().filter(|c| !CYCLES_ON_REPEAT.contains(c)) {
        for &cy in WindowCycle::ALL {
            assert_eq!(length(c, cy, &both), 1, "{} has no cycle under {}", c.raw(), cy.raw());
        }
    }
}

#[test]
fn restore() {
    assert!(q(Restore).frame().is_none());
    let recorded = r(123., 234., 456., 321.);
    assert_eq!(q(Restore).restore(recorded).f(), recorded);
    let stranded = r(9000., 9000., 400., 300.);
    let recovered = q(Restore).restore(stranded).f();
    assert_eq!(recovered.size(), stranded.size());
    assert!(MAIN.visible_frame.contains_rect(&recovered));
    assert_eq!(recovered.mid_x(), MAIN.visible_frame.mid_x());
}

fn obs(frame: Rect, screen: i64) -> Observed { Observed::new(frame, screen) }

#[test]
fn full_screen_restore() {
    let half = r(0., 0., 720., 900.);
    let original = r(100., 100., 600., 400.);
    let full = r(0., 0., 1440., 900.);

    let mut left = WindowActionMemory::<i32>::default();
    let leaving = left.decide(&1, Some(LeftHalf), obs(full, 1).full_screen(true), 3, CLOCK);
    assert_eq!(leaving.step, 0);
    assert!(leaving.restores_full_screen);
    left.commit(1, Some(LeftHalf), None, &leaving, half, 1, CLOCK, false);
    let back = left.decide(&1, Some(Restore), obs(half, 1), 1, CLOCK);
    assert!(back.can_restore && back.restores_full_screen);
    left.commit(1, Some(Restore), None, &back, half, 1, CLOCK, true);
    let again = left.decide(&1, Some(Restore), obs(full, 1).full_screen(true), 1, CLOCK);
    assert!(again.can_restore && again.restores_full_screen, "a window Restore fullscreened is the same chain");

    let mut moved = WindowActionMemory::<i32>::default();
    let mv = moved.decide(&1, Some(NextDisplay), obs(full, 1).full_screen(true), 1, CLOCK);
    moved.commit(1, Some(NextDisplay), None, &mv, original, 2, CLOCK, true);
    let after = moved.decide(&1, Some(Restore), obs(r(1440., 0., 2560., 1440.), 2).full_screen(true), 1, CLOCK);
    assert!(after.can_restore && after.restores_full_screen);
    let by_hand = moved.decide(&1, Some(Restore), obs(original, 2), 1, CLOCK);
    assert!(by_hand.restores_full_screen, "leaving our fullscreen for the frame we placed keeps the chain");

    let mut outside = WindowActionMemory::<i32>::default();
    let seed = outside.decide(&1, Some(LeftHalf), obs(original, 1), 1, CLOCK);
    assert!(!seed.restores_full_screen);
    outside.commit(1, Some(LeftHalf), None, &seed, half, 1, CLOCK, false);
    let external = outside.decide(&1, Some(Restore), obs(full, 1).full_screen(true), 1, CLOCK);
    assert!(external.restores_full_screen && external.last_tile_command.is_none());
    assert_eq!(external.restore_frame, full, "and refreshes the restore point");
}

#[test]
fn memory() {
    let half = r(0., 0., 720., 900.);
    let original = r(100., 100., 600., 400.);
    let mut memory = WindowActionMemory::<i32>::default();
    let mut decision = memory.decide(&1, Some(LeftHalf), obs(original, 1), 3, CLOCK);
    assert_eq!(decision.step, 0);
    assert!(!decision.can_restore);
    assert_eq!(decision.restore_frame, original);
    assert_eq!(decision.origin_screen_id, 1);
    memory.commit(1, Some(LeftHalf), None, &decision, half, 1, CLOCK, false);
    for expected in [1, 2, 0, 1] {
        let applied = q(LeftHalf).step(expected).f();
        let current = memory.record(&1).unwrap().applied_frame;
        decision = memory.decide(&1, Some(LeftHalf), obs(current, 1), 3, CLOCK);
        assert_eq!(decision.step, expected, "the cycle advances to step {expected}");
        assert_eq!(decision.restore_frame, original);
        assert!(decision.can_restore);
        memory.commit(1, Some(LeftHalf), None, &decision, applied, 1, CLOCK, false);
    }
    let current = memory.record(&1).unwrap().applied_frame;
    decision = memory.decide(&1, Some(RightHalf), obs(current, 1), 3, CLOCK);
    assert_eq!(decision.step, 0);
    assert_eq!(decision.restore_frame, original);
    decision = memory.decide(&1, Some(LeftHalf), obs(current, 2), 3, CLOCK);
    assert_eq!(decision.step, 0);
    assert_eq!(decision.origin_screen_id, 2);
    decision = memory.decide(&99, Some(LeftHalf), obs(original, 1), 3, CLOCK);
    assert!(decision.step == 0 && !decision.can_restore);

    let mut crossing = WindowActionMemory::<i32>::default();
    let seed = crossing.decide(&1, Some(LeftHalf), obs(original, 1), 4, CLOCK);
    crossing.commit(1, Some(LeftHalf), None, &seed, half, 2, CLOCK, false);
    decision = crossing.decide(&1, Some(LeftHalf), obs(half, 2), 4, CLOCK);
    assert_eq!(decision.step, 1);
    assert_eq!(decision.origin_screen_id, 1);

    let mut dragged = WindowActionMemory::<i32>::default();
    let seed = dragged.decide(&1, Some(LeftHalf), obs(original, 1), 3, CLOCK);
    dragged.commit(1, Some(LeftHalf), Some(LeftHalf), &seed, half, 1, CLOCK, false);
    let by_user = r(400., 400., 500., 300.);
    decision = dragged.decide(&1, Some(LeftHalf), obs(by_user, 1), 3, CLOCK);
    assert_eq!(decision.step, 0);
    assert_eq!(decision.restore_frame, by_user);
    assert!(decision.last_tile_command.is_none());
    let quantised = r(half.x + 1., half.y, half.width - 1., half.height);
    decision = dragged.decide(&1, Some(LeftHalf), obs(quantised, 1), 3, CLOCK);
    assert_eq!(decision.step, 1, "a sub-tolerance difference keeps the cycle running");
    assert_eq!(decision.last_tile_command, Some(LeftHalf));

    let mut pinned = WindowActionMemory::<i32>::default();
    let mut d = pinned.decide(&1, Some(LeftHalf), obs(original, 1), 1, CLOCK);
    for _ in 0..5 {
        pinned.commit(1, Some(LeftHalf), None, &d, half, 1, CLOCK, false);
        d = pinned.decide(&1, Some(LeftHalf), obs(half, 1), 1, CLOCK);
        assert_eq!(d.step, 0);
    }

    let mut non = WindowActionMemory::<i32>::default();
    let maximized = MAIN.visible_frame;
    let len = length(Maximize, WindowCycle::Sizes, &[MAIN]);
    let mut d = non.decide(&1, Some(Maximize), obs(original, 1), len, CLOCK);
    for _ in 0..5 {
        non.commit(1, Some(Maximize), None, &d, maximized, 1, CLOCK, false);
        d = non.decide(&1, Some(Maximize), obs(maximized, 1), len, CLOCK);
        assert_eq!(d.step, 0);
    }

    let mut timed = WindowActionMemory::<i32>::new(64, Some(60.));
    let seed = timed.decide(&1, Some(LeftHalf), obs(original, 1), 3, CLOCK);
    timed.commit(1, Some(LeftHalf), None, &seed, half, 1, CLOCK, false);
    assert_eq!(timed.decide(&1, Some(LeftHalf), obs(half, 1), 3, CLOCK + 30.).step, 1);
    assert_eq!(timed.decide(&1, Some(LeftHalf), obs(half, 1), 3, CLOCK + 120.).step, 0);

    let mut run = WindowActionMemory::<i32>::default();
    let mut rd = run.decide(&1, Some(LeftHalf), obs(original, 1), 3, CLOCK);
    run.commit(1, Some(LeftHalf), None, &rd, half, 1, CLOCK, false);
    let mut applied = half;
    for c in [Maximize, TopRightQuarter, CenterThird] {
        rd = run.decide(&1, Some(c), obs(applied, 1), 3, CLOCK);
        applied = q(c).f();
        run.commit(1, Some(c), None, &rd, applied, 1, CLOCK, false);
    }
    rd = run.decide(&1, Some(Restore), obs(applied, 1), 3, CLOCK);
    assert_eq!(rd.restore_frame, original, "the restore point survives three other commands");
    assert!(rd.can_restore);
    let restored = q(Restore).restore(rd.restore_frame).f();
    assert_eq!(restored, original);
    run.commit(1, Some(Restore), None, &rd, restored, 1, CLOCK, false);
    let second = run.decide(&1, Some(Restore), obs(restored, 1), 3, CLOCK);
    assert_eq!(q(Restore).restore(second.restore_frame).f(), original, "a second restore is idempotent");

    run.forget_cycle(&1, true);
    let rec = run.record(&1).unwrap();
    assert_eq!(rec.step, 0);
    assert_eq!(rec.origin_screen_id, rec.screen_id);
    assert_eq!(rec.restore_frame, original);
    let toggled = run.decide(&1, Some(Restore), obs(r(0., 0., 1440., 900.), 1).full_screen(true), 1, CLOCK);
    assert!(toggled.can_restore && !toggled.restores_full_screen);
    assert_eq!(toggled.restore_frame, original);

    let mut bounded = WindowActionMemory::<i32>::new(64, None);
    for key in 0..100 {
        let d = bounded.decide(&key, Some(LeftHalf), obs(original, 1), 3, CLOCK);
        bounded.commit(key, Some(LeftHalf), None, &d, half, 1, CLOCK, false);
    }
    assert_eq!(bounded.len(), 64);
    assert!(bounded.record(&99).is_some());
    assert!(bounded.record(&0).is_none());
    assert!(bounded.record(&36).is_some());
    bounded.forget_where(|k| k % 2 == 0);
    assert!(bounded.record(&99).is_some());
    assert!(bounded.record(&98).is_none());
    bounded.forget(&99);
    assert!(bounded.record(&99).is_none());
}

#[test]
fn tiled_restore_point() {
    let mut memory = WindowActionMemory::<i32>::default();
    let d = memory.decide(&1, Some(LeftHalf), obs(r(0., 0., 700., 800.), 1).tiled(true), 1, CLOCK);
    assert!(d.restores_tiled, "a window taken out of tiling restores into tiling");
    memory.commit(1, Some(LeftHalf), Some(LeftHalf), &d, r(0., 0., 720., 900.), 1, CLOCK, false);
    let back = memory.decide(&1, Some(Restore), obs(r(0., 0., 720., 900.), 1), 1, CLOCK);
    assert!(back.can_restore && back.restores_tiled);
}

#[test]
fn fuzz() {
    let displays: Vec<Vec<Screen>> = vec![
        vec![MAIN],
        vec![MAIN, screen(2, r(1440., -200., 2560., 1440.), r(1440., -175., 2560., 1390.))],
        vec![
            screen(5, r(0., 0., 1024., 640.), r(0., 25., 1024., 590.)),
            screen(6, r(-3840., 0., 3840., 2160.), r(-3840., 25., 3840., 2060.)),
        ],
    ];
    let windows =
        [r(100., 100., 600., 400.), r(0., 0., 0., 0.), r(-900., -900., 200., 150.), r(200., 200., 5000., 4000.), r(1439., 899., 1., 1.)];
    let mut checked = 0;
    let mut problems = vec![];
    for screens in &displays {
        for &window in &windows {
            for gap in [0., 1., 8., 25., 200.] {
                for &cycle in WindowCycle::ALL {
                    for step in [0, 1, 5, -3] {
                        for &command in CommandId::ALL {
                            let mut input = Input::new(command, window, screens.clone());
                            input.gap = gap;
                            input.step = step;
                            input.cycle = cycle;
                            input.restore_frame = Some(window);
                            let Some(p) = engine::placement(&input) else { continue };
                            checked += 1;
                            let rect = p.frame;
                            let label = format!("{} gap {gap} step {step} window {window:?}", command.raw());
                            if ![rect.x, rect.y, rect.width, rect.height].iter().all(|v| v.is_finite()) {
                                problems.push(format!("non-finite frame: {label}"));
                            }
                            if rect.width < 0. || rect.height < 0. {
                                problems.push(format!("negative size: {label}"));
                            }
                            let Some(host) = screens.iter().find(|s| s.id == p.screen_id) else {
                                problems.push(format!("unknown screen id: {label}"));
                                continue;
                            };
                            if rect.intersection(&host.visible_frame).is_null() {
                                problems.push(format!("off-screen frame: {label}"));
                            }
                            if engine::placement(&input).map(|p| p.frame) != Some(rect) {
                                problems.push(format!("non-deterministic: {label}"));
                            }
                            let mut repeated = input.clone();
                            repeated.window_frame = rect;
                            let drifting = [MakeLarger, MakeSmaller, MoveLeft, MoveRight, MoveUp, MoveDown, NextDisplay, PreviousDisplay];
                            if step == 0
                                && !drifting.contains(&command)
                                && let Some(again) = engine::placement(&repeated).map(|p| p.frame)
                                && again != rect
                            {
                                problems.push(format!("drifts on repeat: {label} — {rect:?} then {again:?}"));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 1000, "the fuzz sweep exercised a meaningful number of placements");
    assert!(problems.is_empty(), "fuzz sweep found violations: {:#?}", &problems[..problems.len().min(10)]);
}
