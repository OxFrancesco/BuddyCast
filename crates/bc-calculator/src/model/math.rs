// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcMath.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::f64::consts::{E, PI};

use super::types::CalcOperator;

pub fn function(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "sqrt" => f64::sqrt,
        "log" => f64::log10,
        "ln" => f64::ln,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "abs" => f64::abs,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        "round" => f64::round,
        "cot" => |x| 1.0 / x.tan(),
        "sec" => |x| 1.0 / x.cos(),
        "csc" => |x| 1.0 / x.sin(),
        "asin" | "arcsin" => f64::asin,
        "acos" | "arccos" => f64::acos,
        "atan" | "arctan" => f64::atan,
        "sinh" => f64::sinh,
        "cosh" => f64::cosh,
        "tanh" => f64::tanh,
        "asinh" => f64::asinh,
        "acosh" => f64::acosh,
        "atanh" => f64::atanh,
        "cbrt" => f64::cbrt,
        "exp" => f64::exp,
        "log2" => f64::log2,
        "sign" => |x| {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        },
        "trunc" => f64::trunc,
        _ => return None,
    })
}

pub fn constant(name: &str) -> Option<f64> {
    Some(match name {
        "pi" | "π" => PI,
        "e" => E,
        "tau" | "τ" => 2.0 * PI,
        "phi" => (1.0 + 5f64.sqrt()) / 2.0,
        "half" => 0.5,
        _ => return None,
    })
}

/// Factorial for non-negative integers; 170! is the last value representable as a Double.
pub fn factorial(value: f64) -> Option<f64> {
    if !(value >= 0.0 && value.round() == value && value <= 170.0) {
        return None;
    }
    let mut result = 1.0;
    let mut next = 2.0;
    while next <= value {
        result *= next;
        next += 1.0;
    }
    Some(result)
}

pub const MULTIPLE_ARGUMENTS: &[&str] = &[
    "hypot", "round", "log", "gcd", "lcm", "atan2", "pow", "root", "fmod", "min", "max", "sum", "avg", "mean",
    "average", "median", "count", "stddev", "stdev",
];

pub const MEASUREMENTS: &[&str] =
    &["hypot", "round", "min", "max", "sum", "avg", "mean", "average", "median", "stddev", "stdev"];

pub fn has_multiple_arguments(name: &str) -> bool {
    MULTIPLE_ARGUMENTS.contains(&name)
}

pub fn keeps_unit(name: &str) -> bool {
    MEASUREMENTS.contains(&name)
}

pub fn is_function(name: &str) -> bool {
    function(name).is_some() || has_multiple_arguments(name)
}

fn mean(values: &[f64]) -> f64 {
    let count = values.len() as f64;
    values.iter().fold(0.0, |acc, v| acc + v / count)
}

pub fn evaluate(name: &str, values: &[f64]) -> Option<f64> {
    if values.is_empty() || !values.iter().all(|v| v.is_finite()) {
        return None;
    }
    let first = values[0];
    let result = match name {
        "min" => values.iter().copied().fold(first, f64::min),
        "max" => values.iter().copied().fold(first, f64::max),
        "sum" => values.iter().fold(0.0, |acc, v| acc + v),
        "avg" | "mean" | "average" => mean(values),
        "median" => {
            let mut sorted = values.to_vec();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let middle = sorted.len() / 2;
            if sorted.len() % 2 == 1 { sorted[middle] } else { (sorted[middle - 1] + sorted[middle]) / 2.0 }
        }
        "count" => values.len() as f64,
        "stddev" | "stdev" => {
            // The sample deviation, as spreadsheets' STDEV: a typed list is a sample, not a population.
            if values.len() < 2 {
                return None;
            }
            let mean = mean(values);
            let squares = values.iter().fold(0.0, |acc, v| acc + (v - mean) * (v - mean));
            (squares / (values.len() - 1) as f64).sqrt()
        }
        "hypot" => values.iter().fold(0.0, |acc: f64, v| acc.hypot(*v)),
        "gcd" | "lcm" => {
            let mut accumulator: i64 = if name == "gcd" { 0 } else { 1 };
            for &value in values {
                let positive = exact_integer(value)?.abs();
                let (mut a, mut b) = (accumulator, positive);
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                if name == "gcd" {
                    accumulator = a;
                } else if a == 0 {
                    accumulator = 0;
                } else {
                    accumulator = (accumulator / a).checked_mul(positive)?;
                }
            }
            let result = accumulator as f64;
            return (result.abs() < 9_007_199_254_740_992.0).then_some(result);
        }
        _ => {
            if values.len() == 1 && function(name).is_some() {
                function(name)?(first)
            } else {
                if values.len() != 2 {
                    return None;
                }
                let second = values[1];
                match name {
                    "round" => {
                        if second.fract() != 0.0 || !(-308.0..=308.0).contains(&second) {
                            return None;
                        }
                        let factor = 10f64.powf(second);
                        let scaled = first * factor;
                        if scaled.is_finite() { scaled.round() / factor } else { first }
                    }
                    "log" => {
                        if !(first > 0.0 && second > 0.0 && second != 1.0) {
                            return None;
                        }
                        first.ln() / second.ln()
                    }
                    "atan2" => first.atan2(second),
                    "pow" => first.powf(second),
                    "root" => {
                        if second == 0.0 {
                            return None;
                        }
                        if first < 0.0 && second % 2.0 != 0.0 && second.round() == second {
                            -(-first).powf(1.0 / second)
                        } else {
                            first.powf(1.0 / second)
                        }
                    }
                    "fmod" => first % second,
                    _ => return None,
                }
            }
        }
    };
    result.is_finite().then_some(result)
}

fn exact_integer(value: f64) -> Option<i64> {
    if !(value.abs() < 9_007_199_254_740_992.0) || value.fract() != 0.0 {
        return None;
    }
    Some(value as i64)
}

pub fn bitwise(op: CalcOperator, left: f64, right: f64) -> Option<f64> {
    let lhs = exact_integer(left)?;
    let rhs = exact_integer(right)?;
    let result = match op {
        CalcOperator::BitAnd => lhs & rhs,
        CalcOperator::BitOr => lhs | rhs,
        CalcOperator::BitXor => lhs ^ rhs,
        CalcOperator::BitNot => !lhs,
        CalcOperator::ShiftLeft => {
            if !(0..64).contains(&rhs) {
                return None;
            }
            let result = lhs.wrapping_shl(rhs as u32);
            if result >> rhs != lhs {
                return None;
            }
            result
        }
        CalcOperator::ShiftRight => {
            if !(0..64).contains(&rhs) {
                return None;
            }
            lhs >> rhs
        }
        _ => return None,
    };
    let result = result as f64;
    (result.abs() < 9_007_199_254_740_992.0).then_some(result)
}
