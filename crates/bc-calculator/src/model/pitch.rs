// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcPitch.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Equal-tempered pitch against frequency, A4 at 440 Hz: `440 hz to pitch` is A4, `c4 to hz` 261.6 Hz.

use super::formatter::parse_int;
use super::parser::CalcExpressionParser;
use super::result::{CalcResult, Payload};
use super::types::{CalcToken, Kind, UnitCategory};
use super::units;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let n = tokens.len();
    if n < 3 || !units::is_connector(&tokens[n - 2]) {
        return None;
    }
    let target = tokens[n - 1].ident_name()?;
    if target == "pitch" || target == "note" {
        return pitch(&tokens[..n - 2], query);
    }
    if n != 3 {
        return None;
    }
    let midi = midi_number(tokens[0].ident_name()?)?;
    let unit = units::by_name(target)?;
    if unit.category != UnitCategory::Frequency {
        return None;
    }
    let hertz = 440.0 * 2f64.powf((midi - 69.0) / 12.0);
    Some(CalcResult::phrase(query, Payload::measurement(hertz / unit.factor, unit), &unit.name))
}

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

fn pitch(source: &[CalcToken], query: &str) -> Option<CalcResult> {
    let value = CalcExpressionParser::value(source)?;
    let Kind::Unit(unit) = &value.kind else { return None };
    if unit.category != UnitCategory::Frequency {
        return None;
    }
    let hertz = value.amount * unit.factor;
    if !(hertz > 0.0) {
        return None;
    }
    let midi = (69.0 + 12.0 * (hertz / 440.0).log2()).round();
    if !(midi.is_finite() && (0.0..=127.0).contains(&midi)) {
        return None;
    }
    let index = midi as i64;
    let text = format!("{}{}", NAMES[(index % 12) as usize], index / 12 - 1);
    Some(CalcResult::phrase(query, Payload::text(text), "Pitch").chaining(false))
}

/// `a4`, `c-1`, `bb3`: a natural or flat note and its octave, as the MIDI number it names.
fn midi_number(name: &str) -> Option<f64> {
    let lowered = name.to_lowercase();
    let mut rest: &str = &lowered;
    let letter = rest.chars().next()?;
    let step = match letter {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    rest = &rest[letter.len_utf8()..];
    let mut semitone = step;
    if rest.starts_with('b') && rest.chars().count() > 1 {
        semitone -= 1;
        rest = &rest[1..];
    }
    let octave = parse_int(rest)?;
    if !(-1..=9).contains(&octave) {
        return None;
    }
    let midi = ((octave + 1) * 12 + semitone) as f64;
    (0.0..=127.0).contains(&midi).then_some(midi)
}
