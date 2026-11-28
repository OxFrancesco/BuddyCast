// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcQuantity.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use super::currency::{self, CurrencyDef, CurrencyRates};
use super::formatter;
use super::math;
use super::mixed_units;
use super::parser::CalcExpressionParser;
use super::result::{CalcResult, Payload};
use super::types::{CalcOperator, CalcToken, CalcValue, Kind, Unit, UnitCategory};
use super::unit_expression;
use super::units;

pub fn evaluate(
    tokens: &[CalcToken],
    query: &str,
    rates: Option<&CurrencyRates>,
    region: Option<&str>,
    preserve_standalone_unit: bool,
) -> Option<CalcResult> {
    if tokens.len() == 1 && matches!(tokens[0], CalcToken::IntLiteral(..)) {
        return None;
    }
    let (expression_tokens, target_name) = split_conversion(tokens);
    if let Some(target) = &target_name {
        if target != "timespan"
            && target != "duration"
            && is_simple_conversion_source(&expression_tokens)
            && (units::by_name(target).is_some() || currency::by_name(target).is_some())
        {
            return None;
        }
    }

    let mut parser = CalcExpressionParser::new(&expression_tokens, rates);
    let Some(value) = parser.parse() else {
        let message = parser.issue?;
        return Some(CalcResult::new(query, Payload::error(message)));
    };
    if parser.dimension_count == 0 && !value.is_boolean {
        if target_name.is_some()
            || !(parser.operation_count > 0 || (!preserve_standalone_unit && tokens.len() > 1))
        {
            return None;
        }
        return Some(CalcResult::badged(
            formatter::expression(query),
            "Expression",
            "Result",
            Payload::number(value.effective()),
        ));
    }
    if value.is_boolean {
        if target_name.is_some() {
            return None;
        }
        let text = if value.amount == 0.0 { "false" } else { "true" };
        return Some(
            CalcResult::badged(expression_text(&expression_tokens), "Expression", "Boolean", Payload::text(text))
                .chaining(false),
        );
    }

    if parser.used_currency && !parser.used_currency_rate {
        let Some(rates) = rates else {
            return Some(CalcResult::new(query, Payload::error("Exchange rates unavailable — check your connection.")));
        };
        if let Some(code) = parser.currency_codes.iter().find(|code| rates.rate(code).is_none()) {
            return Some(CalcResult::new(query, Payload::error(format!("No exchange rate for {code}."))));
        }
    }

    if let Some(target_name) = &target_name {
        if target_name == "timespan" || target_name == "duration" {
            let Kind::Unit(unit) = &value.kind else { return None };
            if unit.category != UnitCategory::Time {
                return None;
            }
            let seconds = value.amount * unit.factor;
            if !seconds.is_finite() {
                return None;
            }
            let text = formatter::timespan(seconds);
            let source = if parser.operation_count == 0 { unit.name.as_str() } else { "Expression" };
            return Some(CalcResult::badged(
                expression_text(&expression_tokens),
                source,
                "Timespan",
                Payload::text(text),
            ));
        }
        if let Some(pair) = mixed_units::pair(target_name) {
            let Kind::Unit(unit) = &value.kind else { return None };
            if unit.category != pair.0.category {
                return None;
            }
            let text = mixed_units::format(value.amount, unit, &pair)?;
            let source = if parser.operation_count == 0 { unit.name.clone() } else { "Expression".into() };
            let target = if unit.category == UnitCategory::Time {
                "Timespan".to_string()
            } else {
                format!("{} and {}", pair.0.name, pair.1.name)
            };
            return Some(CalcResult::badged(expression_text(&expression_tokens), &source, &target, Payload::text(text)));
        }
        let Some(output) = parser.converted(&value, target_name) else {
            let message = parser.issue?;
            return Some(CalcResult::new(query, Payload::error(message)));
        };
        return converted_result(&output, expression_text(&expression_tokens));
    }

    match &value.kind {
        Kind::Scalar => {
            if parser.operation_count == 0 {
                return None;
            }
            Some(CalcResult::badged(
                expression_text(&expression_tokens),
                "Expression",
                "Result",
                Payload::number(value.effective()),
            ))
        }
        Kind::Unit(unit) => {
            // A bare `50cm` auto-converts below; with an operator the typed units are kept.
            if !preserve_standalone_unit
                && parser.operation_count == 0
                && parser.dimension_count == 1
                && expression_tokens.last().and_then(|t| t.ident_name()).is_some_and(|n| units::by_name(n).is_some())
            {
                return None;
            }
            if !(parser.operation_count > 0 || parser.dimension_count > 1 || preserve_standalone_unit) {
                return None;
            }
            if !preserve_standalone_unit {
                if let Some(rate) = region_rate(&expression_tokens, unit, &value, &mut parser, region) {
                    return Some(rate);
                }
            }
            Some(measurement_result(value.amount, unit, expression_text(&expression_tokens)))
        }
        Kind::Currency(definition) => {
            if parser.operation_count != 0 {
                return Some(currency_result(value.amount, definition, expression_text(&expression_tokens), "Expression"));
            }
            let expression = format!("{} {}", formatter::display(value.amount), definition.code);
            // A bare amount names no target, so the region's own currency becomes one once it's typed.
            if !preserve_standalone_unit {
                if let Some(target) = region_target(region, definition) {
                    if let Some(output) = rates.and_then(|r| r.convert(value.amount, &definition.code, &target.code)) {
                        return Some(currency_result(output, target, expression, &definition.name));
                    }
                }
            }
            Some(currency_result(value.amount, definition, expression, "Expression"))
        }
    }
}

