// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcEngine.swift` (`CalcResult`)
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use super::formatter;
use super::types::{CalcValue, Kind, Unit, UnitCategory};

/// What the card shows on its right side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    /// `display` is grouped ("1,234,567"); `copy_text` is the same answer, ungrouped.
    Value { display: String, copy_text: String },
    /// A friendly error, only for a clear conversion attempt — never a half-typed expression.
    Error { message: String },
}

impl Payload {
    pub fn value(display: impl Into<String>, copy_text: impl Into<String>) -> Self {
        Payload::Value { display: display.into(), copy_text: copy_text.into() }
    }

    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        Payload::Value { display: text.clone(), copy_text: text }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Payload::Error { message: message.into() }
    }

    pub fn number(value: f64) -> Self {
        Self::number_with_suffix(value, "")
    }

    pub fn number_with_suffix(value: f64, suffix: &str) -> Self {
        let text = formatter::copy_text(value);
        Payload::Value { display: formatter::grouped(&text) + suffix, copy_text: text + suffix }
    }

    /// CSS lengths copy unspaced ("24px") so the answer pastes straight into a stylesheet.
    pub fn measurement(value: f64, unit: &Unit) -> Self {
        let text = formatter::copy_text(value);
        let copy_separator = if unit.category == UnitCategory::Pixels { "" } else { " " };
        Payload::Value {
            display: format!("{} {}", formatter::grouped(&text), unit.symbol),
            copy_text: format!("{text}{copy_separator}{}", unit.symbol),
        }
    }

    pub fn money(amount: f64, code: &str) -> Self {
        let text = formatter::currency(amount);
        Payload::Value { display: format!("{} {code}", formatter::grouped(&text)), copy_text: format!("{text} {code}") }
    }

    pub fn quantity(value: &CalcValue) -> Self {
        match &value.kind {
            Kind::Scalar => Self::number(value.effective()),
            Kind::Unit(unit) => Self::measurement(value.amount, unit),
            Kind::Currency(currency) => Self::money(value.amount, &currency.code),
        }
    }
}

/// One calculator card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalcResult {
    /// Normalized echo of what was evaluated, shown on the card's left side ("3×3", "10 km").
    pub expression: String,
    /// Optional word-name pill beneath the left side; None for plain arithmetic.
    pub source_badge: Option<String>,
    /// Optional word-name pill beneath the answer (the unit or kind of result).
    pub target_badge: Option<String>,
    pub payload: Payload,
    /// False when the copy text, typed back as a query, is not this answer: dates, times, booleans.
    pub can_chain: bool,
    pub is_currency: bool,
}

impl CalcResult {
    pub fn new(expression: impl Into<String>, payload: Payload) -> Self {
        Self {
            expression: expression.into(),
            source_badge: None,
            target_badge: None,
            payload,
            can_chain: true,
            is_currency: false,
        }
    }

    pub fn badged(expression: impl Into<String>, source: &str, target: &str, payload: Payload) -> Self {
        Self {
            expression: expression.into(),
            source_badge: Some(source.to_string()),
            target_badge: Some(target.to_string()),
            payload,
            can_chain: true,
            is_currency: false,
        }
    }

    pub fn chaining(mut self, can_chain: bool) -> Self {
        self.can_chain = can_chain;
        self
    }

    pub fn currency(mut self, is_currency: bool) -> Self {
        self.is_currency = is_currency;
        self
    }

    /// A phrase's card: the query echoed with its spacing collapsed, badged by what it answers.
    pub fn phrase(query: &str, payload: Payload, target: &str) -> Self {
        Self::badged(formatter::blank_words(query).join(" "), "Expression", target, payload)
    }

    /// True only for a copyable value; an error card has no primary action and no actions menu.
    pub fn is_actionable(&self) -> bool {
        matches!(self.payload, Payload::Value { .. })
    }

    /// The grouped answer, when this card has one.
    pub fn display(&self) -> Option<&str> {
        match &self.payload {
            Payload::Value { display, .. } => Some(display),
            Payload::Error { .. } => None,
        }
    }

    /// The ungrouped answer that goes to the clipboard, when this card has one.
    pub fn copy_text(&self) -> Option<&str> {
        match &self.payload {
            Payload::Value { copy_text, .. } => Some(copy_text),
            Payload::Error { .. } => None,
        }
    }

    /// The error message, for an error card.
    pub fn error(&self) -> Option<&str> {
        match &self.payload {
            Payload::Error { message } => Some(message),
            Payload::Value { .. } => None,
        }
    }

    /// `expression = answer`, the "copy with expression" action's text (canonical form).
    pub fn copy_with_expression(&self) -> Option<String> {
        self.copy_text().map(|copy| format!("{} = {copy}", self.expression))
    }
}
