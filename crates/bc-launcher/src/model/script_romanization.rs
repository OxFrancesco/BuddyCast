// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/ScriptRomanization.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// ICU's `StringTransform`s are replaced. Han reads through the Unihan Mandarin readings that
// `deunicode` ships, kana through a Hepburn table, Hangul through a jamo table, and the other
// scripts through `deunicode`. The Cyrillic BGN table is Tinycast's own.

//! What a name in another script gets typed as, routed per script.

use super::search_relevance::{fold, normalized};

/// The scripts worth their own rule; everything else the generic table handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Han,
    Japanese,
    Hangul,
    Cyrillic,
    Other,
}

/// Words one space apart, folded; `None` when the name is Latin already.
pub fn latin(name: &str) -> Option<String> {
    let script = script_of(name)?;
    let reading = match script {
        Script::Han => han_reading(name),
        // Only the kana romanize: a Mandarin reading of the kanji would be a wrong word.
        Script::Japanese => {
            let kana: String = name.chars().filter(|c| !in_ranges(HAN, *c)).collect();
            generic_reading(&kana)
        }
        Script::Hangul | Script::Other => generic_reading(name),
        Script::Cyrillic => cyrillic_reading(name),
    };
    let reading = fold(&reading);
    let spaced = reading.split_whitespace().collect::<Vec<_>>().join(" ");
    let folded = normalized(&spaced);
    (!folded.is_empty() && folded != normalized(name)).then_some(folded)
}

/// The first script with a rule of its own, kana before Han so a Japanese title routes right.
pub fn script_of(name: &str) -> Option<Script> {
    let (mut han, mut hangul, mut cyrillic, mut other) = (false, false, false, false);
    for c in name.chars() {
        if in_ranges(KANA, c) {
            return Some(Script::Japanese);
        }
        if in_ranges(HAN, c) {
            han = true;
        } else if in_ranges(HANGUL, c) {
            hangul = true;
        } else if in_ranges(CYRILLIC, c) {
            cyrillic = true;
        } else if c as u32 > 0x24F && c.is_alphabetic() {
            other = true;
        }
    }
    if han {
        Some(Script::Han)
    } else if hangul {
        Some(Script::Hangul)
    } else if cyrillic {
        Some(Script::Cyrillic)
    } else if other {
        Some(Script::Other)
    } else {
        None
    }
}

