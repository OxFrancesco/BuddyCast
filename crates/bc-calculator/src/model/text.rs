// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcText.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use unicode_segmentation::UnicodeSegmentation;

use super::formatter::{blank_words, is_blank, parse_int};
use super::result::{CalcResult, Payload};

pub fn evaluate(query: &str) -> Option<CalcResult> {
    let open = query.find(is_quote)?;
    let close = query.rfind(is_quote)?;
    if open >= close {
        return None;
    }
    let open_end = open + query[open..].chars().next()?.len_utf8();
    let close_end = close + query[close..].chars().next()?.len_utf8();
    let text = &query[open_end..close];
    let before_lowered = query[..open].to_lowercase();
    let after_lowered = query[close_end..].to_lowercase();
    let before = blank_words(&before_lowered);
    let after = blank_words(&after_lowered);
    let mut words: Vec<String> = before.iter().map(|w| w.to_string()).collect();
    if words.last().is_some_and(|w| w == "of" || w == "in") {
        words.pop();
    }
    if words.is_empty() && after.first().is_some_and(|c| ["to", "in", "as"].contains(c)) {
        words = after[1..].iter().map(|w| w.to_string()).collect();
    } else if !after.is_empty() {
        return None;
    }
    match apply(&words, text)? {
        Answer::Count(count, badge) => {
            Some(CalcResult::badged(query, "Text", badge, Payload::number(count as f64)))
        }
        Answer::Text(output) => {
            if output.is_empty() {
                return None;
            }
            Some(CalcResult::badged(query, "Text", "Result", Payload::text(output)).chaining(false))
        }
    }
}

enum Answer {
    Count(usize, &'static str),
    Text(String),
}

fn is_quote(c: char) -> bool {
    c == '"' || c == '“' || c == '”'
}

const CHARACTER_WORDS: &[&str] = &["characters", "character", "chars", "char", "letters"];
const WORD_WORDS: &[&str] = &["words", "word"];

fn apply(words: &[String], text: &str) -> Option<Answer> {
    match words.join(" ").as_str() {
        "length" | "len" | "count" | "character count" | "characters" | "chars" | "letters" | "count characters" => {
            return Some(Answer::Count(text.graphemes(true).count(), "Characters"));
        }
        "word count" | "words" | "count words" => return Some(Answer::Count(blank_words(text).len(), "Words")),
        "uppercase" | "upper case" | "upper" | "caps" => return Some(Answer::Text(text.to_uppercase())),
        "lowercase" | "lower case" | "lower" => return Some(Answer::Text(text.to_lowercase())),
        "capitalize" | "capitalized" | "title case" => return Some(Answer::Text(capitalized(text))),
        "reverse" | "reversed" => return Some(Answer::Text(text.graphemes(true).rev().collect())),
        "trim" | "trimmed" => return Some(Answer::Text(text.trim().to_string())),
        _ => {}
    }
    if words.len() != 3 || !(words[0] == "first" || words[0] == "last") {
        return None;
    }
    let count = parse_int(&words[1])?;
    if count < 0 {
        return None;
    }
    let count = count as usize;
    let first = words[0] == "first";
    if CHARACTER_WORDS.contains(&words[2].as_str()) {
        let graphemes: Vec<&str> = text.graphemes(true).collect();
        let taken = if first {
            graphemes[..count.min(graphemes.len())].concat()
        } else {
            graphemes[graphemes.len().saturating_sub(count)..].concat()
        };
        return Some(Answer::Text(taken));
    }
    if !WORD_WORDS.contains(&words[2].as_str()) {
        return None;
    }
    let split = blank_words(text);
    let taken =
        if first { &split[..count.min(split.len())] } else { &split[split.len().saturating_sub(count)..] };
    Some(Answer::Text(taken.join(" ")))
}

/// Foundation's `capitalized`: each word's first letter uppercased and the rest lowercased.
pub fn capitalized(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut at_word_start = true;
    for c in text.chars() {
        if is_blank(c) || !(c.is_alphanumeric() || c == '\'' || c == '’') {
            at_word_start = true;
            output.push(c);
        } else if at_word_start {
            output.extend(c.to_uppercase());
            at_word_start = false;
        } else {
            output.extend(c.to_lowercase());
        }
    }
    output
}
