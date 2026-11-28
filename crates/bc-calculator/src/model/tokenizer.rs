// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcTokenizer.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use super::currency;
use super::math;
use super::types::{CalcNumberBase, CalcOperator, CalcToken, UnitCategory};
use super::units;
use super::{is_combining_mark, is_letter, is_number, is_scalar_whitespace};

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

fn text(chars: &[char]) -> String {
    chars.iter().collect()
}

/// None on any character that can't be calculator input — "not a calculation", not an error.
pub fn tokenize(input: &str) -> Option<Vec<CalcToken>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens: Vec<CalcToken> = Vec::with_capacity(chars.len() / 2 + 1);
    let mut i = 0;
    let mut depth: i64 = 0;
    let mut function_depth: Option<i64> = None;

    while i < chars.len() {
        let ch = chars[i];
        if is_scalar_whitespace(ch) {
            i += 1;
            continue;
        }

        // Radix literals need ≥1 digit after the prefix, else "0" is a plain number.
        if ch == '0' && i + 2 < chars.len() {
            if let Some(base) = literal_base(chars[i + 1]) {
                let start = i + 2;
                let mut end = start;
                while end < chars.len() && chars[end].is_ascii_hexdigit() {
                    end += 1;
                }
                if end > start {
                    if let Ok(value) = u64::from_str_radix(&text(&chars[start..end]), base.radix()) {
                        tokens.push(CalcToken::IntLiteral(value, base));
                        i = end;
                        continue;
                    }
                }
            }
        }

        if is_digit(ch) {
            if let Some((value, end)) = unit_fraction(&chars, i) {
                tokens.push(CalcToken::Number(value));
                i = end;
                continue;
            }
        }

        if is_digit(ch) || (ch == '.' && i + 1 < chars.len() && is_digit(chars[i + 1])) {
            let mut literal = String::new();
            let mut seen_dot = false;
            while i < chars.len() {
                let c = chars[i];
                if is_digit(c) {
                    literal.push(c);
                } else if c == ',' && function_depth.is_none() && i + 1 < chars.len() && is_digit(chars[i + 1]) {
                } else if c == '.' && !seen_dot {
                    seen_dot = true;
                    literal.push(c);
                } else {
                    break;
                }
                i += 1;
            }
            // Only while the exponent hugs the mantissa — a spaced `2 e` stays 2 × e.
            let mut is_shorthand = false;
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut digits = i + 1;
                if digits < chars.len() && (chars[digits] == '+' || chars[digits] == '-') {
                    digits += 1;
                }
                let mut end = digits;
                while end < chars.len() && is_digit(chars[end]) {
                    end += 1;
                }
                if end > digits {
                    literal.push_str(&text(&chars[i..end]));
                    i = end;
                    is_shorthand = true;
                }
            }
            // An overflowing literal ("1e400") isn't calculator input, so no card.
            let value: f64 = literal.parse().ok()?;
            if !value.is_finite() {
                return None;
            }
            // Attached `k` is ×1,000; whitespace keeps Kelvin, and `10kg` stays a unit.
            if i < chars.len() && (chars[i] == 'k' || chars[i] == 'K') && is_compact_suffix(&chars, i) {
                let scaled = value * 1_000.0;
                if !scaled.is_finite() {
                    return None;
                }
                tokens.push(CalcToken::CompactNumber(scaled));
                i += 1;
            } else if let Some((scale, end)) =
                magnitude_word(&chars, i).or_else(|| currency_magnitude(&chars, i, tokens.last()))
            {
                let scaled = value * scale;
                if !scaled.is_finite() {
                    return None;
                }
                tokens.push(CalcToken::CompactNumber(scaled));
                i = end;
            } else if is_shorthand {
                tokens.push(CalcToken::CompactNumber(value));
            } else {
                tokens.push(CalcToken::Number(value));
            }
            continue;
        }

        if (ch == 'x' || ch == 'X') && is_multiplication_x(&chars, i, tokens.last()) {
            tokens.push(CalcToken::Op(CalcOperator::Multiply));
            i += 1;
            continue;
        }

        if is_letter(ch) || ch == '°' {
            let start = i;
            while i < chars.len() && is_letter(chars[i]) {
                i += 1;
            }
            let mut word = text(&chars[start..i]);
            if i < chars.len() && is_digit(chars[i]) {
                let prefix = word.to_lowercase();
                if units::by_name(&prefix).is_none() && currency::by_name(&prefix).is_some() {
                    tokens.push(CalcToken::Ident(prefix));
                    continue;
                }
            }
            while i < chars.len() {
                let c = chars[i];
                if is_letter(c) || is_combining_mark(c) || c == '°' || is_digit(c) {
                    word.push(c);
                } else if c == '²' {
                    word.push('2');
                } else if c == '³' {
                    word.push('3');
                } else {
                    break;
                }
                i += 1;
            }
            if let Some(previous) = tokens.last() {
                if ends_operand(previous) && may_be_word_operator(&word) {
                    if let Some((word_tokens, end)) = word_operator(&word.to_lowercase(), &chars, i) {
                        tokens.extend(word_tokens);
                        i = end;
                        continue;
                    }
                }
            }
            if let Some(head) = spoken_root_head(&word.to_lowercase()) {
                if following_words(&["root"], &chars, i).is_some() {
                    tokens.push(CalcToken::ident(head));
                    continue;
                }
            }
            if let Some((name, end)) = compound_unit(&chars, i, &word) {
                tokens.push(CalcToken::Ident(name));
                i = end;
            } else {
                let name = if units::by_name(&word).is_some() { word } else { word.to_lowercase() };
                tokens.push(CalcToken::Ident(name));
            }
            continue;
        }

        // Signs are punctuation, so fold to ISO: `€20 to gbp` tokenizes as `20 eur to gbp`.
        if let Some(code) = currency::sign_code(ch) {
            tokens.push(CalcToken::ident(code));
            i += 1;
            continue;
        }

        if let Some(mark) = length_mark(ch) {
            if i > 0 && is_digit(chars[i - 1]) {
                tokens.push(CalcToken::ident(mark));
                i += 1;
                continue;
            }
        }

        if ch == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            tokens.push(CalcToken::Op(CalcOperator::Power));
            i += 2;
            continue;
        }

        if i + 1 < chars.len() {
            let combined = match (ch, chars[i + 1]) {
                ('<', '<') => Some(CalcOperator::ShiftLeft),
                ('>', '>') => Some(CalcOperator::ShiftRight),
                ('=', '=') => Some(CalcOperator::Equal),
                ('!', '=') => Some(CalcOperator::NotEqual),
                ('<', '=') => Some(CalcOperator::LessEqual),
                ('>', '=') => Some(CalcOperator::GreaterEqual),
                _ => None,
            };
            if let Some(op) = combined {
                tokens.push(CalcToken::Op(op));
                i += 2;
                continue;
            }
        }
        if ch == '(' {
            if function_depth.is_none() {
                if let Some(CalcToken::Ident(name)) = tokens.last() {
                    if math::is_function(name) {
                        function_depth = Some(depth);
                    }
                }
            }
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if function_depth == Some(depth) {
                function_depth = None;
            }
        }
        match ch {
            '%' if is_spaced_remainder(&chars, i, tokens.last()) => tokens.push(CalcToken::ident("mod")),
            '+' | '(' | ')' | '!' | '%' | '^' | '&' | '|' | '~' | '<' | '>' | '≤' | '≥' | '≠' | '⊻' => {
                tokens.push(CalcToken::Op(CalcOperator::from_char(ch)?));
            }
            ',' => tokens.push(CalcToken::Comma),
            '*' | '×' => tokens.push(CalcToken::Op(CalcOperator::Multiply)),
            '/' | '÷' => tokens.push(CalcToken::Op(CalcOperator::Divide)),
            '−' => tokens.push(CalcToken::Op(CalcOperator::Subtract)),
            '-' => {
                if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(CalcToken::Arrow);
                    i += 1;
                } else {
                    tokens.push(CalcToken::Op(CalcOperator::Subtract));
                }
            }
            '→' => tokens.push(CalcToken::Arrow),
            // Tolerate a trailing "=" ("2+2="); anywhere else it's not calculator input.
            '=' => {
                if i != chars.len() - 1 {
                    return None;
                }
            }
            _ => return None,
        }
        i += 1;
    }
    Some(tokens)
}

