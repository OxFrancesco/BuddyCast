// SPDX-License-Identifier: AGPL-3.0-or-later
//! Glyphs. Tinycast draws SF Symbols, which Apple licenses for Apple platforms only, so BuddyCast
//! draws the nearest Lucide icon (ISC, `assets/icons/lucide/LICENSE`) for each one.

#![allow(dead_code)]

use rune::Icon;

macro_rules! lucide {
    ($($ident:ident = $name:literal;)*) => {
        $(pub static $ident: Icon = Icon::svg($name, include_str!(concat!("../../assets/icons/lucide/", $name, ".svg")));)*
    };
}

lucide! {
    SEARCH = "search";
    CHEVRON_LEFT = "chevron-left";
    SPARKLES = "sparkles";
    MESSAGES = "messages-square";
    SPELL_CHECK = "spell-check";
    PEN_LINE = "pen-line";
    LANGUAGES = "languages";
    TEXT = "text";
    CALCULATOR = "calculator";
    CLIPBOARD = "clipboard";
    CLIPBOARD_LIST = "clipboard-list";
    CLIPBOARD_PASTE = "clipboard-paste";
    SMILE = "smile";
    FILE_SEARCH = "file-search";
    PANEL_TOP = "panel-top";
    APP_WINDOW = "app-window";
    CAMERA = "camera";
    GLOBE = "globe";
    TERMINAL = "square-terminal";
    BOOK = "book-text";
    VIDEO = "video";
    CALENDAR = "calendar";
    CALENDAR_PLUS = "calendar-plus";
    CALENDAR_CLOCK = "calendar-clock";
    LINK = "link";
    LINK_PLUS = "link-2";
    NOTEBOOK = "notebook-text";
    NOTEBOOK_PEN = "notebook-pen";
    TEXT_SEARCH = "text-search";
    COPY_PLUS = "copy-plus";
    DOOR_OPEN = "door-open";
    LAYERS = "layers";
    UNDO = "undo-2";
    LAYOUT_GRID = "layout-grid";
    DOWNLOAD = "download";
    UPLOAD = "upload";
    BRACES = "braces";
    FILE_DOWN = "file-down";
    CIRCLE_ARROW_DOWN = "circle-arrow-down";
    SETTINGS = "settings";
    INFO = "info";
    HEART = "heart";
    POWER = "power";
    LOCK = "lock";
    MOON = "moon";
    LOG_OUT = "log-out";
    ROTATE_CCW = "rotate-ccw";
    VOLUME_UP = "volume-2";
    VOLUME_DOWN = "volume-1";
    VOLUME_MUTE = "volume-x";
    SUN = "sun";
    BLUETOOTH = "bluetooth";
    WIFI = "wifi";
    TRASH = "trash-2";
    SUN_MOON = "sun-moon";
    MONITOR = "monitor";
    EJECT = "eject";
    KEYBOARD = "keyboard";
}
