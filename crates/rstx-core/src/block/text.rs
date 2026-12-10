// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `Text` state (the second line of a text block: paragraph,
//! definition list item or section title), its specialisations, and the
//! literal blocks that follow a paragraph ending in "::".

use super::{Machine, Outcome, Parser, Resume, State, Trans, join_lines, lines_span};
use crate::diagnostics::Level;
use crate::escape::unescape;
use crate::lines::{Line, get_text_block, py_isspace};
use crate::tree::{NodeId, NodeKind, Span};

impl<'s> Parser<'s, '_> {
    /// `Text.blank`: the end of a one-line paragraph.
    pub(super) fn text_blank(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let context = std::mem::take(&mut m.context);
        let literal_next = self.paragraph(m, &context, m.abs_line_number() - 1);
        m.restore_context(context);
        if literal_next {
            return self.literal_block(m, State::Body);
        }
        Outcome::Next(State::Body)
    }

    /// `Text.eof`: a one-line paragraph at the end of the input.
    pub(super) fn text_eof(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        if m.context.is_empty() {
            return Outcome::Next(m.state);
        }
        self.text_blank(m)
    }

    /// `Text.text`: a paragraph of two or more lines.
    pub(super) fn text_text(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let startline = m.abs_line_number() - 1;
        let start = usize::try_from(m.line_offset).unwrap_or(0);
        let (len, indented) = match get_text_block(self.lines(m.input), start, true) {
            Ok(len) => (len, false),
            Err(len) => (len, true),
        };
        let block = m.input.slice(start, start + len);
        let mut msg = None;
        if indented {
            // The indented line follows the block (docutils passes its line
            // number directly).
            let line = self.lines(m.input).get(start + len).map(|l| l.offset + 1);
            msg = line.and_then(|l| self.report_at(Level::Error, "Unexpected indentation.", l));
        }
        self.next_line(m, len.cast_signed() - 1);
        let mut lines = std::mem::take(&mut m.context);
        lines.extend_from_slice(self.lines(block));
        let literal_next = self.paragraph(m, &lines, startline);
        m.restore_context(lines);
        if let Some(msg) = msg {
            self.doc.append_child(m.node, msg);
        }
        if literal_next {
            self.next_line(m, 1);
            return self.literal_block(m, State::Body);
        }
        Outcome::Next(State::Body)
    }

    /// `RSTState.paragraph`: appends a paragraph (and its messages) made of
    /// `lines` to `m`'s node; returns whether a literal block follows.
    fn paragraph(&mut self, m: &Machine<'s>, lines: &[Line<'s>], lineno: isize) -> bool {
        let mut data = join_lines(lines);
        let trimmed = data.trim_end_matches(py_isspace);
        // The text is the start of the lines, which it is cut to.
        let (len, literal_next) = match literal_marker(trimmed) {
            None => (trimmed.len(), false),
            Some(_) if trimmed == "::" => return true, // no paragraph at all
            Some(text) => (text.len(), true),
        };
        data.truncate(len);
        let span = lines_span(lines);
        let Some(para) = self.doc.new_node(NodeKind::Paragraph, span) else {
            return false;
        };
        let line = self.source_line(m, Some(lineno));
        // docutils appends the paragraph after parsing its text, so messages
        // the inline parser adds to the parent come first.
        let messages = self.inline_lines(m, para, data.into(), lines, span, line);
        self.doc.set_line(para, self.sm_line(m, lineno));
        self.doc.append_child(m.node, para);
        for msg in messages {
            self.doc.append_child(m.node, msg);
        }
        literal_next
    }

    /// `Text.literal_block`: the indented literal block after "::", or a
    /// quoted one if nothing is indented. Continues in state `next`.
    fn literal_block(&mut self, m: &mut Machine<'s>, next: State) -> Outcome<'s> {
        let (block, _, offset, blank_finish) = self.get_indented(m, false, None, None);
        let lines = self.lines(block);
        let content = lines.len() - lines.iter().rev().take_while(|l| l.is_blank()).count();
        if content == 0 {
            // `Text.quoted_literal_block`: parse the following lines with the
            // `QuotedLiteralBlock` state, starting at the current line.
            let from = usize::try_from(m.line_offset).unwrap_or(0);
            let input = m.input.slice(from, m.input.len());
            let mut child = Machine::nested(
                input,
                m.abs_line_offset(),
                m.node,
                State::QuotedLiteralBlock,
            );
            // Its node is the current one.
            child.detached = false;
            return Outcome::Push(child, Resume::QuotedLiteral { next });
        }
        let lines = lines.get(..content).unwrap_or_default();
        let data = join_lines(lines);
        let span = lines_span(lines);
        if let Some(node) = self.text_element(NodeKind::LiteralBlock, &data, span) {
            self.doc.set_line(node, self.sm_line(m, offset + 1));
            self.doc.append_child(m.node, node);
        }
        if !blank_finish {
            self.unindent_warning(m, "Literal block");
        }
        Outcome::Next(next)
    }

    /// The transitions of the `QuotedLiteralBlock` state.
    pub(super) fn quoted_literal_transition(
        &mut self,
        m: &mut Machine<'s>,
        t: Trans,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        match t {
            Trans::Blank if m.context.is_empty() => Outcome::Next(m.state),
            Trans::Blank => Outcome::Eof,
            Trans::Indent => {
                // docutils asserts that context is not empty here.
                let lineno = m.abs_line_number();
                if let Some(msg) =
                    self.report(m, Level::Error, "Unexpected indentation.", Some(lineno))
                {
                    m.messages.push(msg);
                }
                self.previous_line(m, 1);
                Outcome::Eof
            }
            Trans::InitialQuoted => {
                m.quote = line.text.chars().next();
                m.initial_lineno = Some(m.abs_line_number());
                m.set_context(line);
                Outcome::Next(m.state)
            }
            Trans::Quoted => {
                m.context.push(line.clone());
                Outcome::Next(m.state)
            }
            _ => {
                if !m.context.is_empty() {
                    let lineno = m.abs_line_number();
                    if let Some(msg) = self.report(
                        m,
                        Level::Error,
                        "Inconsistent literal block quoting.",
                        Some(lineno),
                    ) {
                        m.messages.push(msg);
                    }
                    self.previous_line(m, 1);
                }
                Outcome::Eof
            }
        }
    }

    /// `QuotedLiteralBlock.eof`: emits the block (or a warning) and messages.
    pub(super) fn quoted_literal_eof(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        if m.context.is_empty() {
            let lineno = m.abs_line_number();
            if let Some(msg) = self.report(
                m,
                Level::Warning,
                "Literal block expected; none found.",
                Some(lineno),
            ) {
                self.doc.append_child(m.node, msg);
            }
            self.previous_line(m, 1);
        } else {
            let text = join_lines(&m.context);
            let span = lines_span(&m.context);
            if let Some(node) = self.text_element(NodeKind::LiteralBlock, &text, span) {
                let line = m.initial_lineno.and_then(|l| self.sm_line(m, l));
                self.doc.set_line(node, line);
                self.doc.append_child(m.node, node);
            }
        }
        for msg in std::mem::take(&mut m.messages) {
            self.doc.append_child(m.node, msg);
        }
        Outcome::Next(m.state)
    }

    /// `Text.indent`: the first item of a definition list.
    pub(super) fn text_indent(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let span = lines_span(&m.context);
        let Some(list) = self.doc.new_node(NodeKind::DefinitionList, span) else {
            return Outcome::Eof;
        };
        // The definition list starts on the line before the indented one.
        self.doc
            .set_line(list, self.sm_line(m, m.abs_line_number() - 1));
        self.doc.append_child(m.node, list);
        let termline = std::mem::take(&mut m.context);
        let outcome =
            self.definition_list_item(m, list, &termline, |blank_finish| Resume::ListFirst {
                list,
                state: State::DefinitionList,
                blank_finish,
                name: "Definition list",
            });
        m.restore_context(termline);
        outcome
    }

    /// `Definition.indent`: a further definition list item.
    pub(super) fn definition_indent(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let termline = std::mem::take(&mut m.context);
        let list = m.node;
        let outcome =
            self.definition_list_item(m, list, &termline, |blank_finish| Resume::ListItem {
                blank_finish,
                next: State::DefinitionList,
            });
        m.restore_context(termline);
        outcome
    }

    /// `Text.definition_list_item`: appends an item to `list` and starts the
    /// nested parse of its definition; `resume` builds the continuation from
    /// the item's blank finish.
    fn definition_list_item(
        &mut self,
        m: &mut Machine<'s>,
        list: NodeId,
        termline: &[Line<'s>],
        resume: impl FnOnce(bool) -> Resume<'s>,
    ) -> Outcome<'s> {
        // The parser is already on the second (indented) line.
        let def_lineno = m.abs_line_number();
        let term_lineno = def_lineno - 1;
        let (indented, _, line_offset, blank_finish) = self.get_indented(m, false, None, None);
        let mut all = termline.to_vec();
        all.extend_from_slice(self.lines(indented));
        let Some(item) = self
            .doc
            .new_node(NodeKind::DefinitionListItem, lines_span(&all))
        else {
            return Outcome::Eof;
        };
        self.doc.set_line(item, self.sm_line(m, term_lineno));
        // docutils attaches the item once it is built, so the term and its
        // classifiers do not get the current line.
        let messages = self.term(m, item, termline, term_lineno);
        self.doc.append_child(list, item);
        let dd_span = lines_span(self.lines(indented));
        let Some(dd) = self.doc.new_node(NodeKind::Definition, dd_span) else {
            return Outcome::Eof;
        };
        self.doc.set_line(dd, self.sm_line(m, def_lineno));
        for msg in messages {
            self.doc.append_child(dd, msg);
        }
        self.doc.append_child(item, dd);
        if termline.first().is_some_and(|l| l.text.ends_with("::")) {
            let msg = "Blank line missing before literal block (after the \"::\")? \
                       Interpreted as a definition list item.";
            if let Some(info) = self.report(m, Level::Info, msg, Some(def_lineno)) {
                self.doc.append_child(dd, info);
            }
        }
        let child = Machine::nested(indented, line_offset, dd, State::Body);
        Outcome::Push(child, resume(blank_finish))
    }

    /// `Text.term`: appends the term and its classifiers to `item`; returns
    /// the inline parser's messages.
    fn term(
        &mut self,
        m: &Machine<'s>,
        item: NodeId,
        lines: &[Line<'s>],
        lineno: isize,
    ) -> Vec<NodeId> {
        let Some(first) = lines.first() else {
            return Vec::new();
        };
        let span = Span::new(first.start, first.end);
        let Some(term) = self.doc.new_node(NodeKind::Term, span) else {
            return Vec::new();
        };
        self.doc.set_line(term, self.sm_line(m, lineno));
        self.doc.append_child(item, term);
        let line = self.source_line(m, Some(lineno));
        // docutils splits the text with its escapes, so an escaped colon
        // does not delimit a classifier.
        self.inline.keep_escapes = true;
        let messages = self.inline_text(m, term, &first.text, span, line);
        self.inline.keep_escapes = false;
        self.split_classifiers(item, term);
        messages
    }
}

impl Parser<'_, '_> {
    /// The classifier split of `Text.term`: text nodes of `term` are split at
    /// " : "; the parts after the first become `classifier` siblings, and
    /// later inline nodes go into the last classifier.
    fn split_classifiers(&mut self, item: NodeId, term: NodeId) {
        let mut last = term;
        for child in self.doc.take_children(term) {
            let Some(node) = self.doc.get(child) else {
                continue;
            };
            let parts = match node.text() {
                Some(text) if node.kind() == NodeKind::Text => split_classifier_delimiter(text),
                _ => Vec::new(),
            };
            if parts.len() < 2 {
                if node.kind() == NodeKind::Text {
                    let text = unescape(node.text().unwrap_or_default());
                    self.doc.set_text(child, text);
                }
                self.doc.append_child(last, child);
                continue;
            }
            let span = node.span();
            let first = unescape(parts.first().map_or("", |p| p.trim_end_matches(py_isspace)));
            let rest: Vec<String> = parts.iter().skip(1).map(|p| unescape(p)).collect();
            if !first.is_empty() {
                let _ = self.doc.append_text(last, first, span);
            }
            for part in rest {
                let Some(classifier) = self.doc.append(item, NodeKind::Classifier, span) else {
                    return;
                };
                if !part.is_empty() {
                    let _ = self.doc.append_text(classifier, part, span);
                }
                last = classifier;
            }
        }
    }
}

/// Python's `re.split(' +: +', text)`.
fn split_classifier_delimiter(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let (mut parts, mut start, mut i) = (Vec::new(), 0, 0);
    while i < bytes.len() {
        if bytes.get(i) != Some(&b' ') {
            i += 1;
            continue;
        }
        let colon = i + bytes
            .get(i..)
            .map_or(0, |b| b.iter().take_while(|&&c| c == b' ').count());
        if bytes.get(colon) == Some(&b':') && bytes.get(colon + 1) == Some(&b' ') {
            let end = colon
                + 1
                + bytes
                    .get(colon + 1..)
                    .map_or(0, |b| b.iter().take_while(|&&c| c == b' ').count());
            parts.push(text.get(start..i).unwrap_or_default());
            start = end;
            i = end;
        } else {
            i = colon;
        }
    }
    parts.push(text.get(start..).unwrap_or_default());
    parts
}

/// The text of a paragraph ending in an unescaped "::" without the marker
/// (docutils keeps one colon unless it follows whitespace), or `None`.
fn literal_marker(data: &str) -> Option<&str> {
    let body = data.strip_suffix("::")?;
    let backslashes = body.len() - body.trim_end_matches('\\').len();
    if backslashes % 2 == 1 {
        return None;
    }
    if body.ends_with([' ', '\n']) {
        Some(body.trim_end_matches(py_isspace))
    } else {
        Some(data.get(..data.len() - 1).unwrap_or_default())
    }
}
