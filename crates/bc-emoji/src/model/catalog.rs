// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Emoji/Model/EmojiCatalog.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// `Bundle.preferredLocalizations` is replaced by BCP 47 / POSIX locale matching, and titles are
// the English strings until BuddyCast has a localization layer.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Grid sections in display order; codes are the compact ones the dataset uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EmojiCategory {
    SmileysAndPeople,
    AnimalsAndNature,
    FoodAndDrink,
    Activity,
    TravelAndPlaces,
    Objects,
    Symbols,
    Flags,
    Arrows,
    Currency,
    Math,
    ShapesAndPunctuation,
    Cjk,
    KeysAndTechnical,
}

impl EmojiCategory {
    pub const ALL: [Self; 14] = [
        Self::SmileysAndPeople,
        Self::AnimalsAndNature,
        Self::FoodAndDrink,
        Self::Activity,
        Self::TravelAndPlaces,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
        Self::Arrows,
        Self::Currency,
        Self::Math,
        Self::ShapesAndPunctuation,
        Self::Cjk,
        Self::KeysAndTechnical,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::SmileysAndPeople => "sp",
            Self::AnimalsAndNature => "an",
            Self::FoodAndDrink => "fd",
            Self::Activity => "ac",
            Self::TravelAndPlaces => "tp",
            Self::Objects => "ob",
            Self::Symbols => "sy",
            Self::Flags => "fl",
            Self::Arrows => "xa",
            Self::Currency => "xc",
            Self::Math => "xm",
            Self::ShapesAndPunctuation => "xs",
            Self::Cjk => "xj",
            Self::KeysAndTechnical => "xk",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.code() == code)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::SmileysAndPeople => "Smileys & People",
            Self::AnimalsAndNature => "Animals & Nature",
            Self::FoodAndDrink => "Food & Drink",
            Self::Activity => "Activity",
            Self::TravelAndPlaces => "Travel & Places",
            Self::Objects => "Objects",
            Self::Symbols => "Symbols",
            Self::Flags => "Flags",
            Self::Arrows => "Arrows",
            Self::Currency => "Currency",
            Self::Math => "Math",
            Self::ShapesAndPunctuation => "Shapes & Punctuation",
            Self::Cjk => "CJK Symbols",
            Self::KeysAndTechnical => "Keys & Technical",
        }
    }

    /// Tinycast's SF Symbol for the category menu; the UI maps it onto its own icon set.
    pub fn system_image(self) -> &'static str {
        match self {
            Self::SmileysAndPeople => "face.smiling",
            Self::AnimalsAndNature => "pawprint",
            Self::FoodAndDrink => "pizza.slice",
            Self::Activity => "gamecontroller",
            Self::TravelAndPlaces => "paperplane",
            Self::Objects => "lightbulb",
            Self::Symbols => "number.sign",
            Self::Flags => "flag",
            Self::Arrows => "arrow.up.right",
            Self::Currency => "dollarsign",
            Self::Math => "squareroot",
            Self::ShapesAndPunctuation => "triangle",
            Self::Cjk => "globe",
            Self::KeysAndTechnical => "command",
        }
    }

    /// Names the selected character in Actions; Unicode's latter categories are symbol collections.
    pub fn item_title(self) -> &'static str {
        match self {
            Self::Symbols
            | Self::Arrows
            | Self::Currency
            | Self::Math
            | Self::ShapesAndPunctuation
            | Self::Cjk
            | Self::KeysAndTechnical => "Symbol",
            _ => "Emoji",
        }
    }
}

/// Which section the picker shows; `All` keeps the catalog's complete ordered overview.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmojiCategoryFilter {
    All,
    Pinned,
    FrequentlyUsed,
    Category(EmojiCategory),
}

impl EmojiCategoryFilter {
    /// All, Pinned and Frequently Used, then every catalog category.
    pub fn all_cases() -> Vec<Self> {
        [Self::All, Self::Pinned, Self::FrequentlyUsed]
            .into_iter()
            .chain(EmojiCategory::ALL.into_iter().map(Self::Category))
            .collect()
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::All => "All Categories",
            Self::Pinned => "Pinned",
            Self::FrequentlyUsed => "Frequently Used",
            Self::Category(category) => category.title(),
        }
    }

    pub fn system_image(self) -> &'static str {
        match self {
            Self::All => "square.grid.3x3.square",
            Self::Pinned => "pin",
            Self::FrequentlyUsed => "clock",
            Self::Category(category) => category.system_image(),
        }
    }
}

