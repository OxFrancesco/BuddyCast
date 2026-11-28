// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcEngine.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use super::calendar::{CalcCalendar, Instant};
use super::currency::{self, CurrencyRates};
use super::date_facts;
use super::date_time;
use super::formatter;
use super::holidays;
use super::number_form;
use super::number_format::CalcNumberFormat;
use super::parser::CalcExpressionParser;
use super::question;
use super::result::{CalcResult, Payload};
use super::science::{self, Science};
use super::split;
use super::text;
use super::time_zone;
use super::tokenizer;
use super::types::{CalcNumberBase, CalcOperator, CalcToken};
use super::units;
use super::{
    finance, growth, percent, pitch, pixel_density, quantity, rate_phrases, rounding, spoken_math, statistics,
    substance,
};

/// Every environment fact the engine needs, injected so evaluation stays pure.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub now: Instant,
    pub calendar: &'a CalcCalendar,
    pub rates: Option<&'a CurrencyRates>,
    pub region: Option<&'a str>,
}

/// Every environment fact is injected; the answer is canonical, for `format` to localize.
pub fn evaluate(raw: &str, env: Env, format: &CalcNumberFormat) -> Option<CalcResult> {
    let raw = super::nfc(raw);
    let trimmed = without_question_mark(raw.trim());
    if trimmed.is_empty() || trimmed.chars().count() > 256 {
        return None;
    }
    if trimmed.contains('"') || trimmed.bytes().any(|b| b == 0xE2) {
        if let Some(text) = text::evaluate(&trimmed) {
            return Some(text);
        }
    }
    let query = format.canonical(&trimmed)?;
    if let Some(answer) = solve(&query, env) {
        return Some(answer);
    }
    if !query.contains('(') {
        return None;
    }
    let inlined = phrases_in_brackets(&query, env);
    let answer = wrapped_quantity(inlined.as_deref().unwrap_or(&query), env)
        .or_else(|| inlined.as_deref().and_then(|text| solve(text, env)))?;
    Some(CalcResult { expression: formatter::expression(&query), ..answer })
}

/// Evaluates canonical English text, as the inner re-evaluations in Tinycast do.
pub(crate) fn evaluate_canonical(raw: &str, env: Env) -> Option<CalcResult> {
    evaluate(raw, env, &CalcNumberFormat::ENGLISH)
}

/// `(2m)` is `2 m`, where a bare `2m` converts.
fn wrapped_quantity(text: &str, env: Env) -> Option<CalcResult> {
    if !(text.starts_with('(') && text.ends_with(')') && text.bytes().any(|b| b.is_ascii_digit())) {
        return None;
    }
    let tokens = tokenizer::tokenize(text)?;
    let quantity = quantity::evaluate(&tokens, text, env.rates, env.region, true)?;
    quantity.is_actionable().then_some(quantity)
}

