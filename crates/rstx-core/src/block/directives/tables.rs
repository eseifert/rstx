// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Table directives (docutils' `directives/tables.py`): `table`, whose
//! content is a grid or simple table, `csv-table`, whose content is
//! comma-separated values, and `list-table`, whose content is a two-level
//! bullet list.

use crate::lines::LineText;

use super::{CLASS, Call, Conv, NAME, OptValue, Run, Spec};
use crate::block::explicit::After;
use crate::block::{Block, Machine, Parser};
use crate::csv::{Dialect, Field};
use crate::diagnostics::Level;
use crate::lines::Line;
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

const ALIGN: Conv = Conv::Choice(&["left", "center", "right"]);
const WIDTH: Conv = Conv::LengthOrPercentageOrUnitless;

pub(super) const TABLE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: &[
        CLASS,
        NAME,
        ("align", ALIGN),
        ("width", WIDTH),
        ("widths", Conv::ValueOrPositiveIntList(&["auto", "grid"])),
    ],
    content: true,
};

pub(super) const LIST_TABLE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: &[
        ("header-rows", Conv::NonnegativeInt),
        ("stub-columns", Conv::NonnegativeInt),
        ("width", WIDTH),
        ("widths", Conv::ValueOrPositiveIntList(&["auto"])),
        CLASS,
        NAME,
        ("align", ALIGN),
    ],
    content: true,
};

pub(super) const CSV_TABLE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: &[
        ("header-rows", Conv::NonnegativeInt),
        ("stub-columns", Conv::NonnegativeInt),
        ("header", Conv::Unchanged),
        ("width", WIDTH),
        ("widths", Conv::ValueOrPositiveIntList(&["auto"])),
        ("file", Conv::Path),
        ("url", Conv::Uri),
        ("encoding", Conv::Encoding),
        CLASS,
        NAME,
        ("align", ALIGN),
        ("delim", Conv::SingleCharOrWhitespace),
        ("keepspace", Conv::Flag),
        ("quote", Conv::SingleChar),
        ("escape", Conv::SingleChar),
    ],
    content: true,
};

/// A `csv-table` whose cells are being parsed.
pub(in crate::block) struct PendingCsvTable {
    call: Call,
    table: NodeId,
    title: Option<NodeId>,
    messages: Vec<NodeId>,
}

/// A `table` or `list-table` whose content is being parsed.
pub(in crate::block) struct PendingTable {
    call: Call,
    list: bool,
    /// The anonymous element the content is parsed into.
    element: NodeId,
    title: Option<NodeId>,
    messages: Vec<NodeId>,
}

/// docutils' `SystemMessagePropagation`: the message replaces the table.
type Propagate = Option<NodeId>;

/// Where the cells of a CSV table are in the source.
struct CsvSource {
    /// The start, the end and whether the text is the source's, of each
    /// line of the directive's content, if the data is its content.
    lines: Option<Vec<(usize, usize, bool)>>,
    /// Where the next cell of the `header` option is looked for, until one
    /// is not found.
    header: std::cell::Cell<Option<usize>>,
    /// The directive.
    directive: Span,
}

impl CsvSource {
    /// The source range of line `i` of `cell`, which is `text`: within the
    /// line of the content it is from (the whole line if the line's
    /// whitespace was normalised), or after the previous cell of the
    /// header. Unknown sources are empty ranges at the start of the
    /// directive.
    fn range(&self, source: &str, cell: &Field, i: usize, text: &str) -> (usize, usize) {
        let unknown = (self.directive.start, self.directive.start);
        let end = self.directive.end;
        let Some(((first, from), (last, to))) = cell.source else {
            let Some(from) = self.header.get() else {
                return unknown;
            };
            let found = source
                .get(from..end.max(from))
                .and_then(|rest| rest.find(text))
                .map(|k| (from + k, from + k + text.len()));
            self.header.set(found.map(|(_, end)| end));
            return found.unwrap_or(unknown);
        };
        let n = first + i;
        let Some(&(line_start, line_end, exact)) =
            self.lines.as_ref().and_then(|l| l.get(n.min(last)))
        else {
            return unknown;
        };
        if !exact || n > last {
            return (line_start, line_end);
        }
        let from = if n == first { from } else { 0 };
        let to = if n == last { to } else { line_end - line_start };
        (
            (line_start + from).min(line_end),
            (line_start + to).min(line_end),
        )
    }
}

