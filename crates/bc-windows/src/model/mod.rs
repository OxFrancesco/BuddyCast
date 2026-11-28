// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pure window-management model: no I/O except the stores, which read and write JSON files
//! under paths the caller passes in.

pub mod command;
pub mod custom_size;
pub mod file_format;
pub mod geom;
pub mod layout;
pub(crate) mod library;
pub mod memory;
pub mod placement;
pub mod room;
pub mod store_file;
pub mod switcher;

#[cfg(test)]
mod tests;
