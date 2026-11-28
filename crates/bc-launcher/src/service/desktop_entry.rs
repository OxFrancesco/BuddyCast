// SPDX-License-Identifier: AGPL-3.0-or-later
//! Desktop Entry files (freedesktop Desktop Entry Specification 1.5): the key-file grammar,
//! value escapes, and localized keys resolved against the user's languages.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::model::search_relevance::normalized;

/// One `[Desktop Action …]` group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopAction {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub exec: Option<String>,
}

/// A parsed `.desktop` file, with every localized field already resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesktopApp {
    /// The desktop-file id, `org.mozilla.firefox.desktop`.
    pub id: String,
    pub path: PathBuf,
    pub entry_type: String,
    /// The name in the user's first language that has one.
    pub name: String,
    /// `name` first, then the user's other languages, then the untranslated `Name`.
    pub names: Vec<String>,
    pub generic_names: Vec<String>,
    pub comment: Option<String>,
    pub keywords: Vec<String>,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub mime_types: Vec<String>,
    pub exec: Option<String>,
    pub try_exec: Option<String>,
    /// `Path=`, the working directory.
    pub working_dir: Option<PathBuf>,
    pub terminal: bool,
    pub no_display: bool,
    pub hidden: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub dbus_activatable: bool,
    pub startup_notify: bool,
    pub startup_wm_class: Option<String>,
    pub actions: Vec<DesktopAction>,
}

impl DesktopApp {
    /// The id without `.desktop`, which keys the user's preferences for this app.
    pub fn app_id(&self) -> &str {
        self.id.strip_suffix(".desktop").unwrap_or(&self.id)
    }

    /// `None` when the text has no `[Desktop Entry]` group.
    pub fn parse(id: &str, path: &Path, text: &str, locales: &[String]) -> Option<DesktopApp> {
        let file = KeyFile::parse(text);
        let main = file.groups.get("Desktop Entry")?;
        let string = |key: &str| main.value(key).map(|v| unescape(v));
        let boolean = |key: &str| main.value(key).is_some_and(|v| matches!(v.trim(), "true" | "1"));
        let list = |key: &str| main.value(key).map(split_list).unwrap_or_default();

        let names = main.localized_all(locales, "Name", false);
        let generic_names = main.localized_all(locales, "GenericName", false);
        let keywords = main.localized_all(locales, "Keywords", true);
        let declared_actions = list("Actions");
        let actions = declared_actions
            .iter()
            .filter_map(|action_id| {
                let group = file.groups.get(&format!("Desktop Action {action_id}"))?;
                let name = group.localized_first(locales, "Name")?;
                Some(DesktopAction {
                    id: action_id.clone(),
                    name,
                    icon: group.value("Icon").map(unescape),
                    exec: group.value("Exec").map(unescape),
                })
            })
            .collect();

        Some(DesktopApp {
            id: id.to_string(),
            path: path.to_path_buf(),
            entry_type: string("Type").unwrap_or_default(),
            name: names.first().cloned().unwrap_or_default(),
            names,
            generic_names,
            comment: main.localized_first(locales, "Comment"),
            keywords,
            icon: string("Icon").filter(|s| !s.is_empty()),
            categories: list("Categories"),
            mime_types: list("MimeType"),
            exec: string("Exec").filter(|s| !s.trim().is_empty()),
            try_exec: string("TryExec").filter(|s| !s.is_empty()),
            working_dir: string("Path").filter(|s| !s.is_empty()).map(PathBuf::from),
            terminal: boolean("Terminal"),
            no_display: boolean("NoDisplay"),
            hidden: boolean("Hidden"),
            only_show_in: list("OnlyShowIn"),
            not_show_in: list("NotShowIn"),
            dbus_activatable: boolean("DBusActivatable"),
            startup_notify: boolean("StartupNotify"),
            startup_wm_class: string("StartupWMClass").filter(|s| !s.is_empty()),
            actions,
        })
    }

    /// `OnlyShowIn` and `NotShowIn` against `$XDG_CURRENT_DESKTOP`'s colon-separated names.
    pub fn shows_in(&self, current_desktops: &[String]) -> bool {
        let listed = |list: &[String]| list.iter().any(|d| current_desktops.contains(d));
        if !self.only_show_in.is_empty() && !listed(&self.only_show_in) {
            return false;
        }
        !listed(&self.not_show_in)
    }
}

/// The groups of a key file, each key keeping its unlocalized and localized raw values.
#[derive(Debug, Default)]
struct KeyFile {
    groups: HashMap<String, Group>,
}

#[derive(Debug, Default)]
struct Group {
    /// key → locale (`""` for the unlocalized value) → raw value.
    values: HashMap<String, HashMap<String, String>>,
}

