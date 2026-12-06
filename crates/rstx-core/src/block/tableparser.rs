// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `tableparser`: the structure of grid and simple tables.
//!
//! The parsers take the lines of an isolated table (as characters, with
//! East Asian wide characters padded by [`PAD`]) and return the column
//! widths and the head and body rows, whose cells hold their lines; the
//! caller builds the nodes and parses the cell contents.

use std::collections::BTreeSet;

use crate::lines::{py_isspace, py_strip};
use crate::unicode::is_combining;

/// docutils' `double_width_pad_char`, appended to each East Asian wide
/// character so that columns line up.
pub(super) const PAD: char = '\0';

/// A cell: rows and columns it spans beyond its own, the index of its first
/// line in the table block, and its lines (each with the index of the table
/// line it comes from).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cell {
    pub(super) morerows: usize,
    pub(super) morecols: usize,
    pub(super) offset: usize,
    pub(super) lines: Vec<CellLine>,
}

/// A line of a cell's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CellLine {
    pub(super) text: String,
    /// The index of the table line it is part of.
    pub(super) line: usize,
    /// The columns of the text in the table line (counting the [`PAD`]s),
    /// as a range.
    pub(super) columns: (usize, usize),
}

/// A row: one entry per column, `None` where a spanning cell covers it.
pub(super) type Row = Vec<Option<Cell>>;

/// The parsed table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TableData {
    pub(super) colwidths: Vec<usize>,
    pub(super) headrows: Vec<Row>,
    pub(super) bodyrows: Vec<Row>,
}

/// docutils' `TableMarkupError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TableMarkupError {
    pub(super) message: String,
    /// The table line the problem is reported at.
    pub(super) offset: usize,
}

fn error(message: String, offset: usize) -> TableMarkupError {
    TableMarkupError { message, offset }
}

/// docutils' `strip_combining_chars`.
pub(super) fn strip_combining(line: &[char]) -> Vec<char> {
    line.iter().copied().filter(|&c| !is_combining(c)).collect()
}

fn rstrip(s: &[char]) -> &[char] {
    let n = s.iter().rev().take_while(|&&c| py_isspace(c)).count();
    s.get(..s.len() - n).unwrap_or_default()
}

/// docutils' `utils.column_indices` for each line: the indices of the
/// characters that are not combining characters, or `None` for a line
/// without combining characters (where they are `0..len`).
fn column_indices(lines: &[Vec<char>]) -> Vec<Option<Vec<usize>>> {
    lines
        .iter()
        .map(|line| {
            line.iter().any(|&c| is_combining(c)).then(|| {
                (0..line.len())
                    .filter(|&k| line.get(k).is_some_and(|&c| !is_combining(c)))
                    .collect()
            })
        })
        .collect()
}

