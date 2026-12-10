// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the characters of a text block are in the source, for the spans
//! of inline nodes.
//!
//! The block parser passes the text of a block (its lines joined, without
//! their indentation), the block's span and, if the text was made of
//! lines, their source ranges. Each line of the text is part of a source
//! line, so it is looked up in its range or else in the source, line after
//! line, within the span. A line that is not found (one whose tabs were
//! expanded, for example) maps to the whole block. The lookups take time
//! linear in the size of the block.

use std::cell::OnceCell;

use super::Source;
use crate::lines::line_end;
use crate::tree::Span;

/// The lines of a [`SourceMap`], kept from one text block to the next so
/// that their memory is used again.
#[derive(Debug, Default)]
pub(crate) struct Buffer(Vec<MappedLine>);

/// Character offsets of a text block to byte offsets of the source.
#[derive(Debug)]
pub(super) struct SourceMap {
    lines: Vec<MappedLine>,
    /// The span of the block.
    block: Span,
}

/// A line of a text block and where it is in the source.
#[derive(Debug)]
struct MappedLine {
    /// The index of its first character in the text.
    char_start: usize,
    /// Its source offset (`None` if it was not found).
    found: Option<usize>,
    /// The number of its characters, or `None` if it is ASCII (then
    /// characters are bytes).
    chars: Option<usize>,
    /// For a line that is not ASCII, the byte offsets of its characters
    /// in the source (and of the character after it), made on the first
    /// lookup: counting characters from the start of the line for each
    /// lookup took time quadratic in its length.
    offsets: OnceCell<Vec<usize>>,
}

impl SourceMap {
    pub(super) fn new(buffer: Buffer, text: &str, src: Source<'_>, source: &str) -> Self {
        let block = src.block;
        let Buffer(mut lines) = buffer;
        lines.clear();
        let mut char_start = 0;
        let mut pos = block.start;
        // Whether a line was found by a search of the block yet.
        let mut anchored = false;
        for (i, line) in text.split('\n').enumerate() {
            let mut found = None;
            if line.is_empty() {
                // Nothing to map.
            } else if let Some(range) = src.lines.get(i) {
                found = find_in_range(source, range.start, range.end, line);
                pos = found.map_or(range.end, |start| start + line.len());
            } else if let Some(region) = source.get(pos..block.end.max(pos)) {
                // The first line may be anywhere in the block (a directive's
                // content follows its options, for example), but it is
                // looked for only once.
                match find_line(region, line, !anchored) {
                    Ok(i) => {
                        found = Some(pos + i);
                        pos += i + line.len();
                    }
                    Err(next) => pos += next,
                }
                anchored = true;
            }
            let chars = (!line.is_ascii()).then(|| line.chars().count());
            lines.push(MappedLine {
                char_start,
                found,
                chars,
                offsets: OnceCell::new(),
            });
            char_start += chars.unwrap_or(line.len()) + 1;
        }
        SourceMap { lines, block }
    }

    /// The map's lines, for the next map.
    pub(super) fn into_buffer(self) -> Buffer {
        Buffer(self.lines)
    }

    /// The source offset of character `i` and its width in bytes, if its
    /// line was found.
    fn byte(&self, source: &str, i: usize) -> Option<(usize, usize)> {
        let line = self
            .lines
            .partition_point(|l| l.char_start <= i)
            .checked_sub(1)?;
        let line = self.lines.get(line)?;
        let start = line.found?;
        let n = i - line.char_start;
        let Some(chars) = line.chars else {
            return Some((start + n, 1));
        };
        let offsets = line.offsets.get_or_init(|| {
            let rest = source.get(start..).unwrap_or_default();
            rest.char_indices()
                .take(chars + 1)
                .map(|(o, _)| o)
                .collect()
        });
        let offset = *offsets.get(n)?;
        let c = source.get(start + offset..)?.chars().next()?;
        Some((start + offset, c.len_utf8()))
    }

    /// The source span of the characters `start..end`, or the block's span
    /// if they cannot be mapped.
    pub(super) fn span(&self, source: &str, start: usize, end: usize) -> Span {
        if end <= start {
            return self
                .byte(source, start)
                .map_or(self.block, |(b, _)| Span::new(b, b));
        }
        // The end of the last character, which is on the right line.
        match (self.byte(source, start), self.byte(source, end - 1)) {
            (Some((a, _)), Some((b, w))) if b + w >= a => Span::new(a, b + w),
            _ => self.block,
        }
    }
}

/// Where `line` is in the source line `start..end` it was made from.
///
/// Usually the line starts there: its indentation was removed from the
/// range too. If the line's whitespace was normalised, the range is the
/// whole source line, and its first occurrence is the best guess. That is
/// mostly after the line's indentation (tabs), which is tried before a
/// search, as building a substring searcher costs more than most lines are
/// long: if `line` does not start with whitespace, no occurrence can start
/// before the first character that is not whitespace.
fn find_in_range(source: &str, start: usize, end: usize, line: &str) -> Option<usize> {
    let range = source.get(start..end)?;
    if range.starts_with(line) {
        return Some(start);
    }
    let bytes = range.as_bytes();
    if line.as_bytes().first().is_some_and(|b| !is_space(*b))
        && let Some(next) = bytes.iter().position(|b| !is_space(*b))
        && bytes
            .get(next..)
            .is_some_and(|rest| rest.starts_with(line.as_bytes()))
    {
        return Some(start + next);
    }
    range.find(line).map(|i| start + i)
}

