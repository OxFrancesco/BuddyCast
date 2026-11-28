// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/WindowManagement/Model/WindowCommand.swift` and
// `Tinycast/Features/WindowManagement/Model/WindowCycle.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! The window command catalog: id, name, symbol, kind, group, whether a repeat press cycles, and
//! whether the command resizes. `CommandId::ALL` is in group order.

use serde::{Deserialize, Serialize};

macro_rules! command_ids {
    ($($variant:ident = $raw:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum CommandId {
            $(#[serde(rename = $raw)] $variant,)*
        }

        impl CommandId {
            pub const ALL: &'static [CommandId] = &[$(CommandId::$variant,)*];

            /// The stable id used in entry ids, hotkey keys and the settings file.
            pub fn raw(self) -> &'static str {
                match self { $(CommandId::$variant => $raw,)* }
            }

            pub fn from_raw(raw: &str) -> Option<CommandId> {
                match raw { $($raw => Some(CommandId::$variant),)* _ => None }
            }
        }
    };
}

command_ids! {
    LeftHalf = "left-half",
    RightHalf = "right-half",
    TopHalf = "top-half",
    BottomHalf = "bottom-half",
    TopLeftQuarter = "top-left-quarter",
    TopRightQuarter = "top-right-quarter",
    BottomLeftQuarter = "bottom-left-quarter",
    BottomRightQuarter = "bottom-right-quarter",
    FirstThreeFourths = "first-three-fourths",
    LastThreeFourths = "last-three-fourths",
    FirstThird = "first-third",
    CenterThird = "center-third",
    LastThird = "last-third",
    FirstTwoThirds = "first-two-thirds",
    LastTwoThirds = "last-two-thirds",
    Maximize = "maximize",
    AlmostMaximize = "almost-maximize",
    ReasonableSize = "reasonable-size",
    MaximizeHeight = "maximize-height",
    MaximizeWidth = "maximize-width",
    Center = "center",
    CenterHalf = "center-half",
    CenterTwoThirds = "center-two-thirds",
    MakeLarger = "make-larger",
    MakeSmaller = "make-smaller",
    Restore = "restore",
    MoveLeft = "move-left",
    MoveRight = "move-right",
    MoveUp = "move-up",
    MoveDown = "move-down",
    MoveToLeftEdge = "move-to-left-edge",
    MoveToRightEdge = "move-to-right-edge",
    MoveToTopEdge = "move-to-top-edge",
    MoveToBottomEdge = "move-to-bottom-edge",
    NextDisplay = "next-display",
    PreviousDisplay = "previous-display",
    ToggleFullscreen = "toggle-fullscreen",
    PreviousSpace = "previous-space",
    NextSpace = "next-space",
}

/// What the mover has to do, so its dispatch stays exhaustive over the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Geometry,
    /// Geometry too, but sourced from the recorded pre-action frame rather than computed.
    Restore,
    /// No geometry at all: the compositor's own fullscreen toggle.
    Fullscreen,
    /// No window at all: moves between workspaces (Tinycast's Spaces).
    Space,
}

/// The launcher section a command belongs to, and the order Settings lists them in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Halves,
    Quarters,
    Fourths,
    Thirds,
    Sizing,
    Moving,
    Fullscreen,
    Spaces,
}