fn literal_base(prefix: char) -> Option<CalcNumberBase> {
    match prefix {
        'x' | 'X' => Some(CalcNumberBase::Hexadecimal),
        'b' | 'B' => Some(CalcNumberBase::Binary),
        'o' | 'O' => Some(CalcNumberBase::Octal),
        _ => None,
    }
}

fn is_multiplication_x(chars: &[char], index: usize, previous: Option<&CalcToken>) -> bool {
    if index == 0 || is_letter(chars[index - 1]) {
        return false;
    }
    let Some(previous) = previous else { return false };
    if !ends_operand(previous) {
        return false;
    }
    let mut end = index + 1;
    while end < chars.len() && is_letter(chars[end]) {
        end += 1;
    }
    if end > index + 1 {
        let name = text(&chars[index..end]).to_lowercase();
        if name == "xor" || currency::by_name(&name).is_some() {
            return false;
        }
    }
    let attached = !is_scalar_whitespace(chars[index - 1]);
    let mut next = index + 1;
    while next < chars.len() && is_scalar_whitespace(chars[next]) {
        next += 1;
    }
    if next >= chars.len() {
        return !attached;
    }
    !matches!(chars[next], ')' | '!' | '%' | '^' | '/' | ',' | '=' | '*' | '×' | '÷' | '−' | '→')
}

