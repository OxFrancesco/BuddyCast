// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcDateFormatters.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// `DateFormatter` becomes a small renderer of the ICU patterns the grammars use, in English.

use super::calendar::{CalcCalendar, HourCycle, Instant, Zone};

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];

/// `date` in `zone`, laid out by an ICU date pattern such as `EEEE, d MMMM`.
pub fn string(date: Instant, calendar: &CalcCalendar, zone: &Zone, pattern: &str) -> String {
    render(date, calendar, zone, pattern)
}

/// For clock times: a `j` lets the locale and the 24-hour switch choose between `h a` and `HH`.
pub fn template(date: Instant, calendar: &CalcCalendar, zone: &Zone, template: &str) -> String {
    let twelve = calendar.locale.hour_cycle() == HourCycle::H12;
    let seconds = template.contains("ss");
    let pattern = match (twelve, seconds) {
        (true, false) => "h:mm a",
        (true, true) => "h:mm:ss a",
        (false, false) => "HH:mm",
        (false, true) => "HH:mm:ss",
    };
    render(date, calendar, zone, pattern)
}

fn render(date: Instant, calendar: &CalcCalendar, zone: &Zone, pattern: &str) -> String {
    let local = calendar.with_zone(zone.clone());
    let parts = local.parts(date);
    let offset = zone.offset_at(date);
    let chars: Vec<char> = pattern.chars().collect();
    let mut output = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '\'' {
                output.push(chars[j]);
                j += 1;
            }
            i = j + 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            output.push(c);
            i += 1;
            continue;
        }
        let mut count = 1;
        while i + count < chars.len() && chars[i + count] == c {
            count += 1;
        }
        i += count;
        match c {
            'E' => {
                let name = WEEKDAYS[(parts.weekday - 1) as usize];
                output.push_str(if count >= 4 { name } else { &name[..3] });
            }
            'd' => output.push_str(&pad(parts.day as i64, count)),
            'M' | 'L' => {
                let name = MONTHS[(parts.month - 1) as usize];
                match count {
                    1 | 2 => output.push_str(&pad(parts.month as i64, count)),
                    3 => output.push_str(&name[..3]),
                    _ => output.push_str(name),
                }
            }
            'y' => {
                if count == 2 {
                    output.push_str(&pad((parts.year as i64).rem_euclid(100), 2));
                } else {
                    output.push_str(&pad(parts.year as i64, count));
                }
            }
            'H' => output.push_str(&pad(parts.hour as i64, count)),
            'h' => {
                let hour = if parts.hour % 12 == 0 { 12 } else { parts.hour % 12 };
                output.push_str(&pad(hour as i64, count));
            }
            'm' => output.push_str(&pad(parts.minute as i64, count)),
            's' => output.push_str(&pad(parts.second as i64, count)),
            'a' => {
                let (am, pm) = calendar.locale.am_pm();
                output.push_str(if parts.hour < 12 { am } else { pm });
            }
            'x' | 'X' => {
                if c == 'X' && offset == 0 {
                    output.push('Z');
                } else {
                    let sign = if offset < 0 { '-' } else { '+' };
                    let minutes = offset.abs() / 60;
                    if count >= 3 {
                        output.push_str(&format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60));
                    } else {
                        output.push_str(&format!("{sign}{:02}{:02}", minutes / 60, minutes % 60));
                    }
                }
            }
            other => {
                for _ in 0..count {
                    output.push(other);
                }
            }
        }
    }
    output
}

fn pad(value: i64, width: usize) -> String {
    if value < 0 {
        return format!("-{:0width$}", -value, width = width);
    }
    format!("{value:0width$}")
}
