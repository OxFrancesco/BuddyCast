// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcScience.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::formatter::{self, parse_double};
use super::is_letter;
use super::result::{CalcResult, Payload};
use super::text::capitalized;

/// Tinycast's `CalcResult??`: a phrase that is named but does not solve stops the engine there.
pub enum Science {
    NotNamed,
    Stop,
    Answer(CalcResult),
}

const ANCHORS: &[&str] = &[
    "molar", "molecular", "light", "sound", "gravity", "gravitational", "planck", "boltzmann", "avogadro", "gas",
    "elementary", "electron", "proton", "neutron", "earth", "solar", "sun", "absolute",
];

pub fn evaluate(query: &str, solve: &dyn Fn(&str) -> Option<CalcResult>) -> Science {
    let found = anchors(query);
    if found.is_empty() {
        return Science::NotNamed;
    }
    if found.iter().any(|w| w == "molar" || w == "molecular") {
        match molar_mass(query) {
            Science::NotNamed => {}
            other => return other,
        }
    }
    let candidates: Vec<(&str, &str)> =
        found.iter().flat_map(|w| BY_ANCHOR.get(w.as_str()).cloned().unwrap_or_default()).collect();
    constant(query, &candidates, solve)
}

fn anchors(query: &str) -> Vec<String> {
    let bytes = query.as_bytes();
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    let mut index = 0;
    loop {
        let folded = if index < bytes.len() { bytes[index] | 0x20 } else { 0 };
        if folded.is_ascii_lowercase() {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(begin) = start {
            if (3..=13).contains(&(index - begin)) {
                let word = query[begin..index].to_lowercase();
                if ANCHORS.contains(&word.as_str()) {
                    found.push(word);
                }
            }
            start = None;
        }
        if index >= bytes.len() {
            return found;
        }
        index += 1;
    }
}

const CONSTANTS: &[(&str, &str)] = &[
    ("speed of light", "299792458 m/s"),
    ("light speed", "299792458 m/s"),
    ("speed of sound", "343 m/s"),
    ("standard gravity", "9.80665 m/s2"),
    ("gravity", "9.80665 m/s2"),
    ("gravitational constant", "6.6743e-11 m³/(kg·s²)"),
    ("planck constant", "6.62607015e-34 J*s"),
    ("planck's constant", "6.62607015e-34 J*s"),
    ("boltzmann constant", "1.380649e-23 J/K"),
    ("avogadro constant", "6.02214076e23 /mol"),
    ("avogadro number", "6.02214076e23"),
    ("avogadro's number", "6.02214076e23"),
    ("gas constant", "8.314462618 J/(mol·K)"),
    ("elementary charge", "1.602176634e-19 coulomb"),
    ("electron mass", "9.1093837015e-31 kg"),
    ("proton mass", "1.67262192369e-27 kg"),
    ("neutron mass", "1.67492749804e-27 kg"),
    ("earth mass", "5.9722e24 kg"),
    ("mass of earth", "5.9722e24 kg"),
    ("earth radius", "6371 km"),
    ("radius of earth", "6371 km"),
    ("solar mass", "1.98847e30 kg"),
    ("mass of the sun", "1.98847e30 kg"),
    ("absolute zero", "-273.15 °C"),
];

static BY_ANCHOR: LazyLock<HashMap<&'static str, Vec<(&'static str, &'static str)>>> = LazyLock::new(|| {
    let mut table: HashMap<&'static str, Vec<(&'static str, &'static str)>> = HashMap::new();
    for &(phrase, literal) in CONSTANTS {
        for word in phrase.split(|c: char| !is_letter(c)).filter(|w| !w.is_empty()) {
            if let Some(anchor) = ANCHORS.iter().find(|a| **a == word) {
                table.entry(anchor).or_default().push((phrase, literal));
            }
        }
    }
    table
});

/// Byte range of `phrase` in `query`, ignoring ASCII case.
fn find_case_insensitive(query: &str, phrase: &str) -> Option<(usize, usize)> {
    let lowered = query.to_lowercase();
    if lowered.len() != query.len() {
        // A case mapping changed the length; compare character by character.
        let chars: Vec<(usize, char)> = query.char_indices().collect();
        let target: Vec<char> = phrase.chars().collect();
        for start in 0..chars.len() {
            if start + target.len() > chars.len() {
                break;
            }
            let matches = (0..target.len())
                .all(|k| chars[start + k].1.to_lowercase().eq(target[k].to_lowercase()));
            if matches {
                let begin = chars[start].0;
                let end = chars.get(start + target.len()).map_or(query.len(), |c| c.0);
                return Some((begin, end));
            }
        }
        return None;
    }
    lowered.find(phrase).map(|begin| (begin, begin + phrase.len()))
}

