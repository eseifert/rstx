// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parts of Python's `unicodedata` that docutils relies on, backed by
//! tables generated from Python itself (`scripts/gen_unicode_tables.py`).

use crate::unicode_tables::{
    ALNUM, ALPHA, ASCII_FOLD, COMBINING, DECIMAL_ZEROS, NON_DECIMAL_DIGITS, UNPRINTABLE, WIDE,
};

/// The ASCII characters of `c`'s NFKD decomposition (Python:
/// `normalize('NFKD', c).encode('ascii', 'ignore')`). ASCII characters map
/// to themselves; `None` means nothing is left.
pub(crate) fn ascii_fold(c: char) -> Option<FoldedChar> {
    if c.is_ascii() {
        return Some(FoldedChar::Ascii(c));
    }
    ASCII_FOLD
        .binary_search_by_key(&c, |&(k, _)| k)
        .ok()
        .and_then(|i| ASCII_FOLD.get(i))
        .map(|&(_, s)| FoldedChar::Str(s))
}

/// Result of [`ascii_fold`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FoldedChar {
    /// The character itself (it is ASCII).
    Ascii(char),
    /// The ASCII part of a non-ASCII character's decomposition.
    Str(&'static str),
}

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    let c = u32::from(c);
    let i = ranges.partition_point(|&(_, hi)| hi < c);
    ranges.get(i).is_some_and(|&(lo, _)| lo <= c)
}

/// East Asian width W (wide) or F (fullwidth).
pub(crate) fn is_wide(c: char) -> bool {
    !c.is_ascii() && in_ranges(c, WIDE)
}

/// A non-zero canonical combining class (Python `unicodedata.combining`).
pub(crate) fn is_combining(c: char) -> bool {
    !c.is_ascii() && in_ranges(c, COMBINING)
}

/// Python's `str.isalnum()` for one character. Python's `\w` in regular
/// expressions is this or `_`.
pub(crate) fn is_alnum(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        in_ranges(c, ALNUM)
    }
}

/// Python's `str.isalpha()` for one character: a letter (Unicode
/// categories `L*`).
pub(crate) fn is_alpha(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic()
    } else {
        in_ranges(c, ALPHA)
    }
}

/// Python's `str.isprintable()` for one character.
pub(crate) fn is_printable(c: char) -> bool {
    if c.is_ascii() {
        !c.is_ascii_control()
    } else {
        !in_ranges(c, UNPRINTABLE)
    }
}

/// The value of a Unicode decimal digit (Python `unicodedata.decimal`).
pub(crate) fn decimal(c: char) -> Option<u32> {
    if c.is_ascii() {
        return c.to_digit(10);
    }
    let cp = u32::from(c);
    let i = DECIMAL_ZEROS.partition_point(|&z| z <= cp);
    let zero = *DECIMAL_ZEROS.get(i.checked_sub(1)?)?;
    let value = cp - zero;
    (value <= 9).then_some(value)
}

/// Python's `str.isdigit()` for one character: decimal digits and other
/// digits such as superscripts.
pub(crate) fn is_digit(c: char) -> bool {
    decimal(c).is_some() || (!c.is_ascii() && in_ranges(c, NON_DECIMAL_DIGITS))
}

/// docutils' `utils.column_width`: the width of `s` in columns, as the
/// parser measures section titles and table cells. Wide characters (East
/// Asian width `W` or `F`) count two columns, combining characters none.
///
/// ```
/// assert_eq!(rstx_core::column_width("Title"), 5);
/// assert_eq!(rstx_core::column_width("日本"), 4);
/// assert_eq!(rstx_core::column_width("e\u{301}"), 1);
/// ```
pub fn column_width(s: &str) -> usize {
    if s.is_ascii() {
        return s.len();
    }
    let (mut width, mut combining) = (0usize, 0usize);
    for c in s.chars() {
        width += if is_wide(c) { 2 } else { 1 };
        combining += usize::from(is_combining(c));
    }
    width.saturating_sub(combining)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding() {
        assert_eq!(ascii_fold('a'), Some(FoldedChar::Ascii('a')));
        assert_eq!(ascii_fold('ä'), Some(FoldedChar::Str("a")));
        assert_eq!(ascii_fold('ﬁ'), Some(FoldedChar::Str("fi")));
        assert_eq!(ascii_fold('ß'), None);
        assert_eq!(ascii_fold('中'), None);
    }

    #[test]
    fn alnum() {
        for c in ['a', 'Z', '5', 'é', 'ß', '\u{4e00}', '\u{663}', '\u{bd}'] {
            assert!(is_alnum(c), "{c:?}");
        }
        // Combining marks are word characters for Rust, not for Python.
        for c in ['_', '-', ' ', '\u{301}', '\u{2014}', '\u{3000}'] {
            assert!(!is_alnum(c), "{c:?}");
        }
    }

    #[test]
    fn decimals() {
        assert_eq!(decimal('7'), Some(7));
        assert_eq!(decimal('\u{663}'), Some(3)); // Arabic-Indic three
        assert_eq!(decimal('\u{ff19}'), Some(9)); // fullwidth nine
        assert_eq!(decimal('\u{bd}'), None); // one half: numeric, not decimal
        assert_eq!(decimal('a'), None);
        assert!(is_digit('\u{663}'));
        assert!(is_digit('\u{b2}')); // superscript two
        assert!(!is_digit('\u{bd}'));
        assert!(!is_digit('x'));
    }

    #[test]
    fn widths() {
        assert_eq!(column_width("abc"), 3);
        assert_eq!(column_width("中文"), 4);
        assert_eq!(column_width("à"), 1); // a + combining grave
        assert_eq!(column_width("ｘ"), 2); // fullwidth
        assert!(is_combining('\u{301}'));
        assert!(!is_wide('a'));
    }
}
