// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcSubstance.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Cooking ingredients between weight and volume: `1 cup of flour in grams`, `density of honey`.

use super::formatter;
use super::parser::CalcExpressionParser;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::text::capitalized;
use super::types::{CalcToken, Kind, UnitCategory};
use super::units;

/// Grams per US cup, from USDA FoodData Central's household measures; the only curated data here.
const GRAMS_PER_CUP: &[(&str, f64)] = &[
    ("water", 236.5882365),
    ("milk", 244.0),
    ("buttermilk", 245.0),
    ("heavy cream", 238.0),
    ("cream", 238.0),
    ("sour cream", 230.0),
    ("yogurt", 245.0),
    ("yoghurt", 245.0),
    ("cream cheese", 232.0),
    ("flour", 125.0),
    ("all purpose flour", 125.0),
    ("bread flour", 137.0),
    ("whole wheat flour", 120.0),
    ("sugar", 200.0),
    ("granulated sugar", 200.0),
    ("white sugar", 200.0),
    ("brown sugar", 220.0),
    ("powdered sugar", 120.0),
    ("icing sugar", 120.0),
    ("butter", 227.0),
    ("honey", 339.0),
    ("maple syrup", 315.0),
    ("molasses", 337.0),
    ("corn syrup", 328.0),
    ("oil", 218.0),
    ("vegetable oil", 218.0),
    ("olive oil", 216.0),
    ("coconut oil", 218.0),
    ("shortening", 205.0),
    ("lard", 205.0),
    ("salt", 292.0),
    ("baking soda", 220.8),
    ("baking powder", 220.8),
    ("cocoa", 86.0),
    ("cocoa powder", 86.0),
    ("cornstarch", 128.0),
    ("oats", 81.0),
    ("rolled oats", 81.0),
    ("rice", 185.0),
    ("white rice", 185.0),
    ("brown rice", 190.0),
    ("quinoa", 170.0),
    ("lentils", 192.0),
    ("peanut butter", 258.0),
    ("chocolate chips", 168.0),
    ("raisins", 145.0),
    ("almonds", 143.0),
    ("walnuts", 117.0),
    ("shredded cheese", 113.0),
    ("parmesan", 100.0),
    ("mayonnaise", 220.0),
    ("ketchup", 240.0),
];

const CUP_MILLILITERS: f64 = 236.5882365;

fn grams_per_cup(name: &str) -> Option<f64> {
    GRAMS_PER_CUP.iter().find(|(n, _)| *n == name).map(|(_, g)| *g)
}

fn is_ingredient_word(token: &CalcToken) -> bool {
    token.ident_name().is_some_and(|name| GRAMS_PER_CUP.iter().any(|(n, _)| n.split(' ').any(|w| w == name)))
}

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !tokens.iter().any(is_ingredient_word) {
        return None;
    }
    density(tokens, query).or_else(|| converted(tokens, query))
}

/// The ingredient that `tokens[..end]` ends with, longest name first, and where it starts.
fn ingredient(tokens: &[CalcToken], begin: usize, end: usize) -> Option<(String, usize)> {
    let available = end - begin;
    for length in (1..=available.min(3)).rev() {
        let start = end - length;
        let names: Vec<&str> = tokens[start..end].iter().filter_map(|t| t.ident_name()).collect();
        let name = names.join(" ");
        if names.len() == length && grams_per_cup(&name).is_some() {
            return Some((name, start));
        }
    }
    None
}

// MARK: - Density

fn density(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let name = if tokens.first().is_some_and(|t| t.is_ident("density"))
        && tokens.len() > 2
        && tokens[1].is_ident("of")
    {
        let (name, start) = ingredient(tokens, 2, tokens.len())?;
        if start != 2 {
            return None;
        }
        name
    } else if tokens.last().is_some_and(|t| t.is_ident("density")) {
        let (name, start) = ingredient(tokens, 0, tokens.len() - 1)?;
        if start != 0 {
            return None;
        }
        name
    } else {
        return None;
    };
    let grams = grams_per_cup(&name)?;
    let text = format!("{} g/cm³", formatter::display(grams / CUP_MILLILITERS));
    Some(CalcResult::badged(query, &capitalized(&name), "Density", Payload::text(text)).chaining(false))
}

// MARK: - Weight and volume

/// `1 cup of flour in grams`, `200 g butter in cups`: the ingredient sits between amount and target.
fn converted(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let n = tokens.len();
    if n < 4 {
        return None;
    }
    let target_name = tokens[n - 1].ident_name()?;
    if !units::is_connector(&tokens[n - 2]) {
        return None;
    }
    let target = units::by_name(target_name).or_else(|| units::by_name(&target_name.to_lowercase()))?;
    let (name, start) = ingredient(tokens, 0, n - 2)?;
    let grams = grams_per_cup(&name)?;
    let mut amount_tokens = &tokens[..start];
    if amount_tokens.last().is_some_and(|t| t.is_ident("of")) {
        amount_tokens = &amount_tokens[..amount_tokens.len() - 1];
    }
    let amount = CalcExpressionParser::value(amount_tokens)?;
    let Kind::Unit(source) = &amount.kind else { return None };
    let grams_per_milliliter = grams / CUP_MILLILITERS;
    let output = match (source.category, target.category) {
        (UnitCategory::Volume, UnitCategory::Weight) => {
            let milliliters = amount.amount * source.factor * 1e6;
            milliliters * grams_per_milliliter / 1000.0 / target.factor
        }
        (UnitCategory::Weight, UnitCategory::Volume) => {
            let milliliters = amount.amount * source.factor * 1000.0 / grams_per_milliliter;
            milliliters / 1e6 / target.factor
        }
        (UnitCategory::Volume, UnitCategory::Volume) | (UnitCategory::Weight, UnitCategory::Weight) => {
            quantity::convert_unit(amount.amount, source, target)
        }
        _ => return None,
    };
    if !output.is_finite() {
        return None;
    }
    let _ = query;
    Some(CalcResult::badged(
        format!("{} {} {name}", formatter::display(amount.amount), source.symbol),
        &capitalized(&name),
        &target.name,
        Payload::measurement(output, target),
    ))
}
