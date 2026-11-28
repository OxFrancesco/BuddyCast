// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Linux side of the launcher: the `.desktop` scan replacing LaunchServices, Exec expansion
//! and detached launching replacing `NSWorkspace.open`, and JSON persistence under XDG state.

pub mod app_index;
pub mod app_scan;
pub mod desktop_entry;
pub mod exec;
pub mod launch;
pub mod persist;

pub use app_index::{AppIndex, IndexConfig, IndexSnapshot, LaunchError};
pub use desktop_entry::DesktopApp;
