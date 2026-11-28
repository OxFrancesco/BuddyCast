// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcSplit.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! A shared amount: `85 + 20% split 3`, `split $120 between 4`, `120 / 4 people`.

use super::currency::CurrencyRates;
use super::formatter::{self, parse_int};
use super::percent;
use super::quantity;
use super::result::{CalcResult, Payload};
use super::tokenizer;
use super::types::{CalcOperator, CalcToken};

const JOINERS: &[&str] = &["between", "among", "by", "into", "in"];
const HEADCOUNTS: &[&str] = &["people", "persons", "person", "ways", "way", "guests", "friends", "diners"];

struct Phrase {
    amount: String,
    count: i64,
}

/// A scan of tokens already in hand, so a query with none of these words pays nothing more.
pub fn mentions(tokens: &[CalcToken]) -> bool {
    tokens.iter().any(|t| {
        t.ident_name()
            .is_some_and(|name| name == "split" || name == "between" || name == "among" || HEADCOUNTS.contains(&name))
    })
}

fn parse(query: &str) -> Option<Phrase> {
    if query.chars().count() > 128 {
        return None;
    }
    let words: Vec<&str> = formatter::blank_words(query);
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    if words.len() < 3 {
        return None;
    }
    if lower[0] == "split" {
        if let Some(joiner) = (2..lower.len()).find(|&i| JOINERS.contains(&lower[i].as_str())) {
            return phrase(&words[1..joiner], &lower[joiner + 1..]);
        }
    }
    if let Some(marker) = (1..lower.len()).find(|&i| ["split", "between", "among"].contains(&lower[i].as_str())) {
        let mut tail: Vec<String> = lower[marker + 1..].to_vec();
        if tail.first().is_some_and(|first| JOINERS.contains(&first.as_str())) {
            tail.remove(0);
        }
        return phrase(&words[..marker], &tail);
    }
    // `120 / 4 people`: the divide is already there, so only the trailing noun is dropped.
    let n = lower.len();
    if HEADCOUNTS.contains(&lower[n - 1].as_str())
        && parse_int(&lower[n - 2]).is_some()
        && (lower[n - 3] == "/" || lower[n - 3] == "÷")
    {
        return phrase(&words[..n - 3], &lower[n - 2..n - 1]);
    }
    None
}

fn phrase(amount: &[&str], tail: &[String]) -> Option<Phrase> {
    let mut tail = tail.to_vec();
    if tail.last().is_some_and(|last| HEADCOUNTS.contains(&last.as_str())) {
        tail.pop();
    }
    if amount.is_empty() || tail.len() != 1 {
        return None;
    }
    let count = parse_int(&tail[0])?;
    if !(1..=10_000).contains(&count) {
        return None;
    }
    Some(Phrase { amount: amount.join(" "), count })
}

/// Divides before rounding and before any `to`, so `$1 / 6 split 2` matches `$1 / 6 / 2`.
pub fn evaluate(query: &str, rates: Option<&CurrencyRates>, region: Option<&str>) -> Option<CalcResult> {
    let phrase = parse(query)?;
    let tokens = tokenizer::tokenize(&phrase.amount)?;
    if tokens.is_empty() {
        return None;
    }
    let expression = formatter::blank_words(query).join(" ");
    let count = phrase.count as f64;
    if let Some(mut share) = percent::amount(&tokens) {
        share.amount /= count;
        return Some(
            CalcResult::badged(expression, "Expression", "Per Person", Payload::quantity(&share))
                .currency(share.is_currency()),
        );
    }
    let end = quantity::conversion_target(&tokens, 0, tokens.len()).map_or(tokens.len(), |t| t.0);
    let mut divided = vec![CalcToken::Op(CalcOperator::Open)];
    divided.extend_from_slice(&tokens[..end]);
    divided.extend([
        CalcToken::Op(CalcOperator::Close),
        CalcToken::Op(CalcOperator::Divide),
        CalcToken::Number(count),
    ]);
    divided.extend_from_slice(&tokens[end..]);
    let each = quantity::evaluate(&divided, &phrase.amount, rates, region, true)?;
    if !(each.is_actionable() && each.can_chain) {
        return None;
    }
    Some(CalcResult {
        expression,
        source_badge: each.source_badge,
        target_badge: Some("Per Person".into()),
        payload: each.payload,
        can_chain: true,
        is_currency: each.is_currency,
    })
}