/// ASCII whitespace that `split_lines` normalises or strips (other
/// whitespace characters are not ASCII and so never skipped).
fn is_space(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, 0x0b | 0x1c..=0x1e)
}

/// Where `line` starts in `region`, the rest of a block, or where to look
/// for the next line if it is not there.
///
/// Lines of a text block follow each other in the source, so unless
/// `anywhere` is set, `line` is looked for only on the source line where
/// the next text starts (the first non-whitespace character) and the line
/// after it: a table cell's next line is on the next source line, after
/// other cells. A line that is not found is taken to be that source line.
/// The searches for the lines of a block then end at most a line after
/// the source they consume, so together they take time linear in its
/// length; searching the rest of the block for each line that is not in
/// the source (because its tabs were expanded, for example) was quadratic.
///
/// The start of the next text is tried first, as building a substring
/// searcher costs more than most lines are long. If `line` does not start
/// with whitespace, no occurrence can start before it.
fn find_line(region: &str, line: &str, anywhere: bool) -> Result<usize, usize> {
    let bytes = region.as_bytes();
    let next = bytes
        .iter()
        .position(|b| !is_space(*b))
        .unwrap_or(bytes.len());
    if line.as_bytes().first().is_some_and(|b| !is_space(*b))
        && bytes
            .get(next..)
            .is_some_and(|rest| rest.starts_with(line.as_bytes()))
    {
        return Ok(next);
    }
    let (_, following) = line_end(bytes, next);
    let end = if anywhere {
        bytes.len()
    } else {
        line_end(bytes, following).0
    };
    region
        .get(..end)
        .and_then(|window| window.find(line))
        .ok_or(following)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_lines_of_a_block() {
        let source = "- item\n  *emphasis* and\n  ünï more\n";
        // The list item's paragraph: its lines without the indentation.
        let text = "item\n*emphasis* and\nünï more";
        let block = |span| Source {
            block: span,
            lines: &[],
        };
        let map = SourceMap::new(
            Buffer::default(),
            text,
            block(Span::new(2, source.len() - 1)),
            source,
        );
        let span = |a, b| {
            let s = map.span(source, a, b);
            source.get(s.start..s.end).unwrap()
        };
        assert_eq!(span(0, 4), "item");
        assert_eq!(span(5, 15), "*emphasis*");
        assert_eq!(span(20, 23), "ünï");
        assert_eq!(span(6, 23), "emphasis* and\n  ünï");
        let missing = SourceMap::new(
            Buffer::default(),
            "tab\texpanded",
            block(Span::new(0, 3)),
            "abc",
        );
        assert_eq!(missing.span("abc", 0, 3), Span::new(0, 3));
    }

    #[test]
    fn finds_lines_on_the_next_source_lines() {
        for (region, line, expected) in [
            ("\n  abc", "abc", Ok(3)),
            ("\n  xabc abc", "abc", Ok(4)),
            ("  abc", " abc", Ok(1)),
            ("abc", "abc", Ok(0)),
            ("\n\t\x0babc", "abc", Ok(3)),
            // A table cell's next line, after the rest of the current one.
            (" | x |\n| abc |", "abc", Ok(9)),
            // Not found: the search for the next line starts after the
            // source line where this one was expected.
            ("\n  ab\n  x\n  abc", "abc", Err(6)),
            ("\n  a b\r\nc", "a\tb", Err(8)),
            ("x\nab\nabc", "abc", Err(2)),
            ("", "abc", Err(0)),
        ] {
            assert_eq!(find_line(region, line, false), expected, "{region:?}");
        }
        // The first line of a block is looked for in all of it.
        assert_eq!(find_line("\n  ab\n  x\n  abc", "abc", true), Ok(12));
        assert_eq!(find_line("\n  ab\n  x\n  ab", "abc", true), Err(6));
    }

    #[test]
    fn finds_lines_in_their_source_line() {
        let source = "x\n\tab\tc ab\n";
        // A line whose tabs were expanded keeps the whole source line.
        assert_eq!(find_in_range(source, 2, 10, "ab\tc"), Some(3));
        assert_eq!(find_in_range(source, 2, 10, "ab"), Some(3));
        assert_eq!(find_in_range(source, 2, 10, " ab"), Some(7));
        assert_eq!(find_in_range(source, 2, 10, "c"), Some(6));
        assert_eq!(find_in_range(source, 2, 10, "d"), None);
    }

    #[test]
    fn maps_lines_by_their_source() {
        let source = "- item\n  *emphasis* and::\n\tmore\n";
        let lines = crate::lines::split_lines(source, 0, 8);
        let [first, second, third] = [0, 1, 2].map(|i| lines[i].skip_chars(2));
        let sources = [first, second, third];
        let text = "item\n*emphasis* and:\n      more";
        let src = Source {
            block: Span::new(0, source.len() - 1),
            lines: &sources,
        };
        let map = SourceMap::new(Buffer::default(), text, src, source);
        let span = |a, b| {
            let s = map.span(source, a, b);
            source.get(s.start..s.end).unwrap()
        };
        assert_eq!(span(0, 4), "item");
        assert_eq!(span(5, 15), "*emphasis*");
        assert_eq!(span(16, 20), "and:");
        // Expanded tabs are not in the source.
        assert_eq!(map.span(source, 22, 32), src.block);
    }
}
