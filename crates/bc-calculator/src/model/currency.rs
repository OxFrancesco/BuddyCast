// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcCurrency.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::currency_data;
use super::parser::CalcExpressionParser;
use super::types::CalcToken;
use super::units;

/// One currency: the ISO 4217 code shown by the amount, plus the long label used as a card badge.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CurrencyDef {
    pub code: String,
    pub name: String,
}

impl CurrencyDef {
    fn new(code: &str, name: &str) -> Self {
        Self { code: code.to_string(), name: name.to_string() }
    }
}

/// A rate snapshot in units per 1 `base`. The rate service fetches; the engine never does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurrencyRates {
    pub base: String,
    pub rates: HashMap<String, f64>,
    /// When this was downloaded, as Unix seconds: drives staleness.
    #[serde(rename = "fetchedAt")]
    pub fetched_at: f64,
}

impl CurrencyRates {
    pub fn rate(&self, code: &str) -> Option<f64> {
        if code == SATOSHI_CODE {
            return self.rate("BTC").map(|rate| rate * SATOSHIS_PER_BITCOIN);
        }
        if let Some(&rate) = self.rates.get(code) {
            if rate > 0.0 && rate.is_finite() {
                return Some(rate);
            }
        }
        if code == self.base { Some(1.0) } else { None }
    }

    /// Cross-rate through the base currency.
    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        let source = self.rate(from)?;
        let target = self.rate(to)?;
        let output = amount / source * target;
        output.is_finite().then_some(output)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConversionParse {
    Value { input: f64, from: CurrencyDef, to: CurrencyDef, output: f64 },
    /// One side is a currency, the other a measurement unit — `10 usd to kg`.
    Mismatch { from: String, to: String },
    /// Both sides are currencies but the snapshot doesn't quote one of them.
    NoRate(String),
    /// No snapshot has ever been downloaded (first run, still offline).
    Unavailable,
}

pub const CATEGORY_NAME: &str = "Currency";

/// `expr currency [to|in|->] currency`, shaped like `units::parse_conversion`, run after it.
pub fn parse_conversion(tokens: &[CalcToken], rates: Option<&CurrencyRates>) -> Option<ConversionParse> {
    let tokens = amount_first(tokens);
    let n = tokens.len();
    if n < 3 || !units::is_connector(&tokens[n - 2]) {
        return parse_pair(&tokens, rates);
    }
    let to_name = tokens[n - 1].ident_name()?;
    let from_name = tokens[n - 3].ident_name()?;

    // A side that is neither currency nor unit is just a typo, and gets no card.
    match (by_name(from_name), by_name(to_name)) {
        (None, None) => None,
        (Some(_), None) => {
            let to = units::by_name(to_name)?;
            Some(ConversionParse::Mismatch {
                from: CATEGORY_NAME.into(),
                to: to.category.display_name().into(),
            })
        }
        (None, Some(_)) => {
            let from = units::by_name(from_name)?;
            Some(ConversionParse::Mismatch {
                from: from.category.display_name().into(),
                to: CATEGORY_NAME.into(),
            })
        }
        (Some(from), Some(to)) => convert(&tokens[..n - 3], from, to, rates),
    }
}

/// Without a snapshot only a currency pair parses to `Unavailable`, whatever its amount.
pub fn is_pair(tokens: &[CalcToken]) -> bool {
    matches!(parse_conversion(tokens, None), Some(ConversionParse::Unavailable))
}

/// Money is written sign-first (`€20`), so swap it back into the `amount currency` order.
fn amount_first(tokens: &[CalcToken]) -> Vec<CalcToken> {
    let mut reordered = tokens.to_vec();
    if tokens.len() >= 2
        && tokens[0].ident_name().is_some_and(|name| by_name(name).is_some())
        && is_number_token(&tokens[1])
    {
        reordered.swap(0, 1);
    }
    reordered
}

fn convert(
    value_tokens: &[CalcToken],
    from: &CurrencyDef,
    to: &CurrencyDef,
    rates: Option<&CurrencyRates>,
) -> Option<ConversionParse> {
    let input = if value_tokens.is_empty() { 1.0 } else { CalcExpressionParser::scalar(value_tokens)? };
    let Some(rates) = rates else { return Some(ConversionParse::Unavailable) };
    if rates.rate(&from.code).is_none() {
        return Some(ConversionParse::NoRate(from.code.clone()));
    }
    if rates.rate(&to.code).is_none() {
        return Some(ConversionParse::NoRate(to.code.clone()));
    }
    let Some(output) = rates.convert(input, &from.code, &to.code) else {
        return Some(ConversionParse::NoRate(to.code.clone()));
    };
    Some(ConversionParse::Value { input, from: from.clone(), to: to.clone(), output })
}

fn is_number_token(token: &CalcToken) -> bool {
    matches!(token, CalcToken::Number(_) | CalcToken::CompactNumber(_))
}

/// `100 usd nzd`: the amount is required, as codes double as words and `try all` is a search.
fn parse_pair(tokens: &[CalcToken], rates: Option<&CurrencyRates>) -> Option<ConversionParse> {
    let n = tokens.len();
    if n < 3 {
        return None;
    }
    let from = by_name(tokens[n - 2].ident_name()?)?;
    let to = by_name(tokens[n - 1].ident_name()?)?;
    convert(&tokens[..n - 2], from, to, rates)
}

/// Hand-written because CLDR won't assign a shared noun.
const CONTESTED: &[(&str, &[&str])] = &[
    ("USD", &["dollar", "dollars"]),
    ("CHF", &["franc", "francs"]),
    ("GBP", &["pound", "pounds"]),
    ("MXN", &["peso", "pesos"]),
    ("INR", &["rupee", "rupees"]),
    ("KES", &["shilling", "shillings"]),
    ("AED", &["dirham", "dirhams"]),
    ("KRW", &["won"]),
    ("RON", &["leu", "lei"]),
    ("RUB", &["ruble", "rubles"]),
    ("SAR", &["riyal", "riyals"]),
];

/// ISO 4217's own names where CLDR differs; the standard is the source of truth.
const ISO_NAMES: &[(&str, &[&str])] = &[
    // ISO 4217 names CNY "Yuan Renminbi"; CLDR says "Chinese Yuan".
    ("CNY", &["rmb", "renminbi"]),
];

/// Codes daily use spells from CLDR's sign, not ISO 4217.
const SIGN_CODES: &[(&str, &[&str])] = &[
    // CLDR writes TWD "NT$", so Taiwan types the sign's code, not TWD.
    ("TWD", &["ntd"]),
];

/// Hand-written because no standards body names a coin.
pub const CRYPTO: &[(&str, &str, &[&str])] = &[
    ("ADA", "Cardano", &["cardano"]),
    ("AVAX", "Avalanche", &["avalanche"]),
    ("BCH", "Bitcoin Cash", &[]),
    ("BNB", "BNB", &["binance"]),
    ("BSV", "Bitcoin SV", &[]),
    ("BTC", "Bitcoin", &["bitcoin"]),
    ("DASH", "Dash", &[]),
    ("DOGE", "Dogecoin", &["dogecoin"]),
    ("DOT", "Polkadot", &["polkadot"]),
    ("EOS", "EOS", &[]),
    ("ETC", "Ethereum Classic", &[]),
    ("ETH", "Ethereum", &["ethereum", "ether"]),
    ("LTC", "Litecoin", &["litecoin"]),
    ("LUNA", "Terra", &["terra"]),
    ("NEO", "Neo", &[]),
    ("POL", "Polygon", &["polygon"]),
    ("SHIB", "Shiba Inu", &["shiba"]),
    ("SOL", "Solana", &["solana"]),
    ("TRX", "TRON", &["tron"]),
    ("USDT", "Tether", &["tether"]),
    ("XLM", "Stellar", &["stellar"]),
    ("XMR", "Monero", &["monero"]),
    ("XRP", "XRP", &["ripple"]),
];

/// The rate service builds its request from this, so the two lists cannot drift apart.
pub fn crypto_codes() -> Vec<&'static str> {
    CRYPTO.iter().map(|(code, _, _)| *code).collect()
}

