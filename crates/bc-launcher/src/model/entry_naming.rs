// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/EntryNaming.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! The one place an entry's searchable names are decided, for every kind alike.

use std::collections::HashSet;

use super::launcher_match::SearchText;
use super::search_relevance::normalized;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Sources {
    pub name: String,
    /// Ranked like the title: a translation, a renamed file, a snippet keyword.
    pub alternate_titles: Vec<String>,
    /// What the entry comes from, shown beside it: an extension's title.
    pub subtitle: Option<String>,
    /// Found by, never ranked by: a declared name, an extension's keywords.
    pub keywords: Vec<String>,
}

impl Sources {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Self::default() }
    }
}

/// Built by [`profile`] alone.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SearchProfile {
    pub title: SearchText,
    pub alternate_titles: Vec<SearchText>,
    pub subtitle: Option<SearchText>,
    /// Match to appear, never to rank.
    pub keywords: Vec<SearchText>,
}

impl SearchProfile {
    /// What an entry holds before its first index pass: nothing a query can reach.
    pub fn unnamed() -> Self {
        Self::default()
    }
}

pub fn profile(sources: &Sources) -> SearchProfile {
    let title = SearchText::new(&sources.name, true);
    // Folded, never transliterated: these compare against the query as typed.
    let alternate_titles = usable(&sources.alternate_titles, std::slice::from_ref(&sources.name))
        .iter()
        .map(|a| SearchText::new(a, false))
        .collect();
    let subtitle = sources
        .subtitle
        .as_deref()
        .map(|s| SearchText::new(s, true))
        .filter(|s| !s.is_empty() && s.units != title.units);
    let mut rejecting = vec![sources.name.clone()];
    rejecting.extend(sources.alternate_titles.iter().cloned());
    let mut keywords: Vec<SearchText> =
        usable(&sources.keywords, &rejecting).iter().map(|k| SearchText::new(k, true)).collect();
    if let Some(subtitle) = &subtitle {
        keywords.push(title.joined(subtitle));
        keywords.push(subtitle.joined(&title));
    }
    SearchProfile { title, alternate_titles, subtitle, keywords }
}

pub fn stripping_app_extension(name: &str) -> &str {
    name.strip_suffix(".app").unwrap_or(name)
}

/// Lists repeat the name and ship `ALTERNATE_NAME_1` placeholders.
pub fn usable(raw: &[String], existing: &[String]) -> Vec<String> {
    let mut seen: HashSet<String> = existing.iter().map(|e| normalized(stripping_app_extension(e))).collect();
    raw.iter()
        .filter_map(|candidate| {
            let name = candidate.trim();
            if name.is_empty() || is_placeholder(name) {
                return None;
            }
            let key = normalized(stripping_app_extension(name));
            (!key.is_empty() && seen.insert(key)).then(|| name.to_string())
        })
        .collect()
}

/// A lone SCREAMING_SNAKE token is an untranslated placeholder, and several ship.
fn is_placeholder(name: &str) -> bool {
    name.contains('_') && !name.chars().any(|c| c.is_lowercase() || c.is_whitespace())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn make(name: &str, alternates: &[&str], subtitle: Option<&str>, keywords: &[&str]) -> SearchProfile {
        let mut sources = Sources::new(name);
        sources.alternate_titles = alternates.iter().map(|s| s.to_string()).collect();
        sources.subtitle = subtitle.map(str::to_string);
        sources.keywords = keywords.iter().map(|s| s.to_string()).collect();
        profile(&sources)
    }

    // FuzzTests `naming`.
    #[test]
    fn naming() {
        let settings = make(
            "System Settings",
            &["System Settings", "系统设置"],
            None,
            &["ALTERNATE_NAME_1", "System Settings", "Preferences"],
        );
        assert_eq!(settings.alternate_titles.len(), 1, "an alternate repeating the title is dropped");
        assert_eq!(
            settings.alternate_titles[0].string(),
            "系统设置",
            "an alternate title is folded, never transliterated"
        );
        assert_eq!(
            settings.keywords.iter().map(SearchText::string).collect::<Vec<_>>(),
            ["preferences"],
            "a placeholder and a repeated name leave the keywords"
        );
        let command = make("Search", &[], Some("Brew"), &[]);
        assert_eq!(command.subtitle.as_ref().map(SearchText::string).as_deref(), Some("brew"), "a subtitle rides along");
        assert_eq!(
            command.keywords.iter().map(SearchText::string).collect::<Vec<_>>(),
            ["search brew", "brew search"],
            "title and subtitle join both ways as keywords"
        );
        assert_eq!(make("Zed", &[], Some("zed"), &[]).subtitle, None, "a subtitle equal to the title is dropped");
        assert!(SearchProfile::unnamed().title.is_empty(), "an unbuilt entry matches nothing");
    }
}
