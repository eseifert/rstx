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

use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

/// One normalised line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line<'a> {
    /// The normalised text (tabs expanded, trailing whitespace removed).
    pub(crate) text: LineText<'a>,
    /// Byte offset of the line's first character in the source. After
    /// [`Line::skip_chars`] on a line whose whitespace was normalised, this
    /// is the start of the original line (an approximation).
    pub(crate) start: usize,
    /// Byte offset just past the line's last non-whitespace character.
    pub(crate) end: usize,
    /// 0-based index of the source line (docutils' line offset).
    pub(crate) offset: usize,
}

impl<'a> Line<'a> {
    /// `true` if the line contains only whitespace (Python `not line.strip()`).
    pub(crate) fn is_blank(&self) -> bool {
        self.text.chars().all(py_isspace)
    }

    /// The line without its first `n` characters (Python `line[n:]`).
    pub(crate) fn skip_chars(&self, n: usize) -> Line<'a> {
        let cut = char_offset(&self.text, n);
        let text = self.text.skip(cut);
        let start = match self.text {
            LineText::Source(_) => (self.start + cut).min(self.end),
            LineText::Made { .. } => self.start,
        };
        Line {
            text,
            start,
            end: self.end,
            offset: self.offset,
        }
    }
}

/// The text of a [`Line`]: a slice of the source, or of text made for it
/// (with its tabs expanded, for example), which the line's copies share.
#[derive(Clone)]
pub(crate) enum LineText<'a> {
    Source(&'a str),
    /// Bytes `start..end` of `text`.
    Made {
        text: Rc<str>,
        start: usize,
        end: usize,
    },
}

impl LineText<'_> {
    /// The text from byte `cut` (a character boundary) on.
    fn skip(&self, cut: usize) -> Self {
        match self {
            LineText::Source(s) => LineText::Source(s.get(cut..).unwrap_or_default()),
            LineText::Made { text, start, end } => LineText::Made {
                text: Rc::clone(text),
                start: (start + cut).min(*end),
                end: *end,
            },
        }
    }

    /// A copy of the text.
    pub(crate) fn into_owned(self) -> String {
        String::from(&*self)
    }
}

impl Deref for LineText<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            LineText::Source(s) => s,
            LineText::Made { text, start, end } => text.get(*start..*end).unwrap_or_default(),
        }
    }
}

impl<'a> From<&'a str> for LineText<'a> {
    fn from(text: &'a str) -> Self {
        LineText::Source(text)
    }
}

impl From<String> for LineText<'_> {
    fn from(text: String) -> Self {
        let end = text.len();
        LineText::Made {
            text: Rc::from(text),
            start: 0,
            end,
        }
    }
}

impl PartialEq for LineText<'_> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for LineText<'_> {}

impl fmt::Display for LineText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

impl fmt::Debug for LineText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

/// Byte offset of character `n` of `s`, or `s.len()` if `s` is shorter.
pub(crate) fn char_offset(s: &str, n: usize) -> usize {
    if s.is_ascii() {
        n.min(s.len())
    } else {
        s.char_indices().nth(n).map_or(s.len(), |(i, _)| i)
    }
}

/// Number of characters in `s` (Python `len(s)`).
pub(crate) fn char_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.chars().count()
    }
}

/// The number of characters `text` has before `stripped`, its end.
pub(crate) fn indentation(text: &str, stripped: &str) -> usize {
    char_len(text.get(..text.len() - stripped.len()).unwrap_or_default())
}

/// Python's `str.lstrip()`.
pub(crate) fn py_lstrip(s: &str) -> &str {
    s.trim_start_matches(py_isspace)
}

/// Python's `str.strip()`.
pub(crate) fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

/// An indented block taken from a list of lines (see [`get_indented`]).
#[derive(Debug)]
pub(crate) struct Indented<'a> {
    /// The lines, with the common indentation removed.
    pub(crate) lines: Vec<Line<'a>>,
    /// The indentation that was removed.
    pub(crate) indent: usize,
    /// Whether the block ended with a blank line or at the end of input.
    pub(crate) blank_finish: bool,
}

