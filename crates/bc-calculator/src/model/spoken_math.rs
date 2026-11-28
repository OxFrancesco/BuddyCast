// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcSpokenMath.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Math asked in words: `is 97 prime`, `5 choose 3`, `6 is to 600 as 8 is to what`.

use super::math;
use super::parser::CalcExpressionParser;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::types::{operands, pat, CalcOperator, CalcToken};

type Pattern = Vec<Option<CalcToken>>;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let mentions = tokens.iter().any(|t| t.ident_name().is_some_and(|n| KEYWORDS.contains(&n)));
    if !mentions {
        return None;
    }
    remainder(tokens, query)
        .or_else(|| prime(tokens, query))
        .or_else(|| clamp(tokens, query))
        .or_else(|| root(tokens, query))
        .or_else(|| proportion(tokens, query))
        .or_else(|| combinatorics(tokens, query))
        .or_else(|| logarithm(tokens, query))
        .or_else(|| multiplier(tokens, query))
}

const KEYWORDS: &[&str] = &[
    "remainder", "prime", "clamp", "root", "to", "choose", "combination", "combinations", "permutation",
    "permutations", "logarithm", "log", "what", "multiplier",
];

fn first_match(tokens: &[CalcToken], patterns: &[Pattern]) -> Option<Vec<Vec<CalcToken>>> {
    patterns.iter().find_map(|pattern| operands(tokens, pattern))
}

/// `(a) op (b)` through the typed parser, so units survive or cancel exactly as typed.
fn combined(a: &[CalcToken], op: CalcOperator, b: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = vec![CalcToken::Op(CalcOperator::Open)];
    out.extend_from_slice(a);
    out.extend([CalcToken::Op(CalcOperator::Close), CalcToken::Op(op), CalcToken::Op(CalcOperator::Open)]);
    out.extend_from_slice(b);
    out.push(CalcToken::Op(CalcOperator::Close));
    out
}

// MARK: - Remainder

fn remainder(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let parts = operands(tokens, &pat!["remainder", "of", _, /, _])?;
    let dividend = CalcExpressionParser::scalar(&parts[0])?;
    let divisor = CalcExpressionParser::scalar(&parts[1])?;
    if divisor == 0.0 {
        return None;
    }
    let result = dividend % divisor;
    result.is_finite().then(|| CalcResult::phrase(query, Payload::number(result), "Remainder"))
}

// MARK: - Primality

fn prime(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let patterns = [
        pat!["is", _, "a", "prime", "number"],
        pat!["is", _, "a", "prime"],
        pat!["is", _, "prime"],
        pat!["is", "prime", _],
    ];
    let parts = first_match(tokens, &patterns)?;
    let value = CalcExpressionParser::scalar(&parts[0])?;
    if !(value >= 0.0 && value.round() == value && value <= 9_007_199_254_740_992.0) {
        return None;
    }
    let text = if is_prime(value as u64) { "true" } else { "false" };
    Some(CalcResult::phrase(query, Payload::text(text), "Prime Number").chaining(false))
}

/// Miller–Rabin with the bases that are deterministic for every 64-bit integer.
fn is_prime(n: u64) -> bool {
    const BASES: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    if n < 2 {
        return false;
    }
    for base in BASES {
        if n % base == 0 {
            return n == base;
        }
    }
    let mut odd = n - 1;
    let mut twos = 0;
    while odd % 2 == 0 {
        odd /= 2;
        twos += 1;
    }
    'witnesses: for base in BASES {
        let mut x = power(base, odd, n);
        if x == 1 || x == n - 1 {
            continue;
        }
        for _ in 1..twos {
            x = multiply(x, x, n);
            if x == n - 1 {
                continue 'witnesses;
            }
        }
        return false;
    }
    true
}

fn multiply(a: u64, b: u64, m: u64) -> u64 {
    ((a as u128 * b as u128) % m as u128) as u64
}

fn power(base: u64, exponent: u64, m: u64) -> u64 {
    let mut result = 1u64;
    let mut base = base % m;
    let mut exponent = exponent;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = multiply(result, base, m);
        }
        base = multiply(base, base, m);
        exponent >>= 1;
    }
    result
}