fn constant(query: &str, candidates: &[(&str, &str)], solve: &dyn Fn(&str) -> Option<CalcResult>) -> Science {
    for &(phrase, literal) in candidates {
        let Some((begin, end)) = find_case_insensitive(query, phrase) else { continue };
        if !is_word(begin, end, query) {
            continue;
        }
        let rest = format!("{}{}", &query[..begin], &query[end..]);
        let name = capitalized(phrase);
        if rest.chars().all(|c| c == ' ') || super::trim_spaces(&rest).to_lowercase() == "the" {
            let value: String = literal.chars().take_while(|c| *c != ' ').collect();
            let unit = &literal[value.len()..];
            let Some(number) = parse_double(&value) else { return Science::Stop };
            let text = formatter::grouped(&formatter::copy_text(number)) + unit;
            return Science::Answer(CalcResult::badged(
                query,
                &name,
                "Value",
                Payload::value(text, formatter::copy_text(number) + unit),
            ));
        }
        let replaced = format!("{}{}{}", &query[..begin], literal, &query[end..]);
        let Some(solved) = solve(&replaced) else { return Science::Stop };
        if !solved.is_actionable() {
            return Science::Stop;
        }
        return Science::Answer(CalcResult {
            expression: query.to_string(),
            source_badge: Some(name),
            target_badge: solved.target_badge,
            payload: solved.payload,
            can_chain: solved.can_chain,
            is_currency: false,
        });
    }
    Science::NotNamed
}

fn is_word(begin: usize, end: usize, text: &str) -> bool {
    let before = text[..begin].chars().next_back();
    let after = text[end..].chars().next();
    !before.is_some_and(is_letter) && !after.is_some_and(is_letter)
}

const LEADS: &[&str] = &["molar mass of ", "molar mass ", "molecular weight of ", "molecular mass of "];

fn molar_mass(query: &str) -> Science {
    let lowered = query.to_lowercase();
    let formula: String = if let Some(lead) = LEADS.iter().find(|lead| lowered.starts_with(*lead)) {
        query.chars().skip(lead.chars().count()).collect()
    } else if lowered.ends_with(" molar mass") {
        let count = query.chars().count() - " molar mass".len();
        query.chars().take(count).collect()
    } else {
        return Science::NotNamed;
    };
    let trimmed = super::trim_spaces(&formula);
    if trimmed.is_empty() || trimmed.chars().count() > 64 || trimmed.starts_with("of") {
        return Science::Stop;
    }
    let Some(grams) = mass(&trimmed) else { return Science::Stop };
    Science::Answer(
        CalcResult::badged(
            query,
            &trimmed,
            "Molar Mass",
            Payload::number_with_suffix((grams * 1000.0).round() / 1000.0, " g/mol"),
        )
        .chaining(false),
    )
}

static WEIGHTS: LazyLock<HashMap<&'static str, f64>> = LazyLock::new(|| {
    const TABLE: &str = "H 1.008 He 4.0026 Li 6.94 Be 9.0122 B 10.81 C 12.011 N 14.007 O 15.999 F 18.998 Ne 20.18 \
        Na 22.99 Mg 24.305 Al 26.982 Si 28.085 P 30.974 S 32.06 Cl 35.45 Ar 39.95 K 39.098 Ca 40.078 \
        Sc 44.956 Ti 47.867 V 50.942 Cr 51.996 Mn 54.938 Fe 55.845 Co 58.933 Ni 58.693 Cu 63.546 \
        Zn 65.38 Ga 69.723 Ge 72.63 As 74.922 Se 78.971 Br 79.904 Kr 83.798 Rb 85.468 Sr 87.62 \
        Y 88.906 Zr 91.224 Nb 92.906 Mo 95.95 Tc 98 Ru 101.07 Rh 102.91 Pd 106.42 Ag 107.87 \
        Cd 112.41 In 114.82 Sn 118.71 Sb 121.76 Te 127.6 I 126.9 Xe 131.29 Cs 132.91 Ba 137.33 \
        La 138.91 Ce 140.12 Pr 140.91 Nd 144.24 Pm 145 Sm 150.36 Eu 151.96 Gd 157.25 Tb 158.93 \
        Dy 162.5 Ho 164.93 Er 167.26 Tm 168.93 Yb 173.05 Lu 174.97 Hf 178.49 Ta 180.95 W 183.84 \
        Re 186.21 Os 190.23 Ir 192.22 Pt 195.08 Au 196.97 Hg 200.59 Tl 204.38 Pb 207.2 Bi 208.98 \
        Po 209 At 210 Rn 222 Fr 223 Ra 226 Ac 227 Th 232.04 Pa 231.04 U 238.03 Np 237 Pu 244 \
        Am 243 Cm 247 Bk 247 Cf 251 Es 252 Fm 257 Md 258 No 259 Lr 266";
    let fields: Vec<&str> = TABLE.split(' ').filter(|f| !f.is_empty()).collect();
    fields.chunks(2).map(|pair| (pair[0], pair[1].parse().unwrap_or(0.0))).collect()
});

