// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcExpressionParser.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::sync::Arc;

use super::currency::{self, CurrencyDef, CurrencyRates};
use super::math;
use super::quantity;
use super::tokenizer;
use super::types::{dim, CalcDimension, CalcOperator, CalcToken, CalcValue, Kind, Unit, UnitCategory, UnitDef};
use super::unit_expression;
use super::units;

const UNARY_BINDING_POWER: i32 = 25;
const COMPOSITE_BINDING_POWER: i32 = 40;
/// Between `+` and `*`: `2 * 500 usd in eur` converts the product, `5 ft 3 in in cm` the height.
const CONVERSION_BINDING_POWER: i32 = 15;

pub struct CalcExpressionParser<'a> {
    pub tokens: &'a [CalcToken],
    pub rates: Option<&'a CurrencyRates>,
    pub position: usize,
    pub operation_count: usize,
    pub dimension_count: usize,
    pub used_currency: bool,
    pub used_currency_rate: bool,
    pub currency_codes: Vec<String>,
    pub issue: Option<String>,
}

struct BinaryOp {
    op: CalcOperator,
    binding_power: i32,
    right_binding_power: i32,
    consumes_token: bool,
}

impl BinaryOp {
    fn new(op: CalcOperator, binding_power: i32, right_binding_power: i32, consumes_token: bool) -> Self {
        Self { op, binding_power, right_binding_power, consumes_token }
    }
}

impl<'a> CalcExpressionParser<'a> {
    pub fn new(tokens: &'a [CalcToken], rates: Option<&'a CurrencyRates>) -> Self {
        Self {
            tokens,
            rates,
            position: 0,
            operation_count: 0,
            dimension_count: 0,
            used_currency: false,
            used_currency_rate: false,
            currency_codes: Vec::new(),
            issue: None,
        }
    }

    pub fn scalar(tokens: &[CalcToken]) -> Option<f64> {
        let value = Self::value(tokens)?;
        value.is_scalar().then(|| value.effective())
    }

    /// A phrase operand with its unit or currency kept; no exchange rates, so no conversion.
    pub fn value(tokens: &[CalcToken]) -> Option<CalcValue> {
        let mut parser = CalcExpressionParser::new(tokens, None);
        let value = parser.parse()?;
        (!value.is_boolean).then_some(value)
    }

    fn current(&self) -> Option<&CalcToken> {
        self.tokens.get(self.position)
    }

    fn current_is(&self, op: CalcOperator) -> bool {
        self.current().is_some_and(|t| t.is_op(op))
    }

    fn current_is_ident(&self, name: &str) -> bool {
        self.current().is_some_and(|t| t.is_ident(name))
    }

    pub fn parse(&mut self) -> Option<CalcValue> {
        let mut value = self.parse_expression(0)?;
        if self.position != self.tokens.len() || !value.effective().is_finite() {
            return None;
        }
        if let Kind::Unit(unit) = &value.kind {
            if unit.category == UnitCategory::Compound {
                if let Some(dimension) = unit.dimension() {
                    if dimension.is_scalar() || dimension == CalcDimension::currency_only() {
                        let unit = unit.clone();
                        if let Some(simplified) =
                            self.derived(value.effective() * unit.factor, dimension, Some(unit))
                        {
                            value = simplified;
                            self.operation_count += 1;
                        }
                    }
                }
            }
        }
        Some(value)
    }

    fn parse_expression(&mut self, min_binding_power: i32) -> Option<CalcValue> {
        let mut left = self.parse_operand()?;
        if !left.effective().is_finite() {
            return None;
        }
        loop {
            if CONVERSION_BINDING_POWER >= min_binding_power {
                if let Some((name, end)) = self.peek_conversion() {
                    self.position = end;
                    self.operation_count += 1;
                    left = self.converted(&left, &name)?;
                    continue;
                }
            }
            let Some(binary) = self.peek_binary(&left) else { return Some(left) };
            if binary.binding_power < min_binding_power {
                return Some(left);
            }
            if binary.consumes_token {
                self.position += 1;
            }
            self.operation_count += 1;
            let right = self.parse_expression(binary.right_binding_power)?;
            let combined = self.apply(binary.op, &left, &right, !binary.consumes_token)?;
            if !combined.effective().is_finite() {
                return None;
            }
            left = combined;
        }
    }

