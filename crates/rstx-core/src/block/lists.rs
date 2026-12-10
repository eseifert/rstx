// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lists and list-like constructs of docutils' `Body` state and their
//! specialised states (`BulletList`, `EnumeratedList`, `FieldList`,
//! `OptionList`, `LineBlock`), plus doctest blocks.

use super::patterns::{self, EnumFormat};
use super::{ChildResult, Machine, Outcome, Parser, Resume, State, Trans, join_lines, lines_span};
use crate::diagnostics::Level;
use crate::lines::{Line, char_offset, get_text_block};
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

/// Enumeration sequences, in docutils' order of preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sequence {
    Arabic,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
    /// `#`: auto-enumeration.
    Auto,
}

const SEQUENCES: [Sequence; 5] = [
    Sequence::Arabic,
    Sequence::LowerAlpha,
    Sequence::UpperAlpha,
    Sequence::LowerRoman,
    Sequence::UpperRoman,
];

impl Sequence {
    /// The `enumtype` attribute value (auto-enumeration is arabic).
    fn name(self) -> &'static str {
        match self {
            Sequence::Arabic | Sequence::Auto => "arabic",
            Sequence::LowerAlpha => "loweralpha",
            Sequence::UpperAlpha => "upperalpha",
            Sequence::LowerRoman => "lowerroman",
            Sequence::UpperRoman => "upperroman",
        }
    }

    /// docutils' `enum.sequenceregexps`.
    fn matches(self, text: &str) -> bool {
        let one = |f: fn(&u8) -> bool| text.len() == 1 && text.as_bytes().iter().all(f);
        let all = |set: &[u8]| !text.is_empty() && text.bytes().all(|b| set.contains(&b));
        match self {
            Sequence::Arabic => !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()),
            Sequence::LowerAlpha => one(u8::is_ascii_lowercase),
            Sequence::UpperAlpha => one(u8::is_ascii_uppercase),
            Sequence::LowerRoman => all(b"ivxlcdm"),
            Sequence::UpperRoman => all(b"IVXLCDM"),
            Sequence::Auto => text == "#",
        }
    }

    fn from_name(name: &str) -> Option<Sequence> {
        SEQUENCES.into_iter().find(|s| s.name() == name)
    }
}

/// The `EnumeratedList` state's settings (docutils' `extra_settings`).
#[derive(Debug, Clone)]
pub(super) struct EnumState {
    format: EnumFormat,
    auto: bool,
    /// The last ordinal, as a decimal number without leading zeros.
    lastordinal: Option<String>,
}

