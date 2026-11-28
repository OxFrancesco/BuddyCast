// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/Fallback.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// a quicklink is named by its UUID string, validated here, rather than a `UUID` value.

//! A launcher fallback: the typed query is its input, so it is offered whatever the query says.

use std::collections::HashMap;

use super::command_id::CommandID;

/// The prefix of a quicklink's entry id, `quicklink:<lowercase uuid>`.
pub const QUICKLINK_ENTRY_ID_PREFIX: &str = "quicklink:";

/// The shipped destinations, in the order a fresh install offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    QuickAI,
    SearchFiles,
    RunShellCommand,
    Define,
}

impl Builtin {
    pub const ALL: [Builtin; 4] = [Self::QuickAI, Self::SearchFiles, Self::RunShellCommand, Self::Define];

    /// Where its name and glyph come from, so a fallback row reads like the command it runs.
    pub fn command(self) -> CommandID {
        match self {
            Self::QuickAI => CommandID::QuickAI,
            Self::SearchFiles => CommandID::SearchFiles,
            Self::RunShellCommand => CommandID::RunShellCommand,
            Self::Define => CommandID::Define,
        }
    }

    pub fn raw_value(self) -> &'static str {
        match self {
            Self::QuickAI => "quickAI",
            Self::SearchFiles => "searchFiles",
            Self::RunShellCommand => "runShellCommand",
            Self::Define => "define",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fallback {
    Builtin(Builtin),
    /// The quicklink's UUID, lowercase.
    Quicklink(String),
}

impl Fallback {
    /// The row's entry id, so a stored order outlives a rename and survives a reinstall.
    pub fn id(&self) -> String {
        match self {
            Fallback::Builtin(builtin) => builtin.command().raw_value().to_string(),
            Fallback::Quicklink(uuid) => format!("{QUICKLINK_ENTRY_ID_PREFIX}{}", uuid.to_lowercase()),
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        if let Some(command) = CommandID::from_raw(id) {
            return Builtin::ALL.into_iter().find(|b| b.command() == command).map(Fallback::Builtin);
        }
        let uuid = id.strip_prefix(QUICKLINK_ENTRY_ID_PREFIX)?;
        is_uuid(uuid).then(|| Fallback::Quicklink(uuid.to_lowercase()))
    }

    pub fn open_verb(&self) -> &'static str {
        match self {
            Fallback::Builtin(Builtin::QuickAI) => "Ask Quick AI",
            Fallback::Builtin(Builtin::SearchFiles) => "Search Files",
            Fallback::Builtin(Builtin::RunShellCommand) => "Run Shell Command",
            Fallback::Builtin(Builtin::Define) => "Define Word",
            Fallback::Quicklink(_) => "Open Quicklink",
        }
    }

    /// Stored order first, then anything it has never seen: a quicklink added today lands last.
    pub fn ordered(available: &[Fallback], stored_ids: &[String]) -> Vec<Fallback> {
        let mut remaining: HashMap<String, Fallback> = HashMap::new();
        for fallback in available {
            remaining.entry(fallback.id()).or_insert_with(|| fallback.clone());
        }
        let known: Vec<Fallback> = stored_ids.iter().filter_map(|id| remaining.remove(id)).collect();
        let unseen = available.iter().filter(|f| remaining.contains_key(&f.id())).cloned();
        known.into_iter().chain(unseen).collect()
    }

    /// The section header. A long query is elided in the middle, so “with…” always survives.
    pub fn section_title(query: &str, limit: usize) -> String {
        let count = query.chars().count();
        if count <= limit {
            return format!("Use “{query}” with…");
        }
        let head: String = query.chars().take(limit / 2).collect();
        let tail_length = limit - limit / 2 - 1;
        let tail: String = query.chars().skip(count - tail_length).collect();
        format!("Use “{head}…{tail}” with…")
    }

    pub const SECTION_TITLE_LIMIT: usize = 72;
}

/// `8-4-4-4-12` hex digits, either case, as Foundation's `UUID(uuidString:)` accepts.
fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(g, n)| g.len() == n && g.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID_A: &str = "0F8FAD5B-D9CB-469F-A165-70867728950E";
    const UUID_B: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

    // FallbackTests `identity`.
    #[test]
    fn identity() {
        for builtin in Builtin::ALL {
            let fallback = Fallback::Builtin(builtin);
            assert_eq!(fallback.id(), builtin.command().raw_value(), "{} is its command's id", builtin.raw_value());
            assert_eq!(Fallback::from_id(&fallback.id()), Some(fallback), "{} round-trips", builtin.raw_value());
        }
        let quicklink = Fallback::Quicklink(UUID_A.to_lowercase());
        assert_eq!(quicklink.id(), format!("quicklink:{}", UUID_A.to_lowercase()), "a quicklink's id is its entry id");
        assert_eq!(Fallback::from_id(&quicklink.id()), Some(quicklink), "a quicklink round-trips");
        let ids: std::collections::HashSet<String> = Builtin::ALL.iter().map(|b| Fallback::Builtin(*b).id()).collect();
        assert_eq!(ids.len(), Builtin::ALL.len(), "built-in ids are distinct");
        assert_eq!(Fallback::from_id(CommandID::About.raw_value()), None, "a plain command is not a fallback");
        assert_eq!(Fallback::from_id("banana"), None, "nonsense is not a fallback");
        assert_eq!(Fallback::from_id(UUID_B), None, "a bare uuid is not a fallback");
    }

    // FallbackTests `ordering`.
    #[test]
    fn ordering() {
        let ai = Fallback::Builtin(Builtin::QuickAI);
        let files = Fallback::Builtin(Builtin::SearchFiles);
        let shell = Fallback::Builtin(Builtin::RunShellCommand);
        let link = Fallback::Quicklink(UUID_B.into());
        let ids = |list: &[&Fallback]| list.iter().map(|f| f.id()).collect::<Vec<_>>();
        assert_eq!(
            Fallback::ordered(&[ai.clone(), files.clone(), shell.clone()], &[]),
            [ai.clone(), files.clone(), shell.clone()],
            "no stored order keeps the offered order"
        );
        assert_eq!(
            Fallback::ordered(&[ai.clone(), files.clone(), shell.clone()], &ids(&[&shell, &ai, &files])),
            [shell.clone(), ai.clone(), files.clone()],
            "a stored order is honoured"
        );
        assert_eq!(
            Fallback::ordered(&[ai.clone(), link.clone(), files.clone()], &ids(&[&files, &ai])),
            [files.clone(), ai.clone(), link.clone()],
            "an unseen fallback lands last"
        );
        assert_eq!(
            Fallback::ordered(&[ai.clone(), files.clone()], &ids(&[&link, &files, &ai])),
            [files.clone(), ai.clone()],
            "a stored id with nothing behind it is skipped"
        );
        assert!(Fallback::ordered(&[], &ids(&[&ai])).is_empty(), "nothing available is nothing offered");
    }

    // FallbackTests `headers`.
    #[test]
    fn headers() {
        assert_eq!(Fallback::section_title("todo", Fallback::SECTION_TITLE_LIMIT), "Use “todo” with…", "a short query is quoted whole");
        let long = "a".repeat(200);
        let title = Fallback::section_title(&long, 20);
        assert!(title.ends_with("” with…"), "a long query still ends in the verb");
        assert!(title.contains("…a"), "a long query is elided");
        assert!(title.chars().count() <= 20 + 13, "a long query is bounded by the limit");
        let exact = "b".repeat(20);
        assert_eq!(Fallback::section_title(&exact, 20), format!("Use “{exact}” with…"), "a query at the limit is kept whole");
        let url = "https://github.com/vgnshiyer/py-apple-books.git";
        assert_eq!(
            Fallback::section_title(url, Fallback::SECTION_TITLE_LIMIT),
            format!("Use “{url}” with…"),
            "the default limit keeps a repository URL whole"
        );
    }

    // FallbackTests `verbs`.
    #[test]
    fn verbs() {
        let mut verbs: Vec<&str> = Builtin::ALL.iter().map(|b| Fallback::Builtin(*b).open_verb()).collect();
        verbs.push(Fallback::Quicklink(UUID_A.into()).open_verb());
        assert!(verbs.iter().all(|v| !v.is_empty()), "every fallback names its own action");
        let distinct: std::collections::HashSet<_> = verbs.iter().collect();
        assert_eq!(distinct.len(), verbs.len(), "the verbs are distinct");
    }
}
