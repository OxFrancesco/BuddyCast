// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcFormatter.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! Hand-rolled, locale-independent number formatting, so every locale renders identically.
//! The `printf` helpers reproduce the C formatting Foundation's `String(format:)` uses.

/// Every integer up to 2^53 is exactly representable as a Double.
const MAX_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

/// Swift's `Character.isBlank`: ASCII space and controls 9–13, else Unicode whitespace.
pub fn is_blank(c: char) -> bool {
    if c.is_ascii() {
        c == ' ' || ('\u{9}'..='\u{d}').contains(&c)
    } else {
        c.is_whitespace()
    }
}

/// Splits on runs of blanks, dropping empty pieces, like `split(whereSeparator: \.isBlank)`.
pub fn blank_words(text: &str) -> Vec<&str> {
    text.split(is_blank).filter(|w| !w.is_empty()).collect()
}

pub fn expression(query: &str) -> String {
    let mut output = String::with_capacity(query.len());
    let mut pending_space = false;
    for c in query.chars() {
        if is_blank(c) {
            pending_space = !output.is_empty();
            continue;
        }
        if pending_space {
            output.push(' ');
        }
        pending_space = false;
        output.push(match c {
            '*' => '×',
            '/' => '÷',
            other => other,
        });
    }
    output
}

/// Human-facing: ≤10 significant digits, trailing zeros trimmed, thousands separators.
pub fn display(value: f64) -> String {
    grouped(&copy_text(value))
}

/// Same rounding, no grouping — what lands on the pasteboard.
pub fn copy_text(value: f64) -> String {
    let v = if value == 0.0 { 0.0 } else { value };
    // Past 2^53 the precision is genuinely gone, so exponent form is the honest answer there.
    if v.round() == v && v.abs() <= MAX_EXACT_INTEGER {
        return format!("{}", v as i64);
    }
    printf_g(v, 10)
}

/// Money: 2 decimals, widening below a cent. Never `%g`.
pub fn currency(value: f64) -> String {
    let magnitude = value.abs();
    // Below ~1e-9 the digits are noise, and a literal "0.00" avoids `%.2f`'s "-0.00".
    if !(magnitude >= 1e-9) {
        return "0.00".to_string();
    }
    if !(magnitude < 0.01) {
        return printf_f(value, 2);
    }
    let places = 3 - magnitude.log10().floor() as i64;
    let mut text = printf_f(value, places.max(0) as usize);
    while text.ends_with('0') {
        text.pop();
    }
    text
}

/// Whole feet + remaining inches, for the bare metric-length auto-conversion only.
pub fn compound_feet_inches(feet: f64) -> String {
    let sign = if feet < 0.0 { "-" } else { "" };
    let magnitude = feet.abs();
    let whole_feet = magnitude.trunc();
    let inches = (magnitude - whole_feet) * 12.0;
    let feet_part = if whole_feet == 0.0 {
        String::new()
    } else {
        format!("{sign}{} {}", display(whole_feet), if whole_feet == 1.0 { "foot" } else { "feet" })
    };
    let inch_text = display(inches);
    let inch_part = format!("{inch_text} {}", if inch_text == "1" { "inch" } else { "inches" });
    if feet_part.is_empty() {
        return format!("{sign}{inch_part}");
    }
    format!("{feet_part} {inch_part}")
}

/// Weeks are the largest step: a month is not a fixed number of seconds.
const TIMESPAN_STEPS: [(f64, &str); 5] =
    [(604800.0, "wk"), (86400.0, "day"), (3600.0, "hr"), (60.0, "min"), (1.0, "s")];

/// Seconds as the largest units that fit: `8,700` → `2 hr 25 min`.
pub fn timespan(seconds: f64) -> String {
    if !seconds.is_finite() {
        return display(seconds);
    }
    let sign = if seconds < 0.0 { "-" } else { "" };
    let mut remainder = seconds.abs().round();
    let mut parts: Vec<String> = Vec::new();
    for (step, symbol) in TIMESPAN_STEPS {
        if remainder < step {
            continue;
        }
        let count = (remainder / step).trunc();
        remainder -= count * step;
        parts.push(format!("{} {symbol}", grouped(&printf_f(count, 0))));
    }
    // Sub-second input has no whole part to show, so it keeps its own precision.
    if parts.is_empty() {
        return format!("{} s", display(seconds));
    }
    format!("{sign}{}", parts.join(" "))
}

