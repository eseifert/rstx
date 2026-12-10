// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Grid and simple tables: docutils' `Body.grid_table_top`,
//! `simple_table_top`, `table`, `isolate_*_table`, `malformed_table` and
//! `build_table`.

use crate::lines::LineText;

use super::explicit::{After, Ctx};
use super::tableparser::{self, PAD, Row, TableData};
use super::{Block, Machine, Outcome, Parser, Resume, State, lines_span};
use crate::diagnostics::Level;
use crate::lines::{Line, py_isspace};
use crate::tree::{AttrValue, NodeId, NodeKind};
use crate::unicode::is_wide;

/// Cell contents still to be parsed, and what to do afterwards.
pub(super) struct PendingCells {
    /// Entries and their contents, last first.
    cells: Vec<(NodeId, Block, isize)>,
    then: CellsThen,
}

/// What follows the parse of the cells.
enum CellsThen {
    /// A grid or simple table: the table and messages for the parent, and
    /// whether a blank line followed.
    Table {
        nodelist: Vec<NodeId>,
        blank_finish: bool,
    },
    /// A directive (`csv-table`): its continuation.
    Directive {
        after: Box<After>,
        blank_finish: bool,
        ctx: Ctx,
    },
}

impl PendingCells {
    /// The cells of a directive's table (in document order), which `after`
    /// finishes.
    pub(super) fn directive(
        mut cells: Vec<(NodeId, Block, isize)>,
        after: After,
        blank_finish: bool,
        ctx: Ctx,
    ) -> Self {
        cells.reverse();
        PendingCells {
            cells,
            then: CellsThen::Directive {
                after: Box::new(after),
                blank_finish,
                ctx,
            },
        }
    }
}

/// What `isolate_simple_table` found after the top border at `start`.
#[derive(Clone, Copy)]
enum SimpleScan {
    /// The table ends at line `end`.
    Table { end: usize, blank_after: bool },
    /// The border at line `at` does not match the top border.
    Mismatch { at: usize, blank_after: bool },
    /// No bottom border: the last border found, if any (`found`), and the
    /// line the scan stopped at.
    NoBottom {
        found_at: Option<usize>,
        at: usize,
        found: bool,
    },
}

/// An isolated table: its lines as characters (with [`PAD`] after wide
/// characters) and the lines they come from.
struct Isolated<'s> {
    chars: Vec<Vec<char>>,
    lines: Vec<Line<'s>>,
}

/// Where the columns of a table line are in the source.
enum ColumnMap {
    /// The line's whitespace was normalised (tabs expanded), so its columns
    /// are not in the source.
    Unknown,
    /// An ASCII line: column `k` is at byte `start + k`.
    Ascii { start: usize },
    /// The byte offset of each column, and of the end of the line.
    Offsets(Vec<usize>),
}

impl ColumnMap {
    /// The map of `chars`, which is the text of `line` padded with
    /// [`PAD`]s and stripped of whitespace at the start or not.
    fn new(line: &Line<'_>, chars: &[char]) -> Self {
        if matches!(line.text, LineText::Made { .. }) {
            return ColumnMap::Unknown;
        }
        let leading = line.text.chars().take_while(|&c| py_isspace(c)).count();
        let kept = chars.iter().take_while(|&&c| py_isspace(c)).count();
        let stripped = leading.saturating_sub(kept);
        let start = line.start + crate::lines::char_offset(&line.text, stripped);
        if line.text.is_ascii() {
            return ColumnMap::Ascii { start };
        }
        let mut offsets = Vec::with_capacity(chars.len() + 1);
        let mut offset = start;
        for &c in chars {
            offsets.push(offset);
            if c != PAD {
                offset += c.len_utf8();
            }
        }
        offsets.push(offset);
        ColumnMap::Offsets(offsets)
    }

    /// The source range of columns `start..end` of `line`, or the whole
    /// line if they are not in the source.
    fn range(&self, line: &Line<'_>, (start, end): (usize, usize)) -> (usize, usize) {
        let at = |k: usize| match self {
            ColumnMap::Unknown => None,
            ColumnMap::Ascii { start } => Some((start + k).min(line.end)),
            ColumnMap::Offsets(offsets) => offsets.get(k).copied(),
        };
        match (at(start), at(end)) {
            (Some(a), Some(b)) if a <= b => (a, b),
            _ => (line.start, line.end),
        }
    }
}

