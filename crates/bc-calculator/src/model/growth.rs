// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcGrowth.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Change at a steady rate: `20 after 5 years at 5% every year`, `time from 20 to 30 at 5% every year`.

use std::sync::Arc;

use super::parser::CalcExpressionParser;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::types::{operands, CalcOperator, CalcToken, CalcValue, Kind, UnitCategory};
use super::units;

type Pattern = Vec<Option<CalcToken>>;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !tokens.iter().any(|t| t.is_ident("every")) {
        return None;
    }
    compounded(tokens, query).or_else(|| time_to_reach(tokens, query)).or_else(|| rate_over(tokens, query))
}

fn w(text: &str) -> Option<CalcToken> {
    Some(CalcToken::ident(text))
}

fn percent() -> Option<CalcToken> {
    Some(CalcToken::Op(CalcOperator::Percent))
}

fn grouped(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = vec![CalcToken::Op(CalcOperator::Open)];
    out.extend_from_slice(tokens);
    out.push(CalcToken::Op(CalcOperator::Close));
    out
}

/// `(a) / (b)` through the typed parser, so `5 years` over `year` cancels to 5.
fn ratio(a: &[CalcToken], b: &[CalcToken]) -> Option<f64> {
    let mut call = grouped(a);
    call.push(CalcToken::Op(CalcOperator::Divide));
    call.extend(grouped(b));
    CalcExpressionParser::scalar(&call)
}

fn rate(tokens: &[CalcToken], trailing: &[&str]) -> Option<f64> {
    let value = CalcExpressionParser::scalar(tokens)?;
    let fraction = value / 100.0;
    match trailing {
        [] => Some(fraction),
        ["growth"] => Some(fraction.abs()),
        ["decay"] => Some(-fraction.abs()),
        _ => None,
    }
}

const MODIFIERS: [&[&str]; 3] = [&[], &["growth"], &["decay"]];

fn with_modifier(head: Pattern, modifier: &[&str], tail: Pattern) -> Pattern {
    let mut pattern = head;
    pattern.extend(modifier.iter().map(|m| w(m)));
    pattern.extend(tail);
    pattern
}

// MARK: - Compounded change

fn compounded(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    for modifier in MODIFIERS {
        let pattern =
            with_modifier(vec![None, w("after"), None, w("at"), None, percent()], modifier, vec![w("every"), None]);
        let Some(parts) = operands(tokens, &pattern) else { continue };
        let Some(mut start) = CalcExpressionParser::value(&parts[0]) else { continue };
        if start.is_percent {
            continue;
        }
        let Some(per_period) = rate(&parts[2], modifier) else { continue };
        let Some(periods) = ratio(&parts[1], &parts[3]) else { continue };
        if !(periods >= 0.0) {
            continue;
        }
        start.amount *= (1.0 + per_period).powf(periods);
        if !start.amount.is_finite() {
            return None;
        }
        return Some(CalcResult::phrase(query, Payload::quantity(&start), "Future Value").currency(start.is_currency()));
    }
    None
}

// MARK: - Time to reach a value

fn time_to_reach(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let lead = tokens.first()?.ident_name()?;
    if !(tokens.len() > 1 && tokens[1].is_ident("from")) {
        return None;
    }
    let unit = units::by_name(lead);
    if !(lead == "time" || unit.is_some_and(|u| u.category == UnitCategory::Time)) {
        return None;
    }
    let rest = &tokens[2..];
    let (periods, period) = compounded_periods(rest).or_else(|| linear_periods(rest))?;
    if !(periods.is_finite() && periods >= 0.0) {
        return None;
    }
    let mut duration = CalcExpressionParser::value(&grouped(&period))?;
    let Kind::Unit(period_unit) = duration.kind.clone() else { return None };
    if period_unit.category != UnitCategory::Time {
        return None;
    }
    duration.amount *= periods;
    if let Some(unit) = unit {
        if !Arc::ptr_eq(unit, &period_unit) {
            duration = CalcValue::new(
                quantity::convert_unit(duration.amount, &period_unit, unit),
                Kind::Unit(unit.clone()),
            );
        }
    }
    Some(CalcResult::phrase(query, Payload::quantity(&duration), "Duration"))
}

fn compounded_periods(tokens: &[CalcToken]) -> Option<(f64, Vec<CalcToken>)> {
    for modifier in MODIFIERS {
        let pattern =
            with_modifier(vec![None, w("to"), None, w("at"), None, percent()], modifier, vec![w("every"), None]);
        let Some(parts) = operands(tokens, &pattern) else { continue };
        let Some(per_period) = rate(&parts[2], modifier) else { continue };
        if !(per_period > -1.0 && per_period != 0.0) {
            continue;
        }
        let Some(growth) = ratio(&parts[1], &parts[0]) else { continue };
        if !(growth > 0.0) {
            continue;
        }
        return Some((growth.ln() / (1.0 + per_period).ln(), parts[3].clone()));
    }
    None
}

fn linear_periods(tokens: &[CalcToken]) -> Option<(f64, Vec<CalcToken>)> {
    let parts = operands(tokens, &vec![None, w("to"), None, w("at"), None, w("every"), None])?;
    let mut difference = grouped(&parts[1]);
    difference.push(CalcToken::Op(CalcOperator::Subtract));
    difference.extend(grouped(&parts[0]));
    let steps = ratio(&difference, &parts[2])?;
    Some((steps, parts[3].clone()))
}

// MARK: - The rate that explains a change

fn rate_over(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let lead = tokens.first()?.ident_name()?;
    if lead != "growth" && lead != "decay" {
        return None;
    }
    let parts = operands(tokens, &vec![w(lead), w("every"), None, w("from"), None, w("to"), None, w("over"), None])?;
    let change = ratio(&parts[2], &parts[1])?;
    if !(change > 0.0) {
        return None;
    }
    let periods = ratio(&parts[3], &parts[0])?;
    if !(periods > 0.0) {
        return None;
    }
    let per_period = change.powf(1.0 / periods) - 1.0;
    let value = (if lead == "decay" { -per_period } else { per_period }) * 100.0;
    if !value.is_finite() {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::number_with_suffix(value, "%"), "Growth Rate"))
}