impl<'s> Parser<'s, '_> {
    /// Runs `child` (if any) and then `resume`; without a child, `resume`
    /// runs right away (docutils skips the nested parse of an empty block).
    fn then_resume(
        &mut self,
        m: &mut Machine<'s>,
        child: Option<Box<Machine<'s>>>,
        resume: Resume<'s>,
    ) -> Outcome<'s> {
        if let Some(child) = child {
            return Outcome::Push(child, resume);
        }
        let result = ChildResult {
            abs_line_offset: m.abs_line_offset(),
            blank_finish: true,
        };
        self.resume(m, resume, result)
    }

    /// Starts the nested parse of the rest of a list after its first item.
    pub(super) fn list_rest(
        m: &Machine<'s>,
        list: NodeId,
        state: State,
        blank_finish: bool,
        name: &'static str,
        enum_state: Option<EnumState>,
    ) -> Outcome<'s> {
        let mut child = m.nested_list(list, state, blank_finish);
        child.enum_state = enum_state;
        Outcome::Push(child, Resume::ListRest { name })
    }

    /// `Body.list_item`: a detached list item and the machine for its body.
    fn list_item(
        &mut self,
        m: &mut Machine<'s>,
        indent: usize,
    ) -> Option<(NodeId, Option<Box<Machine<'s>>>, bool)> {
        let srcline = self.machine_line(m);
        let line = self.line(m)?;
        let has_text = line.text.len() > char_offset(&line.text, indent);
        let (block, _, offset, blank_finish) = if has_text {
            self.get_indented(m, false, Some(indent), None)
        } else {
            self.get_indented(m, false, None, Some(indent))
        };
        let span = Span::new(line.start, lines_span(self.lines(block)).end.max(line.end));
        let item = self.doc.new_node(NodeKind::ListItem, span)?;
        self.doc.set_line(item, srcline);
        let child = (!block.is_empty()).then(|| Machine::nested(block, offset, item, State::Body));
        Some((item, child, blank_finish))
    }

    /// `Body.bullet`: the first item of a bullet list.
    pub(super) fn body_bullet(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let Some(end) = patterns::bullet(&line.text) else {
            return Outcome::Next(m.state);
        };
        let Some(list) = self
            .doc
            .new_node(NodeKind::BulletList, Span::new(line.start, line.end))
        else {
            return Outcome::Eof;
        };
        let srcline = self.machine_line(m);
        self.doc.set_line(list, srcline);
        self.doc.append_child(m.node, list);
        let bullet = line
            .text
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        self.doc.set_attr(list, "bullet", AttrValue::Str(bullet));
        let Some((item, child, blank_finish)) = self.list_item(m, end) else {
            return Outcome::Eof;
        };
        self.doc.append_child(list, item);
        let resume = Resume::ListFirst {
            list,
            state: State::BulletList,
            blank_finish,
            name: "Bullet list",
        };
        self.then_resume(m, child, resume)
    }

    /// `BulletList.bullet`: a further item, if it uses the same bullet.
    pub(super) fn bullet_list_item(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let bullet = line.text.chars().next().map(String::from);
        if bullet.as_deref() != self.doc.str_attr(m.node, "bullet") {
            return m.invalid_input_body(); // a different bullet: a new list
        }
        let Some(end) = patterns::bullet(&line.text) else {
            return m.invalid_input_body();
        };
        self.next_item(m, end, State::BulletList)
    }

    /// Appends a further list item to `m`'s list and parses its body.
    fn next_item(&mut self, m: &mut Machine<'s>, indent: usize, next: State) -> Outcome<'s> {
        let Some((item, child, blank_finish)) = self.list_item(m, indent) else {
            return Outcome::Eof;
        };
        self.doc.append_child(m.node, item);
        self.then_resume(m, child, Resume::ListItem { blank_finish, next })
    }

    /// `Body.enumerator`: the first item of an enumerated list.
    pub(super) fn body_enumerator(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let Some(em) = patterns::enumerator(&line.text) else {
            return Outcome::Next(m.state);
        };
        let (sequence, ordinal) = parse_enumerator(em.text, None);
        if !self.is_enumerated_list_item(m, ordinal.as_deref(), sequence, em.format) {
            return Outcome::TransitionCorrection(Trans::Text);
        }
        let Some(list) = self
            .doc
            .new_node(NodeKind::EnumeratedList, Span::new(line.start, line.end))
        else {
            return Outcome::Eof;
        };
        let srcline = self.machine_line(m);
        self.doc.set_line(list, srcline);
        self.doc.append_child(m.node, list);
        self.doc
            .set_attr(list, "enumtype", AttrValue::Str(sequence.name().into()));
        self.doc
            .set_attr(list, "prefix", AttrValue::Str(em.format.prefix().into()));
        self.doc
            .set_attr(list, "suffix", AttrValue::Str(em.format.suffix().into()));
        let ordinal = ordinal.unwrap_or_default();
        if ordinal != "1" {
            let value = ordinal
                .parse::<i64>()
                .map_or_else(|_| AttrValue::Str(ordinal.clone()), AttrValue::Int);
            self.doc.set_attr(list, "start", value);
            let msg = format!(
                "Enumerated list start value not ordinal-1: \"{}\" (ordinal {ordinal})",
                em.text
            );
            let line = srcline.or_else(|| self.source_line(m, None));
            if let Some(id) = self
                .doc
                .system_message(Level::Info, &msg, line, self.line_span(line))
            {
                self.doc.append_child(m.node, id);
            }
        }
        let Some((item, child, blank_finish)) = self.list_item(m, em.end) else {
            return Outcome::Eof;
        };
        self.doc.append_child(list, item);
        let enum_state = EnumState {
            format: em.format,
            auto: sequence == Sequence::Auto,
            lastordinal: Some(ordinal),
        };
        let resume = Resume::EnumListFirst {
            list,
            blank_finish,
            enum_state,
        };
        self.then_resume(m, child, resume)
    }

    /// `EnumeratedList.enumerator`: a further item, if it continues the list.
    pub(super) fn enum_list_item(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let (Some(em), Some(mut st)) = (patterns::enumerator(&line.text), m.enum_state.take())
        else {
            return m.invalid_input_body();
        };
        let enumtype = self
            .doc
            .str_attr(m.node, "enumtype")
            .and_then(Sequence::from_name);
        let (sequence, ordinal) = parse_enumerator(em.text, enumtype);
        let next_ordinal = st.lastordinal.as_deref().map(increment);
        let continues = em.format == st.format
            && (sequence == Sequence::Auto
                || (Some(sequence) == enumtype
                    && !st.auto
                    && ordinal.is_some()
                    && ordinal == next_ordinal))
            && self.is_enumerated_list_item(m, ordinal.as_deref(), sequence, em.format);
        if !continues {
            m.enum_state = Some(st);
            return m.invalid_input_body(); // a different enumeration: a new list
        }
        if sequence == Sequence::Auto {
            st.auto = true;
        }
        st.lastordinal = ordinal;
        m.enum_state = Some(st);
        self.next_item(m, em.end, State::EnumeratedList)
    }

    /// `Body.is_enumerated_list_item`: the ordinal is valid and the next line
    /// is blank, indented, or starts with the next (or an auto) enumerator.
    fn is_enumerated_list_item(
        &self,
        m: &Machine<'s>,
        ordinal: Option<&str>,
        sequence: Sequence,
        format: EnumFormat,
    ) -> bool {
        let Some(ordinal) = ordinal else {
            return false;
        };
        let next = usize::try_from(m.line_offset + 1)
            .ok()
            .and_then(|i| self.lines(m.input).get(i));
        let Some(next) = next else {
            return true; // end of input
        };
        if next
            .text
            .chars()
            .next()
            .is_none_or(crate::lines::py_isspace)
        {
            return true; // blank or indented
        }
        make_enumerator(&increment(ordinal), sequence, format)
            .is_some_and(|(e, auto)| next.text.starts_with(&e) || next.text.starts_with(&auto))
    }

    /// `Body.field_marker`: the first field of a field list.
    pub(super) fn body_field_marker(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        let Some(list) = self
            .doc
            .new_node(NodeKind::FieldList, Span::new(line.start, line.end))
        else {
            return Outcome::Eof;
        };
        self.doc.append_child(m.node, list);
        let Some((field, child, blank_finish)) = self.field(m, line) else {
            return Outcome::Eof;
        };
        self.doc.append_child(list, field);
        let resume = Resume::ListFirst {
            list,
            state: State::FieldList,
            blank_finish,
            name: "Field list",
        };
        self.then_resume(m, child, resume)
    }

    /// `FieldList.field_marker`: a further field.
    pub(super) fn field_list_item(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let Some((field, child, blank_finish)) = self.field(m, line) else {
            return Outcome::Eof;
        };
        self.doc.append_child(m.node, field);
        self.then_resume(
            m,
            child,
            Resume::ListItem {
                blank_finish,
                next: m.state,
            },
        )
    }

    /// `Body.field`: a detached field and the machine for its body.
    fn field(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
    ) -> Option<(NodeId, Option<Box<Machine<'s>>>, bool)> {
        let fm = patterns::field_marker(&line.text)?;
        let name = fm.name.to_owned();
        let srcline = self.machine_line(m);
        let lineno = m.abs_line_number();
        let (block, _, offset, blank_finish) = self.get_indented(m, false, None, Some(fm.end));
        let span = Span::new(line.start, lines_span(self.lines(block)).end.max(line.end));
        let field = self.doc.new_node(NodeKind::Field, span)?;
        self.doc.set_line(field, srcline);
        let name_node =
            self.doc
                .append(field, NodeKind::FieldName, Span::new(line.start, line.end))?;
        let inline_line = self.source_line(m, Some(lineno));
        let messages = self.inline_text(
            m,
            name_node,
            &name,
            Span::new(line.start, line.end),
            inline_line,
        );
        let body = self
            .doc
            .append(field, NodeKind::FieldBody, lines_span(self.lines(block)))?;
        let raw = join_lines(self.lines(block));
        self.doc.set_rawsource(body, raw);
        for msg in messages {
            self.doc.append_child(body, msg);
        }
        let child = (!block.is_empty()).then(|| Machine::nested(block, offset, body, State::Body));
        Some((field, child, blank_finish))
    }

    /// `Body.option_marker`: the first item of an option list.
    pub(super) fn body_option_marker(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        let Some(end) = patterns::option_marker(&line.text) else {
            return Outcome::Next(m.state);
        };
        let srcline = self.machine_line(m);
        match self.option_list_item(m, line, end) {
            Err(error) => {
                // docutils: "This shouldn't happen; pattern won't match."
                let msg = format!("Invalid option list marker: {error}");
                if let Some(id) = self.report(m, Level::Error, &msg, None) {
                    self.doc.append_child(m.node, id);
                }
                let (block, _, offset, blank_finish) = self.get_indented(m, false, None, Some(end));
                let done = super::body::QuoteDone::Warn {
                    blank_finish,
                    name: "Option list",
                };
                self.block_quote_next(m, Some(block), offset, done, Vec::new())
            }
            Ok(None) => Outcome::TransitionCorrection(Trans::Text),
            Ok(Some((item, child, blank_finish))) => {
                let Some(list) = self
                    .doc
                    .new_node(NodeKind::OptionList, Span::new(line.start, line.end))
                else {
                    return Outcome::Eof;
                };
                self.doc.set_line(list, srcline);
                self.doc.append_child(m.node, list);
                self.doc.append_child(list, item);
                let resume = Resume::ListFirst {
                    list,
                    state: State::OptionList,
                    blank_finish,
                    name: "Option list",
                };
                self.then_resume(m, child, resume)
            }
        }
    }

    /// `OptionList.option_marker`: a further option list item.
    pub(super) fn option_list_next(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let Some(end) = patterns::option_marker(&line.text) else {
            return m.invalid_input_body();
        };
        match self.option_list_item(m, line, end) {
            Err(_) => m.invalid_input_body(),
            Ok(None) => Outcome::TransitionCorrection(Trans::Text),
            Ok(Some((item, child, blank_finish))) => {
                self.doc.append_child(m.node, item);
                self.then_resume(
                    m,
                    child,
                    Resume::ListItem {
                        blank_finish,
                        next: m.state,
                    },
                )
            }
        }
    }

    /// `Body.option_list_item`: `Ok(None)` if the description is missing (not
    /// an option list item; the line is restored), `Err` for an invalid marker.
    #[allow(clippy::type_complexity)]
    fn option_list_item(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        end: usize,
    ) -> Result<Option<(NodeId, Option<Box<Machine<'s>>>, bool)>, String> {
        let offset = m.abs_line_offset();
        let marker = line
            .text
            .get(..char_offset(&line.text, end))
            .unwrap_or_default();
        let options = parse_option_marker(marker)?;
        let (block, _, line_offset, blank_finish) = self.get_indented(m, false, None, Some(end));
        if block.is_empty() {
            self.goto_line(m, offset);
            return Ok(None);
        }
        let span = Span::new(line.start, line.end);
        let build = |p: &mut Self| -> Option<(NodeId, NodeId)> {
            let item = p.doc.new_node(NodeKind::OptionListItem, span)?;
            let group = p.doc.append(item, NodeKind::OptionGroup, span)?;
            for (string, argument) in options {
                let option = p.doc.append(group, NodeKind::Option, span)?;
                let s = p.doc.append(option, NodeKind::OptionString, span)?;
                p.doc.append_text(s, string, span)?;
                if let Some((arg, delimiter)) = argument {
                    let a = p.doc.append(option, NodeKind::OptionArgument, span)?;
                    p.doc
                        .set_attr(a, "delimiter", AttrValue::Str(delimiter.into()));
                    p.doc.append_text(a, arg, span)?;
                }
            }
            let description =
                p.doc
                    .append(item, NodeKind::Description, lines_span(p.lines(block)))?;
            Some((item, description))
        };
        let Some((item, description)) = build(self) else {
            return Ok(None);
        };
        let child = Machine::nested(block, line_offset, description, State::Body);
        Ok(Some((item, Some(child), blank_finish)))
    }

    /// `Body.doctest`: a doctest block (a text block starting with ">>>").
    pub(super) fn body_doctest(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let line = self.current_line(m);
        let start = usize::try_from(m.line_offset).unwrap_or(0);
        let len = get_text_block(self.lines(m.input), start, false).unwrap_or_else(|len| len);
        let lines = self.lines(m.input.slice(start, start + len));
        let data = join_lines(lines);
        let span = lines_span(lines);
        self.next_line(m, len.cast_signed() - 1);
        if let Some(node) = self.text_element(NodeKind::DoctestBlock, &data, span) {
            // docutils sets the document's current line, without a source.
            if let Some(line) = line {
                let number = self.doc.locate_line(line).1;
                self.set_unsourced_line(m, node, number);
            }
            self.doc.append_child(m.node, node);
        }
        Outcome::Next(m.state)
    }

    /// `Body.line_block`: the first line of a line block.
    pub(super) fn body_line_block(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let Some(block) = self
            .doc
            .new_node(NodeKind::LineBlock, Span::new(line.start, line.end))
        else {
            return Outcome::Eof;
        };
        self.doc.append_child(m.node, block);
        let lineno = m.abs_line_number();
        let srcline = self.source_line(m, Some(lineno));
        self.doc.set_line(block, srcline);
        let Some((line_node, messages, blank_finish)) = self.line_block_line(m, line, lineno)
        else {
            return Outcome::Eof;
        };
        self.doc.append_child(block, line_node);
        for msg in messages {
            self.doc.append_child(m.node, msg);
        }
        if blank_finish {
            return self.finish_line_block(m, block, lineno, blank_finish);
        }
        let child = m.nested_list(block, State::LineBlock, false);
        Outcome::Push(child, Resume::LineBlockRest { block, lineno })
    }

    /// `LineBlock.line_block`: a further line.
    pub(super) fn line_block_next(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let lineno = m.abs_line_number();
        let Some((line_node, messages, blank_finish)) = self.line_block_line(m, line, lineno)
        else {
            return Outcome::Eof;
        };
        self.doc.append_child(m.node, line_node);
        let outer = self.doc.get(m.node).and_then(crate::tree::Node::parent);
        for msg in messages {
            if let Some(outer) = outer {
                self.doc.append_child(outer, msg);
            }
        }
        m.blank_finish = blank_finish;
        Outcome::Next(m.state)
    }

    /// Finishes `Body.line_block`: the missing-blank-line warning and the
    /// nesting of lines by their indentation.
    pub(super) fn finish_line_block(
        &mut self,
        m: &mut Machine<'s>,
        block: NodeId,
        lineno: isize,
        blank_finish: bool,
    ) -> Outcome<'s> {
        if !blank_finish {
            let msg = "Line block ends without a blank line.";
            if let Some(id) = self.report(m, Level::Warning, msg, Some(lineno + 1)) {
                self.doc.append_child(m.node, id);
            }
        }
        if let Some(msg) = self.nest_line_block_lines(m, block, lineno) {
            self.doc.append_child(m.node, msg);
        }
        Outcome::Next(m.state)
    }

    /// `Body.line_block_line`: one `line` element, its messages and whether
    /// it ended with a blank line.
    fn line_block_line(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        lineno: isize,
    ) -> Option<(NodeId, Vec<NodeId>, bool)> {
        let spaces = patterns::line_block(&line.text)?;
        let (block, _, _, blank_finish) = self.get_indented(m, true, None, Some(1 + spaces));
        let lines = self.lines(block).to_vec();
        let text = join_lines(&lines);
        let span = Span::new(line.start, lines_span(&lines).end.max(line.end));
        let node = self.doc.new_node(NodeKind::Line, span)?;
        let srcline = self.source_line(m, Some(lineno));
        self.doc.set_line(node, srcline);
        let messages = self.inline_lines(m, node, text.into(), &lines, span, srcline);
        let indent = (line.text.trim_end() != "|").then(|| spaces.saturating_sub(1));
        self.line_indents.insert(node, indent);
        Some((node, messages, blank_finish))
    }

    /// `Body.nest_line_block_lines` and `nest_line_block_segment`: lines
    /// indented more than their neighbours go into nested line blocks.
    /// Iterative, so the depth of the nesting does not matter.
    ///
    /// Each nested line block counts against the nesting depth limit, like
    /// a nested state machine: docutils nests them without a limit, so
    /// indenting each line further made trees as deep as the input has
    /// lines. At the limit, more deeply indented lines stay in the deepest
    /// block, and the returned warning (for line `lineno`) says so.
    pub(super) fn nest_line_block_lines(
        &mut self,
        m: &Machine<'s>,
        block: NodeId,
        lineno: isize,
    ) -> Option<NodeId> {
        let mut items = Vec::new();
        let mut prev = 0;
        for line in self.doc.take_children(block) {
            let indent = self.line_indents.remove(&line).flatten().unwrap_or(prev);
            prev = indent;
            items.push((line, indent));
        }
        // How many levels of nested blocks the limit allows here.
        let levels = self.max_depth.saturating_sub(self.depth() + 1);
        let mut limited = false;
        let mut work = vec![(block, items, 0)];
        while let Some((container, items, level)) = work.pop() {
            let least = items.iter().map(|&(_, i)| i).min().unwrap_or(0);
            let nest = level < levels;
            let mut run = Vec::new();
            for (line, indent) in items {
                if indent > least {
                    if nest {
                        run.push((line, indent));
                        continue;
                    }
                    limited = true;
                }
                if !run.is_empty() {
                    let nested = self.nested_line_block(container, std::mem::take(&mut run));
                    work.push((nested.0, nested.1, level + 1));
                }
                self.doc.append_child(container, line);
            }
            if !run.is_empty() {
                let nested = self.nested_line_block(container, run);
                work.push((nested.0, nested.1, level + 1));
            }
        }
        if !limited {
            return None;
        }
        let msg = format!(
            "Nesting depth limit ({}) exceeded; more deeply indented lines of the line block are not nested.",
            self.max_depth
        );
        self.report(m, Level::Warning, &msg, Some(lineno))
    }

    /// A new line block appended to `container`, paired with its lines.
    fn nested_line_block(
        &mut self,
        container: NodeId,
        lines: Vec<(NodeId, usize)>,
    ) -> (NodeId, Vec<(NodeId, usize)>) {
        let span = self.doc.span_of(container);
        let block = self
            .doc
            .append(container, NodeKind::LineBlock, span)
            .unwrap_or(container);
        (block, lines)
    }
}

