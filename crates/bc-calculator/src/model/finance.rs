// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcFinance.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Compound growth, loans and returns, such as `$1,000 after 3 years at 7%`.

use super::parser::CalcExpressionParser;
use super::result::{CalcResult, Payload};
use super::types::{operands, pat, CalcOperator, CalcToken, CalcValue, Kind, UnitCategory};
use super::units;

pub fn evaluate(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if let Some(investment) = investment_return(tokens, query) {
        return Some(investment);
    }
    if !(tokens.iter().any(|t| t.is_ident("at")) && tokens.iter().any(|t| t.is_op(CalcOperator::Percent))) {
        return None;
    }
    investment_required(tokens, query).or_else(|| terms_answer(tokens, query))
}

fn terms_answer(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let mut rest: &[CalcToken] = tokens;
    let ask = question(&mut rest);
    let periods_per_year = compounding(&mut rest);
    let terms = terms(rest)?;

    let mut answer = terms.principal.clone();
    let badge: &str;
    match ask {
        Question::FutureValue | Question::Interest | Question::PresentValue => {
            let growth = (1.0 + terms.rate / periods_per_year).powf(periods_per_year * terms.years);
            match ask {
                Question::Interest => {
                    answer.amount *= growth - 1.0;
                    badge = "Interest";
                }
                Question::PresentValue => {
                    answer.amount /= growth;
                    badge = "Present Value";
                }
                _ => {
                    answer.amount *= growth;
                    badge = "Future Value";
                }
            }
        }
        Question::Payment(frequency) | Question::LoanInterest(frequency) => {
            let months = terms.years * 12.0;
            if !(months > 0.0) {
                return None;
            }
            let monthly_rate = terms.rate / 12.0;
            let monthly = if monthly_rate == 0.0 {
                1.0 / months
            } else {
                monthly_rate / (1.0 - (1.0 + monthly_rate).powf(-months))
            };
            if matches!(ask, Question::LoanInterest(_)) {
                // Interest is what the payments add over the principal, spread like the payments are.
                answer.amount *= (monthly * months - 1.0) * frequency.months(months) / months;
                badge = frequency.interest_badge();
            } else {
                answer.amount *= monthly * frequency.months(months);
                badge = frequency.badge();
            }
        }
    }
    if !answer.amount.is_finite() {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::quantity(&answer), badge).currency(answer.is_currency()))
}

#[derive(Clone, Copy, PartialEq)]
enum Question {
    FutureValue,
    Interest,
    PresentValue,
    Payment(Frequency),
    LoanInterest(Frequency),
}

#[derive(Clone, Copy, PartialEq)]
enum Frequency {
    Monthly,
    Annual,
    Total,
}

impl Frequency {
    fn months(&self, term: f64) -> f64 {
        match self {
            Frequency::Monthly => 1.0,
            Frequency::Annual => 12.0,
            Frequency::Total => term,
        }
    }

    fn badge(&self) -> &'static str {
        match self {
            Frequency::Monthly => "Monthly Payment",
            Frequency::Annual => "Annual Payment",
            Frequency::Total => "Total Payment",
        }
    }

    fn interest_badge(&self) -> &'static str {
        match self {
            Frequency::Monthly => "Monthly Interest",
            Frequency::Annual => "Annual Interest",
            Frequency::Total => "Total Interest",
        }
    }
}

fn starts_with_words(tokens: &[CalcToken], words: &[&str]) -> bool {
    tokens.len() >= words.len() && words.iter().zip(tokens).all(|(w, t)| t.is_ident(w))
}

fn question(rest: &mut &[CalcToken]) -> Question {
    for (lead, question) in [
        (&["interest", "on"][..], Question::Interest),
        (&["present", "value", "of"][..], Question::PresentValue),
        (&["interest", "repayment", "on"][..], Question::LoanInterest(Frequency::Total)),
    ] {
        if starts_with_words(rest, lead) {
            *rest = &rest[lead.len()..];
            return question;
        }
    }
    if rest.len() <= 3 {
        return Question::FutureValue;
    }
    let frequency = match rest[0].ident_name() {
        Some("monthly") => Frequency::Monthly,
        Some("annual" | "yearly") => Frequency::Annual,
        Some("total") => Frequency::Total,
        _ => return Question::FutureValue,
    };
    let Some(noun) = rest[1].ident_name() else { return Question::FutureValue };
    if ["payment", "payments", "repayment", "repayments"].contains(&noun) && rest[2].is_ident("on") {
        *rest = &rest[3..];
        return Question::Payment(frequency);
    }
    if noun != "interest" {
        return Question::FutureValue;
    }
    let tail = usize::from(rest.get(2).is_some_and(|t| t.is_ident("repayment")));
    if !rest.get(2 + tail).is_some_and(|t| t.is_ident("on")) {
        return Question::FutureValue;
    }
    *rest = &rest[3 + tail..];
    Question::LoanInterest(frequency)
}

/// A trailing `compounding monthly` sets how often interest is added; yearly otherwise.
fn compounding(rest: &mut &[CalcToken]) -> f64 {
    if rest.len() <= 2 {
        return 1.0;
    }
    let count = match rest.last().and_then(|t| t.ident_name()) {
        Some("daily") => 365.0,
        Some("weekly") => 52.0,
        Some("monthly") => 12.0,
        Some("quarterly") => 4.0,
        Some("yearly" | "annually") => 1.0,
        _ => return 1.0,
    };
    let before = &rest[rest.len() - 2];
    if !(before.is_ident("compounding") || before.is_ident("compounded")) {
        return 1.0;
    }
    *rest = &rest[..rest.len() - 2];
    count
}

