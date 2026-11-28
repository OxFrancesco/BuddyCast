// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcNumberForm.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! An answer re-spelled in another notation: `1234567 to sci`, `51.4772° to dms`, `5400 s to hms`.

use super::formatter;
use super::parser::CalcExpressionParser;
use super::result::{CalcResult, Payload};
use super::spoken_math;
use super::types::{CalcToken, CalcValue, Kind, UnitCategory};
use super::units;

#[derive(Clone, Copy)]
enum Form {
    Scientific,
    DegreesMinutesSeconds,
    HoursMinutesSeconds,
    LapTime,
    Multiplier,
    Plain,
}

const FORMS: &[(&[&str], Form)] = &[
    (&["scientific", "notation"], Form::Scientific),
    (&["sci", "not"], Form::Scientific),
    (&["scientific"], Form::Scientific),
    (&["sci"], Form::Scientific),
    (&["dms"], Form::DegreesMinutesSeconds),
    (&["hms"], Form::HoursMinutesSeconds),
    (&["laptime"], Form::LapTime),
    (&["lap", "time"], Form::LapTime),
    (&["multiplier"], Form::Multiplier),
    (&["multiple"], Form::Multiplier),
    (&["plain", "number"], Form::Plain),
    (&["number"], Form::Plain),
    (&["num"], Form::Plain),
];

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if tokens.len() < 3 {
        return None;
    }
    let last = tokens.last()?.ident_name()?;
    if !FORMS.iter().any(|(words, _)| words.last() == Some(&last)) {
        return None;
    }
    for (words, form) in FORMS {
        if tokens.len() < words.len() + 1 {
            continue;
        }
        let start = tokens.len() - words.len() - 1;
        if start == 0 || !units::is_connector(&tokens[start]) {
            continue;
        }
        if !tokens[start + 1..].iter().zip(words.iter()).all(|(t, w)| t.is_ident(w)) {
            continue;
        }
        let Some(value) = CalcExpressionParser::value(&tokens[..start]) else { continue };
        return answer(&value, *form, query);
    }
    None
}

fn answer(value: &CalcValue, form: Form, query: &str) -> Option<CalcResult> {
    match form {
        Form::Scientific => {
            if !value.is_scalar() {
                return None;
            }
            let text = scientific(value.effective())?;
            Some(CalcResult::phrase(query, Payload::text(text), "Scientific"))
        }
        Form::DegreesMinutesSeconds => {
            let degrees = match &value.kind {
                Kind::Scalar => value.effective(),
                Kind::Unit(unit) if unit.category == UnitCategory::Angle => {
                    let degree = units::by_name("deg")?;
                    value.amount * unit.factor / degree.factor
                }
                _ => return None,
            };
            let text = sexagesimal(degrees, ("° ", "′ ", "″"));
            Some(CalcResult::phrase(query, Payload::text(text), "Degrees, Minutes, Seconds").chaining(false))
        }
        Form::HoursMinutesSeconds => {
            let Kind::Unit(unit) = &value.kind else { return None };
            if unit.category != UnitCategory::Time {
                return None;
            }
            let hour = units::by_name("hr")?;
            let text = sexagesimal(value.amount * unit.factor / hour.factor, ("h ", "m ", "s"));
            Some(CalcResult::phrase(query, Payload::text(text), "Hours, Minutes, Seconds").chaining(false))
        }
        Form::LapTime => {
            let Kind::Unit(unit) = &value.kind else { return None };
            if unit.category != UnitCategory::Time || value.amount < 0.0 {
                return None;
            }
            let text = lap_time(value.amount * unit.factor);
            Some(CalcResult::phrase(query, Payload::text(text), "Lap Time").chaining(false))
        }
        Form::Multiplier => {
            if !value.is_scalar() {
                return None;
            }
            spoken_math::multiplier_card(value.effective(), query)
        }
        Form::Plain => {
            if !value.is_scalar() {
                return None;
            }
            Some(CalcResult::phrase(query, Payload::number(value.effective()), "Result"))
        }
    }
}

/// `1.234567e6`: up to ten significant digits, which the tokenizer reads back as the same number.
fn scientific(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some("0e0".into());
    }
    let exponent = value.abs().log10().floor() as i32;
    let mut mantissa = formatter::printf_f(value / 10f64.powi(exponent), 9);
    while mantissa.ends_with('0') {
        mantissa.pop();
    }
    if mantissa.ends_with('.') {
        mantissa.pop();
    }
    // Rounding can carry the mantissa to ten: 9.9999999999 is 1e1, not 10e0.
    if mantissa == "10" || mantissa == "-10" {
        mantissa.pop();
        return Some(format!("{mantissa}e{}", exponent + 1));
    }
    Some(format!("{mantissa}e{exponent}"))
}

fn lap_time(seconds: f64) -> String {
    let milliseconds = (seconds * 1000.0).round();
    let whole = (milliseconds / 1000.0) as i64;
    let fraction = milliseconds % 1000.0;
    let mut text = format!("{:02}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60);
    if fraction > 0.0 {
        let mut digits = format!("{:03}", formatter::printf_f(fraction, 0).parse::<i64>().unwrap_or(0));
        while digits.ends_with('0') {
            digits.pop();
        }
        text.push('.');
        text.push_str(&digits);
    }
    text
}

/// A whole unit, then sixtieths and their sixtieths, the last kept to two decimals.
fn sexagesimal(value: f64, marks: (&str, &str, &str)) -> String {
    let sign = if value < 0.0 { "-" } else { "" };
    let hundredths = (value.abs() * 360_000.0).round();
    let whole = (hundredths / 360_000.0).floor();
    let minutes = ((hundredths - whole * 360_000.0) / 6_000.0).floor();
    let seconds = (hundredths - whole * 360_000.0 - minutes * 6_000.0) / 100.0;
    format!(
        "{sign}{}{}{}{}{}{}",
        formatter::display(whole),
        marks.0,
        minutes as i64,
        marks.1,
        formatter::display(seconds),
        marks.2
    )
}