/// Ctrl+0 / Ctrl++ / Ctrl+-: zooming in shows fewer, larger cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiGridZoom {
    ActualSize,
    ZoomIn,
    ZoomOut,
}

/// User-selectable grid density. Zoom changes this for the current picker session only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct EmojiGridColumns(u8);

impl EmojiGridColumns {
    pub const SIX: Self = Self(6);
    pub const SEVEN: Self = Self(7);
    pub const EIGHT: Self = Self(8);
    pub const NINE: Self = Self(9);
    pub const TEN: Self = Self(10);
    pub const ALL: [Self; 5] = [Self::SIX, Self::SEVEN, Self::EIGHT, Self::NINE, Self::TEN];
    pub const DEFAULT: Self = Self::EIGHT;

    pub fn new(columns: u8) -> Option<Self> { (6..=10).contains(&columns).then_some(Self(columns)) }

    pub fn count(self) -> usize { self.0 as usize }

    /// `None` when the zoom would change nothing: already at the default, or at six or ten columns.
    pub fn applying(self, zoom: EmojiGridZoom, default: Self) -> Option<Self> {
        let next = match zoom {
            EmojiGridZoom::ActualSize => Some(default),
            EmojiGridZoom::ZoomIn => Self::new(self.0 - 1),
            EmojiGridZoom::ZoomOut => Self::new(self.0 + 1),
        };
        next.filter(|&n| n != self)
    }
}

impl Default for EmojiGridColumns {
    fn default() -> Self { Self::DEFAULT }
}

impl TryFrom<u8> for EmojiGridColumns {
    type Error = String;
    fn try_from(value: u8) -> Result<Self, String> {
        Self::new(value).ok_or_else(|| format!("emoji grid columns must be 6 through 10, got {value}"))
    }
}

impl From<EmojiGridColumns> for u8 {
    fn from(value: EmojiGridColumns) -> u8 { value.0 }
}

/// Fitzpatrick skin tone preference; `modifier` is the scalar appended to tone-capable emoji.
/// Serialized as Tinycast's raw values (`none`, `light`, `mediumLight`, ...).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EmojiSkinTone {
    #[default]
    None,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl EmojiSkinTone {
    pub const ALL: [Self; 6] =
        [Self::None, Self::Light, Self::MediumLight, Self::Medium, Self::MediumDark, Self::Dark];

    pub fn modifier(self) -> Option<char> {
        match self {
            Self::None => None,
            Self::Light => Some('\u{1F3FB}'),
            Self::MediumLight => Some('\u{1F3FC}'),
            Self::Medium => Some('\u{1F3FD}'),
            Self::MediumDark => Some('\u{1F3FE}'),
            Self::Dark => Some('\u{1F3FF}'),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::None => "Default",
            Self::Light => "Light",
            Self::MediumLight => "Medium Light",
            Self::Medium => "Medium",
            Self::MediumDark => "Medium Dark",
            Self::Dark => "Dark",
        }
    }

    pub fn sample(self) -> String { apply_tone(self, "👋") }
}

/// One emoji or symbol; `glyph` is the base (untoned) form and doubles as the ID.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EmojiEntry {
    pub glyph: String,
    pub name: String,
    pub category: EmojiCategory,
    pub supports_skin_tone: bool,
    /// Comma-joined search terms; empty for most symbols.
    pub keywords: String,
}

impl EmojiEntry {
    pub fn id(&self) -> &str { &self.glyph }