/// Insert `,` every three integer digits. Exponent-form strings pass through untouched.
pub fn grouped(text: &str) -> String {
    let bytes = text.as_bytes();
    if bytes.contains(&b'e') || bytes.contains(&b'E') {
        return text.to_string();
    }
    let sign_count = usize::from(bytes.first() == Some(&b'-'));
    let integer = bytes.iter().take_while(|&&b| b != b'.').count();
    if integer.saturating_sub(sign_count) <= 3 {
        return text.to_string();
    }
    let mut output = Vec::with_capacity(bytes.len() + integer / 3);
    for (index, &byte) in bytes.iter().enumerate() {
        if index > sign_count && index < integer && (integer - index) % 3 == 0 {
            output.push(b',');
        }
        output.push(byte);
    }
    String::from_utf8(output).unwrap_or_else(|_| text.to_string())
}

// MARK: - C printf and Swift description

/// `String(format: "%.<places>f", value)`.
pub fn printf_f(value: f64, places: usize) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf".into() } else { "inf".into() };
    }
    format!("{value:.places$}")
}

/// `%e` pieces: the mantissa digits (with point) and the decimal exponent.
fn printf_e_parts(value: f64, places: usize) -> (String, i32) {
    let text = format!("{value:.places$e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    (mantissa.to_string(), exponent.parse().unwrap_or(0))
}

fn c_exponent(exponent: i32) -> String {
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{:02}", exponent.abs())
}

/// `String(format: "%.<precision>g", value)`.
pub fn printf_g(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf".into() } else { "inf".into() };
    }
    let p = precision.max(1);
    let (_, x) = printf_e_parts(value, p - 1);
    let mut text = if (p as i32) > x && x >= -4 {
        printf_f(value, (p as i32 - 1 - x) as usize)
    } else {
        let (mantissa, exponent) = printf_e_parts(value, p - 1);
        let mantissa = strip_fraction_zeros(&mantissa);
        return format!("{mantissa}e{}", c_exponent(exponent));
    };
    text = strip_fraction_zeros(&text);
    text
}

fn strip_fraction_zeros(text: &str) -> String {
    if !text.contains('.') {
        return text.to_string();
    }
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}

/// Swift's `Double.description`: shortest round-trip digits, exponent past 1e16 or below 1e-4.
pub fn swift_description(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf".into() } else { "inf".into() };
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let shortest = format!("{value:e}");
    let (mantissa, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..16).contains(&exponent) {
        return format!("{mantissa}e{}", c_exponent(exponent));
    }
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let point = exponent + 1;
    let mut body = if point <= 0 {
        format!("0.{}{}", "0".repeat((-point) as usize), digits)
    } else if (point as usize) >= digits.len() {
        format!("{}{}.0", digits, "0".repeat(point as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    };
    if negative {
        body.insert(0, '-');
    }
    body
}

/// Swift's `Double(String)`: no surrounding whitespace, decimal or `inf`/`nan` spellings.
pub fn parse_double(text: &str) -> Option<f64> {
    if text.is_empty() || text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        return None;
    }
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    if body.starts_with(['+', '-']) {
        return None;
    }
    text.parse::<f64>().ok()
}

/// Swift's `Int(String)`: an optional sign and decimal digits, within 64 bits.
pub fn parse_int(text: &str) -> Option<i64> {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printf_matches_c() {
        assert_eq!(printf_g(1.524157875019e16, 10), "1.524157875e+16");
        assert_eq!(printf_g(1.0 / 3.0, 10), "0.3333333333");
        assert_eq!(printf_g(1e-5, 10), "1e-05");
        assert_eq!(swift_description(1e-5), "1e-05");
        assert_eq!(swift_description(0.1), "0.1");
        assert_eq!(swift_description(100.0), "100.0");
    }
}
