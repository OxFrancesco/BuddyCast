// SPDX-License-Identifier: AGPL-3.0-or-later
//! Window Layouts: saved multi-display arrangements applied in one pass.

pub mod anchor;
pub mod draft;
pub mod geometry;
pub mod plan;
pub mod record;
pub mod store;

pub use anchor::{WindowLayoutAnchor, WindowLayoutDisplay};
pub use draft::WindowLayoutDraft;
pub use plan::{PlanPlacement, Skip, Skipped, Source, WindowLayoutPlan, WindowLayoutScreen, WindowLayoutWindow};
pub use record::{WindowLayout, WindowLayoutEntry, WindowLayoutValidationError};
pub use store::WindowLayoutStore;