/// `Body.parse_enumerator`: the sequence and ordinal of enumerator `text`
/// (`None` for an invalid Roman numeral). `expected` is tried first.
fn parse_enumerator(text: &str, expected: Option<Sequence>) -> (Sequence, Option<String>) {
    let mut sequence = None;
    if text == "#" {
        sequence = Some(Sequence::Auto);
    } else if let Some(expected) = expected {
        sequence = expected.matches(text).then_some(expected);
    } else if text == "i" {
        sequence = Some(Sequence::LowerRoman);
    } else if text == "I" {
        sequence = Some(Sequence::UpperRoman);
    }
    let sequence = sequence
        .or_else(|| SEQUENCES.into_iter().find(|s| s.matches(text)))
        .unwrap_or(Sequence::Arabic);
    let ordinal = match sequence {
        Sequence::Auto => Some("1".to_owned()),
        Sequence::Arabic => {
            let digits = text.trim_start_matches('0');
            Some(if digits.is_empty() { "0" } else { digits }.to_owned())
        }
        Sequence::LowerAlpha | Sequence::UpperAlpha => text
            .bytes()
            .next()
            .map(|b| (b.to_ascii_lowercase() - b'a' + 1).to_string()),
        Sequence::LowerRoman | Sequence::UpperRoman => roman_value(text).map(|v| v.to_string()),
    };
    (sequence, ordinal)
}

