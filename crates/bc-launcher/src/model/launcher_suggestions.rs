// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/LauncherSuggestions.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! What the user reaches for, offered while the search field is empty.

use std::collections::HashSet;

use super::launcher_order::{Signals, by_usage};

pub const LIMIT: usize = 5;
/// A just-installed app or extension is offered before it has ever been opened.
pub const RECENT_INSTALL_LIMIT: usize = 2;
pub const RECENT_INSTALL_WINDOW: f64 = 5.0 * 60.0;

#[derive(Debug, Clone)]
pub struct Traits {
    pub signals: Signals,
    /// Unix seconds.
    pub installed_at: Option<f64>,
    /// A bound shortcut is already a faster way in than this section.
    pub has_hot_key: bool,
    /// A built-in command worth offering someone with no history yet; higher first.
    pub priority: Option<i32>,
}

/// `items` holds only what may be suggested: no favorites, meetings or BuddyCast itself.
pub fn select<Item: Clone>(items: &[Item], now: f64, traits: impl Fn(&Item) -> Traits) -> Vec<Item> {
    let all: Vec<Traits> = items.iter().map(traits).collect();
    let signals = |index: &usize| all[*index].signals.clone();
    let fresh_candidates: Vec<usize> = (0..all.len()).filter(|i| is_fresh_install(&all[*i], now)).collect();
    let fresh: Vec<usize> = by_usage(&fresh_candidates, signals).into_iter().take(RECENT_INSTALL_LIMIT).collect();
    let mut taken: HashSet<usize> = fresh.iter().copied().collect();
    let used_candidates: Vec<usize> = (0..all.len())
        .filter(|i| !taken.contains(i) && all[*i].signals.usage.frecency > 1.0 && !all[*i].has_hot_key)
        .collect();
    let used = by_usage(&used_candidates, signals);
    let mut picked: Vec<usize> = fresh.iter().chain(used.iter()).copied().collect();
    if picked.len() < LIMIT {
        taken.extend(used.iter().copied());
        let mut fill: Vec<(usize, i32)> = (0..all.len())
            .filter(|i| !taken.contains(i) && all[*i].signals.alias.is_none() && !all[*i].has_hot_key)
            .filter_map(|i| all[i].priority.map(|p| (i, p)))
            .collect();
        fill.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        picked.extend(fill.into_iter().map(|(i, _)| i));
    }
    picked.into_iter().take(LIMIT).map(|i| items[i].clone()).collect()
}

fn is_fresh_install(traits: &Traits, now: f64) -> bool {
    if traits.signals.usage.frecency > 1.0 {
        return false;
    }
    traits.installed_at.is_some_and(|installed| now - installed < RECENT_INSTALL_WINDOW)
}

#[cfg(test)]
mod tests {
    use super::super::launcher_match::SearchText;
    use super::super::launcher_ranking_store::LauncherUsage;
    use super::*;

    const NOW: f64 = 2_000_000_000.0;

    #[derive(Clone, Default)]
    struct Candidate {
        name: &'static str,
        frecency: f64,
        alias: Option<&'static str>,
        hot_key: bool,
        priority: Option<i32>,
        installed_minutes_ago: Option<f64>,
    }

    fn c(name: &'static str) -> Candidate {
        Candidate { name, frecency: 1.0, ..Default::default() }
    }

    fn run(candidates: &[Candidate]) -> Vec<&'static str> {
        select(candidates, NOW, |candidate| Traits {
            signals: Signals {
                alias: candidate.alias.map(|a| SearchText::new(a, false)),
                usage: LauncherUsage { frecency: candidate.frecency, search_terms: vec![] },
                priority: 3,
                title: candidate.name.to_string(),
                boosted_terms: Default::default(),
            },
            installed_at: candidate.installed_minutes_ago.map(|m| NOW - m * 60.0),
            has_hot_key: candidate.hot_key,
            priority: candidate.priority,
        })
        .into_iter()
        .map(|c| c.name)
        .collect()
    }

    // FuzzTests `suggestions`.
    #[test]
    fn suggestions() {
        let commands = vec![
            Candidate { priority: Some(70), ..c("Search Files") },
            Candidate { priority: Some(80), ..c("Clipboard History") },
            Candidate { priority: Some(60), ..c("My Schedule") },
            Candidate { priority: Some(50), ..c("Search Emoji & Symbols") },
            Candidate { priority: Some(30), ..c("Create Snippet") },
        ];
        assert_eq!(
            run(&commands),
            ["Clipboard History", "Search Files", "My Schedule", "Search Emoji & Symbols", "Create Snippet"],
            "a new user gets the built-ins, highest priority first"
        );
        let used = vec![Candidate { frecency: 40.0, ..c("Safari") }, Candidate { frecency: 300.0, ..c("Slack") }];
        let mixed: Vec<Candidate> = used.iter().chain(commands.iter()).cloned().collect();
        assert_eq!(run(&mixed)[..3], ["Slack", "Safari", "Clipboard History"], "what the user opens comes first, most frecent first");
        let many: Vec<Candidate> = (1..=8)
            .map(|n| Candidate { frecency: 100.0 + n as f64, ..c(Box::leak(format!("App {n}").into_boxed_str())) })
            .chain(commands.iter().cloned())
            .collect();
        assert_eq!(run(&many).len(), LIMIT, "never more than five");
        let bound: Vec<Candidate> = std::iter::once(Candidate { frecency: 300.0, hot_key: true, ..c("Slack") })
            .chain(commands.iter().cloned())
            .collect();
        assert!(!run(&bound).contains(&"Slack"), "a bound shortcut keeps an entry out");
        assert!(
            run(&[Candidate { alias: Some("cb"), priority: Some(80), ..c("Clipboard History") }]).is_empty(),
            "the fill skips a built-in the user already aliased"
        );
        let fresh = vec![
            Candidate { installed_minutes_ago: Some(1.0), ..c("New One") },
            Candidate { installed_minutes_ago: Some(2.0), ..c("New Two") },
            Candidate { installed_minutes_ago: Some(3.0), ..c("New Three") },
            Candidate { installed_minutes_ago: Some(30.0), ..c("Old") },
        ];
        let picked = run(&fresh.into_iter().chain(used).collect::<Vec<_>>());
        assert_eq!(picked, ["New One", "New Three", "Slack", "Safari"], "up to two fresh installs lead, then the user's habits");
        assert!(!picked.contains(&"Old"), "an install older than five minutes is not fresh");
    }
}