fn solve(query: &str, env: Env) -> Option<CalcResult> {
    let (now, calendar, rates, region) = (env.now, env.calendar, env.rates, env.region);
    if query.bytes().all(|b| b.is_ascii_alphabetic()) {
        return date_time::named_moment(query, now, calendar).map(unchained);
    }
    // The remainder is already canonical, so it must not be re-read in the localized format.
    if let Some(asked) = question::asked(query) {
        if let Some(answer) = evaluate_canonical(&asked, env) {
            return Some(answer);
        }
    }

    if let Some(fact) = date_facts::evaluate(query, now, calendar) {
        return Some(unchained(sighting_noted(fact, query)));
    }

    if let Some(date_time) = date_time::evaluate(query, now, calendar) {
        return Some(unchained(sighting_noted(date_time, query)));
    }

    // Before tokenizing: `5pm ldn in sf` is words, which the tokenizer would reject.
    let may_name_zone = query.bytes().any(|b| (b | 0x20).is_ascii_lowercase() || b >= 128 || b == b':');
    if may_name_zone {
        if let Some(zone) = time_zone::evaluate(query, now, calendar) {
            return Some(unchained(zone));
        }
    }

    match science::evaluate(query, &|text: &str| evaluate_canonical(text, env)) {
        Science::Answer(answer) => return Some(answer),
        Science::Stop => return None,
        Science::NotNamed => {}
    }

    let typed = tokenizer::tokenize(&pace_in_minutes(query))?;
    if typed.is_empty() {
        return None;
    }
    let tokens = question::conversion(&typed).unwrap_or(typed);

    if split::mentions(&tokens) {
        if let Some(share) = split::evaluate(query, rates, region) {
            return Some(share);
        }
    }

    if let Some(partial) = partial_result(&tokens, query, env) {
        return Some(partial);
    }

    // A lone literal reads as an app search, so no card — except a radix one ("0xff").
    if tokens.len() == 1 {
        if let CalcToken::IntLiteral(value, base) = tokens[0] {
            if base != CalcNumberBase::Decimal {
                let display = formatter::grouped(&value.to_string());
                return Some(CalcResult::badged(query, base.name(), "Decimal", Payload::value(display, value.to_string())));
            }
        }
        if let CalcToken::CompactNumber(value) = tokens[0] {
            return Some(CalcResult::badged(query, "Expression", "Result", Payload::number(value)));
        }
        return None;
    }

    if let Some(base) = base_conversion(&tokens, query) {
        return Some(base);
    }
    if let Some(form) = number_form::evaluate(&tokens, query) {
        return Some(form);
    }

    // Typed arithmetic first, so aliases such as `pounds` keep winning in multi-term exprs.
    if let Some(quantity) = quantity::evaluate(&tokens, query, rates, region, false) {
        if quantity.is_actionable() || !currency::is_pair(&tokens) {
            return Some(quantity);
        }
    }

    // Conversions run before the numeric reject below: `m to ft`, `day s` carry no digit.
    if let Some(conversion) = units::parse_conversion(&tokens).or_else(|| units::parse_unit_pair_conversion(&tokens)) {
        return Some(match conversion {
            units::ConversionParse::Value { input, from, to, output } => CalcResult::badged(
                format!("{} {}", formatter::display(input), from.symbol),
                &from.name,
                &to.name,
                Payload::measurement(output, &to),
            ),
            units::ConversionParse::Mismatch { from, to } => CalcResult::new(
                query,
                Payload::error(format!(
                    "Cannot convert {} to {}.",
                    from.category.display_name(),
                    to.category.display_name()
                )),
            ),
        });
    }

    // After units, so `10 pounds to kg` stays weight.
    if let Some(conversion) = currency::parse_conversion(&tokens, rates) {
        return Some(match conversion {
            currency::ConversionParse::Value { input, from, to, output } => CalcResult::badged(
                format!("{} {}", formatter::display(input), from.code),
                &from.name,
                &to.name,
                Payload::money(output, &to.code),
            )
            .currency(true),
            currency::ConversionParse::Mismatch { from, to } => {
                CalcResult::new(query, Payload::error(format!("Cannot convert {from} to {to}.")))
            }
            currency::ConversionParse::NoRate(code) => {
                CalcResult::new(query, Payload::error(format!("No exchange rate for {code}.")))
            }
            currency::ConversionParse::Unavailable => {
                CalcResult::new(query, Payload::error("Exchange rates unavailable — check your connection."))
            }
        });
    }

    if let Some(bare) = units::parse_bare_conversion(&tokens) {
        let payload = if bare.compound {
            Payload::text(formatter::compound_feet_inches(bare.output))
        } else {
            Payload::measurement(bare.output, &bare.to)
        };
        return Some(CalcResult::badged(
            format!("{} {}", formatter::display(bare.input), bare.from.symbol),
            &bare.from.name,
            &bare.to.name,
            payload,
        ));
    }

    percent::evaluate(&tokens, query)
        .or_else(|| rounding::evaluate(&tokens, query))
        .or_else(|| finance::evaluate(&tokens, query))
        .or_else(|| growth::evaluate(&tokens, query))
        .or_else(|| spoken_math::evaluate(&tokens, query))
        .or_else(|| statistics::evaluate(&tokens, query))
        .or_else(|| rate_phrases::evaluate(&tokens, query))
        .or_else(|| substance::evaluate(&tokens, query))
        .or_else(|| pixel_density::evaluate(&tokens, query))
        .or_else(|| pitch::evaluate(&tokens, query))
}