/// `5 usd per gallon` names no target, so its currency becomes the region's own and the unit stays.
fn region_rate(
    tokens: &[CalcToken],
    unit: &Unit,
    value: &CalcValue,
    parser: &mut CalcExpressionParser,
    region: Option<&str>,
) -> Option<CalcResult> {
    let source = unit.currency.as_ref()?;
    if !(tokens.len() > 3
        && tokens[2].is_op(CalcOperator::Divide)
        && unit.symbol.starts_with(&format!("{}/", source.code))
        && is_amount_of(&tokens[0], &tokens[1])
        && unit_expression::parse(&tokens[3..]).is_some())
    {
        return None;
    }
    let target = region_target(region, source)?;
    let rest = &unit.symbol[source.code.len() + 1..];
    let converted = parser.converted(value, &format!("{} / {rest}", target.code))?;
    converted_result(&converted, expression_text(tokens))
}

fn is_amount_of(first: &CalcToken, second: &CalcToken) -> bool {
    let name = match (first, second) {
        (CalcToken::Number(_), CalcToken::Ident(name)) | (CalcToken::Ident(name), CalcToken::Number(_)) => name,
        _ => return false,
    };
    units::by_name(name).is_none() && currency::by_name(name).is_some()
}

/// Converting is the only reason to type a lone amount, so it pairs with the region's own.
fn region_target(region: Option<&str>, from: &CurrencyDef) -> Option<&'static CurrencyDef> {
    let regional = currency::by_name(&region?.to_lowercase())?;
    if regional.code != from.code {
        return Some(regional);
    }
    currency::by_name(if from.code == "USD" { "eur" } else { "usd" })
}

fn converted_result(value: &CalcValue, expression: String) -> Option<CalcResult> {
    match &value.kind {
        Kind::Scalar => None,
        Kind::Unit(unit) => Some(measurement_result(value.amount, unit, expression)),
        Kind::Currency(definition) => Some(currency_result(value.amount, definition, expression, "Expression")),
    }
}

fn measurement_result(amount: f64, unit: &Unit, expression: String) -> CalcResult {
    CalcResult::badged(expression, "Expression", &unit.name, Payload::measurement(amount, unit))
}

fn currency_result(amount: f64, definition: &CurrencyDef, expression: String, source_badge: &str) -> CalcResult {
    CalcResult::badged(expression, source_badge, &definition.name, Payload::money(amount, &definition.code))
        .currency(true)
}

pub fn convert_unit(amount: f64, from: &Unit, to: &Unit) -> f64 {
    (amount * from.factor + from.offset - to.offset) / to.factor
}

fn split_conversion(tokens: &[CalcToken]) -> (Vec<CalcToken>, Option<String>) {
    match conversion_target(tokens, 0, tokens.len()) {
        Some((start, name)) => (tokens[..start].to_vec(), Some(name)),
        None => (tokens.to_vec(), None),
    }
}

pub fn conversion_target(tokens: &[CalcToken], start: usize, end: usize) -> Option<(usize, String)> {
    let mut depth = 0i64;
    for index in start..end {
        if tokens[index].is_op(CalcOperator::Open) {
            depth += 1;
        }
        if tokens[index].is_op(CalcOperator::Close) {
            depth -= 1;
        }
        if depth != 0 || index + 1 >= end || !units::is_connector(&tokens[index]) {
            continue;
        }
        if index + 2 == end {
            if let CalcToken::Ident(name) = &tokens[index + 1] {
                return Some((index, name.clone()));
            }
        }
        if index + 4 == end || index + 3 == end {
            let pair = target_name(&tokens[(index + 1)..end]);
            if mixed_units::pair(&pair).is_some() {
                return Some((index, pair));
            }
        }
        if unit_expression::parse(&tokens[(index + 1)..end]).is_none() {
            continue;
        }
        return Some((index, target_name(&tokens[(index + 1)..end])));
    }
    None
}

