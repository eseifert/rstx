// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Conversion between byte offsets and LSP positions (line and character,
//! where characters are UTF-8 bytes or UTF-16 code units, as negotiated).

use lsp_types::{Position, Range};

/// How LSP positions count characters within a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    Utf8,
    Utf16,
}

/// The line starts of a text.
#[derive(Debug, Clone)]
pub(crate) struct LineIndex {
    /// Byte offsets of the line starts; lines end at `\n`, `\r\n` or `\r`,
    /// as LSP counts them.
    starts: Vec<usize>,
    len: usize,
    encoding: Encoding,
    /// For UTF-16 positions in a text that is not ASCII: the UTF-16 code
    /// units before the first character boundary at or after each multiple
    /// of [`BLOCK`] bytes, and that boundary. Counting the units of a long
    /// line from its start for each position took time quadratic in its
    /// length; counting from the last checkpoint takes at most a block.
    units: Vec<(usize, usize)>,
}

/// The distance in bytes of the checkpoints of [`LineIndex::units`].
const BLOCK: usize = 64;

impl LineIndex {
    pub(crate) fn new(text: &str, encoding: Encoding) -> Self {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        let mut i = 0;
        while let Some(&b) = bytes.get(i) {
            i += 1;
            match b {
                b'\n' => starts.push(i),
                b'\r' => {
                    if bytes.get(i) == Some(&b'\n') {
                        i += 1;
                    }
                    starts.push(i);
                }
                _ => {}
            }
        }
        let mut units = Vec::new();
        if encoding == Encoding::Utf16 && !text.is_ascii() {
            units.reserve(text.len() / BLOCK + 1);
            let mut count = 0;
            let mut next = 0;
            for (i, c) in text.char_indices() {
                while next <= i {
                    units.push((i, count));
                    next += BLOCK;
                }
                count += c.len_utf16();
            }
        }
        LineIndex {
            starts,
            len: text.len(),
            encoding,
            units,
        }
    }

    /// The UTF-16 code units of `text` before byte `offset`, a character
    /// boundary.
    fn units_before(&self, text: &str, offset: usize) -> usize {
        let block = self
            .units
            .partition_point(|&(boundary, _)| boundary <= offset)
            .checked_sub(1)
            .and_then(|k| self.units.get(k));
        let (from, count) = block.copied().unwrap_or((0, 0));
        count
            + text
                .get(from..offset)
                .unwrap_or_default()
                .encode_utf16()
                .count()
    }

    /// The position of byte offset `offset` (clamped to the text).
    pub(crate) fn position(&self, text: &str, offset: usize) -> Position {
        let offset = offset.min(self.len);
        let line = self
            .starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1);
        let start = self.starts.get(line).copied().unwrap_or(0);
        // Without checkpoints, characters are bytes (UTF-8, or ASCII).
        let character = match text.get(start..offset) {
            None => 0,
            Some(prefix) if self.units.is_empty() => prefix.len(),
            Some(_) => self.units_before(text, offset) - self.units_before(text, start),
        };
        Position::new(to_u32(line), to_u32(character))
    }

    /// The range of the byte offsets `start..end`.
    pub(crate) fn range(&self, text: &str, start: usize, end: usize) -> Range {
        Range::new(
            self.position(text, start),
            self.position(text, end.max(start)),
        )
    }

    /// The byte offset of position `position` (clamped to its line).
    pub(crate) fn offset(&self, text: &str, position: Position) -> usize {
        let line = usize::try_from(position.line).unwrap_or(usize::MAX);
        let Some(&start) = self.starts.get(line) else {
            return self.len;
        };
        let end = self.starts.get(line + 1).copied().unwrap_or(self.len);
        let line_text = text.get(start..end).unwrap_or_default();
        let wanted = usize::try_from(position.character).unwrap_or(usize::MAX);
        let mut counted = 0;
        for (i, c) in line_text.char_indices() {
            if counted >= wanted {
                return start + i;
            }
            counted += match self.encoding {
                Encoding::Utf8 => c.len_utf8(),
                Encoding::Utf16 => c.len_utf16(),
            };
        }
        end
    }

    /// The line (0-based) of byte offset `offset`.
    pub(crate) fn line(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1)
    }

    /// The byte range of line `line`, without its line end.
    pub(crate) fn line_range(&self, text: &str, line: usize) -> (usize, usize) {
        let start = self.starts.get(line).copied().unwrap_or(self.len);
        let end = self.starts.get(line + 1).copied().unwrap_or(self.len);
        let line_text = text.get(start..end).unwrap_or_default();
        (
            start,
            start + line_text.trim_end_matches(['\n', '\r']).len(),
        )
    }
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions() {
        let text = "ab\r\nä𝄞x\rlast";
        for encoding in [Encoding::Utf8, Encoding::Utf16] {
            let index = LineIndex::new(text, encoding);
            for offset in [0, 1, 2, 4, 6, 10, 11, 12, text.len()] {
                let position = index.position(text, offset);
                assert_eq!(
                    index.offset(text, position),
                    offset,
                    "{encoding:?} {offset}"
                );
            }
        }
        let utf16 = LineIndex::new(text, Encoding::Utf16);
        assert_eq!(utf16.position(text, 10), Position::new(1, 3));
        let utf8 = LineIndex::new(text, Encoding::Utf8);
        assert_eq!(utf8.position(text, 10), Position::new(1, 6));
        assert_eq!(utf8.position(text, 12), Position::new(2, 0));
        assert_eq!(utf8.line_range(text, 0), (0, 2));
    }

    #[test]
    fn utf16_positions_in_long_lines() {
        let line = "aä𝄞 ".repeat(100);
        let text = format!("{line}\n{line}\r\nx");
        let index = LineIndex::new(&text, Encoding::Utf16);
        let mut start = 0;
        for (offset, c) in text.char_indices() {
            let expected = text[start..offset].encode_utf16().count();
            let position = index.position(&text, offset);
            assert_eq!(position.character as usize, expected, "{offset}");
            assert_eq!(index.offset(&text, position), offset, "{offset}");
            if c == '\n' {
                start = offset + 1;
            }
        }
    }
}