impl<'s> Parser<'s, '_> {
    /// `Body.table_top`: a grid table (`grid`) or a simple table.
    pub(super) fn table_top(&mut self, m: &mut Machine<'s>, grid: bool) -> Outcome<'s> {
        let (block, mut messages, blank_finish) = if grid {
            self.isolate_grid_table(m)
        } else {
            self.isolate_simple_table(m)
        };
        let mut nodelist = Vec::new();
        let mut cells = Vec::new();
        if let Some(block) = block.filter(|b| !b.chars.is_empty()) {
            let data = if grid {
                tableparser::parse_grid(&block.chars)
            } else {
                tableparser::parse_simple(&block.chars)
            };
            match data {
                Ok(data) => {
                    let tableline = m.abs_line_number() - block.chars.len().cast_signed() + 1;
                    if let Some(table) = self.build_table(m, &data, tableline, &block, &mut cells) {
                        nodelist.push(table);
                    }
                }
                Err(err) => {
                    nodelist.extend(self.malformed_table(
                        m,
                        &block.chars,
                        &err.message,
                        err.offset,
                    ));
                }
            }
        }
        nodelist.append(&mut messages);
        cells.reverse();
        self.next_cell(
            m,
            PendingCells {
                cells,
                then: CellsThen::Table {
                    nodelist,
                    blank_finish,
                },
            },
        )
    }

    /// Parses the next cell's contents, or finishes the table.
    pub(super) fn next_cell(
        &mut self,
        m: &mut Machine<'s>,
        mut pending: PendingCells,
    ) -> Outcome<'s> {
        if let Some((entry, block, offset)) = pending.cells.pop() {
            let mut child = Machine::nested(block, offset, entry, State::Body);
            child.connected = false;
            return Outcome::Push(child, Resume::TableCells(pending));
        }
        let (nodelist, blank_finish) = match pending.then {
            CellsThen::Table {
                nodelist,
                blank_finish,
            } => (nodelist, blank_finish),
            CellsThen::Directive {
                after,
                blank_finish,
                ctx,
            } => {
                let child = super::ChildResult {
                    abs_line_offset: m.abs_line_offset(),
                    blank_finish,
                };
                return self.explicit_deferred(m, *after, blank_finish, &child, ctx);
            }
        };
        for id in nodelist {
            self.doc.append_child(m.node, id);
        }
        if !blank_finish {
            let line = Some(m.abs_line_number() + 1);
            if let Some(id) =
                self.report(m, Level::Warning, "Blank line required after table.", line)
            {
                self.doc.append_child(m.node, id);
            }
        }
        Outcome::Next(m.state)
    }

    /// `Body.isolate_grid_table`: the table's lines, or `None` (with
    /// messages) if its borders are broken.
    fn isolate_grid_table(
        &mut self,
        m: &mut Machine<'s>,
    ) -> (Option<Isolated<'s>>, Vec<NodeId>, bool) {
        let mut messages = Vec::new();
        let mut blank_finish = true;
        let start = usize::try_from(m.line_offset).unwrap_or(0);
        let input = self.lines(m.input);
        let (len, indented) = match crate::lines::get_text_block(input, start, true) {
            Ok(n) => (n, None),
            Err(n) => (n, input.get(start + n).map(|l| l.offset + 1)),
        };
        let mut lines: Vec<Line<'s>> = input.get(start..start + len).unwrap_or_default().to_vec();
        self.next_line(m, len.cast_signed() - 1);
        if let Some(srcline) = indented {
            messages.extend(self.report_at(Level::Error, "Unexpected indentation.", srcline));
            blank_finish = false;
        }
        let mut block: Vec<Vec<char>> = lines.iter().map(|l| pad_double_width(&l.text)).collect();
        let width = strip(block.first().map_or(&[], Vec::as_slice)).len();
        // docutils reuses the loop variable after the loops below.
        let mut i = 0;
        for (k, line) in block.iter_mut().enumerate() {
            i = k;
            *line = strip(line).to_vec();
            if !matches!(line.first(), Some('+' | '|')) {
                blank_finish = false;
                break;
            }
            i = k + 1;
        }
        if i < block.len() {
            // Left edge broken at line `i`.
            self.previous_line(m, (block.len() - i).cast_signed());
            block.truncate(i);
            lines.truncate(i);
        } else {
            i = block.len().saturating_sub(1);
        }
        if !block.last().is_some_and(|l| is_grid_border_chars(l)) {
            let mut found = false;
            for k in (2..block.len().saturating_sub(1)).rev() {
                i = k;
                if block.get(k).is_some_and(|l| is_grid_border_chars(l)) {
                    self.previous_line(m, (block.len() - k + 1).cast_signed());
                    block.truncate(k + 1);
                    lines.truncate(k + 1);
                    blank_finish = false;
                    found = true;
                    break;
                }
            }
            if !found {
                let detail = "Bottom border missing or corrupt.";
                messages.extend(self.malformed_table(m, &block, detail, i));
                return (None, messages, blank_finish);
            }
        }
        for (k, line) in block.iter().enumerate() {
            if tableparser::strip_combining(line).len() != width
                || !matches!(line.last(), Some('+' | '|'))
            {
                let detail = "Right border not aligned or missing.";
                messages.extend(self.malformed_table(m, &block, detail, k));
                return (None, messages, blank_finish);
            }
        }
        (
            Some(Isolated {
                chars: block,
                lines,
            }),
            messages,
            blank_finish,
        )
    }

    /// `Body.isolate_simple_table`: the lines from the top border to the
    /// bottom border, or `None` (with messages).
    fn isolate_simple_table(
        &mut self,
        m: &mut Machine<'s>,
    ) -> (Option<Isolated<'s>>, Vec<NodeId>, bool) {
        let start = usize::try_from(m.line_offset).unwrap_or(0);
        let chars = |l: &Line<'_>| crate::lines::chars(&l.text);
        // Only what the scan found is copied out of the input: copying all
        // of it for each table took time quadratic in their number.
        let (scan, block): (SimpleScan, Vec<Line<'s>>) = {
            let input = self.lines(m.input);
            let limit = input.len().saturating_sub(1);
            let toplen = input.get(start).map_or(0, |l| strip(&chars(l)).len());
            let blank_after = |i: usize| i == limit || input.get(i + 1).is_none_or(Line::is_blank);
            let (mut found, mut found_at) = (0, None);
            let mut scan = None;
            let mut i = start + 1;
            while i <= limit {
                let Some(line) = input.get(i) else {
                    break;
                };
                if is_simple_border(&line.text) {
                    if strip(&chars(line)).len() != toplen {
                        scan = Some(SimpleScan::Mismatch {
                            at: i,
                            blank_after: blank_after(i),
                        });
                        break;
                    }
                    found += 1;
                    found_at = Some(i);
                    if found == 2 || blank_after(i) {
                        scan = Some(SimpleScan::Table {
                            end: i,
                            blank_after: blank_after(i),
                        });
                        break;
                    }
                }
                i += 1;
            }
            let scan = scan.unwrap_or(SimpleScan::NoBottom {
                found_at,
                at: i,
                found: found > 0,
            });
            let block_end = match scan {
                SimpleScan::Table { end: at, .. }
                | SimpleScan::Mismatch { at, .. }
                | SimpleScan::NoBottom {
                    found_at: Some(at), ..
                } => at + 1,
                SimpleScan::NoBottom { found_at: None, .. } => input.len(),
            };
            let block = input.get(start..block_end).unwrap_or_default().to_vec();
            (scan, block)
        };
        match scan {
            SimpleScan::Mismatch { at, blank_after } => {
                self.next_line(m, (at - start).cast_signed());
                let block: Vec<Vec<char>> = block.iter().map(chars).collect();
                let detail = "Bottom border or header rule does not match top border.";
                let messages = self.malformed_table(m, &block, detail, at - start);
                (None, messages.into_iter().collect(), blank_after)
            }
            SimpleScan::NoBottom {
                found_at,
                at,
                found,
            } => {
                let mut details = String::from("No bottom table border found");
                if let Some(found_at) = found_at {
                    details.push_str(" or no blank line after table bottom");
                    self.next_line(m, (found_at - start).cast_signed());
                } else {
                    self.next_line(m, (at - start).cast_signed() - 1);
                }
                details.push('.');
                let block: Vec<Vec<char>> = block.iter().map(chars).collect();
                let messages = self.malformed_table(m, &block, &details, 0);
                (None, messages.into_iter().collect(), !found)
            }
            SimpleScan::Table { end, blank_after } => {
                self.next_line(m, (end - start).cast_signed());
                let chars = block.iter().map(|l| pad_double_width(&l.text)).collect();
                (
                    Some(Isolated {
                        chars,
                        lines: block,
                    }),
                    Vec::new(),
                    blank_after,
                )
            }
        }
    }

    /// `Body.malformed_table`: an error with the table's text.
    fn malformed_table(
        &mut self,
        m: &Machine<'s>,
        block: &[Vec<char>],
        detail: &str,
        offset: usize,
    ) -> Option<NodeId> {
        let data: Vec<String> = block
            .iter()
            .map(|l| l.iter().filter(|&&c| c != PAD).collect())
            .collect();
        let data = data.join("\n");
        let startline = m.abs_line_number() - block.len().cast_signed() + 1;
        let mut message = String::from("Malformed table.");
        if !detail.is_empty() {
            message.push('\n');
            message.push_str(detail);
        }
        let error = self.report(
            m,
            Level::Error,
            &message,
            Some(startline + offset.cast_signed()),
        );
        if let Some(id) = error {
            let span = self.doc.span_of(id);
            if let Some(literal) = self.text_element(NodeKind::LiteralBlock, &data, span) {
                self.doc.append_child(id, literal);
            }
        }
        error
    }

    /// `Body.build_table`: the table's nodes; the cells to parse are added
    /// to `cells` in document order.
    fn build_table(
        &mut self,
        m: &Machine<'s>,
        data: &TableData,
        tableline: isize,
        block: &Isolated<'s>,
        cells: &mut Vec<(NodeId, Block, isize)>,
    ) -> Option<NodeId> {
        let span = lines_span(&block.lines);
        // The column maps of the table's lines, made when a cell needs one.
        let mut maps: Vec<Option<ColumnMap>> = Vec::new();
        maps.resize_with(block.lines.len(), || None);
        let table = self.doc.new_node(NodeKind::Table, span)?;
        self.doc
            .set_line(table, self.source_line(m, Some(tableline)));
        let tgroup = self.doc.append(table, NodeKind::Tgroup, span)?;
        let cols = i64::try_from(data.colwidths.len()).unwrap_or(i64::MAX);
        self.doc.set_attr(tgroup, "cols", AttrValue::Int(cols));
        for &width in &data.colwidths {
            let colspec = self.doc.append(tgroup, NodeKind::Colspec, span)?;
            let width = i64::try_from(width).unwrap_or(i64::MAX);
            self.doc
                .set_attr(colspec, "colwidth", AttrValue::Int(width));
        }
        if !data.headrows.is_empty() {
            let thead = self.doc.append(tgroup, NodeKind::Thead, span)?;
            for row in &data.headrows {
                self.build_table_row(thead, row, tableline, (block, &mut maps), cells)?;
            }
        }
        let tbody = self.doc.append(tgroup, NodeKind::Tbody, span)?;
        for row in &data.bodyrows {
            self.build_table_row(tbody, row, tableline, (block, &mut maps), cells)?;
        }
        Some(table)
    }

    /// `Body.build_table_row`. `maps` holds the column maps of the table's
    /// lines.
    fn build_table_row(
        &mut self,
        parent: NodeId,
        rowdata: &Row,
        tableline: isize,
        (block, maps): (&Isolated<'s>, &mut [Option<ColumnMap>]),
        cells: &mut Vec<(NodeId, Block, isize)>,
    ) -> Option<()> {
        let span = lines_span(&block.lines);
        let row = self.doc.append(parent, NodeKind::Row, span)?;
        for cell in rowdata.iter().flatten() {
            let entry = self.doc.append(row, NodeKind::Entry, span)?;
            for (name, value) in [("morerows", cell.morerows), ("morecols", cell.morecols)] {
                if value > 0 {
                    let value = i64::try_from(value).unwrap_or(i64::MAX);
                    self.doc.set_attr(entry, name, AttrValue::Int(value));
                }
            }
            if cell.lines.iter().all(|l| l.text.is_empty()) {
                continue;
            }
            let mut lines: Vec<Line<'s>> = Vec::with_capacity(cell.lines.len());
            for l in &cell.lines {
                let (Some(orig), Some(chars)) = (block.lines.get(l.line), block.chars.get(l.line))
                else {
                    continue;
                };
                let Some(map) = maps.get_mut(l.line) else {
                    continue;
                };
                let (start, end) = map
                    .get_or_insert_with(|| ColumnMap::new(orig, chars))
                    .range(orig, l.columns);
                // The text is the source's unless it had wide characters
                // (padded) or its whitespace was normalised.
                let text = match &orig.text {
                    LineText::Source(s) => s
                        .get(start.saturating_sub(orig.start)..end.saturating_sub(orig.start))
                        .filter(|s| *s == l.text)
                        .map(LineText::Source),
                    LineText::Made { .. } => None,
                };
                lines.push(Line {
                    text: text.unwrap_or_else(|| l.text.clone().into()),
                    start,
                    end,
                    offset: orig.offset,
                });
            }
            let buffer = self.add_cell_buffer(lines);
            let offset = tableline + cell.offset.cast_signed() - 1;
            cells.push((entry, buffer, offset));
        }
        Some(())
    }
}

