// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcPercent.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Percentage phrasings the arithmetic parser misses: `20% off 500`, `50 as % of 200`.

use std::sync::LazyLock;

use super::currency;
use super::formatter;
use super::parser::CalcExpressionParser;
use super::result::{CalcResult, Payload};
use super::types::{operands, pat, CalcOperator, CalcToken, CalcValue};
use super::units;

type Pattern = Vec<Option<CalcToken>>;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let tokens = without_comment(tokens);
    if let Some((value, badge)) = adjusted(&tokens).or_else(|| rule_of_three_amount(&tokens)).or_else(|| with_tax(&tokens)) {
        return Some(CalcResult::phrase(query, Payload::quantity(&value), badge).currency(value.is_currency()));
    }
    if let Some((value, badge)) = percentage(&tokens).or_else(|| rule_of_three_percentage(&tokens)) {
        return Some(CalcResult::phrase(query, Payload::number_with_suffix(value, "%"), badge));
    }
    parse_ratio(&tokens, query)
}

/// A discount, tip or markup phrase's amount, unrounded, for a caller that shares it out.
pub fn amount(tokens: &[CalcToken]) -> Option<CalcValue> {
    adjusted(&without_comment(tokens)).map(|(value, _)| value)
}

fn word(text: &str) -> CalcToken {
    CalcToken::ident(text)
}

const PERCENT: CalcToken = CalcToken::Op(CalcOperator::Percent);

/// Words with a meaning of their own: a tip is the tip alone, and tax `in` a price is inside it.
const KEPT_WORDS: &[&str] = &["tip", "of", "on", "off", "is", "what", "with", "change", "increase", "decrease", "after"];

const TAX_WORDS: &[&str] = &["tax", "vat", "gst"];

/// Words that name a percentage without changing it: `20% discount off 100` is `20% off 100`.
fn without_comment(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let mut tokens = tokens.to_vec();
    if let Some(sales) = tokens.iter().position(|t| t.is_ident("sales")) {
        if sales + 1 < tokens.len() && tokens[sales + 1].is_ident("tax") {
            tokens.remove(sales);
        }
    }
    let Some(index) = tokens.iter().position(|t| *t == PERCENT) else { return tokens };
    if index + 2 >= tokens.len() {
        return tokens;
    }
    let CalcToken::Ident(name) = &tokens[index + 1] else { return tokens };
    if KEPT_WORDS.contains(&name.as_str()) || units::by_name(name).is_some() || currency::by_name(name).is_some() {
        return tokens;
    }
    let relation = &tokens[index + 2];
    let names_included_tax = TAX_WORDS.contains(&name.as_str()) && relation.is_ident("in");
    if names_included_tax || !["of", "on", "off", "in"].iter().any(|w| relation.is_ident(w)) {
        return tokens;
    }
    tokens.remove(index + 1);
    tokens
}

fn with_tax(tokens: &[CalcToken]) -> Option<(CalcValue, &'static str)> {
    if tokens.len() < 4 {
        return None;
    }
    let name = tokens.last()?.ident_name()?;
    if !TAX_WORDS.contains(&name) || tokens[tokens.len() - 2] != PERCENT {
        return None;
    }
    let value = CalcExpressionParser::value(&tokens[..tokens.len() - 1])?;
    (!value.is_percent).then_some((value, "Total"))
}

// MARK: - Amounts scaled by a percentage

/// The operand that keeps its unit, and the multiplier the percentage operand makes of it.
struct Adjustment {
    pattern: Pattern,
    badge: &'static str,
    amount_index: usize,
    factor: fn(f64) -> f64,
}

fn adjustment(pattern: Pattern, badge: &'static str, amount_index: usize, factor: fn(f64) -> f64) -> Adjustment {
    Adjustment { pattern, badge, amount_index, factor }
}

