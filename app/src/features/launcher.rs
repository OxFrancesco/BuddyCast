// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/UI/LauncherScreen.swift`,
// `LauncherCoordinator.swift` and `Features/Launcher/Model/CommandID.swift` (`sfSymbol`, `tint`)
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// SF Symbols become Lucide glyphs.

//! The launcher screen's rows: root search over the app index and every feature's entries.

use bc_launcher::model::command_catalog::command_for;
use bc_launcher::model::command_id::CommandID;
use bc_launcher::model::index::Slice;
use bc_launcher::service::AppIndex;
use bc_launcher::{Entry, Kind, Section as RankedSection};
use bc_windows::model::command::catalog as window_catalog;
use bc_windows::service::{Hyprland, Options as WindowOptions, WindowMover};

use crate::icons;
use crate::palette::{Activation, Row, RowIcon, Section, Source};
use crate::theme::IconTint;

pub struct LauncherSource {
    index: AppIndex,
    /// `None` outside Hyprland, where window commands stay out of the index.
    windows: Option<WindowMover<Hyprland>>,
}

impl LauncherSource {
    pub fn new() -> Self {
        let index = AppIndex::open();
        let windows = Hyprland::connect().ok().map(WindowMover::new);
        if windows.is_some() {
            index.set_slice(Slice::WindowCommands, window_entries());
        }
        Self { index, windows }
    }
}

/// Every window command as a launcher entry, as Tinycast's `WindowCommandCatalog` publishes them.
fn window_entries() -> Vec<Entry> {
    window_catalog::all()
        .into_iter()
        .map(|command| {
            let mut entry = Entry::new(command.entry_id(), command.name, Kind::WindowCommand);
            entry.symbol_name = Some(command.symbol.to_string());
            entry
        })
        .collect()
}

/// The tile tint each kind takes from its Settings tab, as Tinycast's `iconSource`.
fn kind_tint(kind: Kind) -> IconTint {
    match kind {
        Kind::WindowCommand | Kind::WindowLayout | Kind::WindowRoom => IconTint::Mint,
        Kind::Quicklink => IconTint::Blue,
        Kind::Snippet => IconTint::Brown,
        Kind::CustomCommand => IconTint::Graphite,
        Kind::SystemAction => IconTint::Orange,
        Kind::QuickAction => IconTint::Indigo,
        Kind::Meeting => IconTint::Red,
        _ => IconTint::Gray,
    }
}

fn section_title(section: RankedSection) -> String {
    match section {
        RankedSection::Favorites => "Favorites".into(),
        RankedSection::Meetings => Kind::Meeting.descriptor().section_title.into(),
        RankedSection::Suggestions => "Suggestions".into(),
        RankedSection::Results => "Results".into(),
        RankedSection::Kind(kind) => kind.descriptor().section_title.into(),
    }
}

/// A command's glyph and tile, as Tinycast's `CommandID.sfSymbol` and `tint`.
fn command_glyph(command: CommandID) -> (&'static rune::Icon, IconTint) {
    use CommandID::*;
    let glyph = match command {
        QuickAI => &icons::SPARKLES,
        AIChat => &icons::MESSAGES,
        FixGrammar => &icons::SPELL_CHECK,
        Rewrite => &icons::PEN_LINE,
        Translate => &icons::LANGUAGES,
        Summarize => &icons::TEXT,
        CalculatorHistory => &icons::CALCULATOR,
        ClipboardHistory => &icons::CLIPBOARD_LIST,
        PasteSequentially => &icons::CLIPBOARD_PASTE,
        SearchEmoji => &icons::SMILE,
        SearchFiles => &icons::FILE_SEARCH,
        SearchMenuItems => &icons::PANEL_TOP,
        SwitchWindows | SwitchWindowsBackwards => &icons::APP_WINDOW,
        OpenCamera => &icons::CAMERA,
        OpenInBrowser => &icons::GLOBE,
        RunShellCommand | CreateCustomCommand | SearchCustomCommands => &icons::TERMINAL,
        Define => &icons::BOOK,
        JoinNextMeeting => &icons::VIDEO,
        MySchedule => &icons::CALENDAR,
        CreateEvent => &icons::CALENDAR_PLUS,
        CopyMeetingLink => &icons::LINK,
        OpenInCalendar => &icons::CALENDAR_CLOCK,
        ShowNotes => &icons::NOTEBOOK,
        CreateNote => &icons::NOTEBOOK_PEN,
        SearchNotes => &icons::TEXT_SEARCH,
        CreateWindowLayout | CreateSnippet => &icons::COPY_PLUS,
        CaptureWindowLayout => &icons::APP_WINDOW,
        SwitchRoom => &icons::DOOR_OPEN,
        CreateRoom => &icons::LAYERS,
        SwitchToPreviousRoom => &icons::UNDO,
        TidyCurrentRoom => &icons::LAYOUT_GRID,
        CreateQuicklink => &icons::LINK_PLUS,
        SearchQuicklinks => &icons::LINK,
        ImportQuicklinks | ImportSettings => &icons::DOWNLOAD,
        ExportQuicklinks | ExportSettings => &icons::UPLOAD,
        SearchSnippets => &icons::BRACES,
        ImportFromRaycast => &icons::FILE_DOWN,
        CheckForUpdates => &icons::CIRCLE_ARROW_DOWN,
        Settings => &icons::SETTINGS,
        About => &icons::INFO,
        Support => &icons::HEART,
        Quit => &icons::POWER,
    };
    let tint = match command {
        QuickAI | AIChat => IconTint::Purple,
        FixGrammar | Rewrite | Translate | Summarize | ClipboardHistory | PasteSequentially => IconTint::Indigo,
        CalculatorHistory | CheckForUpdates => IconTint::Green,
        SearchEmoji => IconTint::Orange,
        SearchFiles | OpenInBrowser | CreateQuicklink | SearchQuicklinks | ImportQuicklinks | ExportQuicklinks => IconTint::Blue,
        SearchMenuItems | SwitchWindows | SwitchWindowsBackwards | RunShellCommand | CreateCustomCommand
        | SearchCustomCommands => IconTint::Graphite,
        OpenCamera | Settings | About => IconTint::Gray,
        Define | SearchSnippets | CreateSnippet => IconTint::Brown,
        JoinNextMeeting | MySchedule | CreateEvent | CopyMeetingLink | OpenInCalendar | Quit => IconTint::Red,
        ShowNotes | CreateNote | SearchNotes => IconTint::Yellow,
        CreateWindowLayout | CaptureWindowLayout | SwitchRoom | CreateRoom | SwitchToPreviousRoom
        | TidyCurrentRoom => IconTint::Mint,
        ExportSettings | ImportSettings | ImportFromRaycast => IconTint::Cyan,
        Support => IconTint::Pink,
    };
    (glyph, tint)
}