/// Every spoken operator is two to ten letters and starts with one of these.
fn may_be_word_operator(word: &str) -> bool {
    let len = word.len();
    if !(2..=10).contains(&len) {
        return false;
    }
    word.as_bytes().first().is_some_and(|b| b"pmtdscrePMTDSCRE".contains(b))
}

fn spoken_root_head(word: &str) -> Option<&'static str> {
    match word {
        "squared" => Some("square"),
        "cubed" => Some("cube"),
        _ => None,
    }
}

fn word_operator(word: &str, chars: &[char], index: usize) -> Option<(Vec<CalcToken>, usize)> {
    let attached = index < chars.len() && (is_number(chars[index]) || is_combining_mark(chars[index]));
    if attached {
        return None;
    }
    use CalcOperator::*;
    match word {
        "per" => {
            if let Some(end) = following_words(&["cent"], chars, index) {
                return Some((vec![CalcToken::Op(Percent)], end));
            }
            Some((vec![CalcToken::Op(Divide)], index))
        }
        "percent" | "percentage" => Some((vec![CalcToken::Op(Percent)], index)),
        "exponent" => Some((vec![CalcToken::Op(Power)], index)),
        "raised" => {
            let end = following_words(&["to"], chars, index)?;
            Some((vec![CalcToken::Op(Power)], following_words(&["the", "power", "of"], chars, end).unwrap_or(end)))
        }
        "plus" => Some((vec![CalcToken::Op(Add)], index)),
        "minus" => Some((vec![CalcToken::Op(Subtract)], index)),
        "times" => Some((vec![CalcToken::Op(Multiply)], index)),
        "squared" => Some((vec![CalcToken::Op(Power), CalcToken::Number(2.0)], index)),
        "cubed" => Some((vec![CalcToken::Op(Power), CalcToken::Number(3.0)], index)),
        "divided" | "multiplied" => {
            let end = following_words(&["by"], chars, index)?;
            Some((vec![CalcToken::Op(if word == "divided" { Divide } else { Multiply })], end))
        }
        "to" => {
            if let Some(end) = following_words(&["the", "power", "of"], chars, index) {
                return Some((vec![CalcToken::Op(Power)], end));
            }
            // `3 to the 9`: only a digit after `the`, so `to the nearest 10` keeps rounding.
            let end = following_words(&["the"], chars, index)?;
            if end >= chars.len() || !is_scalar_whitespace(chars[end]) {
                return None;
            }
            let next = chars[(end + 1)..].iter().find(|c| !is_scalar_whitespace(**c));
            if next.is_some_and(|c| is_number(*c)) { Some((vec![CalcToken::Op(Power)], end)) } else { None }
        }
        _ => None,
    }
}