    /// A target that ends its scope stays trailing, so `10kg + 500g to lb` converts the whole sum.
    fn peek_conversion(&self) -> Option<(String, usize)> {
        if self.position >= self.tokens.len() || !units::is_connector(&self.tokens[self.position]) {
            return None;
        }
        let (name, end) = quantity::conversion_prefix(self.tokens, self.position + 1)?;
        match self.tokens.get(end) {
            Some(CalcToken::Op(next)) if next.binding_power().is_some() => Some((name, end)),
            _ => None,
        }
    }

    fn peek_binary(&self, left: &CalcValue) -> Option<BinaryOp> {
        use CalcOperator::*;
        match self.current() {
            Some(CalcToken::Op(op)) if op.binding_power().is_some() => {
                let power = op.binding_power().unwrap_or(0);
                Some(BinaryOp::new(*op, power, power + if *op == Power { 0 } else { 1 }, true))
            }
            Some(CalcToken::Ident(name)) if name == "mod" => Some(BinaryOp::new(Percent, 20, 21, true)),
            Some(CalcToken::Ident(name)) if name == "power" => Some(BinaryOp::new(Power, 30, 30, true)),
            Some(CalcToken::Ident(name)) if name == "xor" => Some(BinaryOp::new(BitXor, 6, 7, true)),
            Some(CalcToken::Ident(name)) if name == "of" => Some(BinaryOp::new(Multiply, 20, 21, true)),
            current => {
                if self.current_is(Open) {
                    return Some(BinaryOp::new(Multiply, 20, 21, false));
                }
                if let Some(CalcToken::Ident(name)) = current {
                    if math::constant(name).is_some()
                        || math::is_function(name)
                        || ((name == "square" || name == "cube")
                            && self.tokens.get(self.position + 1).is_some_and(|t| t.is_ident("root")))
                    {
                        return Some(BinaryOp::new(Multiply, 20, 21, false));
                    }
                }
                if !left.is_scalar() && self.starts_quantity(current) {
                    return Some(BinaryOp::new(Add, COMPOSITE_BINDING_POWER, COMPOSITE_BINDING_POWER + 1, false));
                }
                None
            }
        }
    }

    fn apply(&mut self, op: CalcOperator, left: &CalcValue, right: &CalcValue, implicit: bool) -> Option<CalcValue> {
        use CalcOperator::*;
        if left.is_boolean || right.is_boolean {
            return None;
        }
        match op {
            Equal | NotEqual | Less | Greater | LessEqual | GreaterEqual => {
                let amount = self.comparable(right, left)?;
                if !amount.is_finite() {
                    return None;
                }
                let l = left.effective();
                let result = match op {
                    Equal => l == amount,
                    NotEqual => l != amount,
                    Less => l < amount,
                    Greater => l > amount,
                    LessEqual => l <= amount,
                    _ => l >= amount,
                };
                let mut value = CalcValue::scalar(if result { 1.0 } else { 0.0 });
                value.is_boolean = true;
                Some(value)
            }
            Percent => {
                if !left.is_scalar() || !right.is_scalar() {
                    return None;
                }
                Some(CalcValue::scalar(left.effective() % right.effective()))
            }
            BitAnd | BitOr | BitXor | ShiftLeft | ShiftRight => {
                if !left.is_scalar() || !right.is_scalar() {
                    return None;
                }
                Some(CalcValue::scalar(math::bitwise(op, left.effective(), right.effective())?))
            }
            Add | Subtract => self.add_or_subtract(op, left, right, implicit),
            Multiply => self.multiply(left, right),
            Divide => self.divide(left, right),
            Power => {
                if !right.is_scalar() {
                    return None;
                }
                self.power(left, right.effective())
            }
            _ => None,
        }
    }