// MARK: - Clamp

fn clamp(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !tokens.first().is_some_and(|t| t.is_ident("clamp")) {
        return None;
    }
    let parts: Vec<Vec<CalcToken>> = if let Some(matched) = first_match(
        tokens,
        &[pat!["clamp", _, "between", _, "and", _], pat!["clamp", _, "from", _, "to", _]],
    ) {
        matched
    } else if tokens.len() == 4 && tokens[1..].iter().all(|t| quantity::number_value(t).is_some()) {
        tokens[1..].iter().map(|t| vec![t.clone()]).collect()
    } else {
        return None;
    };
    let span = CalcExpressionParser::value(&combined(&parts[2], CalcOperator::Subtract, &parts[1]))?;
    if span.amount < 0.0 {
        return None;
    }
    let mut call = vec![CalcToken::ident("max"), CalcToken::Op(CalcOperator::Open)];
    call.extend_from_slice(&parts[1]);
    call.extend([CalcToken::Comma, CalcToken::ident("min"), CalcToken::Op(CalcOperator::Open)]);
    call.extend_from_slice(&parts[0]);
    call.push(CalcToken::Comma);
    call.extend_from_slice(&parts[2]);
    call.extend([CalcToken::Op(CalcOperator::Close), CalcToken::Op(CalcOperator::Close)]);
    let clamped = CalcExpressionParser::value(&call)?;
    Some(CalcResult::phrase(query, Payload::quantity(&clamped), "Clamped").currency(clamped.is_currency()))
}

// MARK: - Roots

/// `5 root of 100` is the fifth root; the parser already reads the `root 5 of 100` order.
fn root(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let parts = operands(tokens, &pat![_, "root", "of", _])?;
    let degree = CalcExpressionParser::scalar(&parts[0])?;
    if !(degree >= 2.0 && degree.round() == degree) {
        return None;
    }
    let value = CalcExpressionParser::scalar(&parts[1])?;
    let result = math::evaluate("root", &[value, degree])?;
    Some(CalcResult::phrase(query, Payload::number(result), "Root"))
}

// MARK: - Proportions

/// `a : b = x : d` solved for the missing term, typed so `6 km is to 600 km as what is to 8 kg`.
fn proportion(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let missing_third = [
        pat![_, "is", "to", _, "as", "what", "is", "to", _],
        pat![_, "to", _, "as", "what", "to", _],
        pat![_, "to", _, "is", "what", "to", _],
    ];
    let missing_fourth = [
        pat![_, "is", "to", _, "as", _, "is", "to", "what"],
        pat![_, "to", _, "as", _, "to", "what"],
        pat![_, "to", _, "is", _, "to", "what"],
    ];
    use CalcOperator::{Divide, Multiply};
    let product = if let Some(parts) = first_match(tokens, &missing_third) {
        combined(&combined(&parts[0], Multiply, &parts[2]), Divide, &parts[1])
    } else if let Some(parts) = first_match(tokens, &missing_fourth) {
        combined(&combined(&parts[1], Multiply, &parts[2]), Divide, &parts[0])
    } else {
        return None;
    };
    let value = CalcExpressionParser::value(&product)?;
    if !value.amount.is_finite() {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::quantity(&value), "Proportion").currency(value.is_currency()))
}

// MARK: - Combinations and permutations

fn combinatorics(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    // A phrase shape, whether it counts combinations, and whether it names `k` before `n`.
    let shapes: [(Pattern, bool, bool); 7] = [
        (pat![_, "combinations", "of", _], true, true),
        (pat![_, "combination", "of", _], true, true),
        (pat![_, "permutations", "of", _], false, true),
        (pat![_, "permutation", "of", _], false, true),
        (pat![_, "choose", _], true, false),
        (pat![_, "combination", _], true, false),
        (pat![_, "permutation", _], false, false),
    ];
    for (pattern, combination, count_first) in shapes {
        let Some(parts) = operands(tokens, &pattern) else { continue };
        let (n_tokens, k_tokens) = if count_first { (&parts[1], &parts[0]) } else { (&parts[0], &parts[1]) };
        let n = CalcExpressionParser::scalar(n_tokens)?;
        let k = CalcExpressionParser::scalar(k_tokens)?;
        let count = arrangements(n, k, combination)?;
        let badge = if combination { "Combinations" } else { "Permutations" };
        return Some(CalcResult::phrase(query, Payload::number(count), badge));
    }
    None
}