/// docutils' `StringList.pad_double_width`: [`PAD`] after each East Asian
/// wide character.
fn pad_double_width(text: &str) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        out.push(c);
        if is_wide(c) {
            out.push(PAD);
        }
    }
    out
}

/// Python's `str.strip()` on characters.
fn strip(line: &[char]) -> &[char] {
    let start = line.iter().take_while(|&&c| py_isspace(c)).count();
    let end = line.len() - line.iter().rev().take_while(|&&c| py_isspace(c)).count();
    line.get(start..end.max(start)).unwrap_or_default()
}

/// [`is_grid_border`] for a line as characters.
fn is_grid_border_chars(line: &[char]) -> bool {
    let n = line.iter().rev().take_while(|&&c| c == ' ').count();
    let line = line.get(..line.len() - n).unwrap_or_default();
    line.len() >= 5
        && line.starts_with(&['+', '-'])
        && line.ends_with(&['-', '+'])
        && line
            .get(2..line.len() - 2)
            .is_some_and(|mid| mid.iter().all(|&c| c == '-' || c == '+'))
}

/// docutils' `grid_table_top_pat`, `\+-[-+]+-\+ *$`.
pub(super) fn is_grid_border(line: &str) -> bool {
    // All characters of a border are ASCII, so bytes are characters.
    let line = line.trim_end_matches(' ').as_bytes();
    line.len() >= 5
        && line.starts_with(b"+-")
        && line.ends_with(b"-+")
        && line
            .get(2..line.len() - 2)
            .is_some_and(|mid| mid.iter().all(|&b| b == b'-' || b == b'+'))
}

/// docutils' `simple_table_top_pat`, `=+( +=+)+ *$`.
pub(super) fn is_simple_top(line: &str) -> bool {
    let line = line.trim_end_matches(' ');
    line.starts_with('=') && line.contains(' ') && line.bytes().all(|b| b == b'=' || b == b' ')
}

/// docutils' `simple_table_border_pat`, `=+[ =]*$`.
fn is_simple_border(line: &str) -> bool {
    line.starts_with('=') && line.bytes().all(|b| b == b'=' || b == b' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_patterns() {
        let grid = is_grid_border;
        assert!(grid("+---+--+  "));
        assert!(grid("+-+-+"));
        assert!(!grid("+---"));
        assert!(!grid("+--+"));
        assert!(!grid("+===+"));
        assert!(is_simple_top("===  ==="));
        assert!(!is_simple_top("======"));
        assert!(!is_simple_top("=== ---"));
        assert!(is_simple_border("== =="));
        assert!(is_simple_border("===="));
    }

    #[test]
    fn padding() {
        assert_eq!(pad_double_width("a\u{4e00}b"), ['a', '\u{4e00}', PAD, 'b']);
    }
}