pub fn conversion_prefix(tokens: &[CalcToken], start: usize) -> Option<(String, usize)> {
    let (_, end) = unit_expression::prefix(tokens, start)?;
    Some((target_name(&tokens[start..end]), end))
}

fn target_name(tokens: &[CalcToken]) -> String {
    tokens
        .iter()
        .map(|token| match token {
            CalcToken::Ident(name) => name.clone(),
            CalcToken::Op(op) => op.raw().to_string(),
            CalcToken::Number(value) => formatter::copy_text(*value),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_simple_conversion_source(tokens: &[CalcToken]) -> bool {
    match tokens {
        [CalcToken::Ident(_)] => true,
        [CalcToken::Number(_) | CalcToken::CompactNumber(_), CalcToken::Ident(_)] => true,
        [CalcToken::Ident(_), CalcToken::Number(_) | CalcToken::CompactNumber(_)] => true,
        _ => false,
    }
}

/// Normalized echo for the card's left column: symbols, pretty glyphs, `amount code` money.
pub fn expression_text(tokens: &[CalcToken]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(tokens.len());
    let mut attach_next = true;

    fn add(parts: &mut Vec<String>, attach_next: &mut bool, piece: &str, attached: bool) {
        if (*attach_next || attached) && !parts.is_empty() {
            parts.last_mut().unwrap().push_str(piece);
        } else {
            parts.push(piece.to_string());
        }
        *attach_next = false;
    }

    let mut index = 0;
    while index < tokens.len() {
        // Money is written sign-first (`$10`), so echo the amount ahead of its code.
        if let CalcToken::Ident(name) = &tokens[index] {
            if units::by_name(name).is_none() {
                if let Some(definition) = currency::by_name(name) {
                    if let Some(amount) = tokens.get(index + 1).and_then(number_value) {
                        add(&mut parts, &mut attach_next, &formatter::copy_text(amount), false);
                        add(&mut parts, &mut attach_next, &definition.code, false);
                        index += 2;
                        continue;
                    }
                }
            }
        }

        match &tokens[index] {
            CalcToken::Number(value) | CalcToken::CompactNumber(value) => {
                add(&mut parts, &mut attach_next, &formatter::copy_text(*value), false);
            }
            CalcToken::IntLiteral(value, _) => add(&mut parts, &mut attach_next, &value.to_string(), false),
            CalcToken::Ident(name) => {
                let shown = units::by_name(name)
                    .map(|u| u.symbol.clone())
                    .or_else(|| currency::by_name(name).map(|c| c.code.clone()))
                    .unwrap_or_else(|| name.clone());
                add(&mut parts, &mut attach_next, &shown, false);
                attach_next = tokens.get(index + 1).is_some_and(|t| t.is_op(CalcOperator::Open))
                    && math::is_function(name);
            }
            CalcToken::Op(CalcOperator::Open) => {
                add(&mut parts, &mut attach_next, "(", false);
                attach_next = true;
            }
            CalcToken::Op(CalcOperator::Close) => add(&mut parts, &mut attach_next, ")", true),
            CalcToken::Op(CalcOperator::Percent) => add(&mut parts, &mut attach_next, "%", true),
            CalcToken::Op(CalcOperator::Factorial) => add(&mut parts, &mut attach_next, "!", true),
            CalcToken::Op(CalcOperator::Multiply) => add(&mut parts, &mut attach_next, "×", false),
            CalcToken::Op(CalcOperator::Divide) => add(&mut parts, &mut attach_next, "÷", false),
            CalcToken::Op(op) => {
                add(&mut parts, &mut attach_next, &op.text(), false);
                if *op == CalcOperator::Subtract || *op == CalcOperator::Add {
                    attach_next = is_sign(index, tokens);
                }
            }
            CalcToken::Arrow => add(&mut parts, &mut attach_next, "→", false),
            CalcToken::Comma => add(&mut parts, &mut attach_next, ",", true),
        }
        index += 1;
    }
    parts.join(" ")
}

/// True when `+`/`-` negates the operand that follows rather than joining two of them.
fn is_sign(index: usize, tokens: &[CalcToken]) -> bool {
    if index == 0 {
        return true;
    }
    match &tokens[index - 1] {
        CalcToken::Op(previous) => {
            !matches!(previous, CalcOperator::Close | CalcOperator::Percent | CalcOperator::Factorial)
        }
        // A word operator (`of`, `mod`, `sqrt`) introduces an operand, so the sign belongs to it.
        CalcToken::Ident(name) => {
            units::by_name(name).is_none() && currency::by_name(name).is_none() && math::constant(name).is_none()
        }
        _ => false,
    }
}

pub fn number_value(token: &CalcToken) -> Option<f64> {
    match token {
        CalcToken::Number(value) | CalcToken::CompactNumber(value) => Some(*value),
        _ => None,
    }
}
