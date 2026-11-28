// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/Model/EmojiData.generated.swift` and
// `Tinycast/Resources/EmojiKeywords/` (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast,
// 2026-11-28: the dataset and keyword packs are plain files embedded at compile time.

//! The dataset and CLDR keyword packs, emitted by `scripts/gen-emoji.js` from Unicode's
//! `emoji-test.txt` and CLDR annotations. Never edit them by hand; regenerate instead.

/// Unicode emoji up to E17.0 plus curated symbols, one `glyph|name|category|tone|keywords` per line.
pub const RAW: &str = include_str!("../../data/emoji.txt");

/// Keyword packs by language, `glyph|terms` per line.
pub const KEYWORD_PACKS: [(&str, &str); 8] = [
    ("de", include_str!("../../data/keywords/de.txt")),
    ("es", include_str!("../../data/keywords/es.txt")),
    ("fr", include_str!("../../data/keywords/fr.txt")),
    ("ja", include_str!("../../data/keywords/ja.txt")),
    ("ko", include_str!("../../data/keywords/ko.txt")),
    ("pt", include_str!("../../data/keywords/pt.txt")),
    ("ru", include_str!("../../data/keywords/ru.txt")),
    ("zh-Hans", include_str!("../../data/keywords/zh-Hans.txt")),
];

/// The languages a keyword pack ships for.
pub fn available_languages() -> Vec<&'static str> { KEYWORD_PACKS.iter().map(|(l, _)| *l).collect() }

pub fn keyword_pack(language: &str) -> Option<&'static str> {
    KEYWORD_PACKS.iter().find(|(l, _)| *l == language).map(|(_, pack)| *pack)
}
