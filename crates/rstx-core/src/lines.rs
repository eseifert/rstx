// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Splitting the source into lines, exactly like docutils' `string2lines`
//! with `convert_whitespace=True`:
//!
//! 1. vertical tab and form feed become spaces,
//! 2. lines are split with Python's `str.splitlines()` rules,
//! 3. tabs are expanded to the next multiple of the tab width,
//! 4. trailing whitespace (Python's `str.isspace()`) is stripped.
//!
//! Every line remembers where it came from in the source, so later stages can
//! report precise spans.

use std::borrow::Cow;

/// One normalised line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line<'a> {
    /// The normalised text (tabs expanded, trailing whitespace removed).
    pub(crate) text: Cow<'a, str>,
    /// Byte offset of the line's first character in the source.
    pub(crate) start: usize,
    /// Byte offset just past the line's last non-whitespace character.
    pub(crate) end: usize,
}

impl Line<'_> {
    /// `true` if the line is empty after normalisation.
    pub(crate) fn is_blank(&self) -> bool {
        self.text.is_empty()
    }
}

/// Python's `str.isspace()` for a single character.
pub(crate) fn py_isspace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{0b}'
            | '\u{0c}'
            | '\r'
            | '\u{1c}'..='\u{1f}'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// Length in bytes of a line terminator starting at `i`, or 0 if there is none.
///
/// Python's `splitlines()` breaks on `\n`, `\r`, `\r\n`, `\x0b`, `\x0c`,
/// `\x1c`, `\x1d`, `\x1e`, U+0085, U+2028 and U+2029. Vertical tab and form
/// feed are not listed here because docutils turns them into spaces first.
fn terminator_len(bytes: &[u8], i: usize) -> usize {
    match bytes.get(i) {
        Some(b'\n' | 0x1c..=0x1e) => 1,
        Some(b'\r') => {
            if bytes.get(i + 1) == Some(&b'\n') {
                2
            } else {
                1
            }
        }
        Some(0xc2) if bytes.get(i + 1) == Some(&0x85) => 2,
        Some(0xe2)
            if bytes.get(i + 1) == Some(&0x80) && matches!(bytes.get(i + 2), Some(0xa8 | 0xa9)) =>
        {
            3
        }
        _ => 0,
    }
}

/// Splits `src` into normalised lines, starting at byte offset `start`
/// (which must be a character boundary).
pub(crate) fn split_lines(src: &str, start: usize, tab_width: u32) -> Vec<Line<'_>> {
    let bytes = src.as_bytes();
    let mut lines = Vec::new();
    let mut start = start.min(bytes.len());
    let mut i = start;
    while i < bytes.len() {
        let t = terminator_len(bytes, i);
        if t == 0 {
            i += 1;
            continue;
        }
        lines.push(make_line(src, start, i, tab_width));
        i += t;
        start = i;
    }
    if start < bytes.len() {
        lines.push(make_line(src, start, bytes.len(), tab_width));
    }
    lines
}

fn make_line(src: &str, start: usize, end: usize, tab_width: u32) -> Line<'_> {
    // `start` and `end` are always on character boundaries: they are either the
    // ends of the string or next to an ASCII byte / a complete terminator.
    let raw = src.get(start..end).unwrap_or_default();
    // Every character that normalisation changes is whitespace, so stripping
    // first and normalising afterwards gives the same result as docutils.
    let trimmed = raw.trim_end_matches(py_isspace);
    let end = start + trimmed.len();
    let text = if trimmed.contains(['\t', '\u{0b}', '\u{0c}']) {
        Cow::Owned(expand(trimmed, tab_width as usize))
    } else {
        Cow::Borrowed(trimmed)
    };
    Line { text, start, end }
}

/// Converts vertical tabs and form feeds to spaces and expands tabs, counting
/// one column per character like Python's `str.expandtabs()`.
fn expand(s: &str, tab_width: usize) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut col = 0usize;
    for c in s.chars() {
        match c {
            '\t' => {
                if tab_width > 0 {
                    let n = tab_width - col % tab_width;
                    out.extend(std::iter::repeat_n(' ', n));
                    col += n;
                }
            }
            '\u{0b}' | '\u{0c}' => {
                out.push(' ');
                col += 1;
            }
            _ => {
                out.push(c);
                col += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(src: &str) -> Vec<String> {
        split_lines(src, 0, 8)
            .into_iter()
            .map(|l| l.text.into_owned())
            .collect()
    }

    #[test]
    fn matches_python_splitlines() {
        assert_eq!(texts(""), Vec::<String>::new());
        assert_eq!(texts("\n"), [""]);
        assert_eq!(texts("a"), ["a"]);
        assert_eq!(texts("a\n"), ["a"]);
        assert_eq!(texts("a\r\nb\rc\nd"), ["a", "b", "c", "d"]);
        assert_eq!(
            texts("a\u{85}b\u{2028}c\u{2029}d\u{1c}e"),
            ["a", "b", "c", "d", "e"]
        );
        assert_eq!(texts("a\n\n\n"), ["a", "", ""]);
    }

    #[test]
    fn whitespace_normalisation() {
        assert_eq!(texts("x\tY"), ["x       Y"]);
        assert_eq!(texts("abc\td"), ["abc     d"]);
        assert_eq!(texts("ä\tb"), ["ä       b"]);
        assert_eq!(texts("a\u{0c}b"), ["a b"]);
        assert_eq!(texts("trailing \t\u{a0}\u{3000}"), ["trailing"]);
        assert_eq!(texts("\u{feff}bom"), ["\u{feff}bom"]);
    }

    #[test]
    fn spans_point_into_source() {
        let src = "\u{feff}ab  \ncd";
        let lines = split_lines(src, 3, 8);
        assert_eq!((lines[0].start, lines[0].end), (3, 5));
        assert_eq!((lines[1].start, lines[1].end), (8, 10));
    }
}
