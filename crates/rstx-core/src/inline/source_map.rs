// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the characters of a text block are in the source, for the spans
//! of inline nodes.
//!
//! The block parser passes the text of a block (its lines joined, without
//! their indentation) and the block's span. Each line of the text is part
//! of a source line, so it is looked up in the source, line after line,
//! within the span. A line that is not found (one whose tabs were
//! expanded, for example) maps to the whole block.

use crate::tree::Span;

/// Character offsets of a text block to byte offsets of the source.
#[derive(Debug)]
pub(super) struct SourceMap {
    /// For each line: its first character, its source offset (`None` if
    /// it was not found), and whether it is ASCII (then characters are
    /// bytes).
    lines: Vec<(usize, Option<usize>, bool)>,
    /// The span of the block.
    block: Span,
}

impl SourceMap {
    pub(super) fn new(text: &str, block: Span, source: &str) -> Self {
        let mut lines = Vec::new();
        let mut char_start = 0;
        let mut pos = block.start;
        for line in text.split('\n') {
            let found = if line.is_empty() {
                None
            } else {
                source
                    .get(pos..block.end.max(pos))
                    .and_then(|region| region.find(line))
                    .map(|i| pos + i)
            };
            if let Some(start) = found {
                pos = start + line.len();
            }
            let ascii = line.is_ascii();
            lines.push((char_start, found, ascii));
            char_start += if ascii {
                line.len()
            } else {
                line.chars().count()
            } + 1;
        }
        SourceMap { lines, block }
    }

    /// The source offset of character `i` and its width in bytes, if its
    /// line was found.
    fn byte(&self, source: &str, i: usize) -> Option<(usize, usize)> {
        let line = self
            .lines
            .partition_point(|&(start, ..)| start <= i)
            .checked_sub(1)?;
        let &(line_start, found, ascii) = self.lines.get(line)?;
        let start = found?;
        let n = i - line_start;
        if ascii {
            return Some((start + n, 1));
        }
        let rest = source.get(start..)?;
        let (offset, c) = rest.char_indices().nth(n)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_lines_of_a_block() {
        let source = "- item\n  *emphasis* and\n  ünï more\n";
        // The list item's paragraph: its lines without the indentation.
        let text = "item\n*emphasis* and\nünï more";
        let map = SourceMap::new(text, Span::new(2, source.len() - 1), source);
        let span = |a, b| {
            let s = map.span(source, a, b);
            source.get(s.start..s.end).unwrap()
        };
        assert_eq!(span(0, 4), "item");
        assert_eq!(span(5, 15), "*emphasis*");
        assert_eq!(span(20, 23), "ünï");
        assert_eq!(span(6, 23), "emphasis* and\n  ünï");
        let missing = SourceMap::new("tab\texpanded", Span::new(0, 3), "abc");
        assert_eq!(missing.span("abc", 0, 3), Span::new(0, 3));
    }
}
