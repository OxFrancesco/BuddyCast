// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowPlacementEngine.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Pure geometry, entirely in global layout space: top-left origin, +Y down, logical pixels.
//! On Hyprland that is the compositor's own layout space, so no flip exists anywhere.

use super::command::{CommandId, Kind, WindowCycle};
use super::geom::{Point, Rect, Size};

/// A display. `visible_frame` excludes bars and other reserved areas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Hyprland's monitor id; any stable value in tests.
    pub id: i64,
    pub frame: Rect,
    pub visible_frame: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    /// Left, or top, since +Y points down.
    Min,
    Center,
    Max,
}

/// Where a window that refused to shrink sits in its slot; a left half stays left-aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Anchor {
    pub horizontal: Axis,
    pub vertical: Axis,
}

impl Anchor {
    pub const TOP_LEADING: Anchor = Anchor { horizontal: Axis::Min, vertical: Axis::Min };
    pub const CENTERED: Anchor = Anchor { horizontal: Axis::Center, vertical: Axis::Center };

    pub const fn new(horizontal: Axis, vertical: Axis) -> Self { Self { horizontal, vertical } }

    /// Places `size` inside `slot` per the anchor.
    pub fn place(&self, size: Size, slot: Rect) -> Rect {
        fn origin(axis: Axis, slot_min: f64, slot_len: f64, len: f64) -> f64 {
            match axis {
                Axis::Min => slot_min,
                Axis::Center => slot_min + (slot_len - len) / 2.0,
                Axis::Max => slot_min + slot_len - len,
            }
        }
        Rect::new(
            origin(self.horizontal, slot.min_x(), slot.w(), size.width),
            origin(self.vertical, slot.min_y(), slot.h(), size.height),
            size.width,
            size.height,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub command: CommandId,
    pub window_frame: Rect,
    pub screens: Vec<Screen>,
    pub gap: f64,
    /// Cycle position, supplied by `WindowActionMemory` so the geometry itself stays stateless.
    pub step: i64,
    pub cycle: WindowCycle,
    /// The display the chain started on; `None`, or one since unplugged, means the host.
    pub origin_screen_id: Option<i64>,
    /// Read only by `Restore`.
    pub restore_frame: Option<Rect>,
    /// The tile that last placed this window, so a display move re-derives rather than scales.
    pub last_tile_command: Option<CommandId>,
    pub wraps_displays: bool,
    /// Off, a display move keeps the window's size in pixels.
    pub keeps_proportions: bool,
}

impl Input {
    pub fn new(command: CommandId, window_frame: Rect, screens: Vec<Screen>) -> Self {
        Self {
            command,
            window_frame,
            screens,
            gap: 0.0,
            step: 0,
            cycle: WindowCycle::Off,
            origin_screen_id: None,
            restore_frame: None,
            last_tile_command: None,
            wraps_displays: true,
            keeps_proportions: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub frame: Rect,
    pub screen_id: i64,
    pub anchor: Anchor,
    pub resizes: bool,
    /// The tile the window now is, which a later display move re-derives instead of scaling.
    pub tile: Option<CommandId>,
}

impl Placement {
    fn new(frame: Rect, screen_id: i64, anchor: Anchor, resizes: bool) -> Self {
        Self { frame, screen_id, anchor, resizes, tile: None }
    }
}

const STEP_FRACTION: f64 = 0.05;
const ALMOST_MAXIMIZE_FRACTION: f64 = 0.9;
const REASONABLE_SIZE_FRACTION: f64 = 0.6;
/// Hard ceiling: 60% of a 5K display is not a reasonable size for a window.
const REASONABLE_SIZE_MAX: Size = Size::new(1025.0, 900.0);
const ONE_THIRD: f64 = 1.0 / 3.0;
const TWO_THIRDS: f64 = 2.0 / 3.0;
const SIZE_CYCLE: [f64; 3] = [0.5, ONE_THIRD, TWO_THIRDS];

/// The gaps Settings offers; the file is held to the same range.
pub const GAP_RANGE: std::ops::RangeInclusive<i64> = 0..=64;

/// The target placement, or `None` when the mover should write nothing at all.
pub fn placement(input: &Input) -> Option<Placement> {
    let mut placement = geometry(input)?;
    placement.tile = tile_landed_by(input);
    Some(placement)
}

/// Off, Keep aspect ratio moves the window in pixels, so it stops being the tile it was.
fn tile_landed_by(input: &Input) -> Option<CommandId> {
    match input.command {
        CommandId::NextDisplay | CommandId::PreviousDisplay => {
            let last = input.last_tile_command?;
            (input.keeps_proportions && is_tile_command(last)).then_some(last)
        }
        command => is_tile_command(command).then_some(command),
    }
}

fn geometry(input: &Input) -> Option<Placement> {
    let command = input.command.command();
    if !matches!(command.kind, Kind::Geometry | Kind::Restore) || input.screens.is_empty() {
        return None;
    }
    if command.kind == Kind::Restore {
        return restore_placement(input);
    }
    let host = screen_containing(input.window_frame, &input.screens)?;
    if !(host.visible_frame.width > 0.0 && host.visible_frame.height > 0.0) {
        return None;
    }
    if matches!(input.command, CommandId::NextDisplay | CommandId::PreviousDisplay) {
        return display_placement(input, &host);
    }

    let gap = sanitized_gap(input.gap, host.visible_frame);
    // `cycle_length` is 1 for a non-cycling command, so a stale step can never leak in.
    let step = wrapped(input.step, cycle_length(input.command, &input.screens, input.cycle));

    if let Some(half) = Half::of(input.command) {
        return Some(half_placement(input, half, &host, step));
    }
    let base = if input.command == CommandId::CenterHalf {
        Some(centered_fractions(SIZE_CYCLE[step as usize]))
    } else {
        tile_fractions(input.command)
    };
    if let Some(base) = base {
        let fractions = oriented(base, input.command, &host);
        return Some(tile_placement(fractions, &host, gap));
    }

    let canvas = canvas(host.visible_frame, gap);
    if !(canvas.width > 0.0 && canvas.height > 0.0) {
        return None;
    }
    let current = input.window_frame;

    use CommandId::*;
    match input.command {
        Maximize => Some(Placement::new(canvas, host.id, Anchor::TOP_LEADING, true)),
        AlmostMaximize => {
            let size = Size::new(canvas.width * ALMOST_MAXIMIZE_FRACTION, canvas.height * ALMOST_MAXIMIZE_FRACTION);
            Some(Placement::new(rounded(Anchor::CENTERED.place(size, canvas)), host.id, Anchor::CENTERED, true))
        }
        // The cap makes this display-independent; 0.6 < 1 stays inside the canvas unclamped.
        ReasonableSize => {
            let size = Size::new(
                (canvas.width * REASONABLE_SIZE_FRACTION).min(REASONABLE_SIZE_MAX.width),
                (canvas.height * REASONABLE_SIZE_FRACTION).min(REASONABLE_SIZE_MAX.height),
            );
            Some(Placement::new(rounded(Anchor::CENTERED.place(size, canvas)), host.id, Anchor::CENTERED, true))
        }
        // Both keep the untouched axis, but clamp it, so an off-display window comes back.
        MaximizeHeight => {
            let frame = Rect::new(current.min_x(), canvas.min_y(), current.w(), canvas.height);
            Some(Placement::new(rounded(clamped(frame, canvas)), host.id, Anchor::TOP_LEADING, true))
        }
        MaximizeWidth => {
            let frame = Rect::new(canvas.min_x(), current.min_y(), canvas.width, current.h());
            Some(Placement::new(rounded(clamped(frame, canvas)), host.id, Anchor::TOP_LEADING, true))
        }
        Center => {
            let size = Size::new(current.w().min(canvas.width), current.h().min(canvas.height));
            Some(Placement::new(rounded(Anchor::CENTERED.place(size, canvas)), host.id, Anchor::CENTERED, true))
        }
        MakeLarger | MakeSmaller => Some(Placement::new(
            resized(current, canvas, input.command == MakeLarger),
            host.id,
            Anchor::CENTERED,
            true,
        )),
        MoveLeft | MoveRight | MoveUp | MoveDown | MoveToLeftEdge | MoveToRightEdge | MoveToTopEdge
        | MoveToBottomEdge => {
            if current.is_empty() {
                return None;
            }
            Some(Placement::new(shifted(current, canvas, input.command), host.id, Anchor::TOP_LEADING, false))
        }
        _ => None,
    }
}

// MARK: - Screens

/// The display a window lives on: most overlapping area wins, else the one holding its centre.
pub fn screen_containing(frame: Rect, screens: &[Screen]) -> Option<Screen> {
    let mut best: Option<(Screen, f64)> = None;
    for screen in screens {
        let overlap = screen.frame.intersection(&frame);
        let area = if overlap.is_null() { 0.0 } else { overlap.width * overlap.height };
        if area > best.map_or(0.0, |b| b.1) {
            best = Some((*screen, area));
        }
    }
    if let Some((screen, area)) = best
        && area > 0.0
    {
        return Some(screen);
    }
    let centre = Point::new(frame.mid_x(), frame.mid_y());
    screens.iter().find(|s| s.frame.contains_point(centre)).or(screens.first()).copied()
}

/// Left-to-right, then top-to-bottom: stable however the compositor lists its monitors.
pub fn ordered(screens: &[Screen]) -> Vec<Screen> {
    let mut sorted = screens.to_vec();
    sorted.sort_by(|a, b| {
        if a.frame.min_x() != b.frame.min_x() {
            a.frame.min_x().total_cmp(&b.frame.min_x())
        } else {
            a.frame.min_y().total_cmp(&b.frame.min_y())
        }
    });
    sorted
}

fn display_placement(input: &Input, host: &Screen) -> Option<Placement> {
    let ordered = ordered(&input.screens);
    // A single display makes both commands a quiet no-op rather than a pointless re-place.
    if ordered.len() <= 1 {
        return None;
    }
    let index = ordered.iter().position(|s| s.id == host.id)? as i64;
    let next = index + if input.command == CommandId::NextDisplay { 1 } else { -1 };
    let count = ordered.len() as i64;
    if !input.wraps_displays && !(0..count).contains(&next) {
        return None;
    }
    let destination = ordered[((next + count) % count) as usize];
    let frame = moved(input, host, &destination);
    Some(Placement::new(frame, destination.id, Anchor::CENTERED, true))
}

fn moved(input: &Input, from: &Screen, to: &Screen) -> Rect {
    let frame = input.window_frame;
    let target_gap = sanitized_gap(input.gap, to.visible_frame);
    let source = canvas(from.visible_frame, sanitized_gap(input.gap, from.visible_frame));
    let target = canvas(to.visible_frame, target_gap);
    if !input.keeps_proportions {
        let kept = Rect::new(
            target.min_x() + frame.min_x() - source.min_x(),
            target.min_y() + frame.min_y() - source.min_y(),
            to.visible_frame.width.min(frame.w()),
            to.visible_frame.height.min(frame.h()),
        );
        return rounded(clamped(kept, to.visible_frame));
    }
    // Exactness beats proportion: an untouched tile re-derives instead of being scaled.
    if let Some(last) = input.last_tile_command
        && let Some(base) = tile_fractions(last)
    {
        let f = oriented(base, last, to);
        return tile(to.visible_frame, f.x0, f.x1, f.y0, f.y1, target_gap);
    }
    if !(source.width > 0.0 && source.height > 0.0) {
        return frame;
    }
    let rel_x = (frame.min_x() - source.min_x()) / source.width;
    let rel_y = (frame.min_y() - source.min_y()) / source.height;
    let scaled = Rect::new(
        target.min_x() + rel_x * target.width,
        target.min_y() + rel_y * target.height,
        to.visible_frame.width.min(frame.w() / source.width * target.width),
        to.visible_frame.height.min(frame.h() / source.height * target.height),
    );
    rounded(clamped(scaled, to.visible_frame))
}

// MARK: - Restore

fn restore_placement(input: &Input) -> Option<Placement> {
    let restore = input.restore_frame?;
    let host = screen_containing(restore, &input.screens)?;
    let overlap = host.visible_frame.intersection(&restore);
    // A restore point stranded off every display comes back centred, not unreachable.
    let stranded = overlap.is_null() || overlap.width < 40.0 || overlap.height < 40.0;
    let frame = if stranded {
        rounded(clamped(Anchor::CENTERED.place(restore.size(), host.visible_frame), host.visible_frame))
    } else {
        restore
    };
    Some(Placement::new(frame, host.id, Anchor::CENTERED, true))
}

// MARK: - Tiles

#[derive(Clone, Copy, Debug)]
struct Fractions {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    anchor: Anchor,
}

impl Fractions {
    const fn new(x0: f64, x1: f64, y0: f64, y1: f64, anchor: Anchor) -> Self { Self { x0, x1, y0, y1, anchor } }

    fn transposed(self) -> Self {
        Self {
            x0: self.y0,
            x1: self.y1,
            y0: self.x0,
            y1: self.x1,
            anchor: Anchor::new(self.anchor.vertical, self.anchor.horizontal),
        }
    }
}

/// Named by order rather than by side, so a portrait screen stacks them top to bottom.
const FOLLOWS_LONG_SIDE: &[CommandId] = &[
    CommandId::FirstThreeFourths,
    CommandId::LastThreeFourths,
    CommandId::FirstThird,
    CommandId::CenterThird,
    CommandId::LastThird,
    CommandId::FirstTwoThirds,
    CommandId::LastTwoThirds,
    CommandId::CenterHalf,
    CommandId::CenterTwoThirds,
];

/// Reads the display's `frame`, so a side or bottom bar never decides the orientation.
fn oriented(fractions: Fractions, command: CommandId, screen: &Screen) -> Fractions {
    let portrait = screen.frame.height > screen.frame.width;
    if portrait && FOLLOWS_LONG_SIDE.contains(&command) { fractions.transposed() } else { fractions }
}

#[derive(Clone, Copy, PartialEq)]
enum HalfAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Leading,
    Trailing,
}

#[derive(Clone, Copy)]
struct Half {
    axis: HalfAxis,
    edge: Edge,
}

impl Half {
    fn of(command: CommandId) -> Option<Half> {
        let (axis, edge) = match command {
            CommandId::LeftHalf => (HalfAxis::Horizontal, Edge::Leading),
            CommandId::RightHalf => (HalfAxis::Horizontal, Edge::Trailing),
            CommandId::TopHalf => (HalfAxis::Vertical, Edge::Leading),
            CommandId::BottomHalf => (HalfAxis::Vertical, Edge::Trailing),
            _ => return None,
        };
        Some(Half { axis, edge })
    }

    /// Bounds covering `fraction` of the screen along the axis, pinned to the edge.
    fn fractions(self, fraction: f64) -> Fractions {
        let leads = self.edge == Edge::Leading;
        let span = if leads { (0.0, fraction) } else { (1.0 - fraction, 1.0) };
        let along = if leads { Axis::Min } else { Axis::Max };
        match self.axis {
            HalfAxis::Horizontal => Fractions::new(span.0, span.1, 0.0, 1.0, Anchor::new(along, Axis::Min)),
            HalfAxis::Vertical => Fractions::new(0.0, 1.0, span.0, span.1, Anchor::new(Axis::Min, along)),
        }
    }
}

/// Presses before the chain wraps; 1 means this command doesn't cycle at all.
pub fn cycle_length(command: CommandId, screens: &[Screen], cycle: WindowCycle) -> i64 {
    if !command.command().cycles_on_repeat {
        return 1;
    }
    match cycle {
        WindowCycle::Off => 1,
        WindowCycle::Sizes => SIZE_CYCLE.len() as i64,
        // Only an edge half has a strip slot; one display is a no-op, not an in-place flip.
        WindowCycle::Displays => {
            if screens.len() > 1 && Half::of(command).is_some() {
                screens.len() as i64 * 2
            } else {
                1
            }
        }
    }
}

/// A half's slot this press: its own edge on the host, or one walked along the display strip.
fn half_placement(input: &Input, half: Half, host: &Screen, step: i64) -> Placement {
    if input.cycle != WindowCycle::Displays {
        return tile_placement(half.fractions(SIZE_CYCLE[step as usize]), host, input.gap);
    }
    let strip = ordered(&input.screens);
    // Mid-chain the window sits on another display, so counting from it would overshoot.
    let origin_index = strip
        .iter()
        .position(|s| Some(s.id) == input.origin_screen_id)
        .or_else(|| strip.iter().position(|s| s.id == host.id));
    let Some(origin_index) = origin_index.filter(|_| strip.len() > 1) else {
        return tile_placement(half.fractions(0.5), host, input.gap);
    };
    // Left and Top walk backwards, so one shortcut sweeps the whole desktop in one direction.
    let leads = half.edge == Edge::Leading;
    let base = origin_index as i64 * 2 + if leads { 0 } else { 1 };
    let slot = wrapped(base + if leads { -step } else { step }, strip.len() as i64 * 2);
    let edge = if slot % 2 == 0 { Edge::Leading } else { Edge::Trailing };
    tile_placement(Half { axis: half.axis, edge }.fractions(0.5), &strip[(slot / 2) as usize], input.gap)
}

fn tile_placement(f: Fractions, screen: &Screen, gap: f64) -> Placement {
    let frame = tile(screen.visible_frame, f.x0, f.x1, f.y0, f.y1, sanitized_gap(gap, screen.visible_frame));
    Placement::new(frame, screen.id, f.anchor, true)
}

fn centered_fractions(width: f64) -> Fractions {
    Fractions::new((1.0 - width) / 2.0, (1.0 + width) / 2.0, 0.0, 1.0, Anchor::new(Axis::Center, Axis::Min))
}

/// Fractional bounds of a tile command at its base position, or `None` if it isn't one.
fn tile_fractions(command: CommandId) -> Option<Fractions> {
    if let Some(half) = Half::of(command) {
        return Some(half.fractions(0.5));
    }
    use Axis::*;
    use CommandId::*;
    Some(match command {
        TopLeftQuarter => Fractions::new(0.0, 0.5, 0.0, 0.5, Anchor::TOP_LEADING),
        TopRightQuarter => Fractions::new(0.5, 1.0, 0.0, 0.5, Anchor::new(Max, Min)),
        BottomLeftQuarter => Fractions::new(0.0, 0.5, 0.5, 1.0, Anchor::new(Min, Max)),
        BottomRightQuarter => Fractions::new(0.5, 1.0, 0.5, 1.0, Anchor::new(Max, Max)),
        FirstThreeFourths => Fractions::new(0.0, 0.75, 0.0, 1.0, Anchor::TOP_LEADING),
        LastThreeFourths => Fractions::new(0.25, 1.0, 0.0, 1.0, Anchor::new(Max, Min)),
        FirstThird => Fractions::new(0.0, ONE_THIRD, 0.0, 1.0, Anchor::TOP_LEADING),
        CenterThird => Fractions::new(ONE_THIRD, TWO_THIRDS, 0.0, 1.0, Anchor::new(Axis::Center, Min)),
        LastThird => Fractions::new(TWO_THIRDS, 1.0, 0.0, 1.0, Anchor::new(Max, Min)),
        FirstTwoThirds => Fractions::new(0.0, TWO_THIRDS, 0.0, 1.0, Anchor::TOP_LEADING),
        LastTwoThirds => Fractions::new(ONE_THIRD, 1.0, 0.0, 1.0, Anchor::new(Max, Min)),
        // Half the screen's area, so it reads as the family sibling of Center Third.
        CenterHalf => centered_fractions(0.5),
        CenterTwoThirds => {
            Fractions::new(ONE_THIRD / 2.0, 1.0 - ONE_THIRD / 2.0, 0.0, 1.0, Anchor::new(Axis::Center, Min))
        }
        _ => return None,
    })
}

/// Whether the command lands on the fractional grid, which a display move can re-derive.
pub fn is_tile_command(command: CommandId) -> bool { tile_fractions(command).is_some() }

/// A tile from fractional bounds of `visible`: a boundary edge takes the full gap, an interior
/// edge half, so two neighbours leave exactly `gap` between them.
pub fn tile(visible: Rect, x0: f64, x1: f64, y0: f64, y1: f64, gap: f64) -> Rect {
    let left = visible.min_x() + x0 * visible.width + if x0 == 0.0 { gap } else { gap / 2.0 };
    let right = visible.min_x() + x1 * visible.width - if x1 == 1.0 { gap } else { gap / 2.0 };
    let top = visible.min_y() + y0 * visible.height + if y0 == 0.0 { gap } else { gap / 2.0 };
    let bottom = visible.min_y() + y1 * visible.height - if y1 == 1.0 { gap } else { gap / 2.0 };
    rounded(Rect::new(left, top, (right - left).max(1.0), (bottom - top).max(1.0)))
}

/// The box free-floating commands work in: full gap on every side, not the grid's halves.
pub fn canvas(visible: Rect, gap: f64) -> Rect { rounded(visible.inset_by(gap, gap)) }

// MARK: - Sizing

/// Never let repeated shrinking collapse a window to nothing.
fn minimum_size(canvas: Rect) -> Size {
    Size::new(
        canvas.width.min(200f64.max(canvas.width * 0.15)),
        canvas.height.min(150f64.max(canvas.height * 0.15)),
    )
}

/// Even, so each edge moves a whole pixel and the two commands stay exactly invertible.
fn even_step(dimension: f64) -> f64 { 2f64.max((dimension * STEP_FRACTION / 2.0).round() * 2.0) }

/// About the centre, by a fraction of the screen.
fn resized(frame: Rect, canvas: Rect, larger: bool) -> Rect {
    let direction = if larger { 1.0 } else { -1.0 };
    let floor = minimum_size(canvas);
    let width = canvas.width.min(floor.width.max(frame.w() + direction * even_step(canvas.width)));
    let height = canvas.height.min(floor.height.max(frame.h() + direction * even_step(canvas.height)));
    let centred =
        Rect::new(frame.min_x() - (width - frame.w()) / 2.0, frame.min_y() - (height - frame.h()) / 2.0, width, height);
    rounded(clamped(centred, canvas))
}

fn shifted(frame: Rect, canvas: Rect, command: CommandId) -> Rect {
    let dx = (canvas.width * STEP_FRACTION).round();
    let dy = (canvas.height * STEP_FRACTION).round();
    let mut moved = frame;
    match command {
        CommandId::MoveLeft => moved.x -= dx,
        CommandId::MoveRight => moved.x += dx,
        CommandId::MoveUp => moved.y -= dy,
        CommandId::MoveDown => moved.y += dy,
        CommandId::MoveToLeftEdge => moved.x = canvas.min_x(),
        CommandId::MoveToRightEdge => moved.x = canvas.max_x() - frame.w(),
        CommandId::MoveToTopEdge => moved.y = canvas.min_y(),
        CommandId::MoveToBottomEdge => moved.y = canvas.max_y() - frame.h(),
        _ => {}
    }
    rounded(clamped(moved, canvas))
}

// MARK: - Primitives

/// Rounds the four edges, so two tiles sharing a boundary round it identically.
pub fn rounded(rect: Rect) -> Rect {
    let min_x = rect.min_x().round();
    let min_y = rect.min_y().round();
    let max_x = rect.max_x().round();
    let max_y = rect.max_y().round();
    Rect::new(min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0))
}

/// Keeps `frame` inside `bx` unresized; an oversized window pins its leading edge.
pub fn clamped(frame: Rect, bx: Rect) -> Rect {
    let x = frame.min_x().max(bx.min_x()).min(bx.min_x().max(bx.max_x() - frame.w()));
    let y = frame.min_y().max(bx.min_y()).min(bx.min_y().max(bx.max_y() - frame.h()));
    Rect::new(x, y, frame.w(), frame.h())
}

/// A gap wider than the screen would produce zero-width tiles, so cap it before any math.
pub fn sanitized_gap(gap: f64, visible: Rect) -> f64 {
    if !(gap.is_finite() && gap > 0.0 && visible.width > 0.0 && visible.height > 0.0) {
        return 0.0;
    }
    gap.min(visible.width.min(visible.height) / 10.0)
}

/// Wraps into `0..length`, so neither a negative nor an overrun step escapes the cycle.
fn wrapped(value: i64, length: i64) -> i64 { ((value % length) + length) % length }