impl Group {
    pub const ALL: &'static [Group] = &[
        Group::Halves,
        Group::Quarters,
        Group::Fourths,
        Group::Thirds,
        Group::Sizing,
        Group::Moving,
        Group::Fullscreen,
        Group::Spaces,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Halves => "Halves",
            Group::Quarters => "Quarters",
            Group::Fourths => "Fourths",
            Group::Thirds => "Thirds",
            Group::Sizing => "Sizing",
            Group::Moving => "Moving",
            Group::Fullscreen => "Fullscreen",
            Group::Spaces => "Workspaces",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowCommand {
    pub id: CommandId,
    pub name: &'static str,
    /// Tinycast's SF Symbol name, kept as the stable icon key the UI maps to its own icon set.
    pub symbol: &'static str,
    pub kind: Kind,
    pub group: Group,
    pub cycles_on_repeat: bool,
    /// False for the nudges and edge moves, so the mover never writes a size for them.
    pub resizes: bool,
}

pub const ENTRY_ID_PREFIX: &str = "window-command:";

impl WindowCommand {
    pub fn entry_id(&self) -> String { format!("{ENTRY_ID_PREFIX}{}", self.id.raw()) }
}

impl CommandId {
    pub fn command(self) -> WindowCommand {
        WindowCommand {
            id: self,
            name: name(self),
            symbol: symbol(self),
            kind: kind(self),
            group: group(self),
            cycles_on_repeat: CYCLES_ON_REPEAT.contains(&self),
            resizes: !MOVES_ONLY.contains(&self),
        }
    }
}

pub const CYCLES_ON_REPEAT: &[CommandId] =
    &[CommandId::LeftHalf, CommandId::RightHalf, CommandId::TopHalf, CommandId::BottomHalf, CommandId::CenterHalf];

pub const MOVES_ONLY: &[CommandId] = &[
    CommandId::MoveLeft,
    CommandId::MoveRight,
    CommandId::MoveUp,
    CommandId::MoveDown,
    CommandId::MoveToLeftEdge,
    CommandId::MoveToRightEdge,
    CommandId::MoveToTopEdge,
    CommandId::MoveToBottomEdge,
];

/// Tinycast's `WindowCommandCatalog`.
pub mod catalog {
    use super::*;

    pub fn all() -> Vec<WindowCommand> { CommandId::ALL.iter().map(|id| id.command()).collect() }

    pub fn command(id: CommandId) -> WindowCommand { id.command() }

    pub fn command_for_entry_id(entry_id: &str) -> Option<WindowCommand> {
        entry_id.strip_prefix(ENTRY_ID_PREFIX).and_then(CommandId::from_raw).map(CommandId::command)
    }

    /// Catalog order grouped for Settings; `CommandId::ALL` is in group order, so this partitions.
    pub fn grouped() -> Vec<(Group, Vec<WindowCommand>)> {
        Group::ALL
            .iter()
            .filter_map(|&g| {
                let commands: Vec<_> = all().into_iter().filter(|c| c.group == g).collect();
                (!commands.is_empty()).then_some((g, commands))
            })
            .collect()
    }
}

fn name(id: CommandId) -> &'static str {
    use CommandId::*;
    match id {
        LeftHalf => "Left Half",
        RightHalf => "Right Half",
        TopHalf => "Top Half",
        BottomHalf => "Bottom Half",
        TopLeftQuarter => "Top Left Quarter",
        TopRightQuarter => "Top Right Quarter",
        BottomLeftQuarter => "Bottom Left Quarter",
        BottomRightQuarter => "Bottom Right Quarter",
        FirstThreeFourths => "First Three Fourths",
        LastThreeFourths => "Last Three Fourths",
        FirstThird => "First Third",
        CenterThird => "Center Third",
        LastThird => "Last Third",
        FirstTwoThirds => "First Two Thirds",
        LastTwoThirds => "Last Two Thirds",
        Maximize => "Maximize",
        AlmostMaximize => "Almost Maximize",
        ReasonableSize => "Reasonable Size",
        MaximizeHeight => "Maximize Height",
        MaximizeWidth => "Maximize Width",
        Center => "Center",
        CenterHalf => "Center Half",
        CenterTwoThirds => "Center Two Thirds",
        MakeLarger => "Make Larger",
        MakeSmaller => "Make Smaller",
        Restore => "Restore Window",
        MoveLeft => "Move Left",
        MoveRight => "Move Right",
        MoveUp => "Move Up",
        MoveDown => "Move Down",
        MoveToLeftEdge => "Move to Left Edge",
        MoveToRightEdge => "Move to Right Edge",
        MoveToTopEdge => "Move to Top Edge",
        MoveToBottomEdge => "Move to Bottom Edge",
        NextDisplay => "Move to Next Display",
        PreviousDisplay => "Move to Previous Display",
        ToggleFullscreen => "Toggle Fullscreen",
        // Hyprland calls them workspaces; the command is Tinycast's Space switch.
        PreviousSpace => "Switch to Previous Workspace",
        NextSpace => "Switch to Next Workspace",
    }
}