/// docutils' `StringList.get_indented()`: collects the lines from `start` up
/// to (not including) the first line that is not indented, or that is
/// indented less than `block_indent`, and removes the common indentation.
///
/// `first_indent` is the indentation of the first line if it is known (for
/// example after a list bullet); it is removed from the first line only.
pub(crate) fn get_indented<'a>(
    data: &[Line<'a>],
    start: usize,
    until_blank: bool,
    strip_indent: bool,
    block_indent: Option<usize>,
    first_indent: Option<usize>,
) -> Indented<'a> {
    let mut indent = block_indent;
    let first_indent = first_indent.or(block_indent);
    let mut end = start + usize::from(first_indent.is_some());
    let blank_finish = loop {
        let Some(line) = data.get(end) else {
            break true; // block ends at the end of the lines
        };
        let text = &*line.text;
        let insufficient = block_indent.is_some_and(|n| {
            !py_strip(text.get(..char_offset(text, n)).unwrap_or_default()).is_empty()
        });
        if !text.is_empty() && (!text.starts_with(' ') || insufficient) {
            // Finished properly only if the last indented line is blank.
            break end > start && data.get(end - 1).is_some_and(Line::is_blank);
        }
        let stripped = py_lstrip(text);
        if stripped.is_empty() {
            if until_blank {
                break true;
            }
        } else if block_indent.is_none() {
            let line_indent = indentation(text, stripped);
            indent = Some(indent.map_or(line_indent, |i| i.min(line_indent)));
        }
        end += 1;
    };
    let mut lines: Vec<Line<'a>> = data
        .get(start.min(data.len())..end.min(data.len()))
        .unwrap_or_default()
        .to_vec();
    if let (Some(n), Some(first)) = (first_indent, lines.first_mut()) {
        *first = first.skip_chars(n);
    }
    let indent = indent.unwrap_or(0);
    if indent > 0 && strip_indent {
        trim_left(&mut lines, indent, usize::from(first_indent.is_some()));
    }
    Indented {
        lines,
        indent,
        blank_finish,
    }
}

