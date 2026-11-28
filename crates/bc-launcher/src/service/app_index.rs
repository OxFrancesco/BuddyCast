// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported in part from Tinycast `Tinycast/Features/Launcher/Service/AppIndex.swift` and
// `Tinycast/Features/Launcher/UI/LauncherCoordinator.swift` (the visit a launch records)
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// LaunchServices becomes the `.desktop` scan, `NSWorkspace.open` becomes Exec expansion and a
// detached spawn, and `UserDefaults` becomes JSON under the state directory.

//! The launcher's index for the UI: the application scan, every other feature's slice, the
//! user's preferences, search, and launching.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use crate::model::alias_store::Aliases;
use crate::model::command_id::CommandID;
use crate::model::entry::{Entry, Kind};
use crate::model::fallback::Fallback;
use crate::model::fallback_store::Fallbacks;
use crate::model::favorites_store::Favorites;
use crate::model::index::{self, Prefs, Results, SearchContext, SearchIndex, Slice};
use crate::model::launcher_ranking_store::{Clock, LauncherRankingStore};
use crate::model::search_scopes::{self, DataDirs};
use crate::model::visibility_store::Visibility;

use super::app_scan::{self, ScanEnv};
use super::desktop_entry::{DesktopApp, preferred_locales};
use super::exec::{self, ExecContext, ExecError};
use super::launch::{find_in_path, in_terminal, spawn_detached};
use super::persist::Files;

/// Everything the index reads from the environment, so a test can supply its own.
pub struct IndexConfig {
    /// Where preferences and the learned ranking are stored.
    pub state_dir: PathBuf,
    /// The `applications` folders, highest precedence first.
    pub application_dirs: Vec<PathBuf>,
    pub scan: ScanEnv,
    /// `$TERMINAL`, for `Terminal=true` apps.
    pub terminal: Option<String>,
    pub clock: Clock,
}

impl IndexConfig {
    /// The session's XDG directories, locale, desktop and `PATH`, with state under
    /// `bc_core::paths::state()`.
    pub fn from_env() -> Self {
        let env = |key: &str| std::env::var(key).ok();
        let dirs = DataDirs::from_env(env);
        let scan = ScanEnv {
            home: dirs.home.clone(),
            locales: preferred_locales(env),
            current_desktops: env("XDG_CURRENT_DESKTOP")
                .map(|d| d.split(':').filter(|s| !s.is_empty()).map(str::to_string).collect())
                .unwrap_or_default(),
            path: std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default(),
        };
        Self {
            state_dir: bc_core::paths::state(),
            application_dirs: search_scopes::application_dirs(&dirs),
            scan,
            terminal: env("TERMINAL"),
            clock: Box::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0.0, |d| d.as_secs_f64())
            }),
        }
    }
}

#[derive(Debug)]
pub enum LaunchError {
    /// The entry is not an application the index knows.
    NotAnApp,
    /// The app names an action it doesn't declare.
    NoSuchAction,
    /// `Terminal=true`, and neither `$TERMINAL` nor xdg-terminal-exec is available.
    NoTerminal,
    Exec(ExecError),
    Io(std::io::Error),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::NotAnApp => f.write_str("this item can't be opened as an app"),
            LaunchError::NoSuchAction => f.write_str("the app doesn't offer that action"),
            LaunchError::NoTerminal => f.write_str("this app runs in a terminal, and no terminal was found"),
            LaunchError::Exec(e) => e.fmt(f),
            LaunchError::Io(e) => write!(f, "the app couldn't start: {e}"),
        }
    }
}

impl std::error::Error for LaunchError {}

impl From<std::io::Error> for LaunchError {
    fn from(e: std::io::Error) -> Self {
        LaunchError::Io(e)
    }
}

impl From<ExecError> for LaunchError {
    fn from(e: ExecError) -> Self {
        LaunchError::Exec(e)
    }
}

