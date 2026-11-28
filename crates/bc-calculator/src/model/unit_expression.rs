// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcUnitExpression.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::sync::Arc;

use super::currency;
use super::formatter;
use super::types::{CalcDimension, CalcOperator, CalcToken, Unit, UnitCategory, UnitDef};
use super::units;

pub fn named(name: &str) -> Option<Unit> {
    if let Some(unit) = units::by_name(name) {
        return Some(unit.clone());
    }
    let currency = currency::by_name(name)?;
    Some(Arc::new(UnitDef::derived(
        currency.code.clone(),
        &currency.name,
        UnitCategory::Compound,
        1.0,
        CalcDimension::currency_only(),
        Some(currency.clone()),
    )))
}

pub fn parse(tokens: &[CalcToken]) -> Option<Unit> {
    let (unit, end) = prefix(tokens, 0)?;
    (end == tokens.len()).then_some(unit)
}

pub fn prefix(tokens: &[CalcToken], index: usize) -> Option<(Unit, usize)> {
    let mut parser = UnitParser { tokens, index };
    let unit = parser.expression()?;
    Some((unit, parser.index))
}

pub fn factor(tokens: &[CalcToken], index: usize) -> Option<(Unit, usize)> {
    let mut parser = UnitParser { tokens, index };
    let unit = parser.factor()?;
    Some((unit, parser.index))
}

pub fn combine(left: &Unit, right: &Unit, dividing: bool) -> Option<Unit> {
    let lhs = left.dimension()?;
    let rhs = right.dimension()?;
    if !(left.currency.is_none() || right.currency.is_none() || left.currency == right.currency) {
        return None;
    }
    let dimension = lhs.adding(&rhs, if dividing { -1.0 } else { 1.0 });
    if dimension.currency.abs() > 1.0 {
        return None;
    }
    let factor = if dividing { left.factor / right.factor } else { left.factor * right.factor };
    if !(factor.is_finite() && factor > 0.0) {
        return None;
    }
    let right_symbol = if dividing && (right.symbol.contains('/') || right.symbol.contains('·')) {
        format!("({})", right.symbol)
    } else {
        right.symbol.clone()
    };
    let currency = if dimension.currency == 0.0 {
        None
    } else {
        left.currency.clone().or_else(|| right.currency.clone())
    };
    Some(Arc::new(UnitDef::derived(
        format!("{}{}{}", left.symbol, if dividing { "/" } else { "·" }, right_symbol),
        "Compound Units",
        UnitCategory::Compound,
        factor,
        dimension,
        currency,
    )))
}

pub fn power(unit: &Unit, exponent: f64) -> Option<Unit> {
    let dimension = unit.dimension()?;
    let raised = dimension.raised(exponent);
    if raised.currency.abs() > 1.0 || raised.currency.round() != raised.currency {
        return None;
    }
    let factor = unit.factor.powf(exponent);
    if !(factor.is_finite() && factor > 0.0) {
        return None;
    }
    let symbol = if unit.symbol.contains('/') || unit.symbol.contains('·') {
        format!("({})", unit.symbol)
    } else {
        unit.symbol.clone()
    };
    let suffix = if exponent == 2.0 {
        "²".to_string()
    } else if exponent == 3.0 {
        "³".to_string()
    } else {
        format!("^{}", formatter::copy_text(exponent))
    };
    let currency = if raised.currency == 0.0 { None } else { unit.currency.clone() };
    Some(Arc::new(UnitDef::derived(
        symbol + &suffix,
        "Compound Units",
        UnitCategory::Compound,
        factor,
        raised,
        currency,
    )))
}

#[derive(Clone)]
struct UnitParser<'a> {
    tokens: &'a [CalcToken],
    index: usize,
}

impl UnitParser<'_> {
    fn current(&self) -> Option<&CalcToken> {
        self.tokens.get(self.index)
    }

    fn current_is(&self, op: CalcOperator) -> bool {
        self.current().is_some_and(|t| t.is_op(op))
    }

    fn expression(&mut self) -> Option<Unit> {
        let mut left = self.factor()?;
        while self.current_is(CalcOperator::Multiply) || self.current_is(CalcOperator::Divide) {
            let dividing = self.current_is(CalcOperator::Divide);
            let mut next = self.clone();
            next.index += 1;
            let Some(right) = next.factor() else { break };
            let Some(result) = combine(&left, &right, dividing) else { break };
            *self = next;
            left = result;
        }
        Some(left)
    }

    fn factor(&mut self) -> Option<Unit> {
        let unit = match self.current() {
            Some(CalcToken::Ident(name)) if named(name).is_some() => {
                let found = named(name)?;
                self.index += 1;
                found
            }
            Some(token) if token.is_op(CalcOperator::Open) => {
                self.index += 1;
                let found = self.expression()?;
                if !self.current_is(CalcOperator::Close) {
                    return None;
                }
                self.index += 1;
                found
            }
            _ => return None,
        };
        if !self.current_is(CalcOperator::Power) {
            return Some(unit);
        }
        self.index += 1;
        let negative = self.current_is(CalcOperator::Subtract);
        if negative {
            self.index += 1;
        }
        let Some(CalcToken::Number(number)) = self.current() else { return None };
        let number = *number;
        if number > 16.0 {
            return None;
        }
        self.index += 1;
        power(&unit, if negative { -number } else { number })
    }
}