/// docutils' `StringList.trim_left()`: removes `n` characters from the
/// start of every line from index `from` on.
pub(crate) fn trim_left(lines: &mut [Line<'_>], n: usize, from: usize) {
    for line in lines.iter_mut().skip(from) {
        *line = line.skip_chars(n);
    }
}

/// docutils' `StringList.get_text_block()`: the number of lines from `start`
/// up to the next blank line. With `flush_left`, an indented line ends the
/// block early and is reported as `Err` with the length up to it.
pub(crate) fn get_text_block(
    data: &[Line<'_>],
    start: usize,
    flush_left: bool,
) -> Result<usize, usize> {
    let mut end = start;
    while let Some(line) = data.get(end) {
        if line.is_blank() {
            break;
        }
        if flush_left && line.text.starts_with(' ') {
            return Err(end - start);
        }
        end += 1;
    }
    Ok(end.saturating_sub(start))
}

/// The characters of `text`, allocated once: `text.len()` bytes are at
/// least as many characters (collecting `chars()` grows the vector several
/// times).
pub(crate) fn chars(text: &str) -> Vec<char> {
    if text.is_ascii() {
        // Each byte is a character; this copies without decoding.
        return text.bytes().map(char::from).collect();
    }
    let mut chars = Vec::with_capacity(text.len());
    chars.extend(text.chars());
    chars
}

/// Python's `str.isspace()` for a single character.
pub(crate) const fn py_isspace(c: char) -> bool {
    // Most characters are printable ASCII.
    if ' ' < c && c < '\u{85}' {
        return false;
    }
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

/// The bytes a line terminator can start with (see [`terminator_len`]).
// The indexes are constants below 256, evaluated at compile time.
#[allow(clippy::indexing_slicing)]
static TERMINATOR_START: [bool; 256] = {
    let mut table = [false; 256];
    table[b'\n' as usize] = true;
    table[b'\r' as usize] = true;
    table[0x1c] = true;
    table[0x1d] = true;
    table[0x1e] = true;
    table[0xc2] = true;
    table[0xe2] = true;
    table
};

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

/// The end of the line that contains byte `i` and the start of the next
/// one, by the terminators of [`split_lines`]; both are `bytes.len()` at
/// the end.
pub(crate) fn line_end(bytes: &[u8], i: usize) -> (usize, usize) {
    let mut i = i.min(bytes.len());
    while let Some(skip) = bytes.get(i..).and_then(|rest| {
        rest.iter()
            .position(|&b| TERMINATOR_START.get(usize::from(b)) == Some(&true))
    }) {
        i += skip;
        match terminator_len(bytes, i) {
            0 => i += 1,
            t => return (i, i + t),
        }
    }
    (bytes.len(), bytes.len())
}

/// What [`split_lines`] looks for in a byte: [`TERMINATOR`] for one a line
/// terminator can start with, [`NORMALISED`] for whitespace that is
/// replaced (tab, vertical tab, form feed), 0 for the others.
// The indexes are constants below 256, evaluated at compile time.
#[allow(clippy::indexing_slicing)]
static CLASS: [u8; 256] = {
    let mut table = [0; 256];
    let mut b = 0;
    while b < 256 {
        if TERMINATOR_START[b] {
            table[b] = TERMINATOR;
        }
        b += 1;
    }
    table[b'\t' as usize] = NORMALISED;
    table[0x0b] = NORMALISED;
    table[0x0c] = NORMALISED;
    table
};
const TERMINATOR: u8 = 1;
const NORMALISED: u8 = 2;

/// Splits `src` into normalised lines, starting at byte offset `start`
/// (which must be a character boundary).
///
/// Each line is scanned once, for its terminator and for whitespace that
/// is normalised at the same time.
pub(crate) fn split_lines(src: &str, start: usize, tab_width: u32) -> Vec<Line<'_>> {
    let bytes = src.as_bytes();
    let mut lines = Vec::new();
    // The lines whose whitespace is normalised are written one after the
    // other into one string, which they share; until it is complete, their
    // ranges in it are kept apart.
    let mut made = String::new();
    let mut ranges = Vec::new();
    let mut start = start.min(bytes.len());
    while start < bytes.len() {
        let mut normalised = false;
        let mut i = start;
        let (end, next) = loop {
            // Skip words of eight bytes that are all printable ASCII.
            while let Some(word) = bytes
                .get(i..i + 8)
                .and_then(|w| <[u8; 8]>::try_from(w).ok())
            {
                if !is_printable_ascii(u64::from_le_bytes(word)) {
                    break;
                }
                i += 8;
            }
            let Some(&b) = bytes.get(i) else {
                break (bytes.len(), bytes.len());
            };
            match CLASS.get(usize::from(b)) {
                Some(&TERMINATOR) => match terminator_len(bytes, i) {
                    0 => i += 1,
                    t => break (i, i + t),
                },
                Some(&NORMALISED) => {
                    normalised = true;
                    i += 1;
                }
                _ => i += 1,
            }
        };
        let (line, expanded) = make_line(src, start, end, normalised, lines.len());
        if expanded {
            let from = made.len();
            expand(&line.text, tab_width as usize, &mut made);
            ranges.push((lines.len(), from, made.len()));
        }
        lines.push(line);
        start = next;
    }
    if !ranges.is_empty() {
        let made: Rc<str> = Rc::from(made);
        for (i, start, end) in ranges {
            if let Some(line) = lines.get_mut(i) {
                line.text = LineText::Made {
                    text: Rc::clone(&made),
                    start,
                    end,
                };
            }
        }
    }
    lines
}

/// Whether all eight bytes of `word` are ASCII and at least `0x20`, so
/// that none is in [`CLASS`].
const fn is_printable_ascii(word: u64) -> bool {
    const LOW: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    // A byte below 0x20 sets its high bit in `word - 0x20` (bytes at or
    // above 0x80 have it in `word`).
    (word | word.wrapping_sub(LOW * 0x20)) & HIGH == 0
}

/// The line `start..end` of `src`, and whether its whitespace has to be
/// normalised (then its text is still the source's).
fn make_line(
    src: &str,
    start: usize,
    end: usize,
    normalised: bool,
    offset: usize,
) -> (Line<'_>, bool) {
    // `start` and `end` are always on character boundaries: they are either the
    // ends of the string or next to an ASCII byte / a complete terminator.
    let raw = src.get(start..end).unwrap_or_default();
    // Every character that normalisation changes is whitespace, so stripping
    // first and normalising afterwards gives the same result as docutils.
    // Most lines end with an ASCII character that is not whitespace.
    let trimmed = match raw.as_bytes().last() {
        Some(&b) if b.is_ascii() && !py_isspace(char::from(b)) => raw,
        _ => raw.trim_end_matches(py_isspace),
    };
    let end = start + trimmed.len();
    // The whitespace that is normalised may have been stripped.
    let expanded = normalised && trimmed.contains(['\t', '\u{0b}', '\u{0c}']);
    let line = Line {
        text: LineText::Source(trimmed),
        start,
        end,
        offset,
    };
    (line, expanded)
}

/// Converts vertical tabs and form feeds to spaces and expands tabs, counting
/// one column per character like Python's `str.expandtabs()`, appending the
/// result to `out`.
fn expand(s: &str, tab_width: usize, out: &mut String) {
    let mut col = 0usize;
    let mut rest = s;
    // The text between the characters that change is copied in one piece.
    while let Some(i) = rest.bytes().position(|b| matches!(b, b'\t' | 0x0b | 0x0c)) {
        let run = rest.get(..i).unwrap_or_default();
        out.push_str(run);
        col += char_len(run);
        if rest.as_bytes().get(i) == Some(&b'\t') {
            if tab_width > 0 {
                let n = tab_width - col % tab_width;
                out.extend(std::iter::repeat_n(' ', n));
                col += n;
            }
        } else {
            out.push(' ');
            col += 1;
        }
        rest = rest.get(i + 1..).unwrap_or_default();
    }
    out.push_str(rest);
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
    fn long_lines() {
        // Lines longer than a word of eight bytes, with what ends or changes
        // them at every position of a word.
        for n in 0..20 {
            let head = "x".repeat(n);
            assert_eq!(
                texts(&format!("{head}\r\nabcdefghijk")),
                [&*head, "abcdefghijk"]
            );
            assert_eq!(
                texts(&format!("{head}\u{2028}abcdefghi")),
                [&*head, "abcdefghi"]
            );
            assert_eq!(texts(&format!("{head}\u{1d}b")), [&*head, "b"]);
            assert_eq!(
                texts(&format!("{head}\u{2027}abcdefghi")),
                [format!("{head}\u{2027}abcdefghi")]
            );
            assert_eq!(
                texts(&format!("{head}\u{0c}abcdefghi")),
                [format!("{head} abcdefghi")]
            );
            let tab = " ".repeat(8 - n % 8);
            assert_eq!(
                texts(&format!("{head}\tabcdefghi  ")),
                [format!("{head}{tab}abcdefghi")]
            );
        }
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

    fn block(
        src: &str,
        start: usize,
        block_indent: Option<usize>,
        first: Option<usize>,
    ) -> (Vec<String>, usize, bool) {
        let lines = split_lines(src, 0, 8);
        let ind = get_indented(&lines, start, false, true, block_indent, first);
        let texts = ind.lines.iter().map(|l| l.text.to_string()).collect();
        (texts, ind.indent, ind.blank_finish)
    }

    #[test]
    fn indented_blocks() {
        // Unknown indent: the minimum is removed; ends at an unindented line.
        assert_eq!(
            block("  a\n    b\n\n  c\nd\n", 0, None, None),
            (
                vec!["a".into(), "  b".into(), String::new(), "c".into()],
                2,
                false
            )
        );
        // A trailing blank line before the unindented line is a blank finish.
        assert_eq!(
            block("  a\n\nd\n", 0, None, None),
            (vec!["a".into(), String::new()], 2, true)
        );
        // Known first indent (after a list marker): the first line is cut.
        assert_eq!(
            block("- a\n  b\n", 0, None, Some(2)),
            (vec!["a".into(), "b".into()], 2, true)
        );
        // Known block indent: a less indented line ends the block.
        assert_eq!(
            block("1. a\n   b\n  c\n", 0, Some(3), None),
            (vec!["a".into(), "b".into()], 3, false)
        );
        // Non-ASCII indentation characters count as one column each.
        assert_eq!(
            block(" \u{a0}x\n", 0, None, None),
            (vec!["x".into()], 2, true)
        );
    }

    #[test]
    fn text_blocks() {
        let lines = split_lines("a\nb\n  c\n\nd", 0, 8);
        assert_eq!(get_text_block(&lines, 0, false), Ok(3));
        assert_eq!(get_text_block(&lines, 0, true), Err(2));
        assert_eq!(get_text_block(&lines, 4, true), Ok(1));
        assert_eq!(get_text_block(&lines, 9, true), Ok(0));
    }

    #[test]
    fn skip_chars_keeps_spans() {
        let lines = split_lines("  äb\n\tc", 0, 8);
        let l = lines[0].skip_chars(3);
        assert_eq!((&*l.text, l.start, l.end), ("b", 4, 5));
        let l = lines[1].skip_chars(8);
        assert_eq!((&*l.text, l.start, l.offset), ("c", 6, 1));
    }

    #[test]
    fn spans_point_into_source() {
        let src = "\u{feff}ab  \ncd";
        let lines = split_lines(src, 3, 8);
        assert_eq!((lines[0].start, lines[0].end), (3, 5));
        assert_eq!((lines[1].start, lines[1].end), (8, 10));
    }
}