/// The published entries at one moment.
#[derive(Debug, Clone)]
pub struct IndexSnapshot {
    pub entries: Vec<Arc<Entry>>,
    /// Moves whenever the entries do.
    pub revision: u64,
}

struct State {
    index: SearchIndex,
    /// Entry id (the desktop file's path) → the parsed file, for launching.
    apps: HashMap<String, Arc<DesktopApp>>,
    ranking: LauncherRankingStore,
    aliases: Aliases,
    favorites: Favorites,
    visibility: Visibility,
    fallbacks: Fallbacks,
}

pub(crate) struct Inner {
    state: RwLock<State>,
    files: Files,
    pub(crate) application_dirs: Vec<PathBuf>,
    scan: ScanEnv,
    terminal: Option<String>,
    listeners: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

/// Cheap to clone; every clone is the same index.
#[derive(Clone)]
pub struct AppIndex {
    pub(crate) inner: Arc<Inner>,
}

impl AppIndex {
    /// Loads the preferences and scans the session's applications.
    pub fn open() -> Self {
        Self::with_config(IndexConfig::from_env())
    }

    pub fn with_config(config: IndexConfig) -> Self {
        let files = Files { dir: config.state_dir.clone() };
        let state = State {
            index: SearchIndex::new(),
            apps: HashMap::new(),
            ranking: LauncherRankingStore::new(files.ranking(), config.clock),
            aliases: files.load_aliases(),
            favorites: files.load_favorites(),
            visibility: files.load_visibility(),
            fallbacks: files.load_fallbacks(),
        };
        let index = AppIndex {
            inner: Arc::new(Inner {
                state: RwLock::new(state),
                files,
                application_dirs: config.application_dirs,
                scan: config.scan,
                terminal: config.terminal,
                listeners: Mutex::new(Vec::new()),
            }),
        };
        index.refresh();
        index
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, State> {
        self.inner.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, State> {
        self.inner.state.write().unwrap_or_else(|e| e.into_inner())
    }

    /// Calls `listener` after any change to the entries or preferences, on the thread that made
    /// it: a rescan arrives on the watcher's thread.
    pub fn on_change(&self, listener: impl Fn() + Send + Sync + 'static) {
        self.inner.listeners.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(listener));
    }

    fn changed(&self) {
        for listener in self.inner.listeners.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            listener();
        }
    }

    /// The `applications` folders this index reads, highest precedence first.
    pub fn application_dirs(&self) -> &[PathBuf] {
        &self.inner.application_dirs
    }

    /// Rescans the application folders; `true` when the app list changed.
    pub fn refresh(&self) -> bool {
        let apps = app_scan::scan(&self.inner.application_dirs, &self.inner.scan);
        let entries = app_scan::entries(&apps, &self.inner.scan.home);
        let changed = {
            let mut state = self.write();
            state.apps = apps.into_iter().map(|a| (a.path.to_string_lossy().into_owned(), Arc::new(a))).collect();
            state.index.set_slice(Slice::Applications, entries)
        };
        if changed {
            self.changed();
        }
        changed
    }

    pub fn snapshot(&self) -> IndexSnapshot {
        let state = self.read();
        IndexSnapshot { entries: state.index.entries().to_vec(), revision: state.index.revision() }
    }

    /// The launcher's rows for `query`, empty for the sectioned list.
    pub fn search(&self, query: &str, context: &SearchContext) -> Results {
        let state = self.read();
        let usage = state.ranking.snapshot();
        let prefs = Prefs { usage: &usage, aliases: &state.aliases, visibility: &state.visibility, favorites: &state.favorites };
        state.index.results(query, context, &prefs)
    }

    /// Replaces another feature's entries (quicklinks, snippets, system actions…), already in
    /// their display order.
    pub fn set_slice(&self, slice: Slice, entries: Vec<Entry>) {
        assert!(slice != Slice::Applications, "the application slice comes from the scan");
        if self.write().index.set_slice(slice, entries) {
            self.changed();
        }
    }

