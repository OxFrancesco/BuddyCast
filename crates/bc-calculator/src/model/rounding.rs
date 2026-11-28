// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcRounding.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Rounding and fraction phrasings, such as `1/3 to 2 dp` and `0.75 as fraction`.

use super::parser::CalcExpressionParser;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::types::{operands, CalcToken, Kind};

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let mentions_rounding = tokens.iter().any(|t| t.ident_name().is_some_and(|n| KEYWORDS.contains(&n)));
    if !mentions_rounding {
        return None;
    }
    fraction(tokens, query).or_else(|| rounded(tokens, query))
}

const KEYWORDS: &[&str] = &[
    "round", "rounded", "nearest", "dp", "decimal", "decimals", "digit", "digits", "places", "fraction", "frac",
    "improper", "mixed",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Up,
    Down,
    NearestAwayFromZero,
}

fn round(value: f64, rule: Rule) -> f64 {
    match rule {
        Rule::Up => value.ceil(),
        Rule::Down => value.floor(),
        Rule::NearestAwayFromZero => value.round(),
    }
}

// MARK: - Rounding

fn rounded(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let mut rest: &[CalcToken] = tokens;
    let mut rule: Option<Rule> = None;
    let leads_with_round = rest.first().is_some_and(|t| t.is_ident("round"));
    if leads_with_round {
        rest = &rest[1..];
        rule = direction(&mut rest);
    }
    let stops: &[&str] = if leads_with_round { &["rounded", "to", "up", "down"] } else { &["rounded", "to"] };
    let end = rest.iter().position(|t| stops.iter().any(|s| t.is_ident(s)))?;
    let mut value = CalcExpressionParser::value(&rest[..end])?;
    if value.is_percent {
        return None;
    }
    rest = &rest[end..];
    let named = rest.first().is_some_and(|t| t.is_ident("rounded"));
    if named || (leads_with_round && !rest.first().is_some_and(|t| t.is_ident("to"))) {
        if rule.is_some() {
            return None;
        }
        if named {
            rest = &rest[1..];
        }
        rule = direction(&mut rest);
    }
    let precision = if rest.is_empty() {
        if rule.is_none() && !named {
            return None;
        }
        Precision::Step(1.0)
    } else {
        if !rest[0].is_ident("to") {
            return None;
        }
        precision(&rest[1..], &mut rule)?
    };
    value.amount = precision.apply(value.amount, rule.unwrap_or(Rule::NearestAwayFromZero));
    if !value.amount.is_finite() {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::quantity(&value), "Rounded").currency(value.is_currency()))
}

fn direction(rest: &mut &[CalcToken]) -> Option<Rule> {
    match rest.first() {
        Some(t) if t.is_ident("up") => {
            *rest = &rest[1..];
            Some(Rule::Up)
        }
        Some(t) if t.is_ident("down") => {
            *rest = &rest[1..];
            Some(Rule::Down)
        }
        _ => None,
    }
}

enum Precision {
    Step(f64),
    Decimals(i32),
}

impl Precision {
    fn apply(&self, amount: f64, rule: Rule) -> f64 {
        match self {
            Precision::Step(step) => round(amount / step, rule) * step,
            Precision::Decimals(places) => {
                let scale = 10f64.powf(*places as f64);
                round(amount * scale, rule) / scale
            }
        }
    }
}

/// `nearest 5`, `next 10`, `nearest 8th`, `2 dp`; a bare `10` is a step only after `up` or `down`.
fn precision(tokens: &[CalcToken], rule: &mut Option<Rule>) -> Option<Precision> {
    let mut target: &[CalcToken] = tokens;
    if target.first().is_some_and(|t| t.is_ident("the")) {
        target = &target[1..];
    }
    match target.first() {
        Some(t) if t.is_ident("nearest") => target = &target[1..],
        Some(t) if t.is_ident("next") || t.is_ident("last") => {
            let implied = if t.is_ident("next") { Rule::Up } else { Rule::Down };
            if !(rule.is_none() || *rule == Some(implied)) {
                return None;
            }
            *rule = Some(implied);
            target = &target[1..];
        }
        _ => {
            if rule.is_some() {
                if let Some(step) = CalcExpressionParser::scalar(target) {
                    if step > 0.0 {
                        return Some(Precision::Step(step));
                    }
                }
            }
            let places = target.first().and_then(quantity::number_value)?;
            if !(places.round() == places && (0.0..=15.0).contains(&places) && is_place_words(&target[1..])) {
                return None;
            }
            return Some(Precision::Decimals(places as i32));
        }
    }
    if target.len() == 1 {
        if let Some(step) = target[0].ident_name().and_then(step_word) {
            return Some(Precision::Step(step));
        }
    }
    if target.len() == 2 {
        if let (Some(denominator), Some(suffix)) = (quantity::number_value(&target[0]), target[1].ident_name()) {
            if ["st", "nd", "rd", "th"].contains(&suffix) && denominator >= 2.0 {
                return Some(Precision::Step(1.0 / denominator));
            }
        }
    }
    let step = CalcExpressionParser::scalar(target)?;
    (step > 0.0).then_some(Precision::Step(step))
}

