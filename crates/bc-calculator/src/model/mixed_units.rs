// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcMixedUnits.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! A quantity told in two units of one kind, the larger whole: `1.75 m to feet and inches`.

use super::formatter;
use super::types::{Unit, UnitCategory};
use super::units;

/// The (larger, smaller) units a target such as `feet and inches` names.
pub fn pair(target: &str) -> Option<(Unit, Unit)> {
    let names: Vec<&str> =
        target.split(' ').filter(|n| !n.is_empty() && *n != "and" && *n != "&").collect();
    if names.len() != 2 {
        return None;
    }
    let first = unit(names[0])?;
    let second = unit(names[1])?;
    if first.category != second.category
        || first.factor == second.factor
        || first.category == UnitCategory::Temperature
        || first.category == UnitCategory::Compound
    {
        return None;
    }
    Some(if first.factor > second.factor { (first, second) } else { (second, first) })
}

fn unit(name: &str) -> Option<Unit> {
    units::by_name(name).or_else(|| units::by_name(&name.to_lowercase())).cloned()
}

/// Durations keep whole smaller units, as `timespan` does; anything else keeps its fraction.
pub fn format(amount: f64, unit: &Unit, pair: &(Unit, Unit)) -> Option<String> {
    let (larger, smaller) = pair;
    let ratio = larger.factor / smaller.factor;
    let mut total = amount.abs() * unit.factor / smaller.factor;
    if !total.is_finite() {
        return None;
    }
    if unit.category == UnitCategory::Time {
        total = total.round();
    }
    let mut whole = (total / ratio).floor();
    let mut remainder = total - whole * ratio;
    if remainder < ratio * 1e-10 {
        remainder = 0.0;
    }
    // Display rounding can lift a remainder to a whole larger unit: 11.9999999999 in is a foot.
    if let Ok(shown) = formatter::copy_text(remainder).parse::<f64>() {
        if shown >= ratio {
            whole += 1.0;
            remainder = 0.0;
        }
    }
    let mut parts: Vec<String> = Vec::new();
    if whole > 0.0 {
        parts.push(format!("{} {}", formatter::display(whole), larger.symbol));
    }
    if remainder > 0.0 || parts.is_empty() {
        parts.push(format!("{} {}", formatter::display(remainder), smaller.symbol));
    }
    Some(format!("{}{}", if amount < 0.0 { "-" } else { "" }, parts.join(" ")))
}