static ADJUSTMENTS: LazyLock<Vec<Adjustment>> = LazyLock::new(|| {
    let mut list = vec![
        adjustment(pat![_, %, "tip", "on", _], "Tip", 1, |p| p / 100.0),
        adjustment(pat![_, %, "tip", "of", _], "Tip", 1, |p| p / 100.0),
        adjustment(pat![_, %, "off", _], "Discounted", 1, |p| 1.0 - p / 100.0),
        adjustment(pat![_, %, "off", "of", _], "Discounted", 1, |p| 1.0 - p / 100.0),
        adjustment(pat!["take", _, %, "off", _], "Discounted", 1, |p| 1.0 - p / 100.0),
        adjustment(pat![_, %, "of", _], "Result", 1, |p| p / 100.0),
        adjustment(pat![_, %, "from", _], "Result", 1, |p| p / 100.0),
        adjustment(pat![_, %, "on", _], "Increased", 1, |p| 1.0 + p / 100.0),
        adjustment(pat![_, "is", _, %, "of", "what"], "Total", 0, |p| 100.0 / p),
        adjustment(pat![_, "is", _, %, "off", "what"], "Total", 0, |p| 1.0 / (1.0 - p / 100.0)),
        adjustment(pat![_, "is", _, %, "on", "what"], "Total", 0, |p| 1.0 / (1.0 + p / 100.0)),
        adjustment(pat![_, %, "of", "what", "is", _], "Total", 1, |p| 100.0 / p),
        adjustment(pat![_, %, "off", "what", "is", _], "Total", 1, |p| 1.0 / (1.0 - p / 100.0)),
        adjustment(pat![_, %, "on", "what", "is", _], "Total", 1, |p| 1.0 / (1.0 + p / 100.0)),
    ];
    // The tax already inside a price: `20% vat in 120` is 20.
    for name in TAX_WORDS {
        list.push(adjustment(
            vec![None, Some(PERCENT), Some(word(name)), Some(word("in")), None],
            "Tax",
            1,
            |p| p / (100.0 + p),
        ));
    }
    for relation in ["from", "on", "of"] {
        list.push(adjustment(
            vec![None, Some(PERCENT), Some(word("increase")), Some(word(relation)), None],
            "Increased",
            1,
            |p| 1.0 + p / 100.0,
        ));
        list.push(adjustment(
            vec![None, Some(PERCENT), Some(word("decrease")), Some(word(relation)), None],
            "Decreased",
            1,
            |p| 1.0 - p / 100.0,
        ));
    }
    list
});

fn adjusted(tokens: &[CalcToken]) -> Option<(CalcValue, &'static str)> {
    for adjustment in ADJUSTMENTS.iter() {
        let Some(parts) = operands(tokens, &adjustment.pattern) else { continue };
        let Some(mut amount) = CalcExpressionParser::value(&parts[adjustment.amount_index]) else { continue };
        if amount.is_percent {
            continue;
        }
        let Some(percentage) = CalcExpressionParser::scalar(&parts[1 - adjustment.amount_index]) else { continue };
        amount.amount *= (adjustment.factor)(percentage);
        return amount.amount.is_finite().then_some((amount, adjustment.badge));
    }
    None
}

// MARK: - Percentages of, between and as

#[derive(Clone, Copy)]
enum Share {
    Of { part: usize, whole: usize },
    OffOf,
    OnOf,
    ChangeTo { from: usize, to: usize },
    With,
    Growth,
    Times100,
}

struct Ratio {
    pattern: Pattern,
    badge: &'static str,
    share: Share,
}

fn ratio(pattern: Pattern, badge: &'static str, share: Share) -> Ratio {
    Ratio { pattern, badge, share }
}