fn mass(formula: &str) -> Option<f64> {
    let is_cased = formula.chars().any(char::is_uppercase);
    // Lowercase needs a digit, or a word such as `water` would read as W·At·Er.
    if !(is_cased || formula.chars().any(super::is_number)) {
        return None;
    }
    let written = if is_cased { formula.to_string() } else { lowercase_symbols(formula)? };
    let mut total = 0.0;
    for part in written.split(['·', '*', '•', '.']).filter(|p| !p.is_empty()) {
        let digits: String = part.chars().take_while(|c| super::is_number(*c)).collect();
        let mut chars: Vec<char> = part.chars().skip(digits.chars().count()).collect();
        chars.push('\0');
        let mut index = 0;
        let group_mass = group(&chars, &mut index, 0)?;
        if chars[index] != '\0' {
            return None;
        }
        let multiplier = if digits.is_empty() { 1.0 } else { digits.parse::<f64>().unwrap_or(1.0) };
        total += group_mass * multiplier;
    }
    (total > 0.0).then_some(total)
}

fn group(chars: &[char], index: &mut usize, depth: usize) -> Option<f64> {
    if depth >= 8 {
        return None;
    }
    let mut total = 0.0;
    loop {
        let c = chars[*index];
        let part = if c == '(' || c == '[' {
            *index += 1;
            let inner = group(chars, index, depth + 1)?;
            if !(chars[*index] == ')' || chars[*index] == ']') {
                return None;
            }
            *index += 1;
            inner
        } else if c.is_uppercase() {
            let mut symbol = c.to_string();
            *index += 1;
            if chars[*index].is_lowercase() {
                symbol.push(chars[*index]);
                *index += 1;
            }
            *WEIGHTS.get(symbol.as_str())?
        } else {
            return if total > 0.0 { Some(total) } else { None };
        };
        let mut count = 0u64;
        while chars[*index].is_ascii_digit() {
            if count >= 100_000 {
                return None;
            }
            count = count * 10 + chars[*index].to_digit(10).unwrap_or(0) as u64;
            *index += 1;
        }
        total += part * count.max(1) as f64;
    }
}

/// Lowercase has no case to split on, so `co2` (CO₂ or Co₂) stays silent rather than guessing.
fn lowercase_symbols(formula: &str) -> Option<String> {
    let mut output = String::new();
    let mut run = String::new();
    for c in formula.chars().chain(std::iter::once(' ')) {
        if is_letter(c) {
            run.push(c);
            continue;
        }
        if !run.is_empty() {
            output.push_str(&symbols(&run)?);
            run.clear();
        }
        output.push(c);
    }
    output.pop();
    Some(output)
}

fn symbols(run: &str) -> Option<String> {
    let letters: Vec<char> = run.chars().collect();
    let n = letters.len();
    let mut tails: Vec<Option<String>> = vec![None; n + 1];
    let mut readings = vec![0u32; n + 1];
    tails[n] = Some(String::new());
    readings[n] = 1;
    for start in (0..n).rev() {
        for length in 1..=2.min(n - start) {
            let symbol = capitalized(&letters[start..start + length].iter().collect::<String>());
            if WEIGHTS.get(symbol.as_str()).is_none() {
                continue;
            }
            let Some(rest) = tails[start + length].clone() else { continue };
            tails[start] = Some(symbol + &rest);
            readings[start] = (readings[start] + readings[start + length]).min(2);
        }
    }
    if readings[0] == 1 { tails[0].clone() } else { None }
}
