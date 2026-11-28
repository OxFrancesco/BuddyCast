// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcUnits.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::parser::CalcExpressionParser;
use super::types::{dim, CalcDimension, CalcToken, Unit, UnitCategory};
use super::unit_catalog;

static BY_NAME: LazyLock<HashMap<String, Unit>> = LazyLock::new(unit_catalog::make_index);

pub fn by_name(name: &str) -> Option<&'static Unit> {
    BY_NAME.get(name)
}

static BASE_UNITS: LazyLock<HashMap<CalcDimension, Unit>> = LazyLock::new(|| {
    let mut units = HashMap::new();
    for name in [
        "m", "kg", "s", "m2", "m3", "b", "m/s", "pa", "bps", "m/s2", "n", "j", "w", "hz", "a", "v", "ohm",
        "as", "m3/s", "px", "px2", "ppi", "farad", "henry", "siemens", "wb", "tesla", "mol",
    ] {
        if let Some(unit) = by_name(name) {
            if let Some(dimension) = unit.category.dimension() {
                units.insert(dimension, unit.clone());
            }
        }
    }
    units
});

pub fn base_unit(dimension: &CalcDimension) -> Option<&'static Unit> {
    BASE_UNITS.get(dimension)
}

pub fn product_unit(lhs: &Unit, rhs: &Unit) -> Option<Unit> {
    let (measure, duration) = if lhs.category == UnitCategory::Time { (rhs, lhs) } else { (lhs, rhs) };
    if duration.category != UnitCategory::Time {
        return None;
    }
    if let Some(accrued) = accrued_unit(measure) {
        return Some(accrued);
    }
    if duration.factor < 60.0 {
        return None;
    }
    match measure.category {
        UnitCategory::Power => by_name(if measure.factor >= 1000.0 { "kwh" } else { "wh" }).cloned(),
        UnitCategory::ElectricCurrent => by_name(if measure.factor <= 0.001 { "mah" } else { "ah" }).cloned(),
        _ => None,
    }
}

/// A rate over time accrues in its own numerator, so `60 mph * 2 h` is miles rather than meters.
fn accrued_unit(rate: &Unit) -> Option<Unit> {
    let symbol = rate.symbol.replace('²', "2").replace('³', "3");
    let numerator = match symbol.as_str() {
        "mph" => "mi".to_string(),
        "kn" => "nmi".to_string(),
        _ => symbol.split('/').find(|s| !s.is_empty())?.to_string(),
    };
    if numerator == symbol {
        return None;
    }
    let unit = by_name(&numerator).or_else(|| by_name(&numerator.to_lowercase()))?;
    let rate_dimension = rate.dimension()?;
    let unit_dimension = unit.dimension()?;
    (unit_dimension == rate_dimension.adding(&dim!(time: 1), 1.0)).then(|| unit.clone())
}

#[derive(Clone, Debug)]
pub enum ConversionParse {
    Value { input: f64, from: Unit, to: Unit, output: f64 },
    Mismatch { from: Unit, to: Unit },
}

/// A keyword-less conversion to a curated counterpart; `compound` asks for feet+inches.
pub struct BareConversion {
    pub input: f64,
    pub from: Unit,
    pub to: Unit,
    pub output: f64,
    pub compound: bool,
}

/// `expr unit (to|in|->) unit`. Matching the last position lets "in" double as inches.
pub fn parse_conversion(tokens: &[CalcToken]) -> Option<ConversionParse> {
    let n = tokens.len();
    if n < 3 || !is_connector(&tokens[n - 2]) {
        return None;
    }
    let to = by_name(tokens[n - 1].ident_name()?)?.clone();
    let from = by_name(tokens[n - 3].ident_name()?)?.clone();

    let value_tokens = &tokens[..n - 3];
    let input = if value_tokens.is_empty() { 1.0 } else { CalcExpressionParser::scalar(value_tokens)? };

    if from.category != to.category && reciprocal(&from, &to, false) {
        let output = reciprocal_value(input, &from, &to)?;
        return Some(ConversionParse::Value { input, from, to, output });
    }
    if let Some(output) = arc_value(input, &from, &to) {
        return Some(ConversionParse::Value { input, from, to, output });
    }
    if from.category != to.category {
        return Some(ConversionParse::Mismatch { from, to });
    }
    let output = (input * from.factor + from.offset - to.offset) / to.factor;
    if !output.is_finite() {
        return None;
    }
    Some(ConversionParse::Value { input, from, to, output })
}