    /// A disabled feature takes its built-in commands out of the index.
    pub fn set_commands_visible(&self, commands: &[CommandID], visible: bool) {
        if self.write().index.set_commands_visible(commands, visible) {
            self.changed();
        }
    }

    /// A "Show in launcher" switch keeps commands out of search but runnable by shortcut.
    pub fn set_commands_listed(&self, commands: &[CommandID], listed: bool) {
        if self.write().index.set_commands_listed(commands, listed) {
            self.changed();
        }
    }

    /// The parsed desktop file behind an application entry.
    pub fn app(&self, entry: &Entry) -> Option<Arc<DesktopApp>> {
        self.read().apps.get(&entry.id).cloned()
    }

    /// Records a pick, with the query as typed. A query-driven row records nothing, and a query
    /// that named the row's category is not learned as a term.
    pub fn record_launch(&self, entry: &Entry, query: Option<&str>) {
        let Some(term) = index::visit_for_launch(entry, query) else { return };
        self.write().ranking.visit(entry.preference_key(), term.as_deref());
        self.changed();
    }

    /// Opens an application with `args` (file paths or URLs), handing on the compositor's
    /// activation token. Recording the visit is [`record_launch`](Self::record_launch)'s job.
    pub fn launch(&self, entry: &Entry, args: &[String], activation_token: Option<&str>) -> Result<(), LaunchError> {
        let app = self.app(entry).ok_or(LaunchError::NotAnApp)?;
        self.run(&app, app.exec.as_deref(), app.icon.as_deref(), args, activation_token)
    }

    /// Runs one of the app's `[Desktop Action …]` entries.
    pub fn launch_action(
        &self,
        entry: &Entry,
        action_id: &str,
        args: &[String],
        activation_token: Option<&str>,
    ) -> Result<(), LaunchError> {
        let app = self.app(entry).ok_or(LaunchError::NotAnApp)?;
        let action = app.actions.iter().find(|a| a.id == action_id).ok_or(LaunchError::NoSuchAction)?;
        let icon = action.icon.as_deref().or(app.icon.as_deref());
        match action.exec.as_deref() {
            Some(exec) => self.run(&app, Some(exec), icon, args, activation_token),
            None if app.dbus_activatable => dbus_activate(&app, Some(action_id), args, activation_token),
            None => Err(LaunchError::Exec(ExecError::Empty)),
        }
    }

    fn run(
        &self,
        app: &DesktopApp,
        exec: Option<&str>,
        icon: Option<&str>,
        args: &[String],
        activation_token: Option<&str>,
    ) -> Result<(), LaunchError> {
        let Some(exec) = exec else {
            return if app.dbus_activatable {
                dbus_activate(app, None, args, activation_token)
            } else {
                Err(LaunchError::Exec(ExecError::Empty))
            };
        };
        let location = app.path.to_string_lossy();
        let context = ExecContext { name: &app.name, icon, location: &location };
        for argv in exec::expand(exec, args, &context)? {
            let argv = if app.terminal {
                in_terminal(argv, self.inner.terminal.as_deref(), &self.inner.scan.path).ok_or(LaunchError::NoTerminal)?
            } else {
                argv
            };
            spawn_detached(&argv, app.working_dir.as_deref(), activation_token)?;
        }
        Ok(())
    }

    // Aliases

    pub fn alias(&self, entry_key: &str) -> Option<String> {
        self.read().aliases.alias(entry_key).map(str::to_string)
    }

    pub fn aliases(&self) -> HashMap<String, String> {
        self.read().aliases.all().clone()
    }

    /// Stored as typed; a blank alias removes it.
    pub fn set_alias(&self, entry_key: &str, alias: &str) {
        self.mutate(|state, files| {
            let changed = state.aliases.set_alias(alias, entry_key);
            if changed {
                files.save_aliases(&state.aliases);
            }
            changed
        });
    }

    // Favorites

    pub fn favorite_keys(&self) -> Vec<String> {
        self.read().favorites.keys().to_vec()
    }

