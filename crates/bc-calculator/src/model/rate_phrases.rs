// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcRatePhrases.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Rates spoken over time: `$50/hr for 3 hours`, `download 20 GB at 10 MB/s`, `1 hour at 1.5x`.

use super::formatter;
use super::parser::CalcExpressionParser;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::types::{operands, pat, CalcOperator, CalcToken, CalcValue, Kind, UnitCategory};
use super::units;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !tokens.iter().any(|t| ["for", "at", "is", "as"].iter().any(|k| t.is_ident(k))) {
        return None;
    }
    transfer(tokens, query)
        .or_else(|| playback(tokens, query))
        .or_else(|| per_unit(tokens, query))
        .or_else(|| accrued(tokens, query))
}

fn grouped(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = vec![CalcToken::Op(CalcOperator::Open)];
    out.extend_from_slice(tokens);
    out.push(CalcToken::Op(CalcOperator::Close));
    out
}

fn binary(a: &[CalcToken], op: CalcOperator, b: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = grouped(a);
    out.push(CalcToken::Op(op));
    out.extend(grouped(b));
    out
}

fn is_rate(value: &CalcValue) -> bool {
    match &value.kind {
        Kind::Unit(unit) => unit.dimension().is_some_and(|d| d.time < 0.0),
        _ => false,
    }
}

fn is_duration(value: &CalcValue) -> bool {
    matches!(&value.kind, Kind::Unit(unit) if unit.category == UnitCategory::Time)
}

// MARK: - A rate kept up for a while

/// `$50/hr for 3 hours` and `60 km/h for 30 min` accrue the rate's own numerator.
fn accrued(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let parts = operands(tokens, &pat![_, "for", _])?;
    let rate = CalcExpressionParser::value(&parts[0])?;
    if !is_rate(&rate) {
        return None;
    }
    let duration = CalcExpressionParser::value(&parts[1])?;
    if !is_duration(&duration) {
        return None;
    }
    let total = CalcExpressionParser::value(&binary(&parts[0], CalcOperator::Multiply, &parts[1]))?;
    Some(CalcResult::phrase(query, Payload::quantity(&total), "Total").currency(total.is_currency()))
}

// MARK: - Transfers

const TRANSFER_VERBS: &[&str] =
    &["download", "downloading", "upload", "uploading", "transfer", "transferring", "send", "sending"];

fn transfer(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let verb = tokens.first()?.ident_name()?;
    if !TRANSFER_VERBS.contains(&verb) {
        return None;
    }
    let parts = operands(&tokens[1..], &pat![_, "at", _])?;
    let duration = CalcExpressionParser::value(&binary(&parts[0], CalcOperator::Divide, &parts[1]))?;
    let Kind::Unit(unit) = &duration.kind else { return None };
    if unit.category != UnitCategory::Time {
        return None;
    }
    duration_card(duration.amount * unit.factor, query, "Duration")
}

fn duration_card(seconds: f64, query: &str, badge: &str) -> Option<CalcResult> {
    if !(seconds.is_finite() && seconds >= 0.0) {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::text(formatter::timespan(seconds)), badge))
}

// MARK: - Playback speed

fn playback(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let at = tokens.iter().rposition(|t| t.is_ident("at"))?;
    let speed = speed_factor(&tokens[at + 1..])?;
    let mut lead: &[CalcToken] = &tokens[..at];
    let saved = lead.len() >= 2 && lead[0].is_ident("time") && lead[1].is_ident("saved");
    if saved {
        lead = &lead[2..];
        if lead.first().is_some_and(|t| t.is_ident("for") || t.is_ident("on")) {
            lead = &lead[1..];
        }
    }
    let mut duration = CalcExpressionParser::value(lead)?;
    if !is_duration(&duration) {
        return None;
    }
    duration.amount *= if saved { 1.0 - 1.0 / speed } else { 1.0 / speed };
    let badge = if saved { "Time Saved" } else { "Duration" };
    duration.amount.is_finite().then(|| CalcResult::phrase(query, Payload::quantity(&duration), badge))
}

/// `2x`, `1.5x speed`, `2× speed`: the tokenizer reads a trailing `x` as a word or a product.
fn speed_factor(tokens: &[CalcToken]) -> Option<f64> {
    let mut rest = tokens.to_vec();
    if rest.last().is_some_and(|t| t.is_ident("speed")) {
        rest.pop();
    }
    if rest.len() != 2 {
        return None;
    }
    let factor = quantity::number_value(&rest[0])?;
    if !(factor > 0.0 && (rest[1].is_ident("x") || rest[1].is_op(CalcOperator::Multiply))) {
        return None;
    }
    Some(factor)
}

// MARK: - A rate per another unit

fn per_unit(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let patterns = [pat![_, "is", "what", /, _], pat![_, "is", "how", "much", /, _], pat![_, "as", /, _]];
    let parts = patterns.iter().find_map(|p| operands(tokens, p))?;
    if parts[1].len() != 1 {
        return None;
    }
    let name = parts[1][0].ident_name()?;
    let per = units::by_name(name)?;
    if per.category != UnitCategory::Time {
        return None;
    }
    let rate = CalcExpressionParser::value(&parts[0])?;
    if !is_rate(&rate) {
        return None;
    }
    let mut call = grouped(&parts[0]);
    call.extend([
        CalcToken::Op(CalcOperator::Multiply),
        CalcToken::Op(CalcOperator::Open),
        CalcToken::ident(name),
        CalcToken::Op(CalcOperator::Close),
    ]);
    let amount = CalcExpressionParser::value(&call)?;
    let Payload::Value { display, copy_text } = Payload::quantity(&amount) else { return None };
    let suffix = format!("/{}", per.symbol);
    Some(
        CalcResult::phrase(query, Payload::value(display + &suffix, copy_text + &suffix), "Rate")
            .chaining(false)
            .currency(amount.is_currency()),
    )
}
