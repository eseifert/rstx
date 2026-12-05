// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Python string operations whose exact behaviour shows in docutils' output,
//! for example in the text of its messages.

use crate::lines::py_isspace;
use crate::unicode::is_printable;
use std::fmt::Write as _;

/// Whether Python's `codecs.lookup` finds a codec named `name` (using the
/// tables `scripts/gen_encodings.py` generates).
pub(crate) fn codec_exists(name: &str) -> bool {
    use crate::encodings::{ALIASES, MODULES};
    // `encodings.normalize_encoding` of the lower-cased name: runs of
    // characters other than alphanumerics and dots become one underscore;
    // non-ASCII alphanumerics are dropped.
    let mut norm = String::new();
    let mut punct = false;
    for c in name.chars() {
        if c == '.' || crate::unicode::is_alnum(c) {
            if punct && !norm.is_empty() {
                norm.push('_');
            }
            if c.is_ascii() {
                norm.push(c.to_ascii_lowercase());
            }
            punct = false;
        } else {
            punct = true;
        }
    }
    let known = |table: &[&str], name: &str| table.binary_search(&name).is_ok();
    known(ALIASES, &norm)
        || known(ALIASES, &norm.replace('.', "_"))
        || (!norm.contains('.') && known(MODULES, &norm))
}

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

/// Python's `repr()` (and `str()`) of a float.
pub(crate) fn float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.into();
    }
    // Rust's `{:e}` gives the shortest digits that round-trip, as Python.
    let sci = format!("{value:e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if negative { "-" } else { "" };
    if (-4..16).contains(&exp) {
        // Fixed notation with at least one digit after the point.
        let point = exp + 1;
        let (int, frac) = if point <= 0 {
            let zeros = "0".repeat(usize::try_from(-point).unwrap_or(0));
            ("0".to_owned(), format!("{zeros}{digits}"))
        } else {
            let point = usize::try_from(point).unwrap_or(0);
            let padded = format!("{digits:0<point$}");
            let (int, frac) = padded.split_at(point.min(padded.len()));
            (int.to_owned(), frac.to_owned())
        };
        let frac = if frac.is_empty() { "0".into() } else { frac };
        format!("{sign}{int}.{frac}")
    } else {
        let (first, rest) = digits.split_at(1.min(digits.len()));
        let rest = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let esign = if exp < 0 { '-' } else { '+' };
        format!("{sign}{first}{rest}e{esign}{:02}", exp.abs())
    }
}

/// Python's `str.splitlines()`.
pub(crate) fn splitlines(s: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let Some((i, c)) = rest.char_indices().find(|&(_, c)| {
            matches!(
                c,
                '\n' | '\r'
                    | '\u{b}'
                    | '\u{c}'
                    | '\u{1c}'
                    | '\u{1d}'
                    | '\u{1e}'
                    | '\u{85}'
                    | '\u{2028}'
                    | '\u{2029}'
            )
        }) else {
            lines.push(rest);
            break;
        };
        lines.push(rest.get(..i).unwrap_or_default());
        let mut next = i + c.len_utf8();
        if c == '\r' && rest.get(next..).is_some_and(|r| r.starts_with('\n')) {
            next += 1;
        }
        rest = rest.get(next..).unwrap_or_default();
    }
    lines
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
    fn codecs() {
        for name in [
            "UTF-8",
            "utf 8",
            " Utf--8 ",
            "utf8",
            "latin-1",
            "ISO 8859-1",
            "8859",
        ] {
            assert!(codec_exists(name), "{name}");
        }
        for name in ["u.t.f.8", "utf.8", "x", "mbcs", ""] {
            assert!(!codec_exists(name), "{name}");
        }
        assert!(codec_exists("\u{fc}utf8"));
    }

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
    fn floats() {
        let cases = [
            (1.0, "1.0"),
            (2.5, "2.5"),
            (0.5, "0.5"),
            (1e16, "1e+16"),
            (1.5e16, "1.5e+16"),
            (1e-5, "1e-05"),
            (0.0001, "0.0001"),
            (123_456_789_012_345.6, "123456789012345.6"),
            (-0.0, "-0.0"),
            (1e15, "1000000000000000.0"),
            (12_345_678_901_234_567.0, "1.2345678901234568e+16"),
        ];
        for (value, repr) in cases {
            assert_eq!(float_repr(value), repr);
        }
    }

    #[test]
    fn lines() {
        assert_eq!(
            splitlines("a\nb\r\nc\rd\u{2028}e\n"),
            ["a", "b", "c", "d", "e"]
        );
        assert_eq!(splitlines(""), Vec::<&str>::new());
    }

    #[test]
    fn splits() {
        assert_eq!(split(" a  b\nc ").collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(split_max(" a  b\nc d ", 1), ["a", "b\nc d "]);
        assert_eq!(split_max("a b", 0), ["a b"]);
        assert_eq!(split_max("  ", 1), Vec::<&str>::new());
    }
}