    fn add_or_subtract(
        &mut self,
        op: CalcOperator,
        left: &CalcValue,
        right: &CalcValue,
        implicit: bool,
    ) -> Option<CalcValue> {
        let adding = op == CalcOperator::Add;
        let direction = if adding { 1.0 } else { -1.0 };
        if right.is_percent {
            let output = left.effective() * (1.0 + direction * right.amount / 100.0);
            return Some(CalcValue::new(output, left.kind.clone()));
        }
        match (&left.kind, &right.kind) {
            (Kind::Scalar, Kind::Scalar) => {
                Some(CalcValue::scalar(left.effective() + direction * right.effective()))
            }
            (Kind::Unit(lhs), Kind::Unit(rhs)) => {
                if !lhs.is_compatible(rhs) {
                    let (l, r) = (lhs.category.display_name(), rhs.category.display_name());
                    return self.fail(if adding {
                        format!("Cannot add {l} and {r}.")
                    } else {
                        format!("Cannot subtract {l} and {r}.")
                    });
                }
                if lhs.category == UnitCategory::Temperature && lhs.symbol != rhs.symbol {
                    return self.fail("Cannot combine temperatures with different units.".into());
                }
                // Composite ("5 feet 3 inches") answers in its leading unit; `+`/`-` in the last.
                if implicit {
                    let converted = self.converted_measurement(right.amount, rhs, lhs)?;
                    return Some(CalcValue::new(left.amount + direction * converted, Kind::Unit(lhs.clone())));
                }
                let converted = self.converted_measurement(left.amount, lhs, rhs)?;
                Some(CalcValue::new(converted + direction * right.amount, Kind::Unit(rhs.clone())))
            }
            (Kind::Currency(lhs), Kind::Currency(rhs)) => {
                if implicit {
                    let converted = self.converted_currency(right.amount, rhs, lhs)?;
                    return Some(CalcValue::new(left.amount + direction * converted, Kind::Currency(lhs.clone())));
                }
                let converted = self.converted_currency(left.amount, lhs, rhs)?;
                Some(CalcValue::new(converted + direction * right.amount, Kind::Currency(rhs.clone())))
            }
            (Kind::Unit(lhs), Kind::Currency(_)) => {
                let l = lhs.category.display_name();
                self.fail(if adding {
                    format!("Cannot add {l} and Currency.")
                } else {
                    format!("Cannot subtract {l} and Currency.")
                })
            }
            (Kind::Currency(_), Kind::Unit(rhs)) => {
                let r = rhs.category.display_name();
                self.fail(if adding {
                    format!("Cannot add Currency and {r}.")
                } else {
                    format!("Cannot subtract Currency and {r}.")
                })
            }
            // A bare number takes the unit beside it; adjacency stays silent, being a half-typed unit.
            (Kind::Unit(_) | Kind::Currency(_), Kind::Scalar) => {
                if implicit {
                    return None;
                }
                Some(CalcValue::new(left.amount + direction * right.effective(), left.kind.clone()))
            }
            (Kind::Scalar, Kind::Unit(_) | Kind::Currency(_)) => {
                if implicit {
                    return None;
                }
                Some(CalcValue::new(left.effective() + direction * right.amount, right.kind.clone()))
            }
        }
    }

    fn multiply(&mut self, left: &CalcValue, right: &CalcValue) -> Option<CalcValue> {
        match (&left.kind, &right.kind) {
            (Kind::Scalar, Kind::Scalar) => Some(CalcValue::scalar(left.effective() * right.effective())),
            (Kind::Scalar, _) => Some(CalcValue::new(left.effective() * right.effective(), right.kind.clone())),
            (_, Kind::Scalar) => Some(CalcValue::new(left.effective() * right.effective(), left.kind.clone())),
            (Kind::Unit(_), Kind::Unit(_)) | (Kind::Unit(_), Kind::Currency(_)) | (Kind::Currency(_), Kind::Unit(_)) => {
                self.combine(left, right, false)
            }
            _ => self.fail("Multiplication of these unit values is not supported.".into()),
        }
    }