/// docutils' `RomanNumeral.from_string`: the value of a well-formed Roman
/// numeral (1 to 4999) in one case.
fn roman_value(text: &str) -> Option<u32> {
    if text.is_empty()
        || !(text.bytes().all(|b| b.is_ascii_uppercase())
            || text.bytes().all(|b| b.is_ascii_lowercase()))
    {
        return None;
    }
    let s = text.to_ascii_uppercase();
    let mut rest = s.as_str();
    let mut value = 0;
    let n = rest.bytes().take_while(|&b| b == b'M').count().min(4);
    value += 1000 * n as u32;
    rest = rest.get(n..)?;
    for (unit, one, five, ten) in [
        (100, 'C', 'D', 'M'),
        (10, 'X', 'L', 'C'),
        (1, 'I', 'V', 'X'),
    ] {
        let nine: String = [one, ten].iter().collect();
        let four: String = [one, five].iter().collect();
        if let Some(r) = rest.strip_prefix(nine.as_str()) {
            value += 9 * unit;
            rest = r;
        } else if let Some(r) = rest.strip_prefix(four.as_str()) {
            value += 4 * unit;
            rest = r;
        } else {
            if let Some(r) = rest.strip_prefix(five) {
                value += 5 * unit;
                rest = r;
            }
            let ones = rest.chars().take_while(|&c| c == one).count().min(3);
            value += ones as u32 * unit;
            rest = rest.get(ones..)?;
        }
    }
    (rest.is_empty() && (1..=4999).contains(&value)).then_some(value)
}