/// Each ideograph becomes its own syllable, so `wx` reaches `微信` through word starts.
fn han_reading(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if in_ranges(HAN, c) {
            out.push(' ');
            out.push_str(han_syllable(c).unwrap_or(""));
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// The Unihan `kMandarin` reading, toneless. A few readings in `deunicode`'s older table are a
/// rarer reading than the one ICU's Mandarin transform picks; those are corrected here.
fn han_syllable(c: char) -> Option<&'static str> {
    match c {
        '乐' => Some("le"),
        '行' => Some("xing"),
        '长' => Some("chang"),
        '重' => Some("zhong"),
        _ => deunicode::deunicode_char(c).map(str::trim),
    }
}

/// Kana and Hangul through their tables, other letters past Latin Extended through `deunicode`,
/// and everything else (digits, punctuation, emoji) left as written.
fn generic_reading(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_ranges(KANA, c) {
            let start = i;
            while i < chars.len() && in_ranges(KANA, chars[i]) {
                i += 1;
            }
            out.push_str(&kana_reading(&chars[start..i]));
            continue;
        }
        if let Some(syllable) = hangul_syllable(c) {
            out.push_str(&syllable);
        } else if c as u32 > 0x24F && c.is_alphabetic() {
            out.push_str(deunicode::deunicode_char(c).unwrap_or(""));
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// Hepburn, with the long-vowel mark dropped the way a folded macron is.
fn kana_reading(kana: &[char]) -> String {
    let mut out = String::new();
    let mut geminate = false;
    for &raw in kana {
        // Katakana shares hiragana's layout 0x60 higher.
        let c = match raw as u32 {
            0x30A1..=0x30F6 => char::from_u32(raw as u32 - 0x60).unwrap_or(raw),
            _ => raw,
        };
        match c {
            'っ' => {
                geminate = true;
                continue;
            }
            'ー' => continue,
            '・' | '゠' => {
                out.push(' ');
                continue;
            }
            'ゃ' | 'ゅ' | 'ょ' => {
                let vowel = match c {
                    'ゃ' => "a",
                    'ゅ' => "u",
                    _ => "o",
                };
                if out.ends_with("shi") || out.ends_with("chi") {
                    out.pop();
                    out.push_str(vowel);
                } else if out.ends_with("ji") {
                    out.pop();
                    out.push_str(vowel);
                } else if out.ends_with('i') && out.len() >= 2 {
                    out.pop();
                    out.push('y');
                    out.push_str(vowel);
                } else {
                    out.push('y');
                    out.push_str(vowel);
                }
                continue;
            }
            'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' => {
                let vowel = match c {
                    'ぁ' => 'a',
                    'ぃ' => 'i',
                    'ぅ' => 'u',
                    'ぇ' => 'e',
                    _ => 'o',
                };
                let mut tail = out.chars().rev();
                let (last, before) = (tail.next(), tail.next());
                let is_vowel = |c: char| "aiueo".contains(c);
                if last.is_some_and(is_vowel) {
                    out.pop();
                    // A bare `u` carries the glide: ウィ is `wi`, where フィ is `fi`.
                    if last == Some('u') && before.is_none_or(|b| is_vowel(b) || b == ' ') {
                        out.push('w');
                    }
                }
                out.push(vowel);
                continue;
            }
            _ => {}
        }
        let Some(romaji) = kana_romaji(c) else {
            out.push(raw);
            continue;
        };
        if geminate {
            geminate = false;
            if romaji.starts_with("ch") {
                out.push('t');
            } else if let Some(first) = romaji.chars().next().filter(|f| !"aiueon".contains(*f)) {
                out.push(first);
            }
        }
        out.push_str(romaji);
    }
    out
}

fn kana_romaji(c: char) -> Option<&'static str> {
    Some(match c {
        'あ' => "a", 'い' => "i", 'う' => "u", 'え' => "e", 'お' => "o",
        'か' => "ka", 'が' => "ga", 'き' => "ki", 'ぎ' => "gi", 'く' => "ku", 'ぐ' => "gu",
        'け' => "ke", 'げ' => "ge", 'こ' => "ko", 'ご' => "go",
        'さ' => "sa", 'ざ' => "za", 'し' => "shi", 'じ' => "ji", 'す' => "su", 'ず' => "zu",
        'せ' => "se", 'ぜ' => "ze", 'そ' => "so", 'ぞ' => "zo",
        'た' => "ta", 'だ' => "da", 'ち' => "chi", 'ぢ' => "ji", 'つ' => "tsu", 'づ' => "zu",
        'て' => "te", 'で' => "de", 'と' => "to", 'ど' => "do",
        'な' => "na", 'に' => "ni", 'ぬ' => "nu", 'ね' => "ne", 'の' => "no",
        'は' => "ha", 'ば' => "ba", 'ぱ' => "pa", 'ひ' => "hi", 'び' => "bi", 'ぴ' => "pi",
        'ふ' => "fu", 'ぶ' => "bu", 'ぷ' => "pu", 'へ' => "he", 'べ' => "be", 'ぺ' => "pe",
        'ほ' => "ho", 'ぼ' => "bo", 'ぽ' => "po",
        'ま' => "ma", 'み' => "mi", 'む' => "mu", 'め' => "me", 'も' => "mo",
        'や' => "ya", 'ゆ' => "yu", 'よ' => "yo",
        'ら' => "ra", 'り' => "ri", 'る' => "ru", 'れ' => "re", 'ろ' => "ro",
        'ゎ' | 'わ' => "wa", 'ゐ' => "wi", 'ゑ' => "we", 'を' => "wo", 'ん' => "n",
        'ゔ' => "vu", 'ゕ' => "ka", 'ゖ' => "ke",
        'ヷ' => "va", 'ヸ' => "vi", 'ヹ' => "ve", 'ヺ' => "vo",
        _ => return None,
    })
}

/// A precomposed syllable spelled jamo by jamo.
fn hangul_syllable(c: char) -> Option<String> {
    const INITIAL: [&str; 19] =
        ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
    const MEDIAL: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we",
        "wi", "yu", "eu", "ui", "i",
    ];
    const FINAL: [&str; 28] = [
        "", "g", "kk", "gs", "n", "nj", "nh", "d", "l", "lg", "lm", "lb", "ls", "lt", "lp", "lh", "m",
        "b", "bs", "s", "ss", "ng", "j", "ch", "k", "t", "p", "h",
    ];
    let s = (c as u32).checked_sub(0xAC00).filter(|s| *s < 11_172)? as usize;
    Some(format!("{}{}{}", INITIAL[s / 588], MEDIAL[(s % 588) / 28], FINAL[s % 28]))
}

/// ICU's Cyrillic is scientific (`Яндекс` becomes `Ândeks`), never the `yandex` users type.
fn cyrillic_reading(name: &str) -> String {
    let mut result = String::new();
    for c in name.to_lowercase().chars() {
        if let Some(latin) = cyrillic_latin(c) {
            result.push_str(latin);
        } else if c.is_alphabetic() || c.is_numeric() {
            result.push(c);
        } else {
            result.push(' ');
        }
    }
    result
}

fn cyrillic_latin(c: char) -> Option<&'static str> {
    Some(match c {
        'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'ґ' => "g", 'д' => "d", 'е' => "e",
        'ё' => "yo", 'є' => "ye", 'ж' => "zh", 'з' => "z", 'и' => "i", 'і' => "i", 'ї' => "yi",
        'й' => "y", 'к' => "k", 'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p",
        'р' => "r", 'с' => "s", 'т' => "t", 'у' => "u", 'ў' => "u", 'ф' => "f", 'х' => "kh",
        'ц' => "ts", 'ч' => "ch", 'ш' => "sh", 'щ' => "shch", 'ъ' => "", 'ы' => "y", 'ь' => "",
        'э' => "e", 'ю' => "yu", 'я' => "ya",
        _ => return None,
    })
}

