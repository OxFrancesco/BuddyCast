// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Service/WindowMover.swift` and
// `SpaceSwitcher.swift` (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// Accessibility writes become compositor IPC, the fullscreen attribute becomes the compositor's
// fullscreen toggle, and a synthetic Dock swipe becomes a relative workspace switch.

//! Applies window commands: decide → resolve → write → read back → commit, as Tinycast does.

use std::time::{SystemTime, UNIX_EPOCH};

use super::compositor::{Compositor, Window};
use crate::model::command::{CommandId, Kind, WindowCycle};
use crate::model::custom_size::CustomWindowSize;
use crate::model::geom::Rect;
use crate::model::memory::{Decision, Observed, WindowActionMemory};
use crate::model::placement::{self, Input, Placement, Screen};

/// What `perform` needs from the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub gap: f64,
    pub cycle: WindowCycle,
    pub wraps_displays: bool,
    pub keeps_proportions: bool,
}

impl Default for Options {
    fn default() -> Self { Self { gap: 0.0, cycle: WindowCycle::Off, wraps_displays: true, keeps_proportions: true } }
}

pub struct WindowMover<C: Compositor> {
    compositor: C,
    /// Keyed by the compositor's window address, which a closed window can hand on;
    /// `decide` rejects a stale record on its frame, as Tinycast's does for AX elements.
    memory: WindowActionMemory<String>,
}

fn now() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

impl<C: Compositor> WindowMover<C> {
    pub fn new(compositor: C) -> Self { Self { compositor, memory: WindowActionMemory::default() } }

    pub fn compositor(&self) -> &C { &self.compositor }

    /// Drops what's remembered about windows that no longer exist.
    pub fn forget_closed(&mut self, open: &[Window]) {
        self.memory.forget_where(|address| !open.iter().any(|w| &w.address == address));
    }

    /// Runs `command` against the focused window, returning whether anything changed.
    pub fn perform(&mut self, command: CommandId, options: Options) -> Result<bool, C::Error> {
        let catalogued = command.command();
        if catalogued.kind == Kind::Space {
            let step = if command == CommandId::NextSpace { "e+1" } else { "e-1" };
            self.compositor.switch_workspace(step)?;
            return Ok(true);
        }
        let Some(window) = self.compositor.focused_window()? else { return Ok(false) };

        if catalogued.kind == Kind::Fullscreen {
            let entering = !window.full_screen;
            self.compositor.set_full_screen(&window, entering)?;
            // The size chain is moot, but the frame before it is still the Restore target.
            self.memory.forget_cycle(&window.address, entering);
            return Ok(true);
        }

        let screens = self.screens()?;
        let cycle_length = placement::cycle_length(command, &screens, options.cycle);
        self.place(&window, Some(command), &screens, cycle_length, options, |current, screens, decision| {
            placement::placement(&Input {
                command,
                window_frame: current,
                screens: screens.to_vec(),
                gap: options.gap,
                step: decision.step,
                cycle: options.cycle,
                origin_screen_id: Some(decision.origin_screen_id),
                restore_frame: decision.can_restore.then_some(decision.restore_frame),
                last_tile_command: decision.last_tile_command,
                wraps_displays: options.wraps_displays,
                keeps_proportions: options.keeps_proportions,
            })
        })
    }

    /// Applies a custom size to the focused window; Restore undoes it like any command.
    pub fn perform_size(&mut self, size: &CustomWindowSize, gap: f64) -> Result<bool, C::Error> {
        let Some(window) = self.compositor.focused_window()? else { return Ok(false) };
        let screens = self.screens()?;
        let options = Options { gap, ..Options::default() };
        self.place(&window, None, &screens, 1, options, |current, screens, _| size.placement(current, screens, gap))
    }

    fn screens(&self) -> Result<Vec<Screen>, C::Error> {
        Ok(self.compositor.monitors()?.iter().map(|m| m.screen()).collect())
    }

    fn place(
        &mut self,
        window: &Window,
        command: Option<CommandId>,
        screens: &[Screen],
        cycle_length: i64,
        options: Options,
        resolve: impl Fn(Rect, &[Screen], &Decision) -> Option<Placement>,
    ) -> Result<bool, C::Error> {
        let Some(host) = placement::screen_containing(window.frame, screens) else { return Ok(false) };
        let now = now();
        let observed = Observed::new(window.frame, host.id).full_screen(window.full_screen).tiled(!window.floating);
        let mut decision = self.memory.decide(&window.address, command, observed, cycle_length, now);
        // Whatever chain led here, Restore after leaving fullscreen goes back into it.
        if window.full_screen && command != Some(CommandId::Restore) {
            decision.restores_full_screen = true;
        }

        if command == Some(CommandId::Restore) && decision.can_restore && decision.restores_full_screen {
            if window.full_screen {
                return Ok(false);
            }
            self.compositor.set_full_screen(window, true)?;
            self.memory.commit(window.address.clone(), command, None, &decision, window.frame, host.id, now, true);
            return Ok(true);
        }

        // Resolved first, so a command with nowhere to go never takes the window out of fullscreen.
        let Some(target) = resolve(window.frame, screens, &decision) else { return Ok(false) };
        let mut window = window.clone();
        if window.full_screen {
            // Hyprland leaves fullscreen synchronously, so there is no settle wait to bound.
            self.compositor.set_full_screen(&window, false)?;
            window.full_screen = false;
        }

        let canvas = screens.iter().find(|s| s.id == target.screen_id).map(|s| {
            placement::canvas(s.visible_frame, placement::sanitized_gap(options.gap, s.visible_frame))
        });
        // A window the placement doesn't resize keeps its size, seated in the slot per the anchor.
        let mut frame = if target.resizes { target.frame } else { target.anchor.place(window.frame.size(), target.frame) };
        if !target.resizes && let Some(canvas) = canvas {
            frame = placement::clamped(frame, canvas);
        }
        let frame = placement::rounded(frame);
        self.compositor.place(&window, frame)?;

        // Against what landed: a window with a minimum size can refuse part of the write.
        let applied = self
            .compositor
            .windows()?
            .into_iter()
            .find(|w| w.address == window.address)
            .map(|w| w.frame)
            .unwrap_or(frame);
        let landed_on = placement::screen_containing(applied, screens).map(|s| s.id).unwrap_or(target.screen_id);
        let reenters = command.is_some_and(|c| c == CommandId::NextDisplay || c == CommandId::PreviousDisplay)
            && observed.full_screen;
        if reenters {
            self.compositor.set_full_screen(&window, true)?;
        }
        self.memory.commit(window.address.clone(), command, target.tile, &decision, applied, landed_on, now, reenters);
        Ok(applied != observed.frame)
    }
}