    pub fn is_favorite(&self, entry_key: &str) -> bool {
        self.read().favorites.is_favorite(entry_key)
    }

    pub fn toggle_favorite(&self, entry_key: &str) {
        self.mutate(|state, files| {
            let changed = state.favorites.toggle(entry_key);
            files.save_favorites(&state.favorites);
            changed
        });
    }

    /// Swaps two favorites' slots; both keys come from the visible order.
    pub fn exchange_favorites(&self, first: &str, second: &str) {
        self.mutate(|state, files| {
            let changed = state.favorites.exchange(first, second);
            if changed {
                files.save_favorites(&state.favorites);
            }
            changed
        });
    }

    // Visibility

    pub fn is_visible(&self, entry: &Entry) -> bool {
        self.read().visibility.is_visible(entry)
    }

    /// Hide from Search: the row leaves every search; its shortcut keeps firing.
    pub fn set_hidden(&self, entry_key: &str, hidden: bool) {
        self.mutate(|state, files| {
            let changed = state.visibility.set_item_visible(!hidden, entry_key);
            if changed {
                files.save_visibility(&state.visibility);
            }
            changed
        });
    }

    pub fn is_kind_enabled(&self, kind: Kind) -> bool {
        self.read().visibility.is_kind_enabled(kind)
    }

    /// A category's master switch: it gates the rows and the kind's shortcuts.
    pub fn set_kind_enabled(&self, kind: Kind, enabled: bool) {
        self.mutate(|state, files| {
            let changed = state.visibility.set_kind_enabled(enabled, kind);
            if changed {
                files.save_visibility(&state.visibility);
            }
            changed
        });
    }

    /// Whether the entry's global shortcut may fire, given the category switches.
    pub fn allows_hot_key(&self, entry: &Entry) -> bool {
        self.read().visibility.allows_hot_key(entry)
    }

    // Learned ranking

    pub fn has_ranking(&self, entry_key: &str) -> bool {
        self.read().ranking.has_ranking(entry_key)
    }

    pub fn reset_ranking(&self, entry_key: &str) {
        self.mutate(|state, _| {
            let before = state.ranking.revision();
            state.ranking.reset(entry_key);
            state.ranking.revision() != before
        });
    }

    pub fn reset_all_ranking(&self) {
        self.mutate(|state, _| {
            let before = state.ranking.revision();
            state.ranking.reset_all();
            state.ranking.revision() != before
        });
    }

    // Fallbacks

    /// The offered fallbacks in the user's order, the switched-off ones removed.
    pub fn fallbacks(&self, available: &[Fallback]) -> Vec<Fallback> {
        let state = self.read();
        state.fallbacks.ordered(available).into_iter().filter(|f| state.fallbacks.is_enabled(f)).collect()
    }

    pub fn set_fallback_enabled(&self, fallback: &Fallback, enabled: bool) {
        self.mutate(|state, files| {
            state.fallbacks.set_enabled(enabled, fallback);
            files.save_fallbacks(&state.fallbacks);
            true
        });
    }

    pub fn exchange_fallbacks(&self, fallback: &Fallback, other: &Fallback, order: &[Fallback]) {
        self.mutate(|state, files| {
            state.fallbacks.exchange(fallback, other, order);
            files.save_fallbacks(&state.fallbacks);
            true
        });
    }

    /// Adopts preferences another BuddyCast process wrote, such as the Settings window.
    pub fn reload_preferences(&self) {
        self.mutate(|state, files| {
            state.ranking.reload();
            state.aliases = files.load_aliases();
            state.favorites = files.load_favorites();
            state.visibility = files.load_visibility();
            state.fallbacks = files.load_fallbacks();
            true
        });
    }

