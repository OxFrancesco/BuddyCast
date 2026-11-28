// SPDX-License-Identifier: AGPL-3.0-or-later
//! The per-entry preferences on disk, one JSON file each under `$XDG_STATE_HOME/buddycast`,
//! spelled with Tinycast's `UserDefaults` keys so a migration can map them one to one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::alias_store::Aliases;
use crate::model::fallback_store::Fallbacks;
use crate::model::favorites_store::Favorites;
use crate::model::launcher_ranking_store::write_atomic;
use crate::model::visibility_store::Visibility;

pub const RANKING_FILE: &str = "launcher-ranking.json";
pub const ALIASES_FILE: &str = "launcher-aliases.json";
pub const FAVORITES_FILE: &str = "launcher-favorites.json";
pub const VISIBILITY_FILE: &str = "launcher-visibility.json";
pub const FALLBACKS_FILE: &str = "launcher-fallbacks.json";

#[derive(Serialize, Deserialize, Default)]
struct VisibilityFile {
    #[serde(rename = "hiddenLauncherItems", default)]
    hidden_items: Vec<String>,
    #[serde(rename = "hiddenLauncherKinds", default)]
    disabled_kinds: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct FallbacksFile {
    #[serde(rename = "fallbackOrder", default)]
    order: Vec<String>,
    #[serde(rename = "disabledFallbacks", default)]
    disabled: Vec<String>,
}

/// Where each preference lives.
#[derive(Debug, Clone)]
pub struct Files {
    pub dir: PathBuf,
}

impl Files {
    pub fn ranking(&self) -> PathBuf {
        self.dir.join(RANKING_FILE)
    }

    pub fn load_aliases(&self) -> Aliases {
        Aliases::new(read(&self.dir.join(ALIASES_FILE)).unwrap_or_default())
    }

    pub fn save_aliases(&self, aliases: &Aliases) {
        write(&self.dir.join(ALIASES_FILE), aliases.all());
    }

    pub fn load_favorites(&self) -> Favorites {
        Favorites::new(read(&self.dir.join(FAVORITES_FILE)).unwrap_or_default())
    }

    pub fn save_favorites(&self, favorites: &Favorites) {
        write(&self.dir.join(FAVORITES_FILE), favorites.keys());
    }

    pub fn load_visibility(&self) -> Visibility {
        let file: VisibilityFile = read(&self.dir.join(VISIBILITY_FILE)).unwrap_or_default();
        Visibility::new(file.hidden_items, file.disabled_kinds)
    }

    pub fn save_visibility(&self, visibility: &Visibility) {
        let mut hidden_items: Vec<String> = visibility.hidden_item_keys().iter().cloned().collect();
        let mut disabled_kinds: Vec<String> = visibility.disabled_kinds().iter().cloned().collect();
        hidden_items.sort();
        disabled_kinds.sort();
        write(&self.dir.join(VISIBILITY_FILE), &VisibilityFile { hidden_items, disabled_kinds });
    }

    pub fn load_fallbacks(&self) -> Fallbacks {
        let file: FallbacksFile = read(&self.dir.join(FALLBACKS_FILE)).unwrap_or_default();
        Fallbacks { ordered_ids: file.order, disabled_ids: file.disabled.into_iter().collect::<HashSet<_>>() }
    }

    pub fn save_fallbacks(&self, fallbacks: &Fallbacks) {
        let mut disabled: Vec<String> = fallbacks.disabled_ids.iter().cloned().collect();
        disabled.sort();
        write(&self.dir.join(FALLBACKS_FILE), &FallbacksFile { order: fallbacks.ordered_ids.clone(), disabled });
    }
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write<T: Serialize + ?Sized>(path: &Path, value: &T) {
    if let Ok(data) = serde_json::to_vec_pretty(value) {
        let _ = write_atomic(path, &data);
    }
}

/// A map's JSON, for callers exporting the aliases into a backup.
pub fn aliases_json(aliases: &HashMap<String, String>) -> serde_json::Value {
    serde_json::to_value(aliases).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::entry::Kind;

    #[test]
    fn preferences_round_trip_in_tinycasts_shape() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files { dir: dir.path().to_path_buf() };
        let mut visibility = Visibility::default();
        visibility.set_item_visible(false, "firefox");
        visibility.set_kind_enabled(false, Kind::Snippet);
        files.save_visibility(&visibility);
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join(VISIBILITY_FILE)).unwrap()).unwrap();
        assert_eq!(json["hiddenLauncherItems"][0], "firefox");
        assert_eq!(json["hiddenLauncherKinds"][0], "snippet");
        assert_eq!(files.load_visibility().hidden_item_keys(), visibility.hidden_item_keys());

        let mut favorites = Favorites::default();
        favorites.toggle("b");
        favorites.toggle("a");
        files.save_favorites(&favorites);
        assert_eq!(files.load_favorites().keys(), ["b", "a"], "the order survives");

        let mut aliases = Aliases::default();
        aliases.set_alias("ff", "firefox");
        files.save_aliases(&aliases);
        assert_eq!(files.load_aliases().alias("firefox"), Some("ff"));
    }
}
