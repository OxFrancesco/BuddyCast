// SPDX-License-Identifier: AGPL-3.0-or-later
//! Name ordering in place of Foundation's `localizedStandardCompare` (Finder order: case-blind,
//! digit runs compared as numbers) and `localizedCaseInsensitiveCompare`.

use std::cmp::Ordering;

use super::search_relevance::normalized;

/// Numeric and case-blind: `Item 2` before `Item 10`.
pub fn standard_compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (normalized(a), normalized(b));
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(l), Some(r)) if l.is_ascii_digit() && r.is_ascii_digit() => {
                let left = take_digits(&mut x);
                let right = take_digits(&mut y);
                let order = left.len().cmp(&right.len()).then_with(|| left.cmp(&right));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(l), Some(r)) => {
                if l != r {
                    return l.cmp(&r);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Case- and accent-blind, without the numeric runs.
pub fn case_insensitive_compare(a: &str, b: &str) -> Ordering {
    normalized(a).cmp(&normalized(b))
}

fn take_digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(c) = chars.peek().copied().filter(char::is_ascii_digit) {
        digits.push(c);
        chars.next();
    }
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() { "0".to_string() } else { trimmed.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_runs_compare_as_numbers() {
        assert_eq!(standard_compare("Item 2", "Item 10"), Ordering::Less);
        assert_eq!(standard_compare("item", "Item"), Ordering::Equal);
        assert_eq!(standard_compare("Xcode", "Xcode-beta"), Ordering::Less);
    }
}