fn step_word(name: &str) -> Option<f64> {
    Some(match name {
        "ten" => 10.0,
        "hundred" => 100.0,
        "thousand" => 1_000.0,
        "million" => 1_000_000.0,
        "half" => 0.5,
        "third" => 1.0 / 3.0,
        "quarter" => 0.25,
        "tenth" => 0.1,
        "hundredth" => 0.01,
        "thousandth" => 0.001,
        _ => return None,
    })
}

fn is_place_words(tokens: &[CalcToken]) -> bool {
    const PLACE_WORDS: &[&[&str]] = &[
        &["dp"],
        &["digit"],
        &["digits"],
        &["decimal"],
        &["decimals"],
        &["places"],
        &["decimal", "places"],
        &["decimal", "place"],
        &["decimal", "point"],
        &["decimal", "points"],
    ];
    PLACE_WORDS
        .iter()
        .any(|words| words.len() == tokens.len() && words.iter().zip(tokens).all(|(w, t)| t.is_ident(w)))
}

// MARK: - Fractions

fn targets(phrases: &[&[&str]]) -> Vec<Vec<Option<CalcToken>>> {
    let mut list = Vec::new();
    for connector in ["as", "to", "in"] {
        for words in phrases {
            let mut pattern = vec![None, Some(CalcToken::ident(connector))];
            pattern.extend(words.iter().map(|w| Some(CalcToken::ident(w))));
            list.push(pattern);
        }
    }
    list
}

fn fraction(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let mixed = tokens.iter().any(|t| t.is_ident("mixed"));
    let phrases: &[&[&str]] = if mixed {
        &[&["mixed"], &["mixed", "number"], &["a", "mixed", "number"], &["mixed", "fraction"], &["a", "mixed", "fraction"]]
    } else {
        &[&["fraction"], &["a", "fraction"], &["frac"], &["improper"], &["improper", "fraction"], &["an", "improper", "fraction"]]
    };
    let parts = targets(phrases).iter().find_map(|pattern| operands(tokens, pattern))?;
    let value = CalcExpressionParser::value(&parts[0])?;
    if !matches!(value.kind, Kind::Scalar) {
        return None;
    }
    let (numerator, denominator) = simplest_fraction(value.effective())?;
    let mut text = if denominator == 1 { format!("{numerator}") } else { format!("{numerator}/{denominator}") };
    if mixed && denominator > 1 && numerator.abs() > denominator {
        let sign = if numerator < 0 { "-" } else { "" };
        text = format!(
            "{sign}{} {}/{denominator}",
            numerator.abs() / denominator,
            numerator.abs() % denominator
        );
    }
    Some(CalcResult::phrase(query, Payload::text(text), "Fraction"))
}

/// The continued-fraction convergent within a billionth of `value`, kept to readable denominators.
fn simplest_fraction(value: f64) -> Option<(i64, i64)> {
    if !(value.is_finite() && value.abs() < 1e9) {
        return None;
    }
    let target = value.abs();
    let (mut previous_numerator, mut numerator) = (0.0, 1.0);
    let (mut previous_denominator, mut denominator) = (1.0, 0.0);
    let mut remainder = target;
    for _ in 0..32 {
        let whole = remainder.floor();
        (previous_numerator, numerator) = (numerator, whole * numerator + previous_numerator);
        (previous_denominator, denominator) = (denominator, whole * denominator + previous_denominator);
        if denominator > 10_000.0 {
            return None;
        }
        if (numerator / denominator - target).abs() <= 1e-9 * target.max(1.0) {
            let n = numerator as i64;
            return Some((if value < 0.0 { -n } else { n }, denominator as i64));
        }
        remainder = 1.0 / (remainder - whole);
        if !remainder.is_finite() {
            return None;
        }
    }
    None
}