impl KeyFile {
    fn parse(text: &str) -> KeyFile {
        let mut file = KeyFile::default();
        let mut current: Option<String> = None;
        for line in text.lines() {
            let line = line.trim_start();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(header) = line.strip_prefix('[') {
                let name = header.trim_end().strip_suffix(']').unwrap_or(header).to_string();
                // A repeated group is invalid; the first one wins, as GLib reads it.
                current = (!file.groups.contains_key(&name)).then(|| {
                    file.groups.insert(name.clone(), Group::default());
                    name
                });
                continue;
            }
            let (Some(group), Some((key, value))) = (current.as_ref(), line.split_once('=')) else { continue };
            let key = key.trim_end();
            let value = value.trim_start();
            let (key, locale) = match key.split_once('[') {
                Some((base, rest)) => (base, rest.strip_suffix(']').unwrap_or(rest)),
                None => (key, ""),
            };
            let group = file.groups.get_mut(group).expect("current group exists");
            group
                .values
                .entry(key.to_string())
                .or_default()
                .entry(locale.to_string())
                .or_insert_with(|| value.to_string());
        }
        file
    }
}

impl Group {
    fn value(&self, key: &str) -> Option<&str> {
        self.values.get(key)?.get("").map(String::as_str)
    }

    /// The spec's match for one locale, never the unlocalized value.
    fn localized(&self, key: &str, locale: &str) -> Option<&str> {
        let values = self.values.get(key)?;
        locale_variants(locale).iter().find_map(|variant| values.get(variant).map(String::as_str))
    }

    /// The first of the user's languages that translates `key`, else the unlocalized value.
    fn localized_first(&self, locales: &[String], key: &str) -> Option<String> {
        locales
            .iter()
            .find_map(|l| self.localized(key, l))
            .or_else(|| self.value(key))
            .map(unescape)
            .filter(|s| !s.is_empty())
    }

    /// Tinycast's walk: each of the user's languages in order. An English language with no
    /// translation of its own takes the untranslated value at its position, because the default
    /// is conventionally English; the untranslated value closes the list. Lists flatten.
    fn localized_all(&self, locales: &[String], key: &str, is_list: bool) -> Vec<String> {
        let default = self.value(key);
        let mut raw: Vec<&str> = Vec::new();
        for locale in locales {
            match self.localized(key, locale) {
                Some(value) => raw.push(value),
                None if language(locale) == "en" => raw.extend(default),
                None => {}
            }
        }
        raw.extend(default);
        let mut seen = std::collections::HashSet::new();
        raw.into_iter()
            .flat_map(|value| if is_list { split_list(value) } else { vec![unescape(value)] })
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty() && seen.insert(normalized(value)))
            .collect()
    }
}

/// `lang_COUNTRY.ENCODING@MODIFIER` tried as `lang_COUNTRY@MODIFIER`, `lang_COUNTRY`,
/// `lang@MODIFIER`, then `lang`. The encoding never takes part.
pub fn locale_variants(locale: &str) -> Vec<String> {
    let (rest, modifier) = match locale.split_once('@') {
        Some((rest, modifier)) => (rest, Some(modifier)),
        None => (locale, None),
    };
    let rest = rest.split('.').next().unwrap_or(rest);
    let (lang, country) = match rest.split_once('_') {
        Some((lang, country)) => (lang, Some(country)),
        None => (rest, None),
    };
    let mut variants = Vec::new();
    if let (Some(country), Some(modifier)) = (country, modifier) {
        variants.push(format!("{lang}_{country}@{modifier}"));
    }
    if let Some(country) = country {
        variants.push(format!("{lang}_{country}"));
    }
    if let Some(modifier) = modifier {
        variants.push(format!("{lang}@{modifier}"));
    }
    variants.push(lang.to_string());
    variants
}

fn language(locale: &str) -> &str {
    locale.split(['_', '.', '@']).next().unwrap_or(locale)
}

/// The user's message languages, most preferred first: `$LANGUAGE`'s list (GNU gettext's
/// extension, honoured unless the locale is `C`), then `LC_ALL`, `LC_MESSAGES` or `LANG`.
pub fn preferred_locales(lookup: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let set = |key: &str| lookup(key).filter(|v| !v.is_empty());
    let messages = set("LC_ALL").or_else(|| set("LC_MESSAGES")).or_else(|| set("LANG"));
    let is_c = |l: &str| matches!(l.split('.').next(), Some("C" | "POSIX"));
    let mut locales: Vec<String> = Vec::new();
    if !messages.as_deref().is_some_and(is_c)
        && let Some(list) = set("LANGUAGE")
    {
        locales.extend(list.split(':').filter(|l| !l.is_empty()).map(str::to_string));
    }
    locales.extend(messages);
    let mut seen = std::collections::HashSet::new();
    locales.into_iter().filter(|l| !is_c(l) && seen.insert(l.clone())).collect()
}

