// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/FavoriteSlots.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// macOS ANSI virtual key codes become Linux evdev key codes (`KEY_1`…`KEY_0`).

//! ⌘1…⌘9 then ⌘0 for the tenth; favorites past it are listed but carry no chord. On Linux the
//! chord is Super or Ctrl plus the digit, whichever the palette binds.

pub const DIGITS: [char; 10] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];

/// evdev `KEY_1`…`KEY_9`, `KEY_0`: the physical number row, whatever the layout prints on it.
const NUMBER_ROW_KEY_CODES: [u16; 10] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// The favorite a digit launches, or `None` when that key is not a slot.
pub fn index_for_digit(digit: char) -> Option<usize> {
    DIGITS.iter().position(|d| *d == digit)
}

/// The favorite a physical number-row key launches, or `None` when that key is not a slot.
pub fn index_for_key_code(key_code: u16) -> Option<usize> {
    NUMBER_ROW_KEY_CODES.iter().position(|k| *k == key_code)
}

pub fn digit_at(index: isize) -> Option<char> {
    usize::try_from(index).ok().and_then(|i| DIGITS.get(i).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    // FavoritesTests.
    #[test]
    fn slots() {
        // Ten digit keys is the ceiling: there is no ⌘10, so the eleventh favorite gets no chord.
        assert_eq!(DIGITS.len(), 10, "ten slots");
        let distinct: std::collections::HashSet<_> = DIGITS.iter().collect();
        assert_eq!(distinct.len(), DIGITS.len(), "no digit repeats");
        assert_eq!(index_for_digit('1'), Some(0), "⌘1 is the first favorite");
        assert_eq!(index_for_digit('9'), Some(8), "⌘9 is the ninth");
        assert_eq!(index_for_digit('0'), Some(9), "⌘0 is the tenth, not the first");
        assert_eq!(index_for_digit('a'), None, "a letter is not a slot");
        for (index, key_code) in [2u16, 3, 4, 5, 6, 7, 8, 9, 10, 11].into_iter().enumerate() {
            assert_eq!(index_for_key_code(key_code), Some(index), "number-row key {key_code} maps to slot {index}");
        }
        assert_eq!(index_for_key_code(0), None, "unknown keycode is not a slot");
        assert_eq!(digit_at(0), Some('1'), "the first row shows 1");
        assert_eq!(digit_at(9), Some('0'), "the tenth row shows 0");
        assert_eq!(digit_at(10), None, "the eleventh row shows nothing");
        assert_eq!(digit_at(-1), None, "a negative index shows nothing");
        // The row overlay and the key handler must agree, or a row advertises another's chord.
        for index in 0..DIGITS.len() {
            let digit = digit_at(index as isize).expect("slot has a digit");
            assert_eq!(index_for_digit(digit), Some(index), "slot {index} round-trips");
        }
    }
}