const SPEED: CalcDimension = dim!(length: 1, time: -1);
const PACE: CalcDimension = dim!(length: -1, time: 1);

/// `30 mpg to l/100km`, `10 km/h to min/km`; area shares fuel's dimension, so fuel goes by name.
pub fn reciprocal(from: &Unit, to: &Unit, fuel_ratio: bool) -> bool {
    let (Some(lhs), Some(rhs)) = (from.dimension(), to.dimension()) else { return false };
    if is_fuel(to) && (is_fuel(from) || fuel_ratio) {
        return lhs.adding(&rhs, 1.0) == CalcDimension::SCALAR;
    }
    (lhs == SPEED && rhs == PACE) || (lhs == PACE && rhs == SPEED)
}

fn is_fuel(unit: &Unit) -> bool {
    unit.category == UnitCategory::FuelEconomy || unit.category == UnitCategory::FuelConsumption
}

/// A nautical mile is an arcminute of latitude: `4° in nmi`.
pub fn arc_value(amount: f64, from: &Unit, to: &Unit) -> Option<f64> {
    let meters_per_radian = 1852.0 * 10800.0 / std::f64::consts::PI;
    if from.category == UnitCategory::Angle && to.symbol == "nmi" {
        return Some(amount * from.factor * meters_per_radian / to.factor);
    }
    if from.symbol == "nmi" && to.category == UnitCategory::Angle {
        return Some(amount * from.factor / meters_per_radian / to.factor);
    }
    None
}

pub fn reciprocal_value(amount: f64, from: &Unit, to: &Unit) -> Option<f64> {
    let base = amount * from.factor;
    if base == 0.0 {
        return None;
    }
    let output = 1.0 / base / to.factor;
    output.is_finite().then_some(output)
}

/// `day s` → `1 day` in `s`. Same category only, so two-word searches don't produce a card.
pub fn parse_unit_pair_conversion(tokens: &[CalcToken]) -> Option<ConversionParse> {
    if tokens.len() != 2 {
        return None;
    }
    let from = by_name(tokens[0].ident_name()?)?.clone();
    let to = by_name(tokens[1].ident_name()?)?.clone();
    if from.category != to.category {
        return None;
    }
    let output = (from.factor + from.offset - to.offset) / to.factor;
    if !output.is_finite() {
        return None;
    }
    Some(ConversionParse::Value { input: 1.0, from, to, output })
}

/// `expr unit` with no connector. A spaced `k` is excluded, so `5 k` stays an app search.
pub fn parse_bare_conversion(tokens: &[CalcToken]) -> Option<BareConversion> {
    let n = tokens.len();
    if n < 2 {
        return None;
    }
    let from_name = tokens[n - 1].ident_name()?;
    if from_name == "k" {
        return None;
    }
    let from = by_name(from_name)?.clone();
    let (target, compound) = auto_target(&from.symbol)?;
    let to = by_name(target)?.clone();
    let input = CalcExpressionParser::scalar(&tokens[..n - 1])?;
    let output = (input * from.factor + from.offset - to.offset) / to.factor;
    if !output.is_finite() {
        return None;
    }
    Some(BareConversion { input, from, to, output, compound })
}

pub fn is_connector(token: &CalcToken) -> bool {
    match token {
        CalcToken::Arrow => true,
        CalcToken::Ident(name) => name == "to" || name == "in" || name == "as",
        _ => false,
    }
}