/// `RomanNumeral.to_uppercase`.
pub(crate) fn roman_numeral(mut n: u32) -> String {
    const PARTS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, name) in PARTS {
        while n >= value {
            n -= value;
            out.push_str(name);
        }
    }
    out
}

/// Adds one to a decimal number given as a string.
fn increment(number: &str) -> String {
    let mut digits: Vec<u8> = number.bytes().collect();
    let mut i = digits.len();
    loop {
        if i == 0 {
            digits.insert(0, b'1');
            break;
        }
        i -= 1;
        match digits.get_mut(i) {
            Some(d) if *d == b'9' => *d = b'0',
            Some(d) => {
                *d += 1;
                break;
            }
            None => break,
        }
    }
    String::from_utf8(digits).unwrap_or_default()
}

/// `Body.make_enumerator`: the enumerator for `ordinal` and the auto
/// enumerator, both followed by a space; `None` if out of range.
fn make_enumerator(
    ordinal: &str,
    sequence: Sequence,
    format: EnumFormat,
) -> Option<(String, String)> {
    let small = || ordinal.parse::<u32>().ok();
    let enumerator = match sequence {
        Sequence::Auto => "#".to_owned(),
        Sequence::Arabic => ordinal.to_owned(),
        Sequence::LowerAlpha | Sequence::UpperAlpha => {
            let n = small().filter(|n| (1..=26).contains(n))?;
            let c = char::from(b'a' + (n - 1) as u8);
            if sequence == Sequence::UpperAlpha {
                c.to_ascii_uppercase()
            } else {
                c
            }
            .to_string()
        }
        Sequence::LowerRoman | Sequence::UpperRoman => {
            let n = small().filter(|n| (1..=4999).contains(n))?;
            let r = roman_numeral(n);
            if sequence == Sequence::LowerRoman {
                r.to_ascii_lowercase()
            } else {
                r
            }
        }
    };
    let (prefix, suffix) = (format.prefix(), format.suffix());
    Some((
        format!("{prefix}{enumerator}{suffix} "),
        format!("{prefix}#{suffix} "),
    ))
}