fn symbol(id: CommandId) -> &'static str {
    use CommandId::*;
    match id {
        LeftHalf => "rectangle.lefthalf.filled",
        RightHalf => "rectangle.righthalf.filled",
        TopHalf => "rectangle.tophalf.filled",
        BottomHalf => "rectangle.bottomhalf.filled",
        TopLeftQuarter => "rectangle.inset.topleading.filled",
        TopRightQuarter => "rectangle.inset.toptrailing.filled",
        BottomLeftQuarter => "rectangle.inset.bottomleading.filled",
        BottomRightQuarter => "rectangle.inset.bottomtrailing.filled",
        FirstThreeFourths => "rectangle.lefthalf.inset.filled",
        LastThreeFourths => "rectangle.righthalf.inset.filled",
        FirstThird | FirstTwoThirds => "rectangle.leadingthird.inset.filled",
        CenterThird => "rectangle.center.inset.filled",
        LastThird | LastTwoThirds => "rectangle.trailingthird.inset.filled",
        Maximize => "arrow.up.left.and.arrow.down.right",
        AlmostMaximize => "rectangle.inset.filled",
        ReasonableSize => "macwindow",
        MaximizeHeight => "arrow.up.and.down",
        MaximizeWidth => "arrow.left.and.right",
        Center => "rectangle.center.inset.filled",
        CenterHalf => "rectangle.split.3x1",
        CenterTwoThirds => "rectangle.split.3x1.fill",
        MakeLarger => "plus.magnifyingglass",
        MakeSmaller => "minus.magnifyingglass",
        Restore => "arrow.uturn.backward",
        MoveLeft => "arrow.left",
        MoveRight => "arrow.right",
        MoveUp => "arrow.up",
        MoveDown => "arrow.down",
        MoveToLeftEdge => "arrow.left.to.line",
        MoveToRightEdge => "arrow.right.to.line",
        MoveToTopEdge => "arrow.up.to.line",
        MoveToBottomEdge => "arrow.down.to.line",
        NextDisplay | PreviousDisplay => "rectangle.on.rectangle.angled",
        ToggleFullscreen => "arrow.up.left.and.arrow.down.right.square",
        PreviousSpace => "chevron.backward.2",
        NextSpace => "chevron.forward.2",
    }
}

fn kind(id: CommandId) -> Kind {
    match id {
        CommandId::Restore => Kind::Restore,
        CommandId::ToggleFullscreen => Kind::Fullscreen,
        CommandId::PreviousSpace | CommandId::NextSpace => Kind::Space,
        _ => Kind::Geometry,
    }
}

fn group(id: CommandId) -> Group {
    use CommandId::*;
    match id {
        LeftHalf | RightHalf | TopHalf | BottomHalf => Group::Halves,
        TopLeftQuarter | TopRightQuarter | BottomLeftQuarter | BottomRightQuarter => Group::Quarters,
        FirstThreeFourths | LastThreeFourths => Group::Fourths,
        FirstThird | CenterThird | LastThird | FirstTwoThirds | LastTwoThirds => Group::Thirds,
        Maximize | AlmostMaximize | ReasonableSize | MaximizeHeight | MaximizeWidth | Center | CenterHalf
        | CenterTwoThirds | MakeLarger | MakeSmaller | Restore => Group::Sizing,
        MoveLeft | MoveRight | MoveUp | MoveDown | MoveToLeftEdge | MoveToRightEdge | MoveToTopEdge
        | MoveToBottomEdge | NextDisplay | PreviousDisplay => Group::Moving,
        ToggleFullscreen => Group::Fullscreen,
        PreviousSpace | NextSpace => Group::Spaces,
    }
}

/// What a repeat press of a half does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowCycle {
    #[default]
    Off,
    Sizes,
    /// Walk the half one slot along the strip of half-slots every display contributes.
    Displays,
}

impl WindowCycle {
    pub const ALL: &'static [WindowCycle] = &[WindowCycle::Off, WindowCycle::Sizes, WindowCycle::Displays];

    pub fn raw(self) -> &'static str {
        match self {
            WindowCycle::Off => "off",
            WindowCycle::Sizes => "sizes",
            WindowCycle::Displays => "displays",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            WindowCycle::Off => "None",
            WindowCycle::Sizes => "Cycle ½, ⅓ and ⅔",
            WindowCycle::Displays => "Cycle displays",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            WindowCycle::Off => "Repeating a half keeps the same frame.",
            WindowCycle::Sizes => "Repeating a half steps through ⅓ and ⅔.",
            WindowCycle::Displays => "Repeating a half moves it across your displays.",
        }
    }
}
