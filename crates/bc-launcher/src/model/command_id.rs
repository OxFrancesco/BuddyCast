// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/CommandID.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// SF Symbol names and tints stay with the UI; Tinycast's own name reads BuddyCast.

//! Every built-in command, by the id its preferences, hotkeys and fallbacks key on.

/// The Settings pane that lists a command's controls; `None` leaves it to Settings › Commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPane {
    Commands,
    Quicklinks,
    Ai,
    QuickActions,
    FileSearch,
    Notes,
    Snippets,
    Navigation,
    WindowManagement,
    Clipboard,
    Emoji,
    Calendar,
}

impl SettingsPane {
    pub const ALL: [SettingsPane; 12] = [
        Self::Commands, Self::Quicklinks, Self::Ai, Self::QuickActions, Self::FileSearch, Self::Notes,
        Self::Snippets, Self::Navigation, Self::WindowManagement, Self::Clipboard, Self::Emoji, Self::Calendar,
    ];

    /// The commands a pane lists itself; its own switch, not `Enable Commands`, decides they exist.
    pub fn owned_commands(self) -> &'static [CommandID] {
        use CommandID::*;
        match self {
            Self::Commands => &[CreateCustomCommand, SearchCustomCommands],
            Self::Quicklinks => &[CreateQuicklink, SearchQuicklinks, ImportQuicklinks, ExportQuicklinks],
            Self::Ai => &[QuickAI, AIChat],
            Self::QuickActions => &[FixGrammar, Rewrite, Translate, Summarize],
            Self::FileSearch => &[SearchFiles],
            Self::Notes => &[ShowNotes, CreateNote, SearchNotes],
            Self::Snippets => &[SearchSnippets, CreateSnippet],
            Self::Navigation => &[SwitchWindows, SwitchWindowsBackwards, SearchMenuItems],
            Self::WindowManagement => &[
                CreateWindowLayout, CaptureWindowLayout, SwitchRoom, CreateRoom, SwitchToPreviousRoom,
                TidyCurrentRoom,
            ],
            Self::Clipboard => &[ClipboardHistory, PasteSequentially],
            Self::Emoji => &[SearchEmoji],
            Self::Calendar => &[JoinNextMeeting, MySchedule, CreateEvent, CopyMeetingLink, OpenInCalendar],
        }
    }
}

macro_rules! commands {
    ($($case:ident = $raw:literal, $name:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum CommandID { $($case),* }

        impl CommandID {
            pub const ALL: &'static [CommandID] = &[$(CommandID::$case),*];

            pub fn raw_value(self) -> &'static str {
                match self { $(CommandID::$case => $raw),* }
            }

            pub fn from_raw(raw: &str) -> Option<Self> {
                match raw { $($raw => Some(CommandID::$case),)* _ => None }
            }

            /// The English name, which every language keeps searchable as an alternate title.
            pub fn english_name(self) -> &'static str {
                match self { $(CommandID::$case => $name),* }
            }
        }
    };
}

commands! {
    // The palette's chat keeps the id it shipped with, so its hotkeys and fallback still reach it.
    QuickAI = "command:ai-chat", "Quick AI";
    AIChat = "command:ai-chat-window", "AI Chat";
    FixGrammar = "command:fix-grammar", "Fix Grammar";
    Rewrite = "command:rewrite", "Rewrite";
    Translate = "command:translate", "Translate";
    Summarize = "command:summarize", "Summarize";
    CalculatorHistory = "command:calculator-history", "Calculator History";
    ClipboardHistory = "command:clipboard-history", "Clipboard History";
    PasteSequentially = "command:paste-sequentially", "Paste Sequentially";
    SearchEmoji = "command:search-emoji", "Search Emoji & Symbols";
    SearchFiles = "command:search-files", "Search Files";
    SearchMenuItems = "command:search-menu-items", "Search Menu Bar Items";
    SwitchWindows = "command:switch-windows", "Switch Windows";
    SwitchWindowsBackwards = "command:switch-windows-backwards", "Switch Windows Backwards";
    OpenCamera = "command:open-camera", "Open Camera";
    OpenInBrowser = "command:open-in-browser", "Open in Browser";
    RunShellCommand = "command:run-shell-command", "Run Shell Command";
    CreateCustomCommand = "command:create-custom-command", "Create Custom Command";
    SearchCustomCommands = "command:search-custom-commands", "Search Custom Commands";
    Define = "command:define", "Define Word";
    JoinNextMeeting = "command:join-next-meeting", "Join Next Meeting";
    MySchedule = "command:my-schedule", "My Schedule";
    CreateEvent = "command:create-event", "Create Event";
    CopyMeetingLink = "command:copy-meeting-link", "Copy Meeting Link";
    OpenInCalendar = "command:open-in-calendar", "Open in Calendar";
    ShowNotes = "command:show-notes", "Show Notes";
    CreateNote = "command:create-note", "Create Note";
    SearchNotes = "command:search-notes", "Search Notes";
    CreateWindowLayout = "command:create-window-layout", "Create Window Layout";
    CaptureWindowLayout = "command:capture-window-layout", "Create Layout from Current Windows";
    SwitchRoom = "command:switch-room", "Switch Room";
    CreateRoom = "command:create-room", "Create Room";
    SwitchToPreviousRoom = "command:switch-to-previous-room", "Switch to Previous Room";
    TidyCurrentRoom = "command:tidy-current-room", "Tidy Current Room";
    CreateQuicklink = "command:create-quicklink", "Create Quicklink";
    SearchQuicklinks = "command:search-quicklinks", "Search Quicklinks";
    ImportQuicklinks = "command:import-quicklinks", "Import Quicklinks";
    ExportQuicklinks = "command:export-quicklinks", "Export Quicklinks";
    SearchSnippets = "command:search-snippets", "Search Snippets";
    CreateSnippet = "command:create-snippet", "Create Snippet";
    ExportSettings = "command:export-settings", "Export Backup";
    ImportSettings = "command:import-settings", "Import Backup";
    ImportFromRaycast = "command:import-from-raycast", "Import from Raycast";
    CheckForUpdates = "command:check-for-updates", "Check for Updates";
    Settings = "command:settings", "BuddyCast Settings";
    About = "command:about", "About BuddyCast";
    Support = "command:support", "Support BuddyCast";
    Quit = "command:quit", "Quit BuddyCast";
}

