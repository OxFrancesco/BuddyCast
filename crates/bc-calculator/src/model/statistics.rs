// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcStatistics.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Reductions over a spoken list: `average of 10, 20 and 30`, `median of 3 km, 1 km, 2 km`.

use super::parser::CalcExpressionParser;
use super::result::{CalcResult, Payload};
use super::types::{CalcOperator, CalcToken};

/// Phrase, the function it lowers to, and the badge that names which reduction ran.
const STATISTICS: &[(&str, &str, &str)] = &[
    ("average of", "average", "Average"),
    ("avg of", "average", "Average"),
    ("mean of", "average", "Average"),
    ("midpoint between", "average", "Average"),
    ("midpoint of", "average", "Average"),
    ("halfway between", "average", "Average"),
    ("sum of", "sum", "Sum"),
    ("total of", "sum", "Sum"),
    ("min of", "min", "Minimum"),
    ("smaller of", "min", "Minimum"),
    ("lesser of", "min", "Minimum"),
    ("max of", "max", "Maximum"),
    ("larger of", "max", "Maximum"),
    ("greater of", "max", "Maximum"),
    ("median of", "median", "Median"),
    ("count of", "count", "Count"),
    ("standard deviation of", "stddev", "Standard Deviation"),
    ("std dev of", "stddev", "Standard Deviation"),
    ("stddev of", "stddev", "Standard Deviation"),
    ("gcd of", "gcd", "Result"),
    ("gcf of", "gcd", "Result"),
    ("greatest common divisor of", "gcd", "Result"),
    ("greatest common factor of", "gcd", "Result"),
    ("lcm of", "lcm", "Result"),
    ("lowest common multiple of", "lcm", "Result"),
    ("least common multiple of", "lcm", "Result"),
];

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if tokens.len() < 3 {
        return None;
    }
    let lead = tokens[0].ident_name()?;
    if !STATISTICS.iter().any(|(phrase, _, _)| phrase.split(' ').next() == Some(lead)) {
        return None;
    }
    for (phrase, function, badge) in STATISTICS {
        let head: Vec<&str> = phrase.split(' ').collect();
        if !(tokens.len() >= head.len() && head.iter().zip(tokens).all(|(w, t)| t.is_ident(w))) {
            continue;
        }
        let items = split_list(&tokens[head.len()..]);
        if items.len() < 2 {
            return None;
        }
        // Lowered to the function call, so a list keeps units exactly as `sum(…)` does.
        let mut call = vec![CalcToken::ident(function), CalcToken::Op(CalcOperator::Open)];
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                call.push(CalcToken::Comma);
            }
            call.extend_from_slice(item);
        }
        call.push(CalcToken::Op(CalcOperator::Close));
        let value = CalcExpressionParser::value(&call)?;
        return Some(CalcResult::phrase(query, Payload::quantity(&value), badge).currency(value.is_currency()));
    }
    None
}

/// Items split on top-level `,` or `and`, so `sum of 2*3, 4` stays two operands.
fn split_list(tokens: &[CalcToken]) -> Vec<Vec<CalcToken>> {
    let mut items: Vec<Vec<CalcToken>> = Vec::new();
    let mut current: Vec<CalcToken> = Vec::new();
    let mut depth = 0;
    for token in tokens {
        if token.is_op(CalcOperator::Open) {
            depth += 1;
        }
        if token.is_op(CalcOperator::Close) {
            depth -= 1;
        }
        if depth == 0 && (*token == CalcToken::Comma || token.is_ident("and")) {
            if current.is_empty() {
                return Vec::new();
            }
            items.push(std::mem::take(&mut current));
        } else {
            current.push(token.clone());
        }
    }
    if current.is_empty() {
        return Vec::new();
    }
    items.push(current);
    items
}