fn following_words(expected: &[&str], chars: &[char], index: usize) -> Option<usize> {
    let mut end = index;
    for word in expected {
        let mut start = end;
        while start < chars.len() && is_scalar_whitespace(chars[start]) {
            start += 1;
        }
        end = start;
        while end < chars.len() && is_letter(chars[end]) {
            end += 1;
        }
        if text(&chars[start..end]).to_lowercase() != *word {
            return None;
        }
    }
    Some(end)
}

/// Only before a unit, so spaced `1 / 20ms` and a bare `5/2 - 1/2` keep dividing.
fn unit_fraction(chars: &[char], start: usize) -> Option<(f64, usize)> {
    let first = integer(chars, start)?;
    let mut whole = 0.0;
    let mut numerator = first;
    if first.1 < chars.len() && is_scalar_whitespace(chars[first.1]) {
        let mut next = first.1;
        while next < chars.len() && is_scalar_whitespace(chars[next]) {
            next += 1;
        }
        let part = integer(chars, next)?;
        whole = first.0;
        numerator = part;
    }
    if numerator.1 >= chars.len() || chars[numerator.1] != '/' {
        return None;
    }
    let denominator = integer(chars, numerator.1 + 1)?;
    if denominator.0 == 0.0 || !names_unit(chars, denominator.1) {
        return None;
    }
    Some((whole + numerator.0 / denominator.0, denominator.1))
}

fn integer(chars: &[char], start: usize) -> Option<(f64, usize)> {
    let mut end = start;
    while end < chars.len() && chars[end].is_ascii_digit() {
        end += 1;
    }
    if !(end > start && end - start <= 15 && (end == chars.len() || chars[end] != '.')) {
        return None;
    }
    let value = chars[start..end].iter().fold(0.0, |acc, c| acc * 10.0 + (*c as u32 - 48) as f64);
    Some((value, end))
}

/// A percent hugs its number, so only `12 % 5` is a remainder; `12% 5` and `12 % 5%` stay percents.
fn is_spaced_remainder(chars: &[char], index: usize, previous: Option<&CalcToken>) -> bool {
    if index == 0 || !is_scalar_whitespace(chars[index - 1]) {
        return false;
    }
    match previous {
        Some(CalcToken::Number(_)) | Some(CalcToken::CompactNumber(_)) | Some(CalcToken::IntLiteral(..)) => {}
        Some(CalcToken::Op(CalcOperator::Close)) => {}
        _ => return false,
    }
    let mut next = index + 1;
    while next < chars.len() && is_scalar_whitespace(chars[next]) {
        next += 1;
    }
    if next >= chars.len() || !chars[next].is_ascii_digit() {
        return false;
    }
    while next < chars.len() && (chars[next].is_ascii_digit() || chars[next] == '.') {
        next += 1;
    }
    while next < chars.len() && is_scalar_whitespace(chars[next]) {
        next += 1;
    }
    next == chars.len() || chars[next] != '%'
}

fn names_unit(chars: &[char], index: usize) -> bool {
    if index < chars.len() && length_mark(chars[index]).is_some() {
        return true;
    }
    let mut start = index;
    while start < chars.len() && is_scalar_whitespace(chars[start]) {
        start += 1;
    }
    let mut end = start;
    while end < chars.len() && (is_letter(chars[end]) || (end > start && is_number(chars[end]))) {
        end += 1;
    }
    if end <= start {
        return false;
    }
    let name = text(&chars[start..end]);
    units::by_name(&name).is_some()
        || units::by_name(&name.to_lowercase()).is_some()
        || compound_unit(chars, end, &name).is_some()
}

fn length_mark(ch: char) -> Option<&'static str> {
    match ch {
        '"' | '″' | '”' => Some("inch"),
        '\'' | '′' | '’' => Some("ft"),
        _ => None,
    }
}