    fn divide(&mut self, left: &CalcValue, right: &CalcValue) -> Option<CalcValue> {
        if right.effective() == 0.0 {
            return None;
        }
        match (&left.kind, &right.kind) {
            (Kind::Scalar, Kind::Scalar) => finite_division(left.effective(), right.effective(), Kind::Scalar),
            (Kind::Unit(_) | Kind::Currency(_), Kind::Scalar) => {
                finite_division(left.effective(), right.effective(), left.kind.clone())
            }
            (Kind::Scalar, Kind::Unit(_) | Kind::Currency(_)) => {
                let unit = arithmetic_unit(&right.kind)?;
                let inverted = unit_expression::power(&unit, -1.0)?;
                let dimension = inverted.dimension()?;
                if inverted.currency.is_some() {
                    self.used_currency_rate = true;
                }
                let target = units::base_unit(&dimension).cloned().unwrap_or(inverted);
                self.derived(left.effective() / (right.effective() * unit.factor), dimension, Some(target))
            }
            (Kind::Unit(lhs), Kind::Unit(rhs)) => {
                if !lhs.is_compatible(rhs) || lhs.currency.is_some() || rhs.currency.is_some() {
                    let fuel = {
                        let pair = [lhs.category, rhs.category];
                        pair.contains(&UnitCategory::Volume)
                            && pair.contains(&UnitCategory::Length)
                            && lhs.category != rhs.category
                    };
                    let mut ratio = self.combine(left, right, true);
                    if let Some(ratio) = ratio.as_mut() {
                        ratio.is_fuel_ratio = fuel;
                    }
                    return ratio;
                }
                if lhs.category == UnitCategory::Temperature {
                    return self.fail("Division of temperature values is not supported.".into());
                }
                let numerator = left.amount * lhs.factor;
                let denominator = right.amount * rhs.factor;
                finite_division(numerator, denominator, Kind::Scalar)
            }
            (Kind::Currency(lhs), Kind::Currency(rhs)) => {
                let denominator = self.converted_currency(right.amount, rhs, lhs)?;
                finite_division(left.amount, denominator, Kind::Scalar)
            }
            (Kind::Unit(_), Kind::Currency(_)) | (Kind::Currency(_), Kind::Unit(_)) => self.combine(left, right, true),
        }
    }

    fn combine(&mut self, left: &CalcValue, right: &CalcValue, dividing: bool) -> Option<CalcValue> {
        let lhs = arithmetic_unit(&left.kind)?;
        let mut rhs = arithmetic_unit(&right.kind)?;
        if lhs.currency.is_none() && rhs.currency.is_none() {
            if let (Some(left_dimension), Some(right_dimension)) = (lhs.dimension(), rhs.dimension()) {
                let dimension = left_dimension.adding(&right_dimension, if dividing { -1.0 } else { 1.0 });
                let unit = (if dividing { None } else { units::product_unit(&lhs, &rhs) })
                    .or_else(|| units::base_unit(&dimension).cloned());
                if dimension.is_scalar() || unit.is_some() {
                    let amount = if dividing {
                        left.effective() * lhs.factor / (right.effective() * rhs.factor)
                    } else {
                        left.effective() * lhs.factor * right.effective() * rhs.factor
                    };
                    return self.derived(amount, dimension, unit);
                }
            }
        }
        let mut amount = right.effective();
        if let (Some(source), Some(target)) = (rhs.currency.clone(), lhs.currency.clone()) {
            if source != target {
                let factor = self.converted_currency(1.0, &source, &target)?;
                let dimension = rhs.dimension()?;
                amount *= factor.powf(dimension.currency);
                rhs = Arc::new(UnitDef::derived(
                    rhs.symbol.replace(&source.code, &target.code),
                    &rhs.name,
                    rhs.category,
                    rhs.factor,
                    dimension,
                    Some(target),
                ));
            }
        }
        let Some(combined) = unit_expression::combine(&lhs, &rhs, dividing) else {
            return self.fail("Multiplication of these unit values is not supported.".into());
        };
        let Some(dimension) = combined.dimension() else {
            return self.fail("Multiplication of these unit values is not supported.".into());
        };
        if lhs.currency.is_some() || rhs.currency.is_some() {
            self.used_currency_rate = true;
        }
        let base = if dividing {
            left.effective() * lhs.factor / (amount * rhs.factor)
        } else {
            left.effective() * lhs.factor * amount * rhs.factor
        };
        let preferred = if dividing { None } else { units::product_unit(&lhs, &rhs) };
        let unit = preferred.or_else(|| units::base_unit(&dimension).cloned()).unwrap_or(combined);
        self.derived(base, dimension, Some(unit))
    }

    fn derived(&self, amount: f64, dimension: CalcDimension, unit: Option<Unit>) -> Option<CalcValue> {
        if !amount.is_finite() {
            return None;
        }
        if dimension.is_scalar() {
            return Some(CalcValue::scalar(amount));
        }
        let unit = unit.or_else(|| units::base_unit(&dimension).cloned())?;
        if dimension == CalcDimension::currency_only() {
            if let Some(currency) = &unit.currency {
                return Some(CalcValue::new(amount, Kind::Currency(currency.clone())));
            }
        }
        let output = amount / unit.factor;
        output.is_finite().then(|| CalcValue::new(output, Kind::Unit(unit)))
    }

