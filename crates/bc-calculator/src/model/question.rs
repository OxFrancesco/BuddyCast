// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcQuestion.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Questions asked in words, reduced to the expression they ask about: `how many feet in a mile`.

use super::currency;
use super::types::{operands, pat, CalcOperator, CalcToken};
use super::units;

const LEADS: &[&str] = &["what is ", "what's ", "whats ", "how much is ", "calculate ", "compute ", "evaluate "];

/// What follows a leading `what is` or `calculate`, for the engine to try before the whole query.
pub fn asked(query: &str) -> Option<String> {
    // Every lead starts with one of these, so ordinary queries skip lowercasing entirely.
    let first = *query.as_bytes().first()?;
    if !b"wWhHcCeE".contains(&first) || query.len() <= 8 {
        return None;
    }
    let lowered = query.to_lowercase();
    for lead in LEADS {
        if lowered.starts_with(lead) {
            let rest: String = query.chars().skip(lead.chars().count()).collect();
            let rest = super::trim_spaces(&rest);
            return (!rest.is_empty()).then_some(rest);
        }
    }
    None
}

/// The `amount to unit` conversion a worded one asks for, or None when the tokens ask nothing.
pub fn conversion(tokens: &[CalcToken]) -> Option<Vec<CalcToken>> {
    let lead = match tokens.first() {
        Some(CalcToken::Ident(lead)) if tokens.len() >= 3 => lead.as_str(),
        _ => return asked_what(tokens),
    };
    match lead {
        "convert" => {
            let rest: Vec<CalcToken> = tokens[1..]
                .iter()
                .map(|t| if t.is_ident("into") { CalcToken::ident("to") } else { t.clone() })
                .collect();
            (rest.iter().any(units::is_connector) || currency::is_pair(&rest)).then_some(rest)
        }
        "how" => how_many(tokens),
        "exchange" | "rate" => exchange_rate(tokens),
        _ => unit_in(tokens).or_else(|| asked_what(tokens)),
    }
}

fn asked_what(tokens: &[CalcToken]) -> Option<Vec<CalcToken>> {
    if !tokens.iter().any(|t| t.is_ident("is")) {
        return None;
    }
    let parts = operands(tokens, &pat![_, "is", "what", "in", _])
        .or_else(|| operands(tokens, &pat![_, "is", "what", "as", _]))
        .or_else(|| operands(tokens, &pat![_, "is", "how", "many", _]))
        .or_else(|| operands(tokens, &pat![_, "is", "how", "much", "in", _]))?;
    let mut out = parts[0].clone();
    out.push(CalcToken::ident("to"));
    out.extend(parts[1].iter().cloned());
    Some(out)
}

fn how_many(tokens: &[CalcToken]) -> Option<Vec<CalcToken>> {
    if !(tokens[1].is_ident("many") || tokens[1].is_ident("much")) {
        return None;
    }
    let rest: Vec<CalcToken> = tokens[2..]
        .iter()
        .filter(|t| !t.is_ident("are") && !t.is_ident("is"))
        .map(|t| if t.is_ident("per") || t.is_op(CalcOperator::Divide) { CalcToken::ident("in") } else { t.clone() })
        .collect();
    unit_in(&rest)
}

/// `feet in a mile`, `cm in 5 inches`: the amount comes after the unit asked about.
fn unit_in(tokens: &[CalcToken]) -> Option<Vec<CalcToken>> {
    if tokens.len() < 3 || !tokens[1].is_ident("in") {
        return None;
    }
    let target = tokens[0].ident_name()?;
    if units::by_name(target).is_none() && currency::by_name(target).is_none() {
        return None;
    }
    let mut source = tokens[2..].to_vec();
    match &source[0] {
        CalcToken::Ident(word) if word == "a" || word == "an" || word == "one" => source[0] = CalcToken::Number(1.0),
        CalcToken::Number(_) | CalcToken::CompactNumber(_) | CalcToken::Op(CalcOperator::Open) => {}
        _ => return None,
    }
    if source.len() < 2 {
        return None;
    }
    source.push(CalcToken::ident("to"));
    source.push(tokens[0].clone());
    Some(source)
}

fn exchange_rate(tokens: &[CalcToken]) -> Option<Vec<CalcToken>> {
    let mut rest: &[CalcToken] = tokens;
    if rest.first().is_some_and(|t| t.is_ident("exchange")) {
        rest = &rest[1..];
    }
    if !rest.first().is_some_and(|t| t.is_ident("rate")) {
        return None;
    }
    rest = &rest[1..];
    if rest.first().is_some_and(|t| t.is_ident("for") || t.is_ident("from") || t.is_ident("of")) {
        rest = &rest[1..];
    }
    if rest.len() != 3 {
        return None;
    }
    let from = rest[0].ident_name()?;
    let to = rest[2].ident_name()?;
    if !units::is_connector(&rest[1]) || currency::by_name(from).is_none() || currency::by_name(to).is_none() {
        return None;
    }
    let mut out = vec![CalcToken::Number(1.0)];
    out.extend_from_slice(rest);
    Some(out)
}
