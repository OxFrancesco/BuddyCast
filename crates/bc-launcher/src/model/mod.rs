// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tinycast's launcher model: plain Rust with no I/O except the ranking store, which takes its
//! file path and clock from the caller as Tinycast's does.

pub mod alias_store;
pub mod collate;
pub mod command_catalog;
pub mod command_id;
pub mod compact_bar_selection;
pub mod entry;
pub mod entry_naming;
pub mod fallback;
pub mod fallback_store;
pub mod favorite_slots;
pub mod favorites_store;
pub mod index;
pub mod launcher_file_format;
pub mod launcher_match;
pub mod launcher_order;
pub mod launcher_ranking_store;
pub mod launcher_suggestions;
pub mod palette_row_index;
pub mod script_romanization;
pub mod search_relevance;
pub mod search_scopes;
pub mod visibility_store;