    fn mutate(&self, change: impl FnOnce(&mut State, &Files) -> bool) {
        let changed = change(&mut self.write(), &self.inner.files);
        if changed {
            self.changed();
        }
    }
}

/// `org.freedesktop.Application` activation for a `DBusActivatable` app without an `Exec`.
fn dbus_activate(app: &DesktopApp, action: Option<&str>, args: &[String], token: Option<&str>) -> Result<(), LaunchError> {
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let gdbus = find_in_path("gdbus", &path).ok_or(LaunchError::Exec(ExecError::Empty))?;
    let name = app.app_id();
    let object = format!("/{}", name.replace('.', "/").replace('-', "_"));
    let platform = match token {
        Some(t) => format!("{{'activation-token': <'{t}'>, 'desktop-startup-id': <'{t}'>}}"),
        None => "{}".to_string(),
    };
    let mut argv = vec![
        gdbus.to_string_lossy().into_owned(),
        "call".into(),
        "--session".into(),
        "--dest".into(),
        name.into(),
        "--object-path".into(),
        object,
        "--method".into(),
    ];
    match (action, args.is_empty()) {
        (Some(action), _) => argv.extend(["org.freedesktop.Application.ActivateAction".into(), format!("'{action}'"), "[]".into(), platform]),
        (None, true) => argv.extend(["org.freedesktop.Application.Activate".into(), platform]),
        (None, false) => {
            let uris: Vec<String> = args
                .iter()
                .map(|a| if a.contains("://") { a.clone() } else { format!("file://{a}") })
                .map(|u| format!("'{}'", u.replace('\'', "%27")))
                .collect();
            argv.extend(["org.freedesktop.Application.Open".into(), format!("[{}]", uris.join(", ")), platform]);
        }
    }
    spawn_detached(&argv, None, token)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index_over(apps_dir: &std::path::Path, state_dir: &std::path::Path) -> AppIndex {
        AppIndex::with_config(IndexConfig {
            state_dir: state_dir.to_path_buf(),
            application_dirs: vec![apps_dir.to_path_buf()],
            scan: ScanEnv { home: "/home/t".into(), locales: vec!["en_US".into()], ..Default::default() },
            terminal: None,
            clock: Box::new(|| 2_000_000_000.0),
        })
    }

    #[test]
    fn launches_teach_the_ranking_and_survive_a_reopen() {
        let root = tempfile::tempdir().unwrap();
        let apps = root.path().join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        for (file, name) in [("org.example.Safe.desktop", "Safari Clone"), ("slack.desktop", "Slack")] {
            std::fs::write(apps.join(file), format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n")).unwrap();
        }
        let state = root.path().join("state");
        let index = index_over(&apps, &state);
        let first = |index: &AppIndex, q: &str| index.search(q, &SearchContext::default()).items[0].entry.name.clone();
        assert_eq!(first(&index, "sa"), "Safari Clone", "the stronger alignment leads before any use");
        let slack = index.search("slack", &SearchContext::default()).items[0].entry.clone();
        index.record_launch(&slack, Some("sa"));
        assert_eq!(first(&index, "sa"), "Slack", "a pick is learned for its query");
        index.set_alias("org.example.Safe", "web");
        index.toggle_favorite("slack");
        let reopened = index_over(&apps, &state);
        assert_eq!(first(&reopened, "sa"), "Slack", "the learned ranking persists");
        assert_eq!(first(&reopened, "web"), "Safari Clone", "the alias persists");
        assert_eq!(reopened.search("", &SearchContext::default()).items[0].entry.name, "Slack", "the favorite persists");
    }

    #[test]
    fn a_new_desktop_file_appears_on_refresh() {
        let root = tempfile::tempdir().unwrap();
        let apps = root.path().join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        let index = index_over(&apps, &root.path().join("state"));
        let before = index.snapshot().revision;
        std::fs::write(apps.join("new.desktop"), "[Desktop Entry]\nType=Application\nName=Brand New\nExec=true\n").unwrap();
        assert!(index.refresh());
        assert_ne!(index.snapshot().revision, before);
        assert_eq!(index.search("brand", &SearchContext::default()).items[0].entry.name, "Brand New");
    }
}
