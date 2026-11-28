// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rooms: named sets of windows that tile on the display you are on while everything else steps
//! back. Adapted by Tinycast from Rooms by Sara Gordić (MIT).

pub mod arrangement;
pub mod engine;
pub mod grid;
pub mod plan;
pub mod record;
pub mod store;

pub use arrangement::{arrangement as room_arrangement, matcher, parking};
pub use grid::Cell;
pub use plan::{RoomLiveWindow, RoomPlacement, RoomPlan};
pub use record::{Room, RoomLayoutKind, RoomValidationError, RoomWindow};
pub use store::{LedgerEntry, RoomMinimumSizeStore, RoomParkingLedger, RoomStore};
