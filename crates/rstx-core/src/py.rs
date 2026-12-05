// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Python string operations whose exact behaviour shows in docutils' output,
//! for example in the text of its messages.

use crate::lines::py_isspace;
use crate::unicode::is_printable;
use std::fmt::Write as _;

/// Python's `repr()` of a string.
pub(crate) fn repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable(c) => out.push(c),
            c => {
                let n = u32::from(c);
                let _ = match n {
                    0..=0xff => write!(out, "\\x{n:02x}"),
                    0x100..=0xffff => write!(out, "\\u{n:04x}"),
                    _ => write!(out, "\\U{n:08x}"),
                };
            }
        }
    }
    out.push(quote);
    out
}

/// Python's `int()` of a string: optional whitespace and sign, decimal
/// digits (any Unicode decimal digits) with single underscores between
/// them. `None` where Python raises `ValueError`, and for values beyond
/// `i128`.
pub(crate) fn int(s: &str) -> Option<i128> {
    let s = s.trim_matches(py_isspace);
    let (negative, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }
    let mut value: i128 = 0;
    for c in digits.chars().filter(|&c| c != '_') {
        let digit = crate::unicode::decimal(c)?;
        value = value.checked_mul(10)?.checked_add(i128::from(digit))?;
    }
    Some(if negative { -value } else { value })
}

/// Python's `str.split()`: the words between runs of whitespace.
pub(crate) fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split(py_isspace).filter(|w| !w.is_empty())
}

/// Python's `str.split(None, maxsplit)`: at most `maxsplit` splits; the last
/// part is the rest of the string, without its leading whitespace.
pub(crate) fn split_max(s: &str, maxsplit: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = s.trim_start_matches(py_isspace);
    while !rest.is_empty() {
        if parts.len() == maxsplit {
            parts.push(rest);
            break;
        }
        let end = rest.find(py_isspace).unwrap_or(rest.len());
        parts.push(rest.get(..end).unwrap_or_default());
        rest = rest
            .get(end..)
            .unwrap_or_default()
            .trim_start_matches(py_isspace);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reprs() {
        assert_eq!(repr("abc"), "'abc'");
        assert_eq!(repr("it's"), "\"it's\"");
        assert_eq!(repr("'\""), "'\\'\"'");
        assert_eq!(repr("a\\b\n\t\u{7}"), "'a\\\\b\\n\\t\\x07'");
        assert_eq!(
            repr("\u{e9}\u{a0}\u{200b}\u{e0000}"),
            "'\u{e9}\\xa0\\u200b\\U000e0000'"
        );
    }

    #[test]
    fn ints() {
        assert_eq!(int(" 42 "), Some(42));
        assert_eq!(int("+1_000"), Some(1000));
        assert_eq!(int("-7"), Some(-7));
        assert_eq!(int("\u{663}\u{664}"), Some(34));
        for bad in ["", "1__0", "_1", "1_", "1.5", "0x10", "- 1", "\u{bd}"] {
            assert_eq!(int(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn splits() {
        assert_eq!(split(" a  b\nc ").collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(split_max(" a  b\nc d ", 1), ["a", "b\nc d "]);
        assert_eq!(split_max("a b", 0), ["a b"]);
        assert_eq!(split_max("  ", 1), Vec::<&str>::new());
    }
}