/// `5:30 min/km` reads its pace in decimal minutes.
fn pace_in_minutes(query: &str) -> String {
    if !query.contains(':') || !query.contains('/') {
        return query.to_string();
    }
    // `(?<![\d:])\d{1,2}:[0-5]\d(?=\s*min\s*/)`
    let chars: Vec<char> = query.chars().collect();
    for start in 0..chars.len() {
        if start > 0 && (chars[start - 1].is_ascii_digit() || chars[start - 1] == ':') {
            continue;
        }
        let mut colon = start;
        while colon < chars.len() && colon - start < 2 && chars[colon].is_ascii_digit() {
            colon += 1;
        }
        if colon == start || colon >= chars.len() || chars[colon] != ':' {
            continue;
        }
        let tens = colon + 1;
        if !(tens + 1 < chars.len() && ('0'..='5').contains(&chars[tens]) && chars[tens + 1].is_ascii_digit()) {
            continue;
        }
        let end = tens + 2;
        let mut look = end;
        while look < chars.len() && chars[look].is_whitespace() {
            look += 1;
        }
        if !chars[look..].starts_with(&['m', 'i', 'n']) {
            continue;
        }
        look += 3;
        while look < chars.len() && chars[look].is_whitespace() {
            look += 1;
        }
        if look >= chars.len() || chars[look] != '/' {
            continue;
        }
        let minutes: f64 = chars[start..colon].iter().collect::<String>().parse().ok().unwrap_or(0.0);
        let seconds: f64 = chars[tens..end].iter().collect::<String>().parse().ok().unwrap_or(0.0);
        let replaced = formatter::copy_text(minutes + seconds / 60.0);
        let mut output: String = chars[..start].iter().collect();
        output.push_str(&replaced);
        output.extend(&chars[end..]);
        return output;
    }
    query.to_string()
}

fn phrases_in_brackets(query: &str, env: Env) -> Option<String> {
    let mut text: Vec<char> = query.chars().collect();
    let mut from = 0;
    let mut changed = false;
    while let Some(close) = text[from..].iter().position(|c| *c == ')').map(|p| p + from) {
        let replacement = text[..close].iter().rposition(|c| *c == '(').and_then(|open| {
            let inner: String = text[open + 1..close].iter().collect();
            if !is_phrase(&inner) {
                return None;
            }
            let result = evaluate_canonical(&inner, env)?;
            let copy = result.copy_text()?.to_string();
            if !(result.can_chain || is_span(&copy)) {
                return None;
            }
            let mut answer = copy.replace(',', "");
            if let Some(rest) = answer.strip_prefix('-') {
                answer = format!("-({rest})");
            }
            Some((open, answer))
        });
        let Some((open, answer)) = replacement else {
            from = close + 1;
            continue;
        };
        let answer: Vec<char> = format!("({answer})").chars().collect();
        let offset = open + answer.len();
        text.splice(open..=close, answer);
        from = offset;
        changed = true;
    }
    changed.then(|| text.into_iter().collect())
}

/// Not a lone quantity (`2m`) nor a half-typed `2 +`.
fn is_phrase(inner: &str) -> bool {
    let Some(tokens) = tokenizer::tokenize(inner) else { return true };
    if matches!(tokens.last(), Some(CalcToken::Op(_))) {
        return false;
    }
    tokens.len() > 2
}

fn is_span(copy: &str) -> bool {
    let Some(unit) = copy.split(' ').filter(|s| !s.is_empty()).last() else { return false };
    ["day", "days", "wk", "hr", "min", "s"].contains(&unit)
}

fn without_question_mark(text: &str) -> String {
    match text.strip_suffix('?') {
        Some(rest) => rest.trim_matches(|c: char| c == ' ' || c == '\t' || c.is_whitespace() && c != '\n').to_string(),
        None => text.to_string(),
    }
}

// MARK: - Partial expressions

/// A trailing operator keeps the last complete prefix on the card while the user still types.
fn partial_result(tokens: &[CalcToken], query: &str, env: Env) -> Option<CalcResult> {
    let operator_text = partial_operator_text(tokens.last()?)?;
    let prefix_tokens = &tokens[..tokens.len() - 1];
    if prefix_tokens.is_empty() {
        return None;
    }
    if prefix_tokens.len() == 1 {
        if let Some(value) = decimal_literal(&prefix_tokens[0]) {
            return Some(CalcResult::badged(formatter::expression(query), "Expression", "Result", Payload::number(value)));
        }
    }

    if let Some(quantity) = quantity::evaluate(prefix_tokens, &token_query(prefix_tokens), env.rates, env.region, true) {
        let expression = format!("{} {operator_text}", quantity.expression);
        return Some(CalcResult { expression, ..quantity });
    }

    // A conversion's echo drops its target, so echo the typed text; the badges name both.
    if let Some(complete) = evaluate_canonical(&token_query(prefix_tokens), env) {
        return Some(CalcResult { expression: formatter::expression(query), ..complete });
    }

    let value = CalcExpressionParser::scalar(prefix_tokens)?;
    Some(CalcResult::badged(formatter::expression(query), "Expression", "Result", Payload::number(value)))
}

fn partial_operator_text(token: &CalcToken) -> Option<String> {
    let CalcToken::Op(op) = token else { return None };
    match op {
        CalcOperator::Multiply => Some("×".into()),
        CalcOperator::Divide => Some("÷".into()),
        CalcOperator::Add | CalcOperator::Subtract | CalcOperator::Power => Some(op.raw().to_string()),
        _ => None,
    }
}