static RATIOS: LazyLock<Vec<Ratio>> = LazyLock::new(|| {
    let of = Share::Of { part: 0, whole: 1 };
    let change = Share::ChangeTo { from: 0, to: 1 };
    vec![
        ratio(pat![_, "as", %, "of", _], "Percentage", of),
        ratio(pat![_, "as", "a", %, "of", _], "Percentage", of),
        ratio(pat![_, "is", "what", %, "of", _], "Percentage", of),
        ratio(pat![_, "is", "what", %, "off", _], "Percent Change", Share::OffOf),
        ratio(pat![_, "is", "what", %, "on", _], "Percent Change", Share::OnOf),
        ratio(pat![_, "to", _, "is", "what", %], "Percent Change", change),
        ratio(pat![_, "to", _, "as", %], "Percent Change", change),
        ratio(pat!["what", %, "is", _, "of", _], "Percentage", of),
        ratio(pat![_, "is", %, "of", _], "Percentage", of),
        ratio(pat![_, "is", "what", %, _], "Percentage", of),
        ratio(pat![_, "as", %, _], "Percentage", of),
        ratio(pat![_, "is", "what", %, "with", _], "Percentage", Share::With),
        ratio(pat![_, "as", %, "with", _], "Percentage", Share::With),
        ratio(pat![_, "out", "of", _], "Percentage", of),
        ratio(pat![_, "as", "discount", "off", _], "Percent Change", Share::OffOf),
        ratio(pat![_, "is", "what", "discount", "off", _], "Percent Change", Share::OffOf),
        ratio(pat![%, "change", "from", _, "to", _], "Percent Change", change),
        ratio(pat![%, "increase", "from", _, "to", _], "Percent Change", change),
        ratio(pat![%, "decrease", "from", _, "to", _], "Percent Change", change),
        ratio(pat!["what", %, "change", "is", _, "to", _], "Percent Change", change),
        ratio(pat![_, "as", %, "after", "adding", _], "Percent Change", Share::Growth),
        ratio(pat![_, "as", %, "after", _], "Percent Change", Share::Growth),
        ratio(pat![_, "is", "what", %, "after", "adding", _], "Percent Change", Share::Growth),
        ratio(pat![_, "is", "what", %, "after", _], "Percent Change", Share::Growth),
        ratio(pat![_, "as", %], "Percentage", Share::Times100),
        ratio(pat![_, "is", "what", %], "Percentage", Share::Times100),
    ]
});

fn compute(share: Share, parts: &[Vec<CalcToken>]) -> Option<f64> {
    match share {
        Share::Of { part, whole } => share_of(&parts[part], &parts[whole]),
        Share::OffOf => share_of(&parts[0], &parts[1]).map(|v| 100.0 - v),
        Share::OnOf => share_of(&parts[0], &parts[1]).map(|v| v - 100.0),
        Share::ChangeTo { from, to } => share_of(&parts[to], &parts[from]).map(|v| v - 100.0),
        Share::With => share_with(&parts[0], &parts[1]),
        Share::Growth => growth(&parts[0], &parts[1]),
        Share::Times100 => CalcExpressionParser::scalar(&parts[0]).map(|v| v * 100.0),
    }
}

fn percentage(tokens: &[CalcToken]) -> Option<(f64, &'static str)> {
    for ratio in RATIOS.iter() {
        let Some(parts) = operands(tokens, &ratio.pattern) else { continue };
        let Some(value) = compute(ratio.share, &parts) else { continue };
        if !value.is_finite() {
            continue;
        }
        return Some((value, ratio.badge));
    }
    None
}

fn grouped(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = vec![CalcToken::Op(CalcOperator::Open)];
    out.extend_from_slice(tokens);
    out.push(CalcToken::Op(CalcOperator::Close));
    out
}

fn binary(a: &[CalcToken], op: CalcOperator, b: &[CalcToken]) -> Vec<CalcToken> {
    let mut out = grouped(a);
    out.push(CalcToken::Op(op));
    out.extend(grouped(b));
    out
}

/// One part's share of the whole the two make together: `10 is what % with 20` is a third.
fn share_with(part: &[CalcToken], other: &[CalcToken]) -> Option<f64> {
    share_of(part, &binary(part, CalcOperator::Add, other))
}

/// What adding `delta` grew by, given the total it reached: `15 as % after adding 3` is 25%.
fn growth(total: &[CalcToken], delta: &[CalcToken]) -> Option<f64> {
    share_of(delta, &binary(total, CalcOperator::Subtract, delta))
}