    /// Odd roots keep the sign, so `cube root of -8m3` is `-2 m` rather than no answer.
    fn root(&self, value: &CalcValue, degree: f64) -> Option<CalcValue> {
        if !(degree % 2.0 == 1.0 && value.effective() < 0.0) {
            return self.power(value, 1.0 / degree);
        }
        let mut magnitude = value.clone();
        magnitude.amount = -value.amount;
        let mut result = self.power(&magnitude, 1.0 / degree)?;
        result.amount = -result.amount;
        Some(result)
    }

    fn power(&self, value: &CalcValue, exponent: f64) -> Option<CalcValue> {
        match &value.kind {
            Kind::Scalar => self.derived(value.effective().powf(exponent), CalcDimension::SCALAR, None),
            Kind::Unit(unit) => {
                let dimension = unit.dimension()?;
                let raised = dimension.raised(exponent);
                let target = units::base_unit(&raised).cloned().or_else(|| unit_expression::power(unit, exponent));
                self.derived((value.amount * unit.factor).powf(exponent), raised, target)
            }
            Kind::Currency(_) => None,
        }
    }

    fn parse_operand(&mut self) -> Option<CalcValue> {
        let mut value = self.parse_prefix()?;
        loop {
            match self.current().cloned() {
                Some(CalcToken::Ident(name)) => {
                    if !value.is_scalar() || value.is_percent || value.is_boolean {
                        return Some(value);
                    }
                    let Some(kind) = self.dimension_named(&name) else { return Some(value) };
                    value.kind = kind;
                    self.dimension_count += 1;
                    self.position += 1;
                }
                Some(CalcToken::Op(op)) if op == CalcOperator::Multiply || op == CalcOperator::Divide => {
                    if !matches!(self.tokens.get(self.position + 1), Some(CalcToken::Ident(_))) {
                        return Some(value);
                    }
                    let Some(unit) = arithmetic_unit(&value.kind) else { return Some(value) };
                    let Some((next_unit, next_end)) = unit_expression::factor(self.tokens, self.position + 1) else {
                        return Some(value);
                    };
                    if !(next_end == self.tokens.len() || quantity::number_value(&self.tokens[next_end]).is_none()) {
                        return Some(value);
                    }
                    let Some(combined) = unit_expression::combine(&unit, &next_unit, op == CalcOperator::Divide)
                    else {
                        return Some(value);
                    };
                    if combined.currency.is_some() {
                        self.used_currency_rate = true;
                    }
                    value.kind = Kind::Unit(combined);
                    self.dimension_count += 1;
                    self.position = next_end;
                }
                Some(CalcToken::Op(CalcOperator::Percent)) => {
                    if !value.is_scalar() || value.is_percent || value.is_boolean {
                        return None;
                    }
                    value.is_percent = true;
                    self.position += 1;
                }
                Some(CalcToken::Op(CalcOperator::Factorial)) => {
                    if !value.is_scalar() || value.is_percent || value.is_boolean {
                        return None;
                    }
                    value.amount = math::factorial(value.amount)?;
                    self.position += 1;
                }
                _ => return Some(value),
            }
        }
    }

    fn parse_prefix(&mut self) -> Option<CalcValue> {
        match self.current().cloned() {
            Some(CalcToken::Number(value)) | Some(CalcToken::CompactNumber(value)) => {
                self.position += 1;
                Some(CalcValue::scalar(value))
            }
            Some(CalcToken::IntLiteral(value, _)) => {
                self.position += 1;
                Some(CalcValue::scalar(value as f64))
            }
            Some(CalcToken::Op(CalcOperator::BitNot)) => {
                self.position += 1;
                let value = self.parse_expression(UNARY_BINDING_POWER)?;
                if !value.is_scalar() || value.is_boolean {
                    return None;
                }
                Some(CalcValue::scalar(math::bitwise(CalcOperator::BitNot, value.effective(), 0.0)?))
            }
            Some(CalcToken::Op(CalcOperator::Subtract)) => {
                self.position += 1;
                let value = self.parse_expression(UNARY_BINDING_POWER)?;
                if value.is_boolean {
                    return None;
                }
                Some(CalcValue::new(-value.effective(), value.kind))
            }
            Some(CalcToken::Op(CalcOperator::Add)) => {
                self.position += 1;
                let value = self.parse_expression(UNARY_BINDING_POWER)?;
                if value.is_boolean {
                    return None;
                }
                Some(value)
            }
            Some(CalcToken::Op(CalcOperator::Open)) => self.parse_grouped(),
            Some(CalcToken::Ident(name)) => self.parse_ident(&name),
            _ => None,
        }
    }