/// `nCk` or `nPk` by running product, so neither ever forms a factorial larger than its answer.
fn arrangements(n: f64, k: f64, combination: bool) -> Option<f64> {
    if !(n.round() == n && k.round() == k && k >= 0.0 && n >= k && n <= 1e15) {
        return None;
    }
    let steps = if combination { k.min(n - k) } else { k };
    let mut result = 1.0;
    let mut step = 0.0;
    while step < steps {
        result *= n - step;
        if combination {
            result /= step + 1.0;
        }
        if !result.is_finite() {
            return None;
        }
        step += 1.0;
    }
    Some(if combination { result.round() } else { result })
}

// MARK: - Logarithms

fn logarithm(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let value_first = [
        pat!["logarithm", _, "base", _],
        pat!["logarithm", "of", _, "to", "base", _],
        pat!["logarithm", "of", _, "with", "base", _],
        pat![_, "is", _, ^, "what"],
        pat![_, "is", _, "to", "what", "power"],
    ];
    let base_first = [
        pat!["logarithm", "base", _, "of", _],
        pat!["log", "base", _, "of", _],
        pat!["logarithm", _, "of", _],
        pat![_, "to", "what", "power", "is", _],
        pat![_, "to", "what", ^, "is", _],
        pat![_, "with", "what", "power", "is", _],
        pat![_, "with", "what", ^, "is", _],
    ];
    let mut candidates: Vec<(Vec<CalcToken>, Vec<CalcToken>)> = Vec::new();
    for pattern in &value_first {
        if let Some(parts) = operands(tokens, pattern) {
            candidates.push((parts[0].clone(), parts[1].clone()));
        }
    }
    for pattern in &base_first {
        if let Some(parts) = operands(tokens, pattern) {
            candidates.push((parts[1].clone(), parts[0].clone()));
        }
    }
    let result = candidates.iter().find_map(|(value, base)| {
        let value = CalcExpressionParser::scalar(value)?;
        let base = CalcExpressionParser::scalar(base)?;
        math::evaluate("log", &[value, base])
    })?;
    Some(CalcResult::phrase(query, Payload::number(result), "Logarithm"))
}

// MARK: - Multipliers

fn multiplier(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !tokens.iter().any(|t| t.is_ident("multiplier")) {
        return None;
    }
    let leads: [&[&str]; 3] = [&["as", "multiplier"], &["as", "a", "multiplier"], &["is", "what", "multiplier"]];
    let relations: [(&str, fn(f64) -> f64); 3] = [("of", |r| r), ("on", |r| r - 1.0), ("off", |r| 1.0 - r)];
    for lead in leads {
        let lead_tokens: Vec<Option<CalcToken>> = lead.iter().map(|w| Some(CalcToken::ident(w))).collect();
        for (relation, adjust) in relations {
            let mut pattern: Pattern = vec![None];
            pattern.extend(lead_tokens.clone());
            pattern.push(Some(CalcToken::ident(relation)));
            pattern.push(None);
            let Some(parts) = operands(tokens, &pattern) else { continue };
            let Some(ratio) = CalcExpressionParser::scalar(&combined(&parts[0], CalcOperator::Divide, &parts[1]))
            else {
                continue;
            };
            return multiplier_card(adjust(ratio), query);
        }
        let mut pattern: Pattern = vec![None, Some(CalcToken::ident("to")), None];
        pattern.extend(lead_tokens);
        let Some(parts) = operands(tokens, &pattern) else { continue };
        let Some(ratio) = CalcExpressionParser::scalar(&combined(&parts[1], CalcOperator::Divide, &parts[0])) else {
            continue;
        };
        return multiplier_card(ratio, query);
    }
    None
}

pub fn multiplier_card(value: f64, query: &str) -> Option<CalcResult> {
    if !value.is_finite() {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::number_with_suffix(value, "x"), "Multiplier").chaining(false))
}