fn token_query(tokens: &[CalcToken]) -> String {
    tokens
        .iter()
        .map(|token| match token {
            CalcToken::Number(value) | CalcToken::CompactNumber(value) => {
                if value.fract() == 0.0 && value.abs() < 9.2e18 {
                    format!("{}", *value as i64)
                } else {
                    formatter::swift_description(*value)
                }
            }
            // Keep the radix prefix so `0xff -` still reports a hex source, not a decimal one.
            CalcToken::IntLiteral(value, base) => format!("{}{}", base.prefix(), to_radix(*value, base.radix(), false)),
            CalcToken::Ident(name) => name.clone(),
            CalcToken::Op(op) => op.text(),
            CalcToken::Arrow => "->".into(),
            CalcToken::Comma => ",".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A day set by moon sighting can move by one, so the card says so; the copy stays exact.
fn sighting_noted(result: CalcResult, query: &str) -> CalcResult {
    if !holidays::mentions_sighted_day(query) {
        return result;
    }
    match &result.payload {
        Payload::Value { display, copy_text } => {
            let payload = Payload::value(format!("{display} (±1 day)"), copy_text.clone());
            CalcResult { payload, ..result }
        }
        Payload::Error { .. } => result,
    }
}

fn unchained(result: CalcResult) -> CalcResult {
    CalcResult { can_chain: false, is_currency: false, ..result }
}

// MARK: - Number bases

/// `255 to hex`, `2*128 to hex`: an expression on the left, like `units::parse_conversion`.
fn base_conversion(tokens: &[CalcToken], query: &str) -> Option<CalcResult> {
    let (start, radix, prefix, name) = radix_target(tokens)?;
    let value_tokens = &tokens[..start];
    let literal_text = formatter::blank_words(query).first().map(|s| s.to_string()).unwrap_or_else(|| query.to_string());
    let (source, source_badge, source_text): (u64, String, String) = match value_tokens {
        [CalcToken::IntLiteral(value, base)] => (*value, base.name().to_string(), literal_text),
        [single] if decimal_literal(single).is_some_and(is_exact_unsigned) => {
            (decimal_literal(single)? as u64, "Decimal".into(), literal_text)
        }
        _ => {
            let value = CalcExpressionParser::scalar(value_tokens)?;
            if !is_exact_unsigned(value) {
                return None;
            }
            let source = value as u64;
            (source, "Decimal".into(), formatter::grouped(&source.to_string()))
        }
    };
    let output = if radix == 10 {
        formatter::grouped(&source.to_string())
    } else {
        format!("{prefix}{}", to_radix(source, radix, true))
    };
    Some(CalcResult::badged(source_text, &source_badge, &name, Payload::value(output.clone(), output.replace(',', ""))))
}

fn is_exact_unsigned(value: f64) -> bool {
    value >= 0.0 && value.round() == value && value <= 9_007_199_254_740_992.0
}

fn radix_target(tokens: &[CalcToken]) -> Option<(usize, u32, String, String)> {
    let count = tokens.len();
    if count >= 3 && units::is_connector(&tokens[count - 2]) {
        if let Some(base) = tokens[count - 1].ident_name().and_then(CalcNumberBase::from_name) {
            return Some((count - 2, base.radix(), base.prefix().into(), base.name().into()));
        }
    }
    if !(count >= 4 && units::is_connector(&tokens[count - 3]) && tokens[count - 2].is_ident("base")) {
        return None;
    }
    let radix = decimal_literal(&tokens[count - 1])?;
    if radix.fract() != 0.0 || !(2.0..=36.0).contains(&radix) {
        return None;
    }
    let radix = radix as u32;
    if let Some(base) = CalcNumberBase::from_radix(radix) {
        return Some((count - 3, radix, base.prefix().into(), base.name().into()));
    }
    Some((count - 3, radix, String::new(), format!("Base {radix}")))
}

/// Both spellings of a plain decimal literal — "255" and the compact "10k" — echo verbatim.
fn decimal_literal(token: &CalcToken) -> Option<f64> {
    match token {
        CalcToken::Number(value) | CalcToken::CompactNumber(value) => Some(*value),
        _ => None,
    }
}

fn to_radix(mut value: u64, radix: u32, uppercase: bool) -> String {
    if value == 0 {
        return "0".into();
    }
    let mut digits = Vec::new();
    while value > 0 {
        let digit = (value % radix as u64) as u32;
        let c = std::char::from_digit(digit, radix).unwrap_or('0');
        digits.push(if uppercase { c.to_ascii_uppercase() } else { c });
        value /= radix as u64;
    }
    digits.iter().rev().collect()
}