/// docutils' `StringList.get_2D_block` with `strip_indent`: the text of
/// lines `top..bottom` between columns `left` and `right`, where columns do
/// not count combining characters. `indices` are the lines'
/// [`column_indices`].
fn get_2d_block(
    lines: &[Vec<char>],
    indices: &[Option<Vec<usize>>],
    top: usize,
    left: usize,
    bottom: usize,
    right: usize,
) -> Vec<CellLine> {
    let mut indent = right;
    // Each line's text and the index of its first character in the line.
    let mut block: Vec<(&[char], usize, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate().take(bottom).skip(top) {
        let index = |k: usize| match indices.get(i) {
            Some(Some(ci)) => ci.get(k).copied(),
            _ => (k < line.len()).then_some(k),
        };
        let left_i = index(left).unwrap_or(left);
        let right_i = index(right).unwrap_or(line.len());
        let start = left_i.min(line.len());
        let piece = line
            .get(start..right_i.min(line.len()).max(start))
            .unwrap_or_default();
        let piece = rstrip(piece);
        if !piece.is_empty() {
            let leading = piece.iter().take_while(|&&c| py_isspace(c)).count();
            indent = indent.min(leading);
        }
        block.push((piece, i, start));
    }
    let cut = if 0 < indent && indent < right {
        indent
    } else {
        0
    };
    block
        .into_iter()
        .map(|(piece, line, start)| CellLine {
            text: piece.iter().skip(cut).filter(|&&c| c != PAD).collect(),
            line,
            columns: (start + cut.min(piece.len()), start + piece.len()),
        })
        .collect()
}

/// docutils' `TableParser.find_head_body_sep`: the index of the head/body
/// separator line, which is turned into an ordinary row separator.
fn find_head_body_sep(
    block: &mut [Vec<char>],
    is_sep: impl Fn(&[char]) -> bool,
) -> Result<Option<usize>, TableMarkupError> {
    let mut sep: Option<usize> = None;
    for i in 0..block.len() {
        let Some(line) = block.get_mut(i) else {
            continue;
        };
        if is_sep(line) {
            // docutils tests the index for truth, so a separator on the
            // first line does not count as an earlier one.
            if let Some(prev) = sep.filter(|&s| s != 0) {
                return Err(error(
                    format!(
                        "Multiple head/body row separators (table lines {} and {}); only one \
                         allowed.",
                        prev + 1,
                        i + 1
                    ),
                    i,
                ));
            }
            sep = Some(i);
            for c in line.iter_mut() {
                if *c == '=' {
                    *c = '-';
                }
            }
        }
    }
    let last = block.len().saturating_sub(1);
    if sep == Some(0) || sep == Some(last) {
        return Err(error(
            "The head/body row separator may not be the first or last line of the table.".into(),
            last,
        ));
    }
    Ok(sep)
}

/// docutils' grid table head/body separator, `\+=[=+]+=\+ *$`.
fn is_grid_head_sep(line: &[char]) -> bool {
    let line = rstrip_spaces(line);
    line.len() >= 5
        && line.starts_with(&['+', '='])
        && line.ends_with(&['=', '+'])
        && line
            .get(2..line.len() - 2)
            .is_some_and(|mid| mid.iter().all(|&c| c == '=' || c == '+'))
}

fn rstrip_spaces(line: &[char]) -> &[char] {
    let n = line.iter().rev().take_while(|&&c| c == ' ').count();
    line.get(..line.len() - n).unwrap_or_default()
}

/// Parses a grid table (docutils' `GridTableParser`). `block` holds the
/// table's lines, stripped, all of the same width (not counting combining
/// characters).
pub(super) fn parse_grid(block: &[Vec<char>]) -> Result<TableData, TableMarkupError> {
    let mut block = block.to_vec();
    let head_body_sep = find_head_body_sep(&mut block, is_grid_head_sep)?;
    let stripped: Vec<Vec<char>> = block.iter().map(|l| strip_combining(l)).collect();
    let indices = column_indices(&block);
    let width = block.first().map_or(0, Vec::len);
    let mut grid = Grid {
        stripped,
        bottom: block.len().saturating_sub(1),
        right: width.saturating_sub(1),
        // Each cell scan looks at a cell's border at most a few times, so
        // this budget is generous for real tables; it stops hostile ones
        // whose scans would take cubic time.
        budget: 64 * block.len().saturating_mul(width).max(1024),
        rowseps: BTreeSet::from([0]),
        colseps: BTreeSet::from([0]),
    };
    let mut done: Vec<isize> = vec![-1; width];
    let mut cells: Vec<GridCell> = Vec::new();
    let mut corners: Vec<(usize, usize)> = vec![(0, 0)];
    while !corners.is_empty() {
        let (top, left) = corners.remove(0);
        if top == grid.bottom
            || left == grid.right
            || done.get(left).is_some_and(|&d| top.cast_signed() <= d)
        {
            continue;
        }
        let Some((bottom, right)) = grid.scan_cell(top, left)? else {
            continue;
        };
        // `mark_done`
        for col in left..right {
            if let Some(d) = done.get_mut(col) {
                if *d != top.cast_signed() - 1 {
                    return Err(error("Malformed table; overlapping cells.".into(), top));
                }
                *d = bottom.cast_signed() - 1;
            }
        }
        let lines = get_2d_block(&block, &indices, top + 1, left + 1, bottom, right);
        cells.push((top, left, bottom, right, lines));
        corners.push((top, right));
        corners.push((bottom, left));
        corners.sort_unstable();
    }
    // `check_parse_complete`
    let last = grid.bottom.cast_signed() - 1;
    if done.iter().take(grid.right).any(|&d| d != last) {
        return Err(error("Malformed table; parse incomplete.".into(), 0));
    }
    // `structure_from_cells`
    let rowseps: Vec<usize> = grid.rowseps.iter().copied().collect();
    let colseps: Vec<usize> = grid.colseps.iter().copied().collect();
    let row_index = |b: usize| rowseps.binary_search(&b).ok();
    let col_index = |b: usize| colseps.binary_search(&b).ok();
    let colwidths: Vec<usize> = colseps
        .iter()
        .zip(colseps.iter().skip(1))
        .map(|(a, b)| b - a - 1)
        .collect();
    let mut rows: Vec<Row> = vec![vec![None; colwidths.len()]; rowseps.len().saturating_sub(1)];
    for (top, left, bottom, right, lines) in cells {
        let bad = || error("Malformed table; cells overlap.".into(), top);
        let (Some(r), Some(c), Some(rb), Some(cr)) = (
            row_index(top),
            col_index(left),
            row_index(bottom),
            col_index(right),
        ) else {
            return Err(bad());
        };
        let slot = rows
            .get_mut(r)
            .and_then(|row| row.get_mut(c))
            .ok_or_else(bad)?;
        if slot.is_some() {
            return Err(bad());
        }
        *slot = Some(Cell {
            morerows: rb - r - 1,
            morecols: cr - c - 1,
            offset: top + 1,
            lines,
        });
    }
    let (headrows, bodyrows) = match head_body_sep.and_then(row_index) {
        Some(n) => {
            let body = rows.split_off(n.min(rows.len()));
            (rows, body)
        }
        None => (Vec::new(), rows),
    };
    Ok(TableData {
        colwidths,
        headrows,
        bodyrows,
    })
}

/// A traced grid table cell: top, left, bottom and right border, and its
/// lines.
type GridCell = (usize, usize, usize, usize, Vec<CellLine>);

/// The scanning state of a grid table.
struct Grid {
    stripped: Vec<Vec<char>>,
    bottom: usize,
    right: usize,
    budget: usize,
    rowseps: BTreeSet<usize>,
    colseps: BTreeSet<usize>,
}

/// A grid table scan: `None` if the cell is not closed.
type Scan<T> = Result<Option<T>, TableMarkupError>;

impl Grid {
    fn at(&mut self, row: usize, col: usize) -> Result<char, TableMarkupError> {
        if self.budget == 0 {
            return Err(error("Table too complex to parse.".into(), 0));
        }
        self.budget -= 1;
        Ok(self
            .stripped
            .get(row)
            .and_then(|l| l.get(col))
            .copied()
            .unwrap_or(' '))
    }

    /// `scan_cell` and `scan_right`: the bottom right corner of the cell
    /// with the top left corner at `top, left`.
    fn scan_cell(&mut self, top: usize, left: usize) -> Scan<(usize, usize)> {
        let mut colseps = vec![];
        for i in left + 1..=self.right {
            match self.at(top, i)? {
                '+' => {
                    colseps.push(i);
                    if let Some((bottom, rowseps, newcolseps)) = self.scan_down(top, left, i)? {
                        self.rowseps.extend(rowseps);
                        self.colseps.extend(colseps);
                        self.colseps.extend(newcolseps);
                        return Ok(Some((bottom, i)));
                    }
                }
                '-' => {}
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    #[allow(clippy::type_complexity)]
    fn scan_down(
        &mut self,
        top: usize,
        left: usize,
        right: usize,
    ) -> Scan<(usize, Vec<usize>, Vec<usize>)> {
        let mut rowseps = vec![];
        for i in top + 1..=self.bottom {
            match self.at(i, right)? {
                '+' => {
                    rowseps.push(i);
                    if let Some((newrowseps, colseps)) = self.scan_left(top, left, i, right)? {
                        rowseps.extend(newrowseps);
                        return Ok(Some((i, rowseps, colseps)));
                    }
                }
                '|' => {}
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    fn scan_left(
        &mut self,
        top: usize,
        left: usize,
        bottom: usize,
        right: usize,
    ) -> Scan<(Vec<usize>, Vec<usize>)> {
        let mut colseps = vec![];
        for i in (left + 1..right).rev() {
            match self.at(bottom, i)? {
                '+' => colseps.push(i),
                '-' => {}
                _ => return Ok(None),
            }
        }
        if self.at(bottom, left)? != '+' {
            return Ok(None);
        }
        // `scan_up`
        let mut rowseps = vec![];
        for i in (top + 1..bottom).rev() {
            match self.at(i, left)? {
                '+' => rowseps.push(i),
                '|' => {}
                _ => return Ok(None),
            }
        }
        Ok(Some((rowseps, colseps)))
    }
}

/// Parses a simple table (docutils' `SimpleTableParser`). `block` holds
/// the table's lines from the top to the bottom border.
pub(super) fn parse_simple(block: &[Vec<char>]) -> Result<TableData, TableMarkupError> {
    let mut block = block.to_vec();
    let last = block.len().saturating_sub(1);
    for i in [0, last] {
        if let Some(line) = block.get_mut(i) {
            for c in line.iter_mut() {
                if *c == '=' {
                    *c = '-';
                }
            }
        }
    }
    let is_sep =
        |line: &[char]| line.first() == Some(&'=') && line.iter().all(|&c| c == '=' || c == ' ');
    let head_body_sep = find_head_body_sep(&mut block, is_sep)?;
    let mut parser = Simple {
        columns: Vec::new(),
        border_end: 0,
        table: Vec::new(),
    };
    parser.columns = parser.parse_columns(block.first().map_or(&[], Vec::as_slice), 0)?;
    parser.border_end = parser.columns.last().map_or(0, |c| c.1);
    let (firststart, firstend) = parser.columns.first().copied().unwrap_or((0, 0));
    let is_span =
        |line: &[char]| line.first() == Some(&'-') && line.iter().all(|&c| c == '-' || c == ' ');
    let (mut offset, mut start, mut text_found) = (1, 1, false);
    while let Some(line) = block.get(offset) {
        if is_span(line) {
            let rows = block.get(start..offset).unwrap_or_default();
            let span = rstrip(line).to_vec();
            parser.parse_row(rows, start, Some((&span, offset)))?;
            start = offset + 1;
            text_found = false;
        } else if !py_strip(&slice(line, firststart, firstend)).is_empty() {
            if text_found && offset != start {
                let rows = block.get(start..offset).unwrap_or_default();
                parser.parse_row(rows, start, None)?;
            }
            start = offset;
            text_found = true;
        } else if !text_found {
            start = offset + 1;
        }
        offset += 1;
    }
    // `structure_from_cells`
    let colwidths = parser.columns.iter().map(|&(s, e)| e - s).collect();
    let mut first_body_row = 0;
    if let Some(sep) = head_body_sep.filter(|&s| s != 0)
        && let Some(i) = parser.table.iter().position(|row| {
            row.first()
                .and_then(Option::as_ref)
                .is_some_and(|c| c.offset > sep)
        })
    {
        first_body_row = i;
    }
    let bodyrows = parser.table.split_off(first_body_row);
    Ok(TableData {
        colwidths,
        headrows: parser.table,
        bodyrows,
    })
}

/// Python's `line[a:b]` as a string.
fn slice(line: &[char], a: usize, b: usize) -> String {
    let b = b.min(line.len());
    line.get(a.min(b)..b).unwrap_or_default().iter().collect()
}

struct Simple {
    /// Column boundaries `(start, end)` of the top border.
    columns: Vec<(usize, usize)>,
    border_end: usize,
    table: Vec<Row>,
}

impl Simple {
    /// `parse_columns`: the columns of a border or span line.
    fn parse_columns(
        &self,
        line: &[char],
        offset: usize,
    ) -> Result<Vec<(usize, usize)>, TableMarkupError> {
        let mut cols = Vec::new();
        let mut end = 0;
        while let Some(begin) = (end..line.len()).find(|&i| line.get(i) == Some(&'-')) {
            end = (begin..line.len())
                .find(|&i| line.get(i) == Some(&' '))
                .unwrap_or(line.len());
            cols.push((begin, end));
        }
        if let Some(&(_, main_end)) = self.columns.last() {
            match cols.last_mut() {
                Some(last) if last.1 == self.border_end => last.1 = main_end,
                _ => {
                    return Err(error(
                        format!("Column span incomplete in table line {}.", offset + 1),
                        offset,
                    ));
                }
            }
        }
        Ok(cols)
    }

    /// `init_row`: empty cells for the columns of a row.
    fn init_row(&self, colspec: &[(usize, usize)], offset: usize) -> Result<Row, TableMarkupError> {
        let problem = || {
            error(
                format!(
                    "Column span alignment problem in table line {}.",
                    offset + 2
                ),
                offset + 1,
            )
        };
        let mut i = 0;
        let mut cells = Vec::new();
        for &(start, end) in colspec {
            let mut morecols = 0;
            if self.columns.get(i).map(|c| c.0) != Some(start) {
                return Err(problem());
            }
            while self.columns.get(i).ok_or_else(problem)?.1 != end {
                i += 1;
                morecols += 1;
            }
            cells.push(Some(Cell {
                morerows: 0,
                morecols,
                offset,
                lines: Vec::new(),
            }));
            i += 1;
        }
        Ok(cells)
    }

    /// `parse_row`: a row of lines `start..`, with the columns of the span
    /// line after it, if there is one.
    fn parse_row(
        &mut self,
        lines: &[Vec<char>],
        start: usize,
        spanline: Option<(&[char], usize)>,
    ) -> Result<(), TableMarkupError> {
        if lines.is_empty() && spanline.is_none() {
            return Ok(());
        }
        let mut columns = match spanline {
            Some((line, offset)) => self.parse_columns(line, offset)?,
            None => self.columns.clone(),
        };
        self.check_columns(lines, start, &mut columns)?;
        let mut row = self.init_row(&columns, start)?;
        let indices = column_indices(lines);
        for (cell, &(cstart, cend)) in row.iter_mut().zip(&columns) {
            if let Some(cell) = cell {
                cell.lines = get_2d_block(lines, &indices, 0, cstart, lines.len(), cend);
                for line in &mut cell.lines {
                    line.line += start;
                }
            }
        }
        self.table.push(row);
        Ok(())
    }

    /// `check_columns`: text may extend past the last column, but not into
    /// the margins between columns.
    fn check_columns(
        &mut self,
        lines: &[Vec<char>],
        first_line: usize,
        columns: &mut [(usize, usize)],
    ) -> Result<(), TableMarkupError> {
        let lines: Vec<Vec<char>> = lines.iter().map(|l| strip_combining(l)).collect();
        let lastcol = columns.len().saturating_sub(1);
        for i in 0..columns.len() {
            let Some(&(start, end)) = columns.get(i) else {
                continue;
            };
            let nextstart = columns.get(i + 1).map_or(usize::MAX, |c| c.0);
            for (offset, line) in lines.iter().enumerate() {
                if i == lastcol && !py_strip(&slice(line, end, line.len())).is_empty() {
                    let text = rstrip(line.get(start.min(line.len())..).unwrap_or_default());
                    let new_end = start + text.len();
                    let (main_start, main_end) = self.columns.last().copied().unwrap_or((0, 0));
                    if let Some(col) = columns.get_mut(i) {
                        *col = (start, main_end.max(new_end));
                    }
                    if new_end > main_end
                        && let Some(main) = self.columns.last_mut()
                    {
                        *main = (main_start, new_end);
                    }
                } else if !py_strip(&slice(line, end, nextstart)).is_empty() {
                    return Err(error(
                        format!(
                            "Text in column margin in table line {}.",
                            first_line + offset + 1
                        ),
                        first_line + offset,
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(lines: &[&str]) -> Vec<Vec<char>> {
        lines.iter().map(|l| l.chars().collect()).collect()
    }

    fn texts(cell: Option<&Cell>) -> Vec<String> {
        cell.unwrap().lines.iter().map(|l| l.text.clone()).collect()
    }

    #[test]
    fn grid() {
        let data = parse_grid(&block(&[
            "+-----+-----+",
            "| a   | b   |",
            "+=====+=====+",
            "| c         |",
            "+-----+-----+",
        ]))
        .unwrap();
        assert_eq!(data.colwidths, [5, 5]);
        assert_eq!(data.headrows.len(), 1);
        assert_eq!(texts(data.headrows[0][0].as_ref()), ["a"]);
        let c = data.bodyrows[0][0].as_ref().unwrap();
        assert_eq!((c.morerows, c.morecols, c.offset), (0, 1, 3));
        assert!(data.bodyrows[0][1].is_none());
    }

    #[test]
    fn grid_errors() {
        let err = parse_grid(&block(&["+---+", "| a |", "+---+", "| b  ", "+---+"]));
        assert!(err.is_err());
    }

    #[test]
    fn simple() {
        let data = parse_simple(&block(&[
            "=====  =====",
            "a      b",
            "=====  =====",
            "c      d e",
            "=====  =====",
        ]))
        .unwrap();
        assert_eq!(data.colwidths, [5, 5]);
        assert_eq!(texts(data.headrows[0][1].as_ref()), ["b"]);
        assert_eq!(texts(data.bodyrows[0][1].as_ref()), ["d e"]);
    }

    #[test]
    fn simple_errors() {
        let err = parse_simple(&block(&["===  ===", "a  x b", "===  ==="])).unwrap_err();
        assert_eq!(err.message, "Text in column margin in table line 2.");
    }
}
