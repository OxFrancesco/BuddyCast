// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window services need from a compositor. Hyprland implements it; sway's IPC could.

use crate::model::geom::Rect;
use crate::model::placement::Screen;

/// A toplevel window, in global logical layout space (top-left origin, +Y down).
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// The compositor's handle (`0x…` on Hyprland), stable for the window's life.
    pub address: String,
    pub frame: Rect,
    pub workspace_id: i64,
    pub workspace_name: String,
    pub monitor_id: i64,
    pub floating: bool,
    pub full_screen: bool,
    /// The Wayland app id or X11 class; matches a `.desktop` file's id or `StartupWMClass`.
    pub app_id: String,
    pub title: String,
    pub pid: i64,
    /// 0 is the focused window, 1 the one before, and so on: the z-order a switcher wants.
    pub focus_history: i64,
    pub visible: bool,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: i64,
    pub name: String,
    pub frame: Rect,
    /// The frame minus space bars and docks reserve, as macOS's `visibleFrame`.
    pub visible_frame: Rect,
    pub focused: bool,
    pub active_workspace_id: i64,
}

impl Monitor {
    pub fn screen(&self) -> Screen { Screen { id: self.id, frame: self.frame, visible_frame: self.visible_frame } }
}

pub trait Compositor {
    type Error: std::error::Error;

    fn windows(&self) -> Result<Vec<Window>, Self::Error>;
    fn monitors(&self) -> Result<Vec<Monitor>, Self::Error>;
    fn focused_window(&self) -> Result<Option<Window>, Self::Error>;
    /// Moves and resizes `window` to exactly `frame`.
    fn place(&self, window: &Window, frame: Rect) -> Result<(), Self::Error>;
    fn set_full_screen(&self, window: &Window, full_screen: bool) -> Result<(), Self::Error>;
    fn focus(&self, window: &Window) -> Result<(), Self::Error>;
    fn close(&self, window: &Window) -> Result<(), Self::Error>;
    fn move_to_workspace(&self, window: &Window, workspace: &str) -> Result<(), Self::Error>;
    fn switch_workspace(&self, workspace: &str) -> Result<(), Self::Error>;
}