/// The string escapes: `\s`, `\n`, `\t`, `\r` and `\\`. Any other pair is kept as written.
pub fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A `;`-separated list, where `\;` is a literal semicolon and the trailing `;` ends the list.
pub fn split_list(raw: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(';') => current.push(';'),
                Some(other) => {
                    current.push('\\');
                    current.push(other);
                }
                None => current.push('\\'),
            },
            ';' => items.push(unescape(&std::mem::take(&mut current))),
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        items.push(unescape(&current));
    }
    items.into_iter().filter(|i| !i.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
# A comment
[Desktop Entry]
Type=Application
Name=Files
Name[it]=File
Name[de_DE]=Dateien
Name[sr@latin]=Datoteke
GenericName=File Manager
GenericName[it]=Gestore di file
Comment=Access and organize files
Comment[it]=Accedi ai file
Keywords=folder;manager;explore\;disk;
Keywords[it]=cartella;gestore;
Exec=nautilus --new-window %U
Icon=org.gnome.Nautilus
Categories=GNOME;Utility;Core;
Actions=new-window;missing;
OnlyShowIn=GNOME;Hyprland;

[Desktop Action new-window]
Name=New Window
Name[it]=Nuova finestra
Exec=nautilus --new-window
"#;

    fn parse(locales: &[&str]) -> DesktopApp {
        let locales: Vec<String> = locales.iter().map(|l| l.to_string()).collect();
        DesktopApp::parse("org.gnome.Nautilus.desktop", Path::new("/x"), FILE, &locales).unwrap()
    }

    #[test]
    fn locale_fallback_follows_the_spec_order() {
        assert_eq!(
            locale_variants("sr_RS.UTF-8@latin"),
            ["sr_RS@latin", "sr_RS", "sr@latin", "sr"],
            "encoding dropped, modifier kept"
        );
        assert_eq!(parse(&["de_DE.UTF-8"]).name, "Dateien", "lang_COUNTRY matches exactly");
        assert_eq!(parse(&["it_IT.UTF-8"]).name, "File", "lang_COUNTRY falls back to lang");
        assert_eq!(parse(&["sr_RS@latin"]).name, "Datoteke", "lang@MODIFIER is tried before lang");
        assert_eq!(parse(&["de_AT"]).name, "Files", "a country with no entry and no bare lang reads the default");
        assert_eq!(parse(&["it_IT"]).comment.as_deref(), Some("Accedi ai file"));
    }

    #[test]
    fn names_walk_the_users_languages_then_english() {
        assert_eq!(parse(&["it_IT"]).names, ["File", "Files"], "the user's language leads, English rides along");
        assert_eq!(parse(&["en_US", "it_IT"]).names, ["Files", "File"], "an English user reads the untranslated name first");
        assert_eq!(parse(&["ja_JP"]).names, ["Files"], "no translation reads the untranslated name");
        assert_eq!(parse(&["it_IT"]).generic_names, ["Gestore di file", "File Manager"]);
        assert_eq!(
            parse(&["it_IT"]).keywords,
            ["cartella", "gestore", "folder", "manager", "explore;disk"],
            "localized keywords, then the default list, an escaped semicolon kept"
        );
    }

    #[test]
    fn actions_and_lists() {
        let app = parse(&["it"]);
        assert_eq!(app.actions.len(), 1, "a declared action without a group is skipped");
        assert_eq!(app.actions[0].name, "Nuova finestra");
        assert_eq!(app.categories, ["GNOME", "Utility", "Core"]);
        assert!(app.shows_in(&["Hyprland".into()]));
        assert!(!app.shows_in(&["KDE".into()]), "OnlyShowIn hides it elsewhere");
    }

    #[test]
    fn string_escapes() {
        assert_eq!(unescape(r"a\sb\tc\\d\n"), "a b\tc\\d\n");
        assert_eq!(split_list(r"a\;b;c;;"), ["a;b", "c"]);
    }

    #[test]
    fn messages_locale_precedence() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(key, _)| *key == k).map(|(_, v)| v.to_string())
        };
        assert_eq!(preferred_locales(env(&[("LANG", "en_US.UTF-8")])), ["en_US.UTF-8"]);
        assert_eq!(
            preferred_locales(env(&[("LANGUAGE", "it:en"), ("LANG", "it_IT.UTF-8")])),
            ["it", "en", "it_IT.UTF-8"],
            "LANGUAGE leads"
        );
        assert_eq!(preferred_locales(env(&[("LANGUAGE", "it"), ("LC_ALL", "C")])), Vec::<String>::new(), "C ignores LANGUAGE");
        assert_eq!(preferred_locales(env(&[("LC_MESSAGES", "de_DE"), ("LANG", "en_US")])), ["de_DE"]);
    }
}
