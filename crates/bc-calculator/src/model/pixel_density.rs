// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcPixelDensity.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Pixels against physical size: `3000 px to inches at 300 ppi`, `ppi of 27 inch display at 3840x2160`.

use super::parser::CalcExpressionParser;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::types::{CalcOperator, CalcToken, Kind, UnitCategory};
use super::units;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let at = tokens.iter().rposition(|t| t.is_ident("at") || t.is_ident("with"))?;
    if at == 0 {
        return None;
    }
    converted(tokens, at, query).or_else(|| display_density(tokens, at, query))
}

fn grouped(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = vec![CalcToken::Op(CalcOperator::Open)];
    out.extend_from_slice(tokens);
    out.push(CalcToken::Op(CalcOperator::Close));
    out
}

/// `<amount> to <unit> at <density>`: pixels divide by the density, and lengths multiply by it.
fn converted(tokens: &[CalcToken], at: usize, query: &str) -> Option<CalcResult> {
    if at < 3 {
        return None;
    }
    let connector = at - 2;
    if !units::is_connector(&tokens[connector]) || tokens[at - 1].ident_name().is_none() {
        return None;
    }
    let density = CalcExpressionParser::value(&tokens[at + 1..])?;
    let Kind::Unit(density_unit) = &density.kind else { return None };
    if density_unit.category != UnitCategory::PixelDensity {
        return None;
    }
    let source = CalcExpressionParser::value(&tokens[..connector])?;
    let Kind::Unit(source_unit) = &source.kind else { return None };
    let op = match source_unit.category {
        UnitCategory::Pixels => CalcOperator::Divide,
        UnitCategory::Length => CalcOperator::Multiply,
        _ => return None,
    };
    let mut expression = grouped(&tokens[..connector]);
    expression.push(CalcToken::Op(op));
    expression.extend(grouped(&tokens[at + 1..]));
    expression.extend_from_slice(&tokens[connector..at]);
    quantity::evaluate(&expression, query, None, None, false)
}

fn display_density(tokens: &[CalcToken], at: usize, query: &str) -> Option<CalcResult> {
    if !(at > 2 && (tokens[0].is_ident("ppi") || tokens[0].is_ident("density")) && tokens[1].is_ident("of")) {
        return None;
    }
    if tokens.len() != at + 4 {
        return None;
    }
    let width = quantity::number_value(&tokens[at + 1])?;
    if !(tokens[at + 2].is_op(CalcOperator::Multiply) || tokens[at + 2].is_ident("x")) {
        return None;
    }
    let height = quantity::number_value(&tokens[at + 3])?;
    let ppi = units::by_name("ppi")?;
    let inch = units::by_name("in")?;
    let mut size = &tokens[2..at];
    if size.last().is_some_and(|last| ["display", "screen", "monitor", "device"].iter().any(|w| last.is_ident(w))) {
        size = &size[..size.len() - 1];
    }
    let diagonal = CalcExpressionParser::value(size)?;
    let inches = match &diagonal.kind {
        Kind::Scalar => diagonal.amount,
        Kind::Unit(unit) if unit.category == UnitCategory::Length => diagonal.amount * unit.factor / inch.factor,
        _ => return None,
    };
    let density = (width * width + height * height).sqrt() / inches;
    if !(inches > 0.0 && density.is_finite()) {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::measurement(density, ppi), &ppi.name))
}
