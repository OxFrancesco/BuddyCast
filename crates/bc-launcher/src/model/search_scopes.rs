// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/SearchScopes.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the scopes are the freedesktop `applications` folders under the XDG data directories, plus
// Flatpak's export folders, instead of `.app` bundle folders. The `.app` walk has no Linux
// counterpart; the tilde and normalization rules are unchanged.

//! Where applications are found, in precedence order, and how a scope path is stored.

use std::path::{Path, PathBuf};

/// The XDG base directories an index reads, captured once so the walk is pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirs {
    pub home: PathBuf,
    /// `$XDG_DATA_HOME`, or `~/.local/share`.
    pub data_home: PathBuf,
    /// `$XDG_DATA_DIRS`, or `/usr/local/share:/usr/share`.
    pub data_dirs: Vec<PathBuf>,
}

impl DataDirs {
    /// Reads the environment the way the Base Directory spec says: relative paths are ignored.
    pub fn from_env(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let home = PathBuf::from(lookup("HOME").filter(|h| !h.is_empty()).unwrap_or_else(|| "/".into()));
        let data_home = lookup("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        let dirs: Vec<PathBuf> = lookup("XDG_DATA_DIRS")
            .unwrap_or_default()
            .split(':')
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .collect();
        let data_dirs =
            if dirs.is_empty() { vec!["/usr/local/share".into(), "/usr/share".into()] } else { dirs };
        Self { home, data_home, data_dirs }
    }
}

/// Every `applications` folder, highest precedence first: the user's own, then each
/// `$XDG_DATA_DIRS` entry, then Flatpak's exports when the session didn't list them.
/// A desktop-file id found in an earlier folder hides the same id in a later one.
pub fn application_dirs(dirs: &DataDirs) -> Vec<PathBuf> {
    let mut roots = vec![dirs.data_home.clone()];
    roots.extend(dirs.data_dirs.iter().cloned());
    roots.push(dirs.home.join(".local/share/flatpak/exports/share"));
    roots.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    let mut seen = std::collections::HashSet::new();
    roots
        .into_iter()
        .map(|root| PathBuf::from(trim_trailing_slash(&root.to_string_lossy())).join("applications"))
        .filter(|dir| seen.insert(dir.clone()))
        .collect()
}

/// Tilde-abbreviated and unslashed, so a settings backup stays portable across machines.
pub fn abbreviate(path: &str, home: &Path) -> String {
    let trimmed = trim_trailing_slash(path);
    let home = trim_trailing_slash(&home.to_string_lossy());
    if home.is_empty() || home == "/" {
        return trimmed;
    }
    if trimmed == home {
        return "~".into();
    }
    match trimmed.strip_prefix(&format!("{home}/")) {
        Some(rest) => format!("~/{rest}"),
        None => trimmed,
    }
}

pub fn expand(path: &str, home: &Path) -> String {
    let trimmed = trim_trailing_slash(path);
    if trimmed == "~" {
        return home.to_string_lossy().into_owned();
    }
    match trimmed.strip_prefix("~/") {
        Some(rest) => home.join(rest).to_string_lossy().into_owned(),
        None => trimmed,
    }
}

/// Abbreviates every path and drops duplicates, preserving order.
pub fn normalize(paths: &[String], home: &Path) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    paths.iter().map(|p| abbreviate(p, home)).filter(|p| !p.is_empty() && seen.insert(p.clone())).collect()
}

fn trim_trailing_slash(path: &str) -> String {
    let mut path = path.trim().to_string();
    while path.chars().count() > 1 && path.ends_with('/') {
        path.pop();
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/tester";

    // ScopesTests, the path helpers.
    #[test]
    fn paths() {
        let home = Path::new(HOME);
        assert_eq!(expand("~/Applications", home), format!("{HOME}/Applications"), "expand resolves a tilde");
        assert_eq!(abbreviate(&format!("{HOME}/Applications"), home), "~/Applications", "abbreviate restores the tilde");
        assert_eq!(abbreviate(&expand("~/Applications", home), home), "~/Applications", "the two round-trip");
        assert_eq!(expand("/Applications", home), "/Applications", "expand leaves an absolute path alone");
        assert_eq!(abbreviate("/Applications/", home), "/Applications", "a trailing slash is trimmed");
        assert_eq!(abbreviate("/", home), "/", "root survives trimming");
        assert_eq!(
            normalize(&[format!("{HOME}/Apps"), "~/Apps".into(), "/A".into()], home),
            ["~/Apps", "/A"],
            "normalize dedups after abbreviating"
        );
        assert_eq!(normalize(&["/B".into(), "/A".into()], home), ["/B", "/A"], "normalize preserves order");
        assert_eq!(normalize(&["  ".into(), "/A".into()], home), ["/A"], "normalize drops blanks");
        assert_eq!(abbreviate("/home/testerx/a", home), "/home/testerx/a", "a sibling of home keeps its path");
    }

    #[test]
    fn precedence_follows_the_base_directory_spec() {
        let env = |key: &str| match key {
            "HOME" => Some(HOME.to_string()),
            "XDG_DATA_DIRS" => Some("/usr/local/share:relative/share:/usr/share/:/usr/share".to_string()),
            _ => None,
        };
        let dirs = application_dirs(&DataDirs::from_env(env));
        let expected: Vec<PathBuf> = [
            "/home/tester/.local/share/applications",
            "/usr/local/share/applications",
            "/usr/share/applications",
            "/home/tester/.local/share/flatpak/exports/share/applications",
            "/var/lib/flatpak/exports/share/applications",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(dirs, expected, "user first, relative and repeated entries dropped, Flatpak last");

        let unset = DataDirs::from_env(|key| (key == "HOME").then(|| HOME.to_string()));
        assert_eq!(unset.data_dirs, [PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")]);
    }
}
