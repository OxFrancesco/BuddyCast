// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Service/FallbackStore.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the order and switches are pure; the service persists them.

//! The user's fallback order and the fallbacks they switched off.

use std::collections::HashSet;

use super::fallback::Fallback;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fallbacks {
    pub ordered_ids: Vec<String>,
    pub disabled_ids: HashSet<String>,
}

impl Fallbacks {
    pub fn ordered(&self, available: &[Fallback]) -> Vec<Fallback> {
        Fallback::ordered(available, &self.ordered_ids)
    }

    pub fn is_enabled(&self, fallback: &Fallback) -> bool {
        !self.disabled_ids.contains(&fallback.id())
    }

    pub fn set_enabled(&mut self, enabled: bool, fallback: &Fallback) {
        if enabled {
            self.disabled_ids.remove(&fallback.id());
        } else {
            self.disabled_ids.insert(fallback.id());
        }
    }

    /// Swaps two neighbours and stores the whole visible order, so no later row can drift.
    pub fn exchange(&mut self, fallback: &Fallback, other: &Fallback, order: &[Fallback]) {
        let from = order.iter().position(|f| f == fallback);
        let to = order.iter().position(|f| f == other);
        if let (Some(from), Some(to)) = (from, to) {
            let mut updated = order.to_vec();
            updated.swap(from, to);
            self.ordered_ids = updated.iter().map(Fallback::id).collect();
        }
    }
}