/// Keyword-less counterpart per unit; only `m→ft` is compound.
pub fn auto_target(symbol: &str) -> Option<(&'static str, bool)> {
    let target = match symbol {
        "mm" => "in",
        "cm" => "in",
        "m" => return Some(("ft", true)),
        "km" => "mi",
        "dm" => "cm",
        "in" => "cm",
        "ft" => "m",
        "yd" => "m",
        "mi" => "km",
        "mg" => "g",
        "g" => "oz",
        "kg" => "lb",
        "oz" => "g",
        "lb" => "kg",
        "°C" => "f",
        "°F" => "c",
        "K" => "c",
        "ms" => "s",
        "s" => "ms",
        "min" => "s",
        "hr" => "min",
        "day" => "hr",
        "week" => "day",
        "mo" => "day",
        "yr" => "day",
        "workdays" => "hr",
        "mm²" => "in2",
        "cm²" => "in2",
        "m²" => "ft2",
        "km²" => "mi2",
        "in²" => "cm2",
        "ft²" => "m2",
        "yd²" => "m2",
        "mi²" => "km2",
        "acre" => "m2",
        "ha" => "acre",
        "dm²" => "cm2",
        "mL" => "floz",
        "L" => "gal",
        "cup" => "ml",
        "tbsp" => "ml",
        "tsp" => "ml",
        "gal" => "l",
        "qt" => "l",
        "pt" => "ml",
        "fl oz" => "ml",
        "cL" => "ml",
        "dL" => "ml",
        "mm³" => "ml",
        "cm³" => "ml",
        "dm³" => "l",
        "m³" => "l",
        "in³" => "ml",
        "ft³" => "l",
        "yd³" => "l",
        "L/s" => "l/min",
        "L/min" => "l/h",
        "L/h" => "l/min",
        "m³/s" => "l/s",
        "m³/h" => "l/min",
        "gal/min" => "l/min",
        "mpg" => "km/l",
        "km/L" => "mpg",
        "bit" => "b",
        "B" => "bit",
        "kB" => "kib",
        "MB" => "mib",
        "GB" => "gib",
        "TB" => "tib",
        "PB" => "tb",
        "KiB" => "kb",
        "MiB" => "mb",
        "GiB" => "gb",
        "TiB" => "tb",
        "deg" => "rad",
        "rad" => "deg",
        "grad" => "deg",
        "turn" => "deg",
        "arcmin" => "deg",
        "arcsec" => "deg",
        "km/h" => "mph",
        "mph" => "kmh",
        "m/s" => "kmh",
        "kn" => "kmh",
        "ft/s" => "mph",
        "bar" => "psi",
        "psi" => "bar",
        "atm" => "psi",
        "mbar" => "psi",
        "kPa" => "psi",
        "hPa" => "psi",
        "mmHg" => "psi",
        "Torr" => "psi",
        "Mbps" => "kbps",
        "Gbps" => "mbps",
        "Kbps" => "bps",
        "bps" => "kbps",
        "Tbps" => "gbps",
        "Bps" => "bps",
        "kBps" => "kbps",
        "MBps" => "mbps",
        "GBps" => "gbps",
        "TBps" => "tbps",
        "Wh" => "kwh",
        "mWh" => "wh",
        "kWh" => "wh",
        "MWh" => "kwh",
        "W" => "kw",
        "mW" => "w",
        "kW" => "w",
        "MW" => "kw",
        "A" => "ma",
        "mA" => "a",
        "µA" => "ma",
        "MA" => "a",
        "V" => "mv",
        "mV" => "v",
        "kV" => "v",
        "MV" => "kv",
        "Ω" => "kohm",
        "mΩ" => "ohm",
        "kΩ" => "ohm",
        "MΩ" => "kohm",
        "As" => "ah",
        "Ah" => "mah",
        "mAh" => "ah",
        "MAh" => "ah",
        "px" => "rem",
        "rem" => "px",
        "em" => "px",
        "ppi" => "px/cm",
        "px/cm" => "ppi",
        "px/mm" => "ppi",
        "px/m" => "ppi",
        _ => return None,
    };
    Some((target, false))
}