struct Terms {
    principal: CalcValue,
    years: f64,
    rate: f64,
}

/// Term and yearly rate come in either order: `for 3 years at 7%` or `at 7% for 3 years`.
fn terms(tokens: &[CalcToken]) -> Option<Terms> {
    let normalized: Vec<CalcToken> = tokens
        .iter()
        .map(|t| if t.is_ident("after") || t.is_ident("over") { CalcToken::ident("for") } else { t.clone() })
        .collect();
    let (principal, term, rate) = if let Some(parts) = operands(&normalized, &pat![_, "for", _, "at", _, %]) {
        (parts[0].clone(), parts[1].clone(), parts[2].clone())
    } else if let Some(parts) = operands(&normalized, &pat![_, "at", _, %, "for", _]) {
        (parts[0].clone(), parts[2].clone(), parts[1].clone())
    } else {
        return None;
    };
    let amount = CalcExpressionParser::value(&principal)?;
    if amount.is_percent {
        return None;
    }
    let years = years(&term)?;
    if !(years > 0.0 && years <= 1_000.0) {
        return None;
    }
    let percent = CalcExpressionParser::scalar(&rate)?;
    Some(Terms { principal: amount, years, rate: percent / 100.0 })
}

// MARK: - Returns

fn investment_return(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    if !(tokens.iter().any(|t| t.is_ident("invested")) || tokens.iter().any(|t| t.is_ident("grew"))) {
        return None;
    }
    let mut rest = tokens.to_vec();
    let percent = CalcToken::Op(CalcOperator::Percent);
    for suffix in [
        vec![CalcToken::ident("as"), CalcToken::ident("a"), percent.clone()],
        vec![CalcToken::ident("as"), percent.clone()],
    ] {
        if rest.len() > suffix.len() && rest[rest.len() - suffix.len()..] == suffix[..] {
            rest.truncate(rest.len() - suffix.len());
        }
    }
    if let Some(parts) = operands(&rest, &pat![_, "invested", _, "returned"]) {
        if let Some(gain) = ratio(&parts[1], &parts[0]) {
            return percent_card((gain - 1.0) * 100.0, query, "Return");
        }
    }
    if rest.len() <= 3 {
        return None;
    }
    let periods = match rest[0].ident_name() {
        Some("annual" | "annualized" | "yearly") => 1.0,
        Some("quarterly") => 4.0,
        Some("monthly") => 12.0,
        Some("weekly") => 52.0,
        Some("daily") => 365.0,
        _ => return None,
    };
    if !(rest[1].is_ident("return") && rest[2].is_ident("on")) {
        return None;
    }
    let normalized: Vec<CalcToken> =
        rest[3..].iter().map(|t| if t.is_ident("over") { CalcToken::ident("after") } else { t.clone() }).collect();
    let parts = operands(&normalized, &pat![_, "invested", _, "returned", "after", _])
        .or_else(|| operands(&normalized, &pat![_, "that", "grew", "to", _, "after", _]))?;
    let gain = ratio(&parts[1], &parts[0])?;
    if !(gain > 0.0) {
        return None;
    }
    let years = years(&parts[2])?;
    if !(years > 0.0) {
        return None;
    }
    let rate = gain.powf(1.0 / (years * periods)) - 1.0;
    percent_card(rate * 100.0, query, "Return")
}

/// `investment required for $50,000/year at 4%`: the capital whose yield pays that rate forever.
fn investment_required(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let parts = operands(tokens, &pat!["investment", "required", "for", _, "at", _, %])?;
    let rate = CalcExpressionParser::scalar(&parts[1])?;
    if !(rate > 0.0) {
        return None;
    }
    let mut call = vec![CalcToken::Op(CalcOperator::Open)];
    call.extend_from_slice(&parts[0]);
    call.extend([
        CalcToken::Op(CalcOperator::Close),
        CalcToken::Op(CalcOperator::Multiply),
        CalcToken::Op(CalcOperator::Open),
        CalcToken::ident("yr"),
        CalcToken::Op(CalcOperator::Close),
    ]);
    let mut yearly = CalcExpressionParser::value(&call)?;
    if yearly.is_percent {
        return None;
    }
    yearly.amount /= rate / 100.0;
    if !yearly.amount.is_finite() {
        return None;
    }
    Some(CalcResult::phrase(query, Payload::quantity(&yearly), "Investment").currency(yearly.is_currency()))
}

fn ratio(a: &[CalcToken], b: &[CalcToken]) -> Option<f64> {
    let mut call = vec![CalcToken::Op(CalcOperator::Open)];
    call.extend_from_slice(a);
    call.extend([
        CalcToken::Op(CalcOperator::Close),
        CalcToken::Op(CalcOperator::Divide),
        CalcToken::Op(CalcOperator::Open),
    ]);
    call.extend_from_slice(b);
    call.push(CalcToken::Op(CalcOperator::Close));
    CalcExpressionParser::scalar(&call)
}

fn years(tokens: &[CalcToken]) -> Option<f64> {
    let duration = CalcExpressionParser::value(tokens)?;
    let Kind::Unit(unit) = &duration.kind else { return None };
    if unit.category != UnitCategory::Time {
        return None;
    }
    let year = units::by_name("yr")?;
    Some(duration.amount * unit.factor / year.factor)
}

fn percent_card(value: f64, query: &str, badge: &str) -> Option<CalcResult> {
    value.is_finite().then(|| CalcResult::phrase(query, Payload::number_with_suffix(value, "%"), badge))
}