    /// Foundation's `capitalized`: each word's first letter upper-cased, the rest lower-cased.
    pub fn display_name(&self) -> String {
        let mut out = String::with_capacity(self.name.len());
        let mut previous: Option<char> = None;
        for c in self.name.chars() {
            let starts_word = previous.is_none_or(|p| !p.is_alphabetic() && p != '\'' && p != '’');
            if starts_word {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            previous = Some(c);
        }
        out
    }

    pub fn display(&self, tone: EmojiSkinTone) -> String {
        if !self.supports_skin_tone || tone == EmojiSkinTone::None {
            return self.glyph.clone();
        }
        apply_tone(tone, &self.glyph)
    }
}

/// Base scalar + tone modifier; VS16 is stripped, the modifier already forcing emoji (UTS #51).
pub fn apply_tone(tone: EmojiSkinTone, glyph: &str) -> String {
    let Some(modifier) = tone.modifier() else { return glyph.to_string() };
    let mut out: String = glyph.chars().filter(|&c| c != '\u{FE0F}').collect();
    out.push(modifier);
    out
}

/// Parse `glyph|name|category|tone|keywords` records, dropping malformed lines. Each pack is
/// `glyph|terms` lines whose terms join after the English keywords, in pack order.
pub fn parse(raw: &str, localized: &[&str]) -> Vec<EmojiEntry> {
    let localized_terms = terms(localized);
    let mut result = Vec::with_capacity(2200);
    for line in raw.split('\n').filter(|l| !l.is_empty()) {
        let fields: Vec<&str> = line.splitn(5, '|').collect();
        let [glyph, name, category, tone, keywords] = fields[..] else { continue };
        let Some(category) = EmojiCategory::from_code(category) else { continue };
        let mut keywords = keywords.to_string();
        for pack in localized_terms.get(glyph).into_iter().flatten() {
            if !keywords.is_empty() {
                keywords.push(',');
            }
            keywords.push_str(pack);
        }
        result.push(EmojiEntry {
            glyph: glyph.to_string(),
            name: name.to_string(),
            category,
            supports_skin_tone: tone == "1",
            keywords,
        });
    }
    result
}

fn terms<'a>(packs: &[&'a str]) -> HashMap<&'a str, Vec<&'a str>> {
    let mut result: HashMap<&str, Vec<&str>> = HashMap::new();
    for pack in packs {
        for line in pack.split('\n') {
            let Some((glyph, terms)) = line.split_once('|') else { continue };
            if glyph.is_empty() || terms.is_empty() {
                continue;
            }
            result.entry(glyph).or_default().push(terms);
        }
    }
    result
}

/// A pack per language the user reads; "en" is the catalog and the matcher's answer to no match.
/// `preferred` takes BCP 47 tags (`fr-CA`, `zh-Hans-CN`) or POSIX locales (`fr_CA.UTF-8`).
pub fn keyword_languages<S: AsRef<str>>(available: &[&str], preferred: &[S]) -> Vec<String> {
    let mut candidates = vec!["en"];
    candidates.extend_from_slice(available);
    let mut result: Vec<String> = Vec::new();
    for language in preferred {
        let Some(found) = preferred_localization(&candidates, language.as_ref()) else { continue };
        if found != "en" && !result.iter().any(|r| r == found) {
            result.push(found.to_string());
        }
    }
    result
}

/// The candidate one language preference reads, most specific first.
fn preferred_localization<'a>(candidates: &[&'a str], tag: &str) -> Option<&'a str> {
    let tag = tag.split(['.', '@']).next().unwrap_or("").replace('_', "-");
    let mut parts = tag.split('-').filter(|p| !p.is_empty());
    let language = parts.next()?.to_ascii_lowercase();
    if language == "c" || language == "posix" {
        return None;
    }
    let mut script: Option<String> = None;
    let mut region: Option<String> = None;
    for part in parts {
        if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) && script.is_none() {
            script = Some(part.to_ascii_lowercase());
        } else if (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
            || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
        {
            region.get_or_insert_with(|| part.to_ascii_lowercase());
        }
    }
    // Chinese reads its script, inferred from the region when the tag names none.
    if language == "zh" && script.is_none() {
        script = Some(match region.as_deref() {
            Some("tw" | "hk" | "mo") => "hant".to_string(),
            _ => "hans".to_string(),
        });
    }
    let mut wanted = Vec::new();
    if let (Some(s), Some(r)) = (&script, &region) {
        wanted.push(format!("{language}-{s}-{r}"));
    }
    if let Some(s) = &script {
        wanted.push(format!("{language}-{s}"));
    }
    if let Some(r) = &region {
        wanted.push(format!("{language}-{r}"));
    }
    wanted.push(language);
    wanted.iter().find_map(|w| candidates.iter().copied().find(|c| c.eq_ignore_ascii_case(w)))
}
