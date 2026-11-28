// SPDX-License-Identifier: AGPL-3.0-or-later
//! `CGRect`, `CGSize` and `CGPoint` with CoreGraphics' semantics, which the placement math was
//! written against: a null rect, touching rects intersecting as an empty rect, half-open point
//! containment, and an inset that turns null when it would go negative.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };
    pub const fn new(x: f64, y: f64) -> Self { Self { x, y } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const ZERO: Size = Size { width: 0.0, height: 0.0 };
    pub const fn new(width: f64, height: f64) -> Self { Self { width, height } }
}

/// A rectangle in global, top-left-origin, +Y-down logical pixels (Tinycast's AX space).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };
    /// `CGRect.null`: the result of intersecting two rects that do not meet.
    pub const NULL: Rect = Rect { x: f64::INFINITY, y: f64::INFINITY, width: 0.0, height: 0.0 };
    /// `CGRect.infinite`.
    pub const INFINITE: Rect = Rect { x: -f64::MAX / 2.0, y: -f64::MAX / 2.0, width: f64::MAX, height: f64::MAX };

    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self { Self { x, y, width, height } }

    pub fn from_origin_size(origin: Point, size: Size) -> Self {
        Self::new(origin.x, origin.y, size.width, size.height)
    }

    pub fn origin(&self) -> Point { Point::new(self.x, self.y) }
    pub fn size(&self) -> Size { Size::new(self.width, self.height) }

    pub fn is_null(&self) -> bool { self.x.is_infinite() || self.y.is_infinite() }
    pub fn is_infinite(&self) -> bool { *self == Rect::INFINITE }
    pub fn is_empty(&self) -> bool { self.is_null() || self.width == 0.0 || self.height == 0.0 }

    pub fn min_x(&self) -> f64 { if self.width < 0.0 { self.x + self.width } else { self.x } }
    pub fn max_x(&self) -> f64 { if self.width < 0.0 { self.x } else { self.x + self.width } }
    pub fn min_y(&self) -> f64 { if self.height < 0.0 { self.y + self.height } else { self.y } }
    pub fn max_y(&self) -> f64 { if self.height < 0.0 { self.y } else { self.y + self.height } }
    pub fn mid_x(&self) -> f64 { (self.min_x() + self.max_x()) / 2.0 }
    pub fn mid_y(&self) -> f64 { (self.min_y() + self.max_y()) / 2.0 }
    pub fn w(&self) -> f64 { self.width.abs() }
    pub fn h(&self) -> f64 { self.height.abs() }

    fn standardized(&self) -> Rect {
        Rect::new(self.min_x(), self.min_y(), self.w(), self.h())
    }

    /// Touching rects meet in an empty rect; only disjoint ones give [`Rect::NULL`].
    pub fn intersection(&self, other: &Rect) -> Rect {
        if self.is_null() || other.is_null() {
            return Rect::NULL;
        }
        let (a, b) = (self.standardized(), other.standardized());
        let x0 = a.min_x().max(b.min_x());
        let y0 = a.min_y().max(b.min_y());
        let x1 = a.max_x().min(b.max_x());
        let y1 = a.max_y().min(b.max_y());
        if x1 < x0 || y1 < y0 {
            return Rect::NULL;
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        let shared = self.intersection(other);
        !shared.is_null() && !shared.is_empty()
    }

    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_null() {
            return other.standardized();
        }
        if other.is_null() {
            return self.standardized();
        }
        let x0 = self.min_x().min(other.min_x());
        let y0 = self.min_y().min(other.min_y());
        let x1 = self.max_x().max(other.max_x());
        let y1 = self.max_y().max(other.max_y());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn contains_rect(&self, other: &Rect) -> bool {
        if self.is_null() || other.is_null() {
            return false;
        }
        other.min_x() >= self.min_x()
            && other.max_x() <= self.max_x()
            && other.min_y() >= self.min_y()
            && other.max_y() <= self.max_y()
    }

    /// Half-open, like `CGRectContainsPoint`.
    pub fn contains_point(&self, p: Point) -> bool {
        !self.is_null() && p.x >= self.min_x() && p.x < self.max_x() && p.y >= self.min_y() && p.y < self.max_y()
    }

    /// Null when the inset would leave a negative width or height.
    pub fn inset_by(&self, dx: f64, dy: f64) -> Rect {
        if self.is_null() {
            return Rect::NULL;
        }
        let s = self.standardized();
        let r = Rect::new(s.x + dx, s.y + dy, s.width - 2.0 * dx, s.height - 2.0 * dy);
        if r.width < 0.0 || r.height < 0.0 { Rect::NULL } else { r }
    }

    pub fn offset_by(&self, dx: f64, dy: f64) -> Rect {
        if self.is_null() {
            return *self;
        }
        Rect::new(self.x + dx, self.y + dy, self.width, self.height)
    }
}

// Swift's `Codable` spelling of the CoreGraphics types, so stored records read the same:
// a rect is `[[x, y], [width, height]]`, a point `[x, y]`, a size `[width, height]`.

impl Serialize for Rect {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        [[self.x, self.y], [self.width, self.height]].serialize(s)
    }
}

impl<'de> Deserialize<'de> for Rect {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let [[x, y], [w, h]] = <[[f64; 2]; 2]>::deserialize(d)?;
        Ok(Rect::new(x, y, w, h))
    }
}

impl Serialize for Point {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { [self.x, self.y].serialize(s) }
}

impl<'de> Deserialize<'de> for Point {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let [x, y] = <[f64; 2]>::deserialize(d)?;
        Ok(Point::new(x, y))
    }
}

impl Serialize for Size {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { [self.width, self.height].serialize(s) }
}

impl<'de> Deserialize<'de> for Size {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let [w, h] = <[f64; 2]>::deserialize(d)?;
        Ok(Size::new(w, h))
    }
}

/// Swift's `String.trimmingCharacters(in: .whitespacesAndNewlines)`.
pub(crate) fn trimmed(s: &str) -> String { s.trim().to_string() }

/// Case-insensitive name order, then id, as Tinycast's `precedes` functions sort.
pub(crate) fn name_order(a: &str, b: &str) -> std::cmp::Ordering { a.to_lowercase().cmp(&b.to_lowercase()) }