    fn parse_ident(&mut self, name: &str) -> Option<CalcValue> {
        if (name == "square" || name == "cube")
            && self.tokens.get(self.position + 1).is_some_and(|t| t.is_ident("root"))
        {
            self.position += 2;
            if self.current_is_ident("of") {
                self.position += 1;
            }
            let value = self.parse_operand()?;
            if value.is_boolean {
                return None;
            }
            self.operation_count += 1;
            return self.root(&value, if name == "square" { 2.0 } else { 3.0 });
        }
        if name == "root" {
            if let Some(degree) = self.number_at(self.position + 1) {
                if self.tokens.get(self.position + 2).is_some_and(|t| t.is_ident("of")) {
                    self.position += 3;
                    if !(degree >= 2.0 && degree.round() == degree) {
                        return None;
                    }
                    let value = self.parse_operand()?;
                    if value.is_boolean {
                        return None;
                    }
                    self.operation_count += 1;
                    return self.root(&value, degree);
                }
            }
        }
        if let Some(constant) = math::constant(name) {
            self.position += 1;
            return Some(CalcValue::scalar(constant));
        }
        if math::has_multiple_arguments(name)
            && self.tokens.get(self.position + 1).is_some_and(|t| t.is_op(CalcOperator::Open))
        {
            return self.parse_function(name);
        }
        if let Some(function) = math::function(name) {
            self.position += 1;
            let argument = self.parse_operand()?;
            if argument.is_boolean {
                return None;
            }
            self.operation_count += 1;
            if name == "log" && self.current_is_ident("base") {
                self.position += 1;
                if !argument.is_scalar() {
                    return None;
                }
                let base = self.parse_operand()?;
                if !base.is_scalar() || base.is_boolean {
                    return None;
                }
                let result = math::evaluate("log", &[argument.effective(), base.effective()])?;
                return self.derived(result, CalcDimension::SCALAR, None);
            }
            if argument.is_scalar() {
                return self.derived(function(argument.effective()), CalcDimension::SCALAR, None);
            }
            if let Kind::Unit(unit) = &argument.kind {
                if unit.category == UnitCategory::Angle && ["sin", "cos", "tan", "cot", "sec", "csc"].contains(&name) {
                    return self.derived(function(argument.amount * unit.factor), CalcDimension::SCALAR, None);
                }
            }
            if name == "sqrt" {
                return self.power(&argument, 0.5);
            }
            if name == "cbrt" {
                return self.root(&argument, 3.0);
            }
            if ["abs", "floor", "ceil", "round", "trunc"].contains(&name) {
                return Some(CalcValue::new(function(argument.amount), argument.kind));
            }
            return None;
        }
        if self.is_after_division() {
            if let Some(unit) = units::by_name(name) {
                self.position += 1;
                self.dimension_count += 1;
                return Some(CalcValue::new(1.0, Kind::Unit(unit.clone())));
            }
        }
        if units::by_name(name).is_some() {
            return None;
        }
        let definition = currency::by_name(name)?;
        let amount = self.number_at(self.position + 1)?;
        self.position += 2;
        self.record_currency(&definition.code);
        self.dimension_count += 1;
        Some(CalcValue::new(amount, Kind::Currency(definition.clone())))
    }

    fn comparable(&mut self, value: &CalcValue, reference: &CalcValue) -> Option<f64> {
        if value.is_boolean || reference.is_boolean {
            return None;
        }
        match (&reference.kind, &value.kind) {
            (Kind::Scalar, Kind::Scalar) => Some(value.effective()),
            (Kind::Unit(target), Kind::Unit(source)) => {
                if !target.is_compatible(source) {
                    return self.fail_comparison();
                }
                self.converted_measurement(value.effective(), source, target)
            }
            (Kind::Currency(target), Kind::Currency(source)) => {
                self.converted_currency(value.effective(), source, target)
            }
            _ => self.fail_comparison(),
        }
    }

    fn fail_comparison(&mut self) -> Option<f64> {
        self.issue = Some("Cannot compare values with different dimensions.".into());
        None
    }

