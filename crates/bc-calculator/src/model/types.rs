// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcValue.swift`, `CalcDimension.swift`,
// `CalcToken.swift`, `CalcOperator.swift`, `CalcNumberBase.swift`, `UnitDef.swift` and
// `UnitCategory.swift` (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::currency::CurrencyDef;

// MARK: - Dimension

#[derive(Clone, Copy, Debug, Default)]
pub struct CalcDimension {
    pub length: f64,
    pub mass: f64,
    pub time: f64,
    pub data: f64,
    pub electric_current: f64,
    pub pixels: f64,
    pub currency: f64,
    pub substance: f64,
}

impl CalcDimension {
    pub const SCALAR: CalcDimension = CalcDimension {
        length: 0.0,
        mass: 0.0,
        time: 0.0,
        data: 0.0,
        electric_current: 0.0,
        pixels: 0.0,
        currency: 0.0,
        substance: 0.0,
    };

    fn fields(&self) -> [f64; 8] {
        [
            self.length,
            self.mass,
            self.time,
            self.data,
            self.electric_current,
            self.pixels,
            self.currency,
            self.substance,
        ]
    }

    pub fn adding(&self, other: &Self, scale: f64) -> Self {
        Self {
            length: self.length + other.length * scale,
            mass: self.mass + other.mass * scale,
            time: self.time + other.time * scale,
            data: self.data + other.data * scale,
            electric_current: self.electric_current + other.electric_current * scale,
            pixels: self.pixels + other.pixels * scale,
            currency: self.currency + other.currency * scale,
            substance: self.substance + other.substance * scale,
        }
    }

    pub fn raised(&self, power: f64) -> Self {
        Self {
            length: self.length * power,
            mass: self.mass * power,
            time: self.time * power,
            data: self.data * power,
            electric_current: self.electric_current * power,
            pixels: self.pixels * power,
            currency: self.currency * power,
            substance: self.substance * power,
        }
    }

    pub fn currency_only() -> Self {
        Self { currency: 1.0, ..Self::SCALAR }
    }

    pub fn is_scalar(&self) -> bool {
        *self == Self::SCALAR
    }
}

impl PartialEq for CalcDimension {
    fn eq(&self, other: &Self) -> bool {
        self.fields() == other.fields()
    }
}

impl Eq for CalcDimension {}

impl Hash for CalcDimension {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for field in self.fields() {
            // Swift hashes -0 and 0 alike, as they compare equal.
            let normalized = if field == 0.0 { 0.0 } else { field };
            normalized.to_bits().hash(state);
        }
    }
}

macro_rules! dim {
    ($($field:ident : $value:expr),* $(,)?) => {
        CalcDimension { $($field: $value as f64,)* ..CalcDimension::SCALAR }
    };
}
pub(crate) use dim;

// MARK: - Unit category

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitCategory {
    Length,
    Weight,
    Temperature,
    Time,
    Area,
    Volume,
    DigitalStorage,
    Angle,
    Speed,
    Pressure,
    DataRate,
    Acceleration,
    Force,
    Energy,
    Power,
    Frequency,
    ElectricCurrent,
    Voltage,
    Resistance,
    ElectricCharge,
    VolumeFlow,
    Capacitance,
    Inductance,
    Conductance,
    MagneticFlux,
    MagneticFluxDensity,
    Torque,
    Substance,
    FuelEconomy,
    FuelConsumption,
    Pixels,
    PixelArea,
    PixelDensity,
    Compound,
}

impl UnitCategory {
    pub fn from_raw(raw: &str) -> Option<Self> {
        use UnitCategory::*;
        Some(match raw {
            "length" => Length,
            "weight" => Weight,
            "temperature" => Temperature,
            "time" => Time,
            "area" => Area,
            "volume" => Volume,
            "digitalStorage" => DigitalStorage,
            "angle" => Angle,
            "speed" => Speed,
            "pressure" => Pressure,
            "dataRate" => DataRate,
            "acceleration" => Acceleration,
            "force" => Force,
            "energy" => Energy,
            "power" => Power,
            "frequency" => Frequency,
            "electricCurrent" => ElectricCurrent,
            "voltage" => Voltage,
            "resistance" => Resistance,
            "electricCharge" => ElectricCharge,
            "volumeFlow" => VolumeFlow,
            "capacitance" => Capacitance,
            "inductance" => Inductance,
            "conductance" => Conductance,
            "magneticFlux" => MagneticFlux,
            "magneticFluxDensity" => MagneticFluxDensity,
            "torque" => Torque,
            "substance" => Substance,
            "fuelEconomy" => FuelEconomy,
            "fuelConsumption" => FuelConsumption,
            "pixels" => Pixels,
            "pixelArea" => PixelArea,
            "pixelDensity" => PixelDensity,
            "compound" => Compound,
            _ => return None,
        })
    }

