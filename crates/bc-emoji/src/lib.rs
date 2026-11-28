// SPDX-License-Identifier: AGPL-3.0-or-later
//! Emoji & Symbols, ported from Tinycast's `Features/Emoji`.
//!
//! ```no_run
//! use bc_emoji::*;
//!
//! let index = EmojiIndex::new(&preferred_languages());
//! let mut frequent = FrequentEmojiStore::open_default();
//! let pinned = PinnedEmojiStore::open_default();
//!
//! let hits = index.search("party", &frequent, EmojiIndex::DEFAULT_LIMIT);
//! let glyph = hits[0].display(EmojiSkinTone::Medium); // what to paste
//! frequent.record(&hits[0].glyph).ok(); // tally the base glyph, never the toned one
//!
//! let sections = grid_sections("", &index, &frequent, &pinned, EmojiCategoryFilter::All, EmojiGridColumns::DEFAULT);
//! let nav = geometry(&sections, EmojiGridColumns::DEFAULT);
//! let below = nav.down(0);
//! ```

pub mod model;
pub mod service;

pub use model::catalog::{
    EmojiCategory, EmojiCategoryFilter, EmojiEntry, EmojiGridColumns, EmojiGridZoom, EmojiSkinTone, apply_tone,
    keyword_languages, parse,
};
pub use model::data::{available_languages, keyword_pack};
pub use model::geometry::EmojiGridGeometry;
pub use service::frequent::{FrequentEmoji, FrequentEmojiStore};
pub use service::grid::{GridSection, GridSectionKind, frequently_used, geometry, grid_sections};
pub use service::index::EmojiIndex;
pub use service::languages::preferred_languages;
pub use service::pinned::PinnedEmojiStore;

#[cfg(test)]
mod tests;
