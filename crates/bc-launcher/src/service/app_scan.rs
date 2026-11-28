// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported in part from Tinycast `Tinycast/Features/Launcher/Service/AppIndex.swift` (`scan`)
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// LaunchServices and `.app` bundles become freedesktop `.desktop` files; the same-name subtitle
// rule and the name-then-id sort are Tinycast's.

//! Finds the installed applications: every `.desktop` file under the `applications` folders, the
//! first file per desktop-file id winning, filtered the way a menu filters them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::model::collate::case_insensitive_compare;
use crate::model::entry::{Entry, Kind};
use crate::model::search_relevance::normalized;
use crate::model::search_scopes;

use super::desktop_entry::DesktopApp;
use super::launch::find_in_path;

/// What a scan reads besides the files.
#[derive(Debug, Clone, Default)]
pub struct ScanEnv {
    pub home: PathBuf,
    /// The user's message languages, most preferred first.
    pub locales: Vec<String>,
    /// `$XDG_CURRENT_DESKTOP`, split on `:`.
    pub current_desktops: Vec<String>,
    /// `$PATH`, for `TryExec`.
    pub path: Vec<PathBuf>,
}

/// Every desktop file by id, highest-precedence folder first. A later folder's file with an id
/// already seen is ignored even when the earlier one hides itself: that is how a user's
/// `Hidden=true` copy in `~/.local/share/applications` removes a system app.
pub fn desktop_files(dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for dir in dirs {
        let mut found = Vec::new();
        walk(dir, dir, &mut found, &mut HashSet::new(), 0);
        found.sort();
        for (id, path) in found {
            if seen.insert(id.clone()) {
                files.push((id, path));
            }
        }
    }
    files
}