    pub fn display_name(&self) -> &'static str {
        use UnitCategory::*;
        match self {
            Length => "Length",
            Weight => "Weight",
            Temperature => "Temperature",
            Time => "Time",
            Area => "Area",
            Volume => "Volume",
            DigitalStorage => "Digital Storage",
            Angle => "Angle",
            Speed => "Speed",
            Pressure => "Pressure",
            DataRate => "Data Transfer Rate",
            Acceleration => "Acceleration",
            Force => "Force",
            Energy => "Energy",
            Power => "Power",
            Frequency => "Frequency",
            ElectricCurrent => "Electric Current",
            Voltage => "Voltage",
            Resistance => "Resistance",
            ElectricCharge => "Electric Charge",
            VolumeFlow => "Volume Flow Rate",
            Capacitance => "Capacitance",
            Inductance => "Inductance",
            Conductance => "Conductance",
            MagneticFlux => "Magnetic Flux",
            MagneticFluxDensity => "Magnetic Flux Density",
            Torque => "Torque",
            Substance => "Amount of Substance",
            FuelEconomy => "Fuel Economy",
            FuelConsumption => "Fuel Consumption",
            Compound => "Compound Units",
            Pixels => "Pixels",
            PixelArea => "Pixel Area",
            PixelDensity => "Pixel Density",
        }
    }

    pub fn dimension(&self) -> Option<CalcDimension> {
        use UnitCategory::*;
        Some(match self {
            Length => dim!(length: 1),
            Weight => dim!(mass: 1),
            Time => dim!(time: 1),
            Area => dim!(length: 2),
            Volume => dim!(length: 3),
            DigitalStorage => dim!(data: 1),
            Speed => dim!(length: 1, time: -1),
            Pressure => dim!(length: -1, mass: 1, time: -2),
            DataRate => dim!(time: -1, data: 1),
            Acceleration => dim!(length: 1, time: -2),
            Force => dim!(length: 1, mass: 1, time: -2),
            Energy => dim!(length: 2, mass: 1, time: -2),
            Power => dim!(length: 2, mass: 1, time: -3),
            Frequency => dim!(time: -1),
            ElectricCurrent => dim!(electric_current: 1),
            Voltage => dim!(length: 2, mass: 1, time: -3, electric_current: -1),
            Resistance => dim!(length: 2, mass: 1, time: -3, electric_current: -2),
            ElectricCharge => dim!(time: 1, electric_current: 1),
            VolumeFlow => dim!(length: 3, time: -1),
            Capacitance => dim!(length: -2, mass: -1, time: 4, electric_current: 2),
            Inductance => dim!(length: 2, mass: 1, time: -2, electric_current: -2),
            Conductance => dim!(length: -2, mass: -1, time: 3, electric_current: 2),
            MagneticFlux => dim!(length: 2, mass: 1, time: -2, electric_current: -1),
            MagneticFluxDensity => dim!(mass: 1, time: -2, electric_current: -1),
            Torque => dim!(length: 2, mass: 1, time: -2),
            Substance => dim!(substance: 1),
            FuelEconomy => dim!(length: -2),
            FuelConsumption => dim!(length: 2),
            Pixels => dim!(pixels: 1),
            PixelArea => dim!(pixels: 2),
            PixelDensity => dim!(length: -1, pixels: 1),
            Temperature | Angle | Compound => return None,
        })
    }
}

// MARK: - Unit

/// A unit as an affine map onto its base: `base = value * factor + offset`. Temperature only.
#[derive(Clone, Debug)]
pub struct UnitDef {
    /// Canonical display form: "mi", "°F", "GiB".
    pub symbol: String,
    /// Long label for the card badge: "Miles", "Fahrenheit".
    pub name: String,
    pub category: UnitCategory,
    pub factor: f64,
    pub offset: f64,
    pub derived_dimension: Option<CalcDimension>,
    pub currency: Option<CurrencyDef>,
}