    fn parse_function(&mut self, name: &str) -> Option<CalcValue> {
        self.position += 2;
        let mut values: Vec<CalcValue> = Vec::new();
        loop {
            let end = self.argument_end()?;
            let value = self.parse_scope(end)?;
            if value.is_boolean {
                return None;
            }
            values.push(value);
            self.position = end + 1;
            if self.tokens[end].is_op(CalcOperator::Close) {
                break;
            }
        }
        self.operation_count += 1;
        let first = values[0].clone();
        let keeps_unit = math::keeps_unit(name);
        let mut amounts: Vec<f64> = Vec::new();
        for (index, value) in values.iter().enumerate() {
            if name == "round" && index == 1 {
                if !value.is_scalar() {
                    return None;
                }
                amounts.push(value.effective());
            } else if keeps_unit {
                amounts.push(self.comparable(value, &first)?);
            } else {
                if !value.is_scalar() {
                    return None;
                }
                amounts.push(value.effective());
            }
        }
        let result = math::evaluate(name, &amounts)?;
        Some(CalcValue::new(result, if keeps_unit { first.kind } else { Kind::Scalar }))
    }

    fn parse_grouped(&mut self) -> Option<CalcValue> {
        let close = self.matching_parenthesis()?;
        self.position += 1;
        let value = self.parse_scope(close)?;
        self.position = close + 1;
        Some(value)
    }

    /// A group or argument is its own conversion scope, so `(20 sgd to usd) * 30` converts first.
    fn parse_scope(&mut self, end: usize) -> Option<CalcValue> {
        let target = quantity::conversion_target(self.tokens, self.position, end);
        let value = self.parse_scoped_value(target.as_ref().map_or(end, |t| t.0))?;
        self.position = end;
        let Some((_, name)) = target else { return Some(value) };
        self.operation_count += 1;
        self.converted(&value, &name)
    }

    /// A lone unit or currency implies an amount of 1, the way `eur to usd` already does.
    fn parse_scoped_value(&mut self, end: usize) -> Option<CalcValue> {
        if end == self.position + 1 {
            if let CalcToken::Ident(name) = &self.tokens[self.position] {
                if let Some(kind) = self.dimension_named(&name.clone()) {
                    self.position = end;
                    self.dimension_count += 1;
                    return Some(CalcValue::new(1.0, kind));
                }
            }
        }
        if self.position < end && matches!(self.tokens[self.position], CalcToken::Ident(_)) {
            if let Some(unit) = unit_expression::parse(&self.tokens[self.position..end]) {
                self.position = end;
                self.dimension_count += 1;
                if unit.currency.is_some() {
                    self.used_currency_rate = true;
                }
                return Some(CalcValue::new(1.0, Kind::Unit(unit)));
            }
        }
        let value = self.parse_expression(0)?;
        (self.position == end).then_some(value)
    }

    /// `100 / s` is one second, as `(s)` is; only here, so `m s` keeps meaning a unit pair.
    fn is_after_division(&self) -> bool {
        self.position > 0 && self.tokens[self.position - 1].is_op(CalcOperator::Divide)
    }

    fn argument_end(&self) -> Option<usize> {
        let mut depth = 0;
        for index in self.position..self.tokens.len() {
            match &self.tokens[index] {
                CalcToken::Op(CalcOperator::Open) => depth += 1,
                CalcToken::Op(CalcOperator::Close) => {
                    if depth == 0 {
                        return Some(index);
                    }
                    depth -= 1;
                }
                CalcToken::Comma if depth == 0 => return Some(index),
                _ => {}
            }
        }
        None
    }