/// Subfolders form the id's prefix: `kde4/okular.desktop` is `kde4-okular.desktop`.
fn walk(root: &Path, dir: &Path, found: &mut Vec<(String, PathBuf)>, visited: &mut HashSet<PathBuf>, depth: usize) {
    if depth > 8 || !std::fs::canonicalize(dir).is_ok_and(|real| visited.insert(real)) {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for item in read.flatten() {
        let path = item.path();
        if path.is_dir() {
            walk(root, &path, found, visited, depth + 1);
        } else if path.extension().is_some_and(|e| e == "desktop") {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let id = relative.to_string_lossy().replace('/', "-");
            found.push((id, path));
        }
    }
}

/// The launchable applications: `Type=Application`, not hidden, shown in this desktop, with a
/// `TryExec` that resolves and something to run.
pub fn scan(dirs: &[PathBuf], env: &ScanEnv) -> Vec<DesktopApp> {
    desktop_files(dirs)
        .into_iter()
        .filter_map(|(id, path)| {
            let text = std::fs::read_to_string(&path).ok()?;
            DesktopApp::parse(&id, &path, &text, &env.locales)
        })
        .filter(|app| is_launchable(app, env))
        .collect()
}

fn is_launchable(app: &DesktopApp, env: &ScanEnv) -> bool {
    app.entry_type == "Application"
        && !app.hidden
        && !app.no_display
        && !app.name.is_empty()
        && (app.exec.is_some() || app.dbus_activatable)
        && app.shows_in(&env.current_desktops)
        && app.try_exec.as_deref().is_none_or(|t| find_in_path(t, &env.path).is_some())
}

/// The application slice, sorted by name. Copies sharing a name show their folder, Tinycast's
/// rule for telling installations apart.
pub fn entries(apps: &[DesktopApp], home: &Path) -> Vec<Entry> {
    let mut result: Vec<Entry> = apps.iter().map(entry).collect();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, entry) in result.iter().enumerate() {
        by_name.entry(normalized(&entry.name)).or_default().push(index);
    }
    for group in by_name.values().filter(|g| g.len() > 1) {
        for index in group {
            let folder = apps[*index].path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            result[*index].subtitle = Some(search_scopes::abbreviate(&folder, home));
        }
    }
    result.sort_by(|a, b| case_insensitive_compare(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
    result
}

fn entry(app: &DesktopApp) -> Entry {
    let mut entry = Entry::new(app.path.to_string_lossy(), app.name.clone(), Kind::Application);
    entry.app_id = Some(app.app_id().to_string());
    entry.alternate_titles = app.names.iter().skip(1).cloned().collect();
    // Generic names and keywords find an app without ranking it, as a declared name does.
    entry.keywords = app.generic_names.iter().chain(&app.keywords).cloned().collect();
    // The last part of a reverse-DNS id is often the program's own name: `Nautilus` for Files.
    if let Some(stem) = app.app_id().rsplit('.').next().filter(|s| app.app_id().contains('.') && !s.is_empty()) {
        entry.keywords.push(stem.to_string());
    }
    entry.icon = app.icon.clone();
    entry.path = Some(app.path.clone());
    entry.installed_at = std::fs::metadata(&app.path)
        .and_then(|m| m.created())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64());
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, relative: &str, body: &str) {
        let path = dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let kind = if body.contains("Type=") { "" } else { "Type=Application\n" };
        std::fs::write(path, format!("[Desktop Entry]\n{kind}{body}\n")).unwrap();
    }

    #[test]
    fn precedence_dedupe_and_filters() {
        let root = tempfile::tempdir().unwrap();
        let user = root.path().join("user/applications");
        let system = root.path().join("system/applications");
        write(&system, "firefox.desktop", "Name=Firefox System\nExec=firefox %u");
        write(&user, "firefox.desktop", "Name=Firefox Mine\nExec=firefox %u");
        write(&system, "removed.desktop", "Name=Removed\nExec=removed");
        write(&user, "removed.desktop", "Name=Removed\nHidden=true");
        write(&system, "kde4/okular.desktop", "Name=Okular\nExec=okular %U");
        write(&system, "handler.desktop", "Name=Handler\nExec=handler\nNoDisplay=true");
        write(&system, "gnome-only.desktop", "Name=Gnome Only\nExec=x\nOnlyShowIn=GNOME;");
        write(&system, "not-here.desktop", "Name=Not Here\nExec=x\nNotShowIn=Hyprland;");
        write(&system, "missing.desktop", "Name=Missing\nExec=x\nTryExec=definitely-not-installed-bc");
        write(&system, "link.desktop", "Name=Link\nExec=x\nType=Link");
        write(&system, "noexec.desktop", "Name=No Exec");
        write(&system, "dbus.desktop", "Name=DBus App\nDBusActivatable=true");
        let env = ScanEnv { current_desktops: vec!["Hyprland".into()], path: vec![], ..Default::default() };
        let apps = scan(&[user, system], &env);
        let mut names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["DBus App", "Firefox Mine", "Okular"], "precedence, Hidden masking, and every filter");
        let okular = apps.iter().find(|a| a.name == "Okular").unwrap();
        assert_eq!(okular.id, "kde4-okular.desktop", "a subfolder joins the id with a dash");
    }

    #[test]
    fn same_named_copies_show_their_folder() {
        let a = DesktopApp {
            id: "a.desktop".into(),
            path: "/home/t/.local/share/applications/a.desktop".into(),
            name: "Editor".into(),
            names: vec!["Editor".into()],
            ..Default::default()
        };
        let b = DesktopApp { id: "org.x.Editor.desktop".into(), path: "/usr/share/applications/org.x.Editor.desktop".into(), ..a.clone() };
        let list = entries(&[a, b], Path::new("/home/t"));
        let subtitles: Vec<_> = list.iter().map(|e| e.subtitle.clone().unwrap()).collect();
        assert_eq!(subtitles, ["~/.local/share/applications", "/usr/share/applications"]);
        assert_eq!(list[1].app_id.as_deref(), Some("org.x.Editor"));
        assert!(list[1].keywords.contains(&"Editor".to_string()), "the id's last part finds it");
    }
}
