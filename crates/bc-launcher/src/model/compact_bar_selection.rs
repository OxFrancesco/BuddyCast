// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/CompactBarSelection.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use super::command_id::CommandID;

/// The highlighted command in the collapsed palette's bar; `None` is the search field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompactBarSelection {
    pub command: Option<CommandID>,
}

impl CompactBarSelection {
    pub fn move_by(&mut self, step: isize, commands: &[CommandID]) {
        let current = self
            .command
            .and_then(|c| commands.iter().position(|x| *x == c))
            .map_or(0, |i| i as isize + 1);
        let next = (current + step).clamp(0, commands.len() as isize) as usize;
        self.command = if next == 0 { None } else { Some(commands[next - 1]) };
    }

    pub fn reconcile(&mut self, commands: &[CommandID]) {
        if self.command.is_some_and(|c| !commands.contains(&c)) {
            self.command = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // CompactBarTests, minus the settings-file binding that the Settings feature owns.
    #[test]
    fn compact_bar() {
        let defaults = CommandID::DEFAULT_COMPACT_BAR_COMMANDS;
        assert_eq!(
            defaults,
            [CommandID::ClipboardHistory, CommandID::SearchEmoji, CommandID::SearchFiles, CommandID::SearchQuicklinks],
            "the always-on commands lead the default"
        );
        assert_eq!(CommandID::COMPACT_BAR_OPTIONS.len(), 8, "eight supported destinations");
        for count in 0..=CommandID::COMPACT_BAR_LIMIT {
            let commands = &defaults[..count];
            let mut selection = CompactBarSelection::default();
            selection.move_by(-1, commands);
            assert_eq!(selection.command, None, "Left stops at Search with {count} slots");
            for command in commands {
                selection.move_by(1, commands);
                assert_eq!(selection.command, Some(*command), "Right follows configured order");
            }
            selection.move_by(1, commands);
            assert_eq!(selection.command, commands.last().copied(), "Right stops at the last visible slot");
            for _ in commands {
                selection.move_by(-1, commands);
            }
            assert_eq!(selection.command, None, "Left returns to Search");
        }

        let mut selection = CompactBarSelection { command: Some(CommandID::SearchFiles) };
        selection.reconcile(&[CommandID::SearchFiles, CommandID::ClipboardHistory]);
        assert_eq!(selection.command, Some(CommandID::SearchFiles), "reordering preserves the selected command");
        selection.reconcile(&[CommandID::ClipboardHistory]);
        assert_eq!(selection.command, None, "removing or disabling the selected command returns to Search");
        selection.command = Some(CommandID::ShowNotes);
        selection.move_by(1, &defaults);
        assert_eq!(selection.command, Some(defaults[0]), "an obsolete selection starts from Search");

        assert_eq!(CommandID::compact_bar_commands(&[]), Some(vec![]), "empty means no shortcuts");
        let chosen = vec![CommandID::QuickAI, CommandID::SearchEmoji, CommandID::MySchedule, CommandID::ShowNotes];
        let raw: Vec<String> = chosen.iter().map(|c| c.raw_value().to_string()).collect();
        assert_eq!(CommandID::compact_bar_commands(&raw), Some(chosen), "all additional destinations retain their order");
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let five: Vec<String> = CommandID::COMPACT_BAR_OPTIONS[..5].iter().map(|c| c.raw_value().to_string()).collect();
        for invalid in [
            strings(&["unknown"]),
            strings(&[CommandID::Quit.raw_value()]),
            strings(&[CommandID::SearchFiles.raw_value(), CommandID::SearchFiles.raw_value()]),
            five,
        ] {
            assert_eq!(CommandID::compact_bar_commands(&invalid), None, "invalid command lists are rejected whole");
        }
    }
}