    fn matching_parenthesis(&self) -> Option<usize> {
        if !self.current_is(CalcOperator::Open) {
            return None;
        }
        let mut depth = 0;
        for index in self.position..self.tokens.len() {
            if self.tokens[index].is_op(CalcOperator::Open) {
                depth += 1;
            }
            if self.tokens[index].is_op(CalcOperator::Close) {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
        }
        None
    }

    pub fn converted(&mut self, value: &CalcValue, target_name: &str) -> Option<CalcValue> {
        match &value.kind {
            Kind::Scalar => None,
            Kind::Unit(from) => {
                if let Some(to) = units::by_name(target_name).cloned().or_else(|| compound_target(target_name)) {
                    if !from.is_compatible(&to) && units::reciprocal(from, &to, value.is_fuel_ratio) {
                        let output = units::reciprocal_value(value.effective(), from, &to)?;
                        return Some(CalcValue::new(output, Kind::Unit(to)));
                    }
                    if !from.is_compatible(&to) {
                        if let Some(output) = units::arc_value(value.effective(), from, &to) {
                            return Some(CalcValue::new(output, Kind::Unit(to)));
                        }
                    }
                    if !from.is_compatible(&to) {
                        return self.fail(format!(
                            "Cannot convert {} to {}.",
                            from.category.display_name(),
                            to.category.display_name()
                        ));
                    }
                    let output = self.converted_measurement(value.effective(), from, &to)?;
                    if !output.is_finite() {
                        return None;
                    }
                    return Some(CalcValue::new(output, Kind::Unit(to)));
                }
                if currency::by_name(target_name).is_some() {
                    return self.fail(format!(
                        "Cannot convert {} to {}.",
                        from.category.display_name(),
                        currency::CATEGORY_NAME
                    ));
                }
                None
            }
            Kind::Currency(from) => {
                if let Some(to) = currency::by_name(target_name) {
                    let output = self.converted_currency(value.amount, from, to)?;
                    return Some(CalcValue::new(output, Kind::Currency(to.clone())));
                }
                if let Some(to) = units::by_name(target_name) {
                    return self.fail(format!(
                        "Cannot convert {} to {}.",
                        currency::CATEGORY_NAME,
                        to.category.display_name()
                    ));
                }
                None
            }
        }
    }

    fn converted_measurement(&mut self, amount: f64, from: &Unit, to: &Unit) -> Option<f64> {
        let mut amount = amount;
        if let (Some(source), Some(target)) = (&from.currency, &to.currency) {
            if source != target {
                let factor = self.converted_currency(1.0, source, target)?;
                let dimension = from.dimension()?;
                amount *= factor.powf(dimension.currency);
            }
        }
        Some(quantity::convert_unit(amount, from, to))
    }

    fn dimension_named(&mut self, name: &str) -> Option<Kind> {
        if let Some(unit) = units::by_name(name) {
            return Some(Kind::Unit(unit.clone()));
        }
        let definition = currency::by_name(name)?;
        self.record_currency(&definition.code);
        Some(Kind::Currency(definition.clone()))
    }

    fn converted_currency(&mut self, amount: f64, from: &CurrencyDef, to: &CurrencyDef) -> Option<f64> {
        self.record_currency(&from.code);
        self.record_currency(&to.code);
        if from.code == to.code {
            return Some(amount);
        }
        let Some(rates) = self.rates else {
            self.issue = Some("Exchange rates unavailable — check your connection.".into());
            return None;
        };
        if rates.rate(&from.code).is_none() {
            self.issue = Some(format!("No exchange rate for {}.", from.code));
            return None;
        }
        if rates.rate(&to.code).is_none() {
            self.issue = Some(format!("No exchange rate for {}.", to.code));
            return None;
        }
        rates.convert(amount, &from.code, &to.code)
    }

    fn record_currency(&mut self, code: &str) {
        self.used_currency = true;
        if !self.currency_codes.iter().any(|c| c == code) {
            self.currency_codes.push(code.to_string());
        }
    }

    fn number_at(&self, index: usize) -> Option<f64> {
        quantity::number_value(self.tokens.get(index)?)
    }

    fn starts_quantity(&self, token: Option<&CalcToken>) -> bool {
        match token {
            Some(CalcToken::Number(_)) | Some(CalcToken::CompactNumber(_)) | Some(CalcToken::IntLiteral(..)) => true,
            Some(CalcToken::Ident(name)) => {
                units::by_name(name).is_none()
                    && currency::by_name(name).is_some()
                    && self.number_at(self.position + 1).is_some()
            }
            _ => false,
        }
    }

    fn fail<T>(&mut self, message: String) -> Option<T> {
        self.issue = Some(message);
        None
    }
}

fn arithmetic_unit(kind: &Kind) -> Option<Unit> {
    match kind {
        Kind::Unit(unit) => Some(unit.clone()),
        Kind::Currency(currency) => unit_expression::named(&currency.code.to_lowercase()),
        Kind::Scalar => None,
    }
}

fn finite_division(numerator: f64, denominator: f64, kind: Kind) -> Option<CalcValue> {
    let output = numerator / denominator;
    output.is_finite().then(|| CalcValue::new(output, kind))
}

fn compound_target(name: &str) -> Option<Unit> {
    if !name.contains(' ') {
        return None;
    }
    let tokens = tokenizer::tokenize(name)?;
    unit_expression::parse(&tokens)
}

#[allow(dead_code)]
const _DIM_CHECK: CalcDimension = dim!(currency: 1);