impl CommandID {
    pub const DEFAULT_COMPACT_BAR_COMMANDS: [CommandID; 4] =
        [Self::ClipboardHistory, Self::SearchEmoji, Self::SearchFiles, Self::SearchQuicklinks];
    pub const COMPACT_BAR_OPTIONS: [CommandID; 8] = [
        Self::ClipboardHistory, Self::SearchEmoji, Self::SearchFiles, Self::SearchQuicklinks,
        Self::SearchSnippets, Self::ShowNotes, Self::MySchedule, Self::QuickAI,
    ];
    pub const COMPACT_BAR_LIMIT: usize = 4;

    pub fn valid_compact_bar_commands(commands: &[CommandID]) -> bool {
        let distinct: std::collections::HashSet<_> = commands.iter().collect();
        commands.len() <= Self::COMPACT_BAR_LIMIT
            && distinct.len() == commands.len()
            && commands.iter().all(|c| Self::COMPACT_BAR_OPTIONS.contains(c))
    }

    pub fn compact_bar_commands(identifiers: &[String]) -> Option<Vec<CommandID>> {
        let commands: Vec<CommandID> = identifiers.iter().filter_map(|i| Self::from_raw(i)).collect();
        (commands.len() == identifiers.len() && Self::valid_compact_bar_commands(&commands)).then_some(commands)
    }

    /// The shown name. BuddyCast ships English only so far, so it is the English name.
    pub fn name(self) -> &'static str {
        self.english_name()
    }

    pub fn is_built_in_quick_action(self) -> bool {
        matches!(self, Self::FixGrammar | Self::Rewrite | Self::Translate | Self::Summarize)
    }

    /// Queries this command wins until the user opens a rival more.
    pub fn boosted_terms(self) -> &'static [&'static str] {
        match self {
            Self::QuickAI => &["ai"],
            Self::AIChat => &["chat"],
            _ => &[],
        }
    }

    /// Suggested, highest first, until the user's own habits fill the section.
    pub fn suggestion_priority(self) -> Option<i32> {
        match self {
            Self::ClipboardHistory => Some(80),
            Self::SearchFiles => Some(70),
            Self::MySchedule => Some(60),
            Self::SearchEmoji => Some(50),
            Self::CreateQuicklink | Self::CreateSnippet => Some(30),
            _ => None,
        }
    }

    /// Query-driven: the typed text is their input, so they are built where offered, never listed.
    pub fn is_query_driven(self) -> bool {
        matches!(self, Self::OpenInBrowser | Self::RunShellCommand)
    }

    /// A chord carries no query, and none should be able to quit the app outright.
    pub fn is_bindable(self) -> bool {
        !self.is_query_driven() && self != Self::Quit
    }

    /// The pane that lists this command's controls; `None` leaves it to Settings › Commands.
    pub fn owner(self) -> Option<SettingsPane> {
        SettingsPane::ALL.into_iter().find(|pane| pane.owned_commands().contains(&self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_values_round_trip_and_stay_distinct() {
        let raws: std::collections::HashSet<_> = CommandID::ALL.iter().map(|c| c.raw_value()).collect();
        assert_eq!(raws.len(), CommandID::ALL.len());
        for command in CommandID::ALL {
            assert_eq!(CommandID::from_raw(command.raw_value()), Some(*command));
        }
    }

    #[test]
    fn each_command_has_at_most_one_owner() {
        for command in CommandID::ALL {
            let owners = SettingsPane::ALL.iter().filter(|p| p.owned_commands().contains(command)).count();
            assert!(owners <= 1, "{command:?} has {owners} owners");
        }
        assert_eq!(CommandID::Settings.owner(), None, "what no feature switch governs stays in Commands");
        assert_eq!(CommandID::QuickAI.owner(), Some(SettingsPane::Ai));
    }
}