fn row_icon(entry: &Entry) -> RowIcon {
    if let Some(command) = command_for(entry) {
        let (glyph, tint) = command_glyph(command);
        return RowIcon::Tile { glyph, tint };
    }
    if entry.kind.descriptor().is_symbol_icon {
        let symbol = entry.symbol_name.as_deref().unwrap_or("questionmark");
        return RowIcon::Tile { glyph: crate::symbols::lucide(symbol), tint: kind_tint(entry.kind) };
    }
    match &entry.icon {
        Some(icon) => {
            // A themed name falls back to the app id, the convention most icon themes follow.
            let mut names = vec![icon.clone()];
            if let Some(id) = &entry.app_id
                && id != icon
            {
                names.push(id.to_lowercase());
            }
            names.push("application-x-executable".into());
            RowIcon::Themed(names)
        }
        None => RowIcon::Themed(vec!["application-x-executable".into()]),
    }
}

fn row(entry: &Entry, alias: Option<String>) -> Row {
    let descriptor = entry.kind.descriptor();
    Row {
        id: entry.id.clone(),
        title: entry.name.clone(),
        subtitle: entry.subtitle.clone(),
        kind_label: entry.kind_label().to_string(),
        icon: row_icon(entry),
        alias,
        primary_action: descriptor.open_verb.to_string(),
    }
}

impl Source for LauncherSource {
    fn sections(&mut self, query: &str) -> Vec<Section> {
        let results = self.index.search(query, &Default::default());
        let mut sections: Vec<Section> = Vec::new();
        for item in results.items {
            let title = section_title(item.section);
            let r = row(&item.entry, item.alias.clone());
            match sections.last_mut() {
                Some(last) if last.title == title => last.rows.push(r),
                _ => sections.push(Section { title, rows: vec![r] }),
            }
        }
        sections
    }

    fn activate(&mut self, row: &Row, query: &str) -> Activation {
        let snapshot = self.index.snapshot();
        let Some(entry) = snapshot.entries.iter().find(|e| e.id == row.id).cloned() else {
            return Activation::Stay;
        };
        match entry.kind {
            Kind::Application => match self.index.launch(&entry, &[], None) {
                Ok(()) => {
                    self.index.record_launch(&entry, Some(query).filter(|q| !q.is_empty()));
                    Activation::Hide
                }
                Err(err) => {
                    eprintln!("buddycast: couldn't open {}: {err}", entry.name);
                    Activation::Stay
                }
            },
            Kind::WindowCommand => {
                let Some(mover) = self.windows.as_mut() else { return Activation::Stay };
                let Some(command) = window_catalog::command_for_entry_id(&entry.id) else { return Activation::Stay };
                self.index.record_launch(&entry, Some(query).filter(|q| !q.is_empty()));
                // The palette is a layer surface, so the window it acts on keeps Hyprland's focus.
                if let Err(err) = mover.perform(command.id, WindowOptions::default()) {
                    eprintln!("buddycast: {}: {err}", command.name);
                }
                Activation::Hide
            }
            // Other kinds arrive with their features.
            _ => Activation::Stay,
        }
    }
}