/// `$5M`, `€2bn`: only right after a currency, where `m` and `b` can't mean metre or byte.
fn currency_magnitude(chars: &[char], index: usize, previous: Option<&CalcToken>) -> Option<(f64, usize)> {
    let code = previous?.ident_name()?;
    currency::by_name(code)?;
    let mut end = index;
    while end < chars.len() && is_letter(chars[end]) {
        end += 1;
    }
    if end <= index || (end < chars.len() && is_number(chars[end])) {
        return None;
    }
    match text(&chars[index..end]).as_str() {
        "m" | "M" => Some((1e6, end)),
        "b" | "B" | "bn" => Some((1e9, end)),
        "t" | "T" | "tn" => Some((1e12, end)),
        _ => None,
    }
}

pub(crate) fn ends_operand(token: &CalcToken) -> bool {
    match token {
        CalcToken::Number(_) | CalcToken::CompactNumber(_) | CalcToken::IntLiteral(..) => true,
        CalcToken::Op(op) => matches!(op, CalcOperator::Close | CalcOperator::Factorial | CalcOperator::Percent),
        CalcToken::Ident(name) => !["to", "in", "of", "mod", "power", "and"].contains(&name.as_str()),
        CalcToken::Arrow | CalcToken::Comma => false,
    }
}

/// Only a spelling the table resolves, so `6/2(1+2)` keeps dividing.
fn compound_unit(chars: &[char], index: usize, prefix: &str) -> Option<(String, usize)> {
    if index >= chars.len() || !(chars[index] == '/' || is_scalar_whitespace(chars[index])) {
        return None;
    }
    let separator = if chars[index] == '/' { "/" } else { " " };
    let mut right_start = index + 1;
    while right_start < chars.len() && is_scalar_whitespace(chars[right_start]) {
        right_start += 1;
    }
    let mut end = right_start;
    while end < chars.len() && (is_letter(chars[end]) || is_number(chars[end])) {
        end += 1;
    }
    if end <= right_start {
        return None;
    }
    let mut spelling = format!("{prefix}{separator}{}", text(&chars[right_start..end]));
    if !spelling.is_ascii() {
        spelling = spelling.replace('²', "2").replace('³', "3");
    }
    let name = if units::by_name(&spelling).is_some() { spelling } else { spelling.to_lowercase() };
    units::by_name(&name)?;
    Some((name, end))
}

/// The scale of a whole magnitude word following a literal (`13 million`), and where it ends.
/// Short scale only: the engine reads canonical English, where a billion is 10⁹.
fn magnitude_word(chars: &[char], index: usize) -> Option<(f64, usize)> {
    let mut start = index;
    while start < chars.len() && is_scalar_whitespace(chars[start]) {
        start += 1;
    }
    let mut end = start;
    while end < chars.len() && is_letter(chars[end]) {
        end += 1;
    }
    if end <= start {
        return None;
    }
    if end < chars.len() && (is_number(chars[end]) || is_combining_mark(chars[end])) {
        return None;
    }
    let scale = match text(&chars[start..end]).to_lowercase().as_str() {
        "thousand" => 1e3,
        "million" => 1e6,
        "billion" => 1e9,
        "trillion" => 1e12,
        "quadrillion" => 1e15,
        _ => return None,
    };
    Some((scale, end))
}

/// Whether the `k` at `index` is a thousands suffix rather than Kelvin or a unit's head.
fn is_compact_suffix(chars: &[char], index: usize) -> bool {
    let next = index + 1;
    if next >= chars.len() {
        return true;
    }
    if is_temperature_conversion(chars, next) {
        return false;
    }
    if !is_letter(chars[next]) {
        return true;
    }
    let mut end = next;
    while end < chars.len() && is_letter(chars[end]) {
        end += 1;
    }
    currency::by_name(&text(&chars[next..end]).to_lowercase()).is_some()
}

/// True when the rest reads as a conversion into a temperature unit, keeping `k` as Kelvin.
fn is_temperature_conversion(chars: &[char], index: usize) -> bool {
    let remainder = text(&chars[index..]).trim().to_lowercase();
    for connector in ["to", "in", "->", "→"] {
        if let Some(target) = remainder.strip_prefix(connector) {
            if units::by_name(target.trim()).is_some_and(|u| u.category == UnitCategory::Temperature) {
                return true;
            }
        }
    }
    false
}