impl<'s> Parser<'s, '_> {
    /// `RSTTable.run` and `ListTable.run` up to the nested parse.
    pub(super) fn table_directive(&mut self, m: &Machine<'s>, call: &Call, list: bool) -> Run {
        if call.content.is_empty() {
            let (level, msg) = if list {
                (
                    Level::Error,
                    format!(
                        "The \"{}\" directive is empty; content required.",
                        call.name
                    ),
                )
            } else {
                (
                    Level::Warning,
                    format!(
                        "Content block expected for the \"{}\" directive; none found.",
                        call.name
                    ),
                )
            };
            return Run::Done(self.table_error(m, call, level, &msg).into_iter().collect());
        }
        let (title, messages) = self.make_title(m, call);
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Run::Done(Vec::new());
        };
        let pending = PendingTable {
            call: call.clone(),
            list,
            element,
            title,
            messages,
        };
        Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Table(Box::new(pending)),
        }
    }

    /// The `csv-table` directive: a table of the rows of its content. The
    /// cells are parsed before [`Parser::finish_csv_table`] finishes it.
    pub(super) fn csv_table(&mut self, m: &Machine<'s>, call: &Call) -> Run {
        match self.build_csv_table(m, call) {
            Ok(run) => run,
            Err(message) => Run::Done(message.into_iter().collect()),
        }
    }

    fn build_csv_table(&mut self, m: &Machine<'s>, call: &Call) -> Result<Run, Propagate> {
        let file = call.option("file");
        let url = call.option("url");
        if !self.opts.file_insertion_enabled && (file.is_some() || url.is_some()) {
            let msg = format!(
                "File and URL access deactivated; ignoring \"{}\" directive.",
                call.name
            );
            return Err(self.table_error(m, call, Level::Warning, &msg));
        }
        let (title, messages) = self.make_title(m, call);
        let data = self.csv_data(m, call)?;
        let dialect = csv_dialect(call);
        let parsed = dialect.validate().and_then(|()| {
            let mut head = match call.option("header") {
                Some(OptValue::Str(header)) => crate::csv::read(header.split('\n'), &dialect)?,
                _ => Vec::new(),
            };
            // The header's fields are not in the lines the data is from.
            for field in head.iter_mut().flatten() {
                field.source = None;
            }
            let rows = crate::csv::read(data.iter().map(String::as_str), &dialect)?;
            Ok((head, rows))
        });
        let (mut head, mut body) = parsed.map_err(|detail| {
            let msg = format!(
                "Error with CSV data in \"{}\" directive:\n{detail}",
                call.name
            );
            self.table_error(m, call, Level::Error, &msg)
        })?;
        let max_cols = head.iter().chain(&body).map(Vec::len).max().unwrap_or(0);
        let int_option = |name: &str| match call.option(name) {
            Some(OptValue::Int(n)) => usize::try_from(*n).unwrap_or(0),
            _ => 0,
        };
        let (header_rows, stub_columns) = (int_option("header-rows"), int_option("stub-columns"));
        let lens: Vec<usize> = body.iter().map(Vec::len).collect();
        self.check_table_dimensions(m, call, &lens, header_rows, stub_columns)?;
        let mut rest = body.split_off(header_rows.min(body.len()));
        head.append(&mut body);
        let widths = self.column_widths(m, call, max_cols)?;
        for row in head.iter_mut().chain(&mut rest) {
            row.resize_with(max_cols.max(row.len()), Field::default);
        }
        let table = self.doc.new_node(NodeKind::Table, call.span).ok_or(None)?;
        self.doc
            .set_line(table, self.source_line(m, Some(call.content_offset)));
        let mut cells = Vec::new();
        self.build_csv_rows(table, &widths, stub_columns, [head, rest], call, &mut cells)?;
        let pending = PendingCsvTable {
            call: call.clone(),
            table,
            title,
            messages,
        };
        Ok(Run::Cells {
            cells,
            after: After::CsvTable(Box::new(pending)),
        })
    }

    /// Where the cells of `call`'s table are in the source.
    fn csv_source(&self, call: &Call) -> CsvSource {
        let lines = (call.option("file").is_none() && call.option("url").is_none()).then(|| {
            self.lines(call.content)
                .iter()
                .map(|l| (l.start, l.end, matches!(l.text, LineText::Source(_))))
                .collect()
        });
        // The header cells are looked for after the option's name.
        let source = self.doc.source();
        let header = call.option("header").and_then(|_| {
            let options = source.get(call.span.start..call.span.end)?;
            options.find(":header:").map(|i| call.span.start + i)
        });
        CsvSource {
            lines,
            header: std::cell::Cell::new(header),
            directive: call.span,
        }
    }

    /// `CSVTable.get_csv_data`: the lines of CSV data.
    fn csv_data(&mut self, m: &Machine<'s>, call: &Call) -> Result<Vec<String>, Propagate> {
        let file = call.option("file");
        let url = call.option("url");
        let (level, msg) = if !call.content.is_empty() {
            if file.is_none() && url.is_none() {
                let lines = self.lines(call.content);
                return Ok(lines.iter().map(|l| l.text.to_string()).collect());
            }
            (
                Level::Error,
                format!(
                    "\"{}\" directive may not both specify an external file and have content.",
                    call.name
                ),
            )
        } else if file.is_some() && url.is_some() {
            (
                Level::Error,
                format!(
                    "The \"file\" and \"url\" options may not be simultaneously specified \
                     for the \"{}\" directive.",
                    call.name
                ),
            )
        } else if let Some(OptValue::Str(file)) = file {
            let (path, text) = self.read_file(m, call, file);
            match text {
                Ok(text) => {
                    let lines = crate::py::splitlines(&text);
                    return Ok(lines.into_iter().map(String::from).collect());
                }
                // docutils does not catch decoding errors here and fails.
                Err(error) => {
                    let level = match error {
                        super::files::ReadError::TooLarge => Level::Error,
                        _ => Level::Severe,
                    };
                    (level, error.message(&call.name, &path, false))
                }
            }
        } else if let Some(OptValue::Str(url)) = url {
            (
                Level::Severe,
                format!(
                    "Problems with \"{}\" directive URL \"{url}\":\nnetwork access is \
                     disabled.",
                    call.name
                ),
            )
        } else {
            (
                Level::Warning,
                format!(
                    "The \"{}\" directive requires content; none supplied.",
                    call.name
                ),
            )
        };
        Err(self.table_error(m, call, level, &msg))
    }

    /// `RSTState.build_table` for CSV data: the columns, and the rows of
    /// the head and the body. Cells with text are added to `cells` for a
    /// nested parse.
    fn build_csv_rows(
        &mut self,
        table: NodeId,
        widths: &[i64],
        stub_columns: usize,
        [head, body]: [Vec<Vec<Field>>; 2],
        call: &Call,
        cells: &mut Vec<(NodeId, Block, isize)>,
    ) -> Result<(), Propagate> {
        let span = call.span;
        let source = self.csv_source(call);
        match call.option("widths") {
            Some(OptValue::Str(w)) if w == "auto" => self.push_class(table, "colwidths-auto"),
            Some(_) => self.push_class(table, "colwidths-given"),
            None => {}
        }
        let tgroup = self.doc.append(table, NodeKind::Tgroup, span).ok_or(None)?;
        let cols = i64::try_from(widths.len()).unwrap_or(i64::MAX);
        self.doc.set_attr(tgroup, "cols", AttrValue::Int(cols));
        for (i, &width) in widths.iter().enumerate() {
            let colspec = self
                .doc
                .append(tgroup, NodeKind::Colspec, span)
                .ok_or(None)?;
            self.doc
                .set_attr(colspec, "colwidth", AttrValue::Int(width));
            if i < stub_columns {
                self.doc.set_attr(colspec, "stub", AttrValue::Bool(true));
            }
        }
        for (kind, rows) in [(NodeKind::Thead, head), (NodeKind::Tbody, body)] {
            if kind == NodeKind::Thead && rows.is_empty() {
                continue;
            }
            let part = self.doc.append(tgroup, kind, span).ok_or(None)?;
            for row in rows {
                let row_node = self.doc.append(part, NodeKind::Row, span).ok_or(None)?;
                for cell in row {
                    let entry = self
                        .doc
                        .append(row_node, NodeKind::Entry, span)
                        .ok_or(None)?;
                    let lines: Vec<Line<'s>> = crate::py::splitlines(&cell.text)
                        .into_iter()
                        .enumerate()
                        .map(|(i, text)| {
                            let (start, end) = source.range(self.doc.source(), &cell, i, text);
                            Line {
                                text: text.to_owned().into(),
                                start,
                                end,
                                // The cell's lines are numbered from its start.
                                offset: i,
                            }
                        })
                        .collect();
                    if lines.iter().all(|l| l.text.is_empty()) {
                        continue;
                    }
                    let block = self.add_cell_buffer(lines);
                    cells.push((entry, block, call.content_offset - 1));
                }
            }
        }
        Ok(())
    }

    /// The rest of `CSVTable.run` after the cells were parsed.
    pub(in crate::block) fn finish_csv_table(
        &mut self,
        m: &Machine<'s>,
        st: PendingCsvTable,
    ) -> Vec<NodeId> {
        let (table, call) = (st.table, &st.call);
        self.add_table_classes(table, call);
        if let Some(OptValue::Str(align)) = call.option("align") {
            self.doc
                .set_attr(table, "align", AttrValue::Str(align.clone()));
        }
        self.set_table_width(table, call);
        self.add_name(m, table, call);
        if let Some(title) = st.title {
            let rest = self.doc.take_children(table);
            self.doc.append_child(table, title);
            for child in rest {
                self.doc.append_child(table, child);
            }
        }
        self.doc
            .set_line(table, self.source_line(m, Some(call.lineno)));
        let mut nodes = vec![table];
        nodes.extend(st.messages);
        nodes
    }

    /// `Table.make_title`: the title from the argument, and messages.
    fn make_title(&mut self, m: &Machine<'s>, call: &Call) -> (Option<NodeId>, Vec<NodeId>) {
        let line = self.source_line(m, Some(call.lineno));
        let Some(text) = call.arguments.first() else {
            return (None, Vec::new());
        };
        let Some(node) = self.doc.new_node(NodeKind::Title, call.span) else {
            return (None, Vec::new());
        };
        let messages = self.inline_text(m, node, text, call.span, line);
        self.doc.set_line(node, line);
        (Some(node), messages)
    }

    /// The rest of `RSTTable.run` or `ListTable.run` after the content was
    /// parsed.
    pub(in crate::block) fn finish_table(
        &mut self,
        m: &Machine<'s>,
        st: PendingTable,
    ) -> Vec<NodeId> {
        let result = if st.list {
            self.finish_list_table(m, &st)
        } else {
            self.finish_rst_table(m, &st)
        };
        let table = match result {
            Ok(table) => table,
            Err(message) => return message.into_iter().collect(),
        };
        let call = &st.call;
        if st.list {
            if let Some(OptValue::Str(align)) = call.option("align") {
                self.doc
                    .set_attr(table, "align", AttrValue::Str(align.clone()));
            }
            self.add_table_classes(table, call);
            self.set_table_width(table, call);
        }
        self.add_name(m, table, call);
        if let Some(title) = st.title {
            let rest = self.doc.take_children(table);
            self.doc.append_child(table, title);
            for child in rest {
                self.doc.append_child(table, child);
            }
        }
        let mut nodes = vec![table];
        nodes.extend(st.messages);
        nodes
    }

    /// `RSTTable.run`: the one table of the content, adjusted.
    fn finish_rst_table(
        &mut self,
        m: &Machine<'s>,
        st: &PendingTable,
    ) -> Result<NodeId, Propagate> {
        let call = &st.call;
        let children: Vec<NodeId> = self.doc.children(st.element).collect();
        let table = match children.as_slice() {
            [table] if self.kind(*table) == Some(NodeKind::Table) => *table,
            _ => {
                let msg = format!(
                    "Error parsing content block for the \"{}\" directive: exactly one table \
                     expected.",
                    call.name
                );
                return Err(self.table_error(m, call, Level::Error, &msg));
            }
        };
        self.doc.take_children(st.element);
        self.add_table_classes(table, call);
        self.set_table_width(table, call);
        self.doc
            .set_line(table, self.source_line(m, Some(call.lineno)));
        if let Some(OptValue::Str(align)) = call.option("align") {
            self.doc
                .set_attr(table, "align", AttrValue::Str(align.clone()));
        }
        if let Some(OptValue::IntList(_)) = call.option("widths") {
            let tgroup = self.doc.children(table).next();
            let cols = tgroup
                .and_then(|t| self.doc.get(t))
                .and_then(|n| match n.attr("cols") {
                    Some(AttrValue::Int(n)) => usize::try_from(*n).ok(),
                    _ => None,
                })
                .unwrap_or(0);
            let widths = self.column_widths(m, call, cols)?;
            let colspecs: Vec<NodeId> = tgroup
                .map(|t| self.doc.children(t).collect::<Vec<_>>())
                .unwrap_or_default()
                .into_iter()
                .filter(|&c| self.kind(c) == Some(NodeKind::Colspec))
                .collect();
            for (colspec, width) in colspecs.into_iter().zip(widths) {
                self.doc
                    .set_attr(colspec, "colwidth", AttrValue::Int(width));
            }
        }
        match call.option("widths") {
            Some(OptValue::Str(w)) if w == "auto" => self.push_class(table, "colwidths-auto"),
            Some(_) => self.push_class(table, "colwidths-given"),
            None => {}
        }
        Ok(table)
    }

    /// `ListTable.run`: a table built from the two-level bullet list.
    fn finish_list_table(
        &mut self,
        m: &Machine<'s>,
        st: &PendingTable,
    ) -> Result<NodeId, Propagate> {
        let call = &st.call;
        let rows = self.check_list_content(m, call, st.element)?;
        let num_cols = rows.first().map_or(0, Vec::len);
        let widths = self.column_widths(m, call, num_cols)?;
        let int_option = |name: &str| match call.option(name) {
            Some(OptValue::Int(n)) => usize::try_from(*n).unwrap_or(0),
            _ => 0,
        };
        let (header_rows, stub_columns) = (int_option("header-rows"), int_option("stub-columns"));
        let lens: Vec<usize> = rows.iter().map(Vec::len).collect();
        self.check_table_dimensions(m, call, &lens, header_rows, stub_columns)?;
        // `build_table_from_list`
        let table = self.doc.new_node(NodeKind::Table, call.span).ok_or(None)?;
        self.doc
            .set_line(table, self.source_line(m, Some(call.lineno)));
        match call.option("widths") {
            Some(OptValue::Str(w)) if w == "auto" => self.push_class(table, "colwidths-auto"),
            Some(_) => self.push_class(table, "colwidths-given"),
            None => {}
        }
        let tgroup = self
            .doc
            .append(table, NodeKind::Tgroup, call.span)
            .ok_or(None)?;
        let cols = i64::try_from(widths.len()).unwrap_or(i64::MAX);
        self.doc.set_attr(tgroup, "cols", AttrValue::Int(cols));
        for (i, width) in widths.iter().enumerate() {
            let colspec = self
                .doc
                .append(tgroup, NodeKind::Colspec, call.span)
                .ok_or(None)?;
            self.doc
                .set_attr(colspec, "colwidth", AttrValue::Int(*width));
            if i < stub_columns {
                self.doc.set_attr(colspec, "stub", AttrValue::Bool(true));
            }
        }
        let mut row_nodes = Vec::new();
        for row in rows {
            let row_node = self.doc.new_node(NodeKind::Row, call.span).ok_or(None)?;
            for cell in row {
                let entry = self
                    .doc
                    .append(row_node, NodeKind::Entry, call.span)
                    .ok_or(None)?;
                for child in self.doc.take_children(cell) {
                    self.doc.append_child(entry, child);
                }
            }
            row_nodes.push(row_node);
        }
        let body = row_nodes.split_off(header_rows.min(row_nodes.len()));
        if header_rows > 0 {
            let thead = self
                .doc
                .append(tgroup, NodeKind::Thead, call.span)
                .ok_or(None)?;
            for row in row_nodes {
                self.doc.append_child(thead, row);
            }
        }
        let tbody = self
            .doc
            .append(tgroup, NodeKind::Tbody, call.span)
            .ok_or(None)?;
        for row in body {
            self.doc.append_child(tbody, row);
        }
        Ok(table)
    }

    /// `ListTable.check_list_content`: the list items of the rows.
    fn check_list_content(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        element: NodeId,
    ) -> Result<Vec<Vec<NodeId>>, Propagate> {
        let children: Vec<NodeId> = self.doc.children(element).collect();
        let list = match children.as_slice() {
            [list] if self.kind(*list) == Some(NodeKind::BulletList) => *list,
            _ => {
                let msg = format!(
                    "Error parsing content block for the \"{}\" directive: exactly one bullet \
                     list expected.",
                    call.name
                );
                return Err(self.table_error(m, call, Level::Error, &msg));
            }
        };
        let mut rows = Vec::new();
        let mut num_cols = 0;
        let items: Vec<NodeId> = self.doc.children(list).collect();
        for (index, item) in items.into_iter().enumerate() {
            let inner: Vec<NodeId> = self.doc.children(item).collect();
            let row_list = match inner.as_slice() {
                [row] if self.kind(*row) == Some(NodeKind::BulletList) => *row,
                _ => {
                    let msg = format!(
                        "Error parsing content block for the \"{}\" directive: two-level \
                         bullet list expected, but row {} does not contain a second-level \
                         bullet list.",
                        call.name,
                        index + 1
                    );
                    return Err(self.table_error(m, call, Level::Error, &msg));
                }
            };
            let cells: Vec<NodeId> = self.doc.children(row_list).collect();
            if index == 0 {
                num_cols = cells.len();
            } else if cells.len() != num_cols {
                let msg = format!(
                    "Error parsing content block for the \"{}\" directive: uniform two-level \
                     bullet list expected, but row {} does not contain the same number of \
                     items as row 1 ({} vs {num_cols}).",
                    call.name,
                    index + 1,
                    cells.len()
                );
                return Err(self.table_error(m, call, Level::Error, &msg));
            }
            rows.push(cells);
        }
        Ok(rows)
    }

    /// `Table.get_column_widths`.
    fn column_widths(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        cols: usize,
    ) -> Result<Vec<i64>, Propagate> {
        if let Some(OptValue::IntList(widths)) = call.option("widths") {
            if widths.len() != cols {
                let msg = format!(
                    "\"{}\" widths do not match the number of columns in table ({cols}).",
                    call.name
                );
                return Err(self.table_error(m, call, Level::Error, &msg));
            }
            return Ok(widths.clone());
        }
        if cols == 0 {
            let msg = "No table data detected in CSV file.";
            return Err(self.table_error(m, call, Level::Error, msg));
        }
        let width = i64::try_from(100 / cols).unwrap_or(0);
        Ok(vec![width; cols])
    }

    /// `Table.check_table_dimensions`.
    fn check_table_dimensions(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        rows: &[usize],
        header_rows: usize,
        stub_columns: usize,
    ) -> Result<(), Propagate> {
        let name = &call.name;
        let msg = if rows.len() < header_rows {
            Some(format!(
                "{header_rows} header row(s) specified but only {} row(s) of data supplied \
                 (\"{name}\" directive).",
                rows.len()
            ))
        } else if rows.len() == header_rows && header_rows > 0 {
            Some(format!(
                "Insufficient data supplied ({} row(s)); no data remaining for table body, \
                 required by \"{name}\" directive.",
                rows.len()
            ))
        } else {
            rows.iter().find_map(|&len| {
                if len < stub_columns {
                    Some(format!(
                        "{stub_columns} stub column(s) specified but only {len} columns(s) of \
                         data supplied (\"{name}\" directive)."
                    ))
                } else if len == stub_columns && stub_columns > 0 {
                    Some(format!(
                        "Insufficient data supplied ({len} columns(s)); no data remaining for \
                         table body, required by \"{name}\" directive."
                    ))
                } else {
                    None
                }
            })
        };
        match msg {
            Some(msg) => Err(self.table_error(m, call, Level::Error, &msg)),
            None => Ok(()),
        }
    }

    /// An error about the directive, with its source.
    fn table_error(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        level: Level,
        msg: &str,
    ) -> Option<NodeId> {
        let id = self.report(m, level, msg, Some(call.lineno))?;
        if let Some(literal) =
            self.text_element(NodeKind::LiteralBlock, &call.block_text, call.span)
        {
            self.doc.append_child(id, literal);
        }
        Some(id)
    }

    /// `node['classes'] += self.options.get('class', [])`.
    fn add_table_classes(&mut self, table: NodeId, call: &Call) {
        if let Some(OptValue::List(classes)) = call.option("class") {
            self.doc
                .list_attr_mut(table, "classes")
                .extend(classes.iter().cloned());
        }
    }

    /// `Table.set_table_width`.
    fn set_table_width(&mut self, table: NodeId, call: &Call) {
        if let Some(OptValue::Str(width)) = call.option("width") {
            self.doc
                .set_attr(table, "width", AttrValue::Str(width.clone()));
        }
    }

    fn push_class(&mut self, node: NodeId, class: &str) {
        self.doc
            .list_attr_mut(node, "classes")
            .push(class.to_owned());
    }

    fn kind(&self, id: NodeId) -> Option<NodeKind> {
        self.doc.get(id).map(crate::tree::Node::kind)
    }
}

/// docutils' `CSVTable.DocutilsDialect` with the directive's options.
fn csv_dialect(call: &Call) -> Dialect {
    let char_option = |name: &str| match call.option(name) {
        Some(OptValue::Str(s)) => s.chars().next(),
        _ => None,
    };
    let escapechar = char_option("escape");
    Dialect {
        delimiter: char_option("delim").unwrap_or(','),
        quotechar: char_option("quote").unwrap_or('"'),
        escapechar,
        doublequote: escapechar.is_none(),
        skipinitialspace: call.option("keepspace").is_none(),
        strict: true,
    }
}
