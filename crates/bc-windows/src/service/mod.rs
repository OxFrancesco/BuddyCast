// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Linux side: Hyprland IPC in place of macOS Accessibility.

pub mod compositor;
pub mod hyprland;
pub mod mover;

pub use compositor::{Compositor, Monitor, Window};
pub use hyprland::Hyprland;
pub use mover::{Options, WindowMover};
