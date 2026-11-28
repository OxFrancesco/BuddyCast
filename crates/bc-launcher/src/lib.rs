// SPDX-License-Identifier: AGPL-3.0-or-later
//! Root search and the app index: Tinycast's launcher ranking in `model`, and the Linux
//! `.desktop` index, launcher and persistence in `service`.

pub mod model;
pub mod service;

pub use model::entry::{Entry, Kind, KindDescriptor};
pub use model::index::{RankedItem, Results, SearchContext, Section, Slice};
pub use model::launcher_match::SearchSensitivity;