fn in_ranges(ranges: &[(u32, u32)], c: char) -> bool {
    let v = c as u32;
    ranges.iter().any(|(lo, hi)| (*lo..=*hi).contains(&v))
}

const HAN: &[(u32, u32)] = &[(0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xF900, 0xFAFF)];
const KANA: &[(u32, u32)] = &[(0x3040, 0x309F), (0x30A0, 0x30FF), (0x31F0, 0x31FF)];
const HANGUL: &[(u32, u32)] = &[(0x1100, 0x11FF), (0x3130, 0x318F), (0xA960, 0xA97F), (0xAC00, 0xD7AF)];
const CYRILLIC: &[(u32, u32)] = &[(0x0400, 0x052F)];

#[cfg(test)]
mod tests {
    use super::super::launcher_match::{SearchSensitivity, SearchText};
    use super::*;

    fn latin_text(raw: &str) -> String {
        SearchText::new(raw, true).string()
    }

    // FuzzTests `transliteration`.
    #[test]
    fn transliteration() {
        use crate::model::launcher_match::{Outcome, match_text};
        let passes = |q: &str, t: &str| {
            match_text(&SearchText::new(q, true), &SearchText::new(t, true))
                .is_some_and(|o| SearchSensitivity::High.accepts(&o, SearchText::new(q, true).units.len()))
        };
        assert_eq!(latin_text("微信"), "wei xin", "Han reads as spaced pinyin");
        assert!(passes("wx", "微信"), "…so its initials hit word starts");
        assert!(passes("weixin", "微信"), "…and the joined reading hits too");
        assert_eq!(
            match_text(&SearchText::new("微信", true), &SearchText::new("微信", true)),
            Some(Outcome::Exact),
            "…and the name typed in Chinese is exact"
        );
        assert_eq!(latin_text("网易云音乐"), "wang yi yun yin le", "a longer reading keeps its syllables");
        assert_eq!(latin_text("Safari浏览器"), "safari liu lan qi", "mixed script keeps the Latin word");
        assert_eq!(latin_text("Телеграм"), "telegram", "Cyrillic reads the way users type it");
        assert_eq!(latin_text("メモ帳"), "memo", "the kana romanize, the kanji drop");
        assert_eq!(latin_text("Café Noir"), "cafe noir", "an accent folds away");
        assert_eq!(latin_text("ｃａｆｅ"), "cafe", "full-width input folds");
        assert_eq!(latin_text("Visual Studio Code"), "visual studio code", "Latin text is left as folded");
        assert_eq!(latin_text("\u{200E}Safari"), "safari", "invisible format scalars never reach the scorer");
    }

    // The table rows of docs/features/launcher.md, "Non-Latin names".
    #[test]
    fn script_routing() {
        assert_eq!(script_of("Adobe — Creative Cloud"), None);
        assert_eq!(script_of("メモ帳"), Some(Script::Japanese));
        assert_eq!(script_of("微信"), Some(Script::Han));
        assert_eq!(latin("Ελληνικά").as_deref(), Some("ellenika"));
        assert_eq!(latin("Яндекс").as_deref(), Some("yandeks"));
        assert_eq!(latin("キャッシュ").as_deref(), Some("kyasshu"));
        assert_eq!(latin("한국").as_deref(), Some("hangug"));
    }
}