pub type Unit = Arc<UnitDef>;

impl PartialEq for UnitDef {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
            || (self.symbol == other.symbol
                && self.name == other.name
                && self.category == other.category
                && self.factor == other.factor
                && self.offset == other.offset
                && self.derived_dimension == other.derived_dimension
                && self.currency == other.currency)
    }
}

impl UnitDef {
    pub fn new(symbol: &str, name: &str, category: UnitCategory, factor: f64) -> Self {
        Self {
            symbol: symbol.to_string(),
            name: name.to_string(),
            category,
            factor,
            offset: 0.0,
            derived_dimension: None,
            currency: None,
        }
    }

    pub fn derived(
        symbol: String,
        name: &str,
        category: UnitCategory,
        factor: f64,
        dimension: CalcDimension,
        currency: Option<CurrencyDef>,
    ) -> Self {
        Self {
            symbol,
            name: name.to_string(),
            category,
            factor,
            offset: 0.0,
            derived_dimension: Some(dimension),
            currency,
        }
    }

    pub fn dimension(&self) -> Option<CalcDimension> {
        self.derived_dimension.or_else(|| self.category.dimension())
    }

    pub fn is_compatible(&self, other: &UnitDef) -> bool {
        if self.category != UnitCategory::Compound && self.category == other.category {
            return true;
        }
        match self.dimension() {
            Some(dimension) => Some(dimension) == other.dimension(),
            None => false,
        }
    }
}

// MARK: - Value

#[derive(Clone, Debug)]
pub enum Kind {
    Scalar,
    Unit(Unit),
    Currency(CurrencyDef),
}

#[derive(Clone, Debug)]
pub struct CalcValue {
    pub amount: f64,
    pub kind: Kind,
    pub is_percent: bool,
    pub is_boolean: bool,
    /// `24.5 l / 350 km` lands on area's dimension, so only the division knows it was fuel.
    pub is_fuel_ratio: bool,
}

impl CalcValue {
    pub fn new(amount: f64, kind: Kind) -> Self {
        Self { amount, kind, is_percent: false, is_boolean: false, is_fuel_ratio: false }
    }

    pub fn scalar(amount: f64) -> Self {
        Self::new(amount, Kind::Scalar)
    }

    pub fn effective(&self) -> f64 {
        if self.is_percent { self.amount / 100.0 } else { self.amount }
    }

    pub fn is_currency(&self) -> bool {
        matches!(self.kind, Kind::Currency(_))
    }

    pub fn is_scalar(&self) -> bool {
        matches!(self.kind, Kind::Scalar)
    }
}

// MARK: - Tokens

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalcNumberBase {
    Binary = 2,
    Octal = 8,
    Decimal = 10,
    Hexadecimal = 16,
}

impl CalcNumberBase {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "bin" | "binary" => Self::Binary,
            "oct" | "octal" => Self::Octal,
            "dec" | "decimal" => Self::Decimal,
            "hex" | "hexadecimal" => Self::Hexadecimal,
            _ => return None,
        })
    }

    pub fn from_radix(radix: u32) -> Option<Self> {
        Some(match radix {
            2 => Self::Binary,
            8 => Self::Octal,
            10 => Self::Decimal,
            16 => Self::Hexadecimal,
            _ => return None,
        })
    }

    pub fn radix(&self) -> u32 {
        *self as u32
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Binary => "Binary",
            Self::Octal => "Octal",
            Self::Decimal => "Decimal",
            Self::Hexadecimal => "Hexadecimal",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::Binary => "0b",
            Self::Octal => "0o",
            Self::Decimal => "",
            Self::Hexadecimal => "0x",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalcOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Factorial,
    Percent,
    Open,
    Close,
    BitAnd,
    BitOr,
    BitNot,
    BitXor,
    ShiftLeft,
    ShiftRight,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
}

impl CalcOperator {
    pub fn from_char(c: char) -> Option<Self> {
        use CalcOperator::*;
        Some(match c {
            '+' => Add,
            '-' => Subtract,
            '*' => Multiply,
            '/' => Divide,
            '^' => Power,
            '!' => Factorial,
            '%' => Percent,
            '(' => Open,
            ')' => Close,
            '&' => BitAnd,
            '|' => BitOr,
            '~' => BitNot,
            '⊻' => BitXor,
            '«' => ShiftLeft,
            '»' => ShiftRight,
            '≡' => Equal,
            '≠' => NotEqual,
            '<' => Less,
            '>' => Greater,
            '≤' => LessEqual,
            '≥' => GreaterEqual,
            _ => return None,
        })
    }