// MARK: - Rule of three

fn rule_of_three_amount(tokens: &[CalcToken]) -> Option<(CalcValue, &'static str)> {
    let words = rule_of_three_words(tokens);
    let (known, known_percent, asked_percent) = rule_of_three_parts(&words, true)?;
    let mut value = CalcExpressionParser::value(&known)?;
    if value.is_percent {
        return None;
    }
    let given = CalcExpressionParser::scalar(&known_percent)?;
    if given == 0.0 {
        return None;
    }
    let asked = CalcExpressionParser::scalar(&asked_percent)?;
    value.amount *= asked / given;
    value.amount.is_finite().then_some((value, "Proportion"))
}

fn rule_of_three_percentage(tokens: &[CalcToken]) -> Option<(f64, &'static str)> {
    let words = rule_of_three_words(tokens);
    let (known, known_percent, asked) = rule_of_three_parts(&words, false)?;
    let ratio = share_of(&asked, &known)?;
    let given = CalcExpressionParser::scalar(&known_percent)?;
    let value = ratio / 100.0 * given;
    value.is_finite().then_some((value, "Percentage"))
}

fn rule_of_three_words(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let rest = if tokens.first().is_some_and(|t| t.is_ident("if")) { &tokens[1..] } else { tokens };
    rest.iter().filter(|t| **t != CalcToken::Comma).cloned().collect()
}

/// The known amount, its percentage, and what is asked, in either `30 is 20%` or `20% is 30` order.
fn rule_of_three_parts(
    tokens: &[CalcToken],
    asked_is_percent: bool,
) -> Option<(Vec<CalcToken>, Vec<CalcToken>, Vec<CalcToken>)> {
    let ask: Pattern = if asked_is_percent { pat!["what", "is", _, %] } else { pat!["what", "is", _] };
    let mut first = pat![_, "is", _, %];
    first.extend(ask.clone());
    if let Some(mut parts) = operands(tokens, &first) {
        let c = parts.remove(2);
        let b = parts.remove(1);
        let a = parts.remove(0);
        return Some((a, b, c));
    }
    let mut second = pat![_, %, "is", _];
    second.extend(ask);
    if let Some(mut parts) = operands(tokens, &second) {
        let c = parts.remove(2);
        let b = parts.remove(1);
        let a = parts.remove(0);
        return Some((b, a, c));
    }
    None
}

/// As a percentage, divided by the parser so compatible units cancel: `500 m as % of 2 km` is 25%.
fn share_of(part: &[CalcToken], whole: &[CalcToken]) -> Option<f64> {
    CalcExpressionParser::scalar(&binary(part, CalcOperator::Divide, whole)).map(|v| v * 100.0)
}

// MARK: - Ratios

/// Integers only, so the reduced pair stays exact.
fn parse_ratio(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !(tokens.len() >= 5 && tokens[0].is_ident("ratio") && tokens[1].is_ident("of")) {
        return None;
    }
    let to_index = tokens.iter().position(|t| t.is_ident("to"))?;
    if to_index < 2 {
        return None;
    }
    let a = CalcExpressionParser::scalar(&tokens[2..to_index])?;
    let b = CalcExpressionParser::scalar(&tokens[to_index + 1..])?;
    if !(a.round() == a && b.round() == b && a.abs() <= 1e15 && b.abs() <= 1e15 && (a != 0.0 || b != 0.0)) {
        return None;
    }
    let divisor = greatest_common_divisor(a.abs(), b.abs());
    if !(divisor > 0.0) {
        return None;
    }
    let text = format!("{} : {}", formatter::display(a / divisor), formatter::display(b / divisor));
    Some(CalcResult::phrase(query, Payload::text(text), "Ratio").chaining(false))
}

fn greatest_common_divisor(a: f64, b: f64) -> f64 {
    let (mut x, mut y) = (a, b);
    while y > 0.0 {
        (x, y) = (y, x % y);
    }
    x
}