/// A fixed split of BTC, so it is priced off that rate and never fetched as a coin of its own.
pub const SATOSHI_CODE: &str = "SATS";
pub const SATOSHI_NAME: &str = "Satoshi";
pub const SATOSHIS_PER_BITCOIN: f64 = 100_000_000.0;

/// Lookup by lowercased ident, generated data first so the hand-written tables above win.
static BY_NAME: LazyLock<HashMap<String, CurrencyDef>> = LazyLock::new(|| {
    let mut defs: HashMap<&str, CurrencyDef> = HashMap::new();
    let mut table: HashMap<String, CurrencyDef> = HashMap::new();
    for (code, name) in currency_data::ALL {
        let def = CurrencyDef::new(code, name);
        defs.insert(code, def.clone());
        table.insert(code.to_lowercase(), def);
    }
    for (word, code) in currency_data::ALIASES {
        if let Some(def) = defs.get(code) {
            table.insert(super::nfc(word), def.clone());
        }
    }
    // After the generated nouns, so a ticker beats one: `sol` is Solana, `soles` stays PEN.
    for (code, name, aliases) in CRYPTO {
        let def = CurrencyDef::new(code, name);
        defs.insert(code, def.clone());
        table.insert(code.to_lowercase(), def.clone());
        for word in *aliases {
            table.insert(word.to_string(), def.clone());
        }
    }
    table.insert(SATOSHI_CODE.to_lowercase(), CurrencyDef::new(SATOSHI_CODE, SATOSHI_NAME));
    for group in [CONTESTED, ISO_NAMES, SIGN_CODES] {
        for (code, words) in group {
            let Some(def) = defs.get(code) else { continue };
            for word in *words {
                table.insert(word.to_string(), def.clone());
            }
        }
    }
    table
});

pub fn by_name(name: &str) -> Option<&'static CurrencyDef> {
    BY_NAME.get(name)
}

pub fn by_code(code: &str) -> Option<&'static CurrencyDef> {
    BY_NAME.get(&code.to_lowercase())
}

/// The currency sign → lowercased ISO code table the tokenizer folds.
pub fn sign_code(c: char) -> Option<&'static str> {
    currency_data::SIGNS.iter().find(|(sign, _)| *sign == c).map(|(_, code)| *code)
}

/// Every fiat code the generated table carries.
pub fn fiat_codes() -> impl Iterator<Item = &'static str> {
    currency_data::ALL.iter().map(|(code, _)| *code)
}