    pub fn raw(&self) -> char {
        use CalcOperator::*;
        match self {
            Add => '+',
            Subtract => '-',
            Multiply => '*',
            Divide => '/',
            Power => '^',
            Factorial => '!',
            Percent => '%',
            Open => '(',
            Close => ')',
            BitAnd => '&',
            BitOr => '|',
            BitNot => '~',
            BitXor => '⊻',
            ShiftLeft => '«',
            ShiftRight => '»',
            Equal => '≡',
            NotEqual => '≠',
            Less => '<',
            Greater => '>',
            LessEqual => '≤',
            GreaterEqual => '≥',
        }
    }

    pub fn binding_power(&self) -> Option<i32> {
        use CalcOperator::*;
        match self {
            Equal | NotEqual | Less | Greater | LessEqual | GreaterEqual => Some(2),
            BitOr => Some(5),
            BitXor => Some(6),
            BitAnd => Some(7),
            ShiftLeft | ShiftRight => Some(8),
            Add | Subtract => Some(10),
            Multiply | Divide => Some(20),
            Power => Some(30),
            _ => None,
        }
    }

    pub fn text(&self) -> String {
        match self {
            CalcOperator::Equal => "==".into(),
            CalcOperator::ShiftLeft => "<<".into(),
            CalcOperator::ShiftRight => ">>".into(),
            CalcOperator::BitXor => "xor".into(),
            other => other.raw().to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CalcToken {
    Number(f64),
    /// Shorthand (`10k`, `1e5`, `2 million`), kept distinct so a lone one still earns a card.
    CompactNumber(f64),
    /// Radix-prefixed integer literal (0xff / 0b1010 / 0o777), kept exact for base conversion.
    IntLiteral(u64, CalcNumberBase),
    Ident(String),
    Op(CalcOperator),
    /// `->` or `→`.
    Arrow,
    Comma,
}

impl CalcToken {
    pub fn ident(name: &str) -> Self {
        CalcToken::Ident(name.to_string())
    }

    pub fn is_ident(&self, name: &str) -> bool {
        matches!(self, CalcToken::Ident(n) if n == name)
    }

    pub fn ident_name(&self) -> Option<&str> {
        match self {
            CalcToken::Ident(name) => Some(name),
            _ => None,
        }
    }

    pub fn is_op(&self, op: CalcOperator) -> bool {
        matches!(self, CalcToken::Op(o) if *o == op)
    }
}

/// The runs `pattern` leaves open — each `None` is one — or None unless the whole query matches.
pub fn operands(tokens: &[CalcToken], pattern: &[Option<CalcToken>]) -> Option<Vec<Vec<CalcToken>>> {
    let mut result: Vec<Vec<CalcToken>> = Vec::new();
    let mut cursor = 0;
    for (index, part) in pattern.iter().enumerate() {
        if let Some(fixed) = part {
            if cursor >= tokens.len() || tokens[cursor] != *fixed {
                return None;
            }
            cursor += 1;
            continue;
        }
        let mut end = tokens.len();
        if let Some(Some(next)) = pattern.get(index + 1) {
            if cursor >= tokens.len() {
                return None;
            }
            let found = tokens[(cursor + 1)..].iter().position(|t| t == next)? + cursor + 1;
            end = found;
        }
        if end <= cursor {
            return None;
        }
        result.push(tokens[cursor..end].to_vec());
        cursor = end;
    }
    if cursor == tokens.len() { Some(result) } else { None }
}

/// Builds a pattern from words (`Some(ident)`), `None` holes and `%`.
#[macro_export]
#[doc(hidden)]
macro_rules! pat {
    (@one _) => { None };
    (@one %) => { Some($crate::model::types::CalcToken::Op($crate::model::types::CalcOperator::Percent)) };
    (@one /) => { Some($crate::model::types::CalcToken::Op($crate::model::types::CalcOperator::Divide)) };
    (@one ^) => { Some($crate::model::types::CalcToken::Op($crate::model::types::CalcOperator::Power)) };
    (@one $word:literal) => { Some($crate::model::types::CalcToken::Ident($word.to_string())) };
    ($($part:tt),* $(,)?) => { vec![$(pat!(@one $part)),*] };
}
pub(crate) use pat;