/// An option of an option list: its string and its argument with delimiter.
type ParsedOption = (String, Option<(String, &'static str)>);

/// `Body.parse_option_marker`: splits the marker into options.
fn parse_option_marker(marker: &str) -> Result<Vec<ParsedOption>, String> {
    let marker = marker.trim_end_matches(crate::lines::py_isspace);
    let mut options = Vec::new();
    for optionstring in split_options(marker) {
        let mut tokens: Vec<String> = optionstring
            .split(crate::lines::py_isspace)
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect();
        let mut delimiter = " ";
        let first = tokens.first().cloned().unwrap_or_default();
        if let Some((name, value)) = first.split_once('=') {
            // "--opt=value"
            tokens.splice(..1, [name.to_owned(), value.to_owned()]);
            delimiter = "=";
        } else if first.chars().count() > 2
            && ((first.starts_with('-') && !first.starts_with("--")) || first.starts_with('+'))
        {
            // "-ovalue"
            let cut = char_offset(&first, 2);
            tokens.splice(
                ..1,
                [
                    first.get(..cut).unwrap_or_default().to_owned(),
                    first.get(cut..).unwrap_or_default().to_owned(),
                ],
            );
            delimiter = "";
        }
        if tokens.len() > 1
            && tokens.get(1).is_some_and(|t| t.starts_with('<'))
            && tokens.last().is_some_and(|t| t.ends_with('>'))
        {
            // "-o <value1 value2>": one argument
            let joined = tokens.get(1..).unwrap_or_default().join(" ");
            tokens.truncate(1);
            tokens.push(joined);
        }
        match tokens.as_slice() {
            [string] => options.push((string.clone(), None)),
            [string, argument] => {
                options.push((string.clone(), Some((argument.clone(), delimiter))));
            }
            _ => {
                return Err(format!(
                    "wrong number of option tokens (={}), should be 1 or 2: \"{optionstring}\"",
                    tokens.len()
                ));
            }
        }
    }
    Ok(options)
}

/// `re.split(r', (?![^<]*>)', marker)`: splits at ", " outside `<...>`.
fn split_options(marker: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut search = 0;
    while let Some(i) = marker
        .get(search..)
        .and_then(|r| r.find(", "))
        .map(|i| i + search)
    {
        let after = marker.get(i + 2..).unwrap_or_default();
        let inside = after
            .find(['<', '>'])
            .is_some_and(|j| after.as_bytes().get(j) == Some(&b'>'));
        if !inside {
            parts.push(marker.get(start..i).unwrap_or_default());
            start = i + 2;
        }
        search = i + 2;
    }
    parts.push(marker.get(start..).unwrap_or_default());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerators() {
        assert_eq!(
            parse_enumerator("i", None),
            (Sequence::LowerRoman, Some("1".into()))
        );
        assert_eq!(
            parse_enumerator("i", Some(Sequence::LowerAlpha)),
            (Sequence::LowerAlpha, Some("9".into()))
        );
        assert_eq!(
            parse_enumerator("ii", Some(Sequence::LowerAlpha)),
            (Sequence::LowerRoman, Some("2".into()))
        );
        assert_eq!(
            parse_enumerator("007", None),
            (Sequence::Arabic, Some("7".into()))
        );
        assert_eq!(parse_enumerator("iiii", None), (Sequence::LowerRoman, None));
        assert_eq!(roman_value("MMMMCMXCIX"), Some(4999));
        assert_eq!(roman_value("XLII"), Some(42));
        assert_eq!(roman_value("IIX"), None);
        assert_eq!(roman_numeral(1994), "MCMXCIV");
        assert_eq!(increment("199"), "200");
        assert_eq!(increment("9"), "10");
        assert_eq!(
            make_enumerator("4", Sequence::LowerRoman, EnumFormat::Parens),
            Some(("(iv) ".into(), "(#) ".into()))
        );
        assert_eq!(
            make_enumerator("27", Sequence::LowerAlpha, EnumFormat::Period),
            None
        );
        assert_eq!(
            make_enumerator("5000", Sequence::UpperRoman, EnumFormat::Period),
            None
        );
    }

    #[test]
    fn options() {
        assert_eq!(
            split_options("-a, -b <x, y>, -c"),
            ["-a", "-b <x, y>", "-c"]
        );
        let parsed = parse_option_marker("--opt=<a b>, -fFILE").unwrap();
        assert_eq!(
            parsed,
            vec![
                ("--opt".to_owned(), Some(("<a b>".to_owned(), "="))),
                ("-f".to_owned(), Some(("FILE".to_owned(), ""))),
            ]
        );
    }
}
