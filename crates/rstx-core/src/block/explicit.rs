// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Explicit markup: docutils' `Body.explicit_markup` and the `Explicit`
//! state for the constructs that follow the first one.
//!
//! An explicit markup block starts with `..` and is a footnote, citation,
//! hyperlink target, substitution definition, directive or, if it is none of
//! these, a comment.

use super::{Machine, Outcome, Parser, Resume, State, lines_span};
use crate::diagnostics::Level;
use crate::lines::{Line, py_strip};
use crate::names::{fully_normalize_name, simplename};
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

/// What parsing one explicit construct produced.
pub(super) enum Construct<'s> {
    /// Finished nodes for the parent, and whether the construct ended with a
    /// blank line.
    Done(Vec<NodeId>, bool),
    /// Nodes for the parent, and a nested parse (into one of them, usually)
    /// that has to run before the next construct.
    Nested(Vec<NodeId>, Box<Machine<'s>>, bool),
    /// A nested parse whose result becomes the construct's nodes afterwards.
    Deferred(Box<Machine<'s>>, After, bool),
    /// Block quotes of the content at the offset, with a class (docutils'
    /// `Body.block_quote` called by a directive).
    BlockQuote(super::Block, isize, &'static str, bool),
    /// Table cells to parse (entries, contents and offsets), after which
    /// the continuation makes the construct's nodes.
    Cells(Vec<(NodeId, super::Block, isize)>, After, bool),
}

/// What turns the result of a deferred nested parse into nodes.
pub(super) enum After {
    /// A substitution definition (`Body.substitution_def`).
    SubstitutionDef(Box<super::substitutions::Pending>),
    /// The `replace` directive.
    Replace {
        element: NodeId,
        name: String,
        lineno: isize,
    },
    /// The `table` or `list-table` directive.
    Table(Box<super::directives::PendingTable>),
    /// The `csv-table` directive, after its cells were parsed.
    CsvTable(Box<super::directives::PendingCsvTable>),
    /// The `meta` directive.
    Meta(Box<super::directives::PendingMeta>),
    /// The `figure` directive with content.
    Figure(Box<super::directives::PendingFigure>),
    /// The `class` directive with content: the classes for the nodes
    /// parsed into `element`.
    Class {
        element: NodeId,
        classes: Vec<String>,
    },
    /// A directive the host registered, after the parses it requested.
    Host(Box<super::directives::HostAfter>),
}

impl After {
    /// The state the nested parse starts in.
    pub(super) fn initial_state(&self) -> super::State {
        match self {
            After::Meta(_) => super::State::MetaBody,
            _ => super::State::Body,
        }
    }
}

/// Where an explicit construct is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ctx {
    /// In an explicit markup block: `first` is set for its first construct
    /// (in state `Body`), which starts the `Explicit` list.
    Explicit { first: bool },
    /// A directive embedded in a substitution definition
    /// (`SubstitutionDef.embedded_directive`).
    Embedded,
}

impl<'s> Parser<'s, '_> {
    /// `Body.explicit_markup`: the first construct of an explicit markup
    /// block; the rest are parsed by a nested machine in state `Explicit`.
    pub(super) fn body_explicit_markup(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        let construct = self.explicit_construct(m, line);
        self.explicit_finish(m, construct, Ctx::Explicit { first: true })
    }

    /// `Explicit.explicit_markup`: a further construct of the block.
    pub(super) fn explicit_next(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let construct = self.explicit_construct(m, line);
        self.explicit_finish(m, construct, Ctx::Explicit { first: false })
    }

    /// Appends a construct's nodes to `m`'s node and continues.
    pub(super) fn explicit_finish(
        &mut self,
        m: &mut Machine<'s>,
        construct: Construct<'s>,
        ctx: Ctx,
    ) -> Outcome<'s> {
        match construct {
            Construct::Done(nodes, blank_finish) => {
                for id in nodes {
                    self.doc.append_child(m.node, id);
                }
                Self::construct_done(m, blank_finish, ctx)
            }
            Construct::Nested(nodes, child, blank_finish) => {
                for id in nodes {
                    self.doc.append_child(m.node, id);
                }
                Outcome::Push(child, Resume::Explicit { blank_finish, ctx })
            }
            Construct::Deferred(child, after, blank_finish) => {
                Outcome::Push(child, Resume::Deferred(Box::new(after), blank_finish, ctx))
            }
            Construct::Cells(cells, after, blank_finish) => {
                let pending =
                    super::tables::PendingCells::directive(cells, after, blank_finish, ctx);
                self.next_cell(m, pending)
            }
            Construct::BlockQuote(content, offset, class, blank_finish) => {
                let done = super::body::QuoteDone::Directive {
                    class,
                    blank_finish,
                    ctx,
                };
                self.block_quote_next(m, Some(content), offset, done, Vec::new())
            }
        }
    }

    /// Continues after a deferred nested parse: turns its result into nodes.
    pub(super) fn explicit_deferred(
        &mut self,
        m: &mut Machine<'s>,
        after: After,
        blank_finish: bool,
        child: &super::ChildResult,
        ctx: Ctx,
    ) -> Outcome<'s> {
        let (nodes, blank_finish) = match after {
            After::SubstitutionDef(pending) => (
                self.finish_substitution_def(m, &pending),
                child.blank_finish,
            ),
            After::Replace {
                element,
                name,
                lineno,
            } => (self.finish_replace(m, element, &name, lineno), blank_finish),
            After::Table(pending) => (self.finish_table(m, *pending), blank_finish),
            After::CsvTable(pending) => (self.finish_csv_table(m, *pending), blank_finish),
            After::Meta(pending) => (
                self.finish_meta(m, &pending, child.abs_line_offset),
                blank_finish,
            ),
            After::Figure(pending) => (self.finish_figure(m, &pending), blank_finish),
            After::Class { element, classes } => {
                (self.finish_class(element, &classes), blank_finish)
            }
            After::Host(after) => (self.finish_host_directive(m, *after), blank_finish),
        };
        for id in nodes {
            self.doc.append_child(m.node, id);
        }
        Self::construct_done(m, blank_finish, ctx)
    }

    /// What follows a parsed construct: `Body.explicit_list` after the first
    /// one of a block, the next line in state `Explicit` after the others,
    /// and the end of the `SubstitutionDef` machine after an embedded
    /// directive.
    pub(super) fn construct_done(m: &mut Machine<'s>, blank_finish: bool, ctx: Ctx) -> Outcome<'s> {
        match ctx {
            Ctx::Explicit { first: true } => {
                let child = m.nested_list(m.node, State::Explicit, blank_finish);
                Outcome::Push(
                    child,
                    Resume::ListRest {
                        name: "Explicit markup",
                    },
                )
            }
            Ctx::Explicit { first: false } => {
                m.blank_finish = blank_finish;
                Outcome::Next(m.state)
            }
            Ctx::Embedded => {
                if !m.at_eof() {
                    m.blank_finish = blank_finish;
                }
                Outcome::Eof
            }
        }
    }

    /// `Body.explicit_construct`: determines which construct the current
    /// line starts and parses it. Constructs that are not recognised (yet)
    /// are comments.
    fn explicit_construct(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Construct<'s> {
        if let Some((label, end)) = footnote_label(&line.text) {
            return self.footnote(m, line, label, end);
        }
        if let Some((label, end)) = citation_label(&line.text) {
            return self.citation(m, line, label, end);
        }
        let marker_end = explicit_markup(&line.text).unwrap_or(2);
        let mut errors = Vec::new();
        if let Some(end) = hyperlink_target_start(&line.text) {
            if let Some((target, blank_finish)) = self.hyperlink_target(m, line, end) {
                return Construct::Done(vec![target], blank_finish);
            }
            // docutils' `MarkupError`: a warning, and a comment from the line
            // the machine is on now.
            let msg = "malformed hyperlink target.";
            errors.extend(self.report(m, Level::Warning, msg, Some(m.abs_line_number())));
        } else if let Some(end) = substitution_start(&line.text) {
            if let Some(construct) = self.substitution_def(m, line, end) {
                return construct;
            }
            let msg = "malformed substitution definition.";
            errors.extend(self.report(m, Level::Warning, msg, Some(m.abs_line_number())));
        } else if let Some((name, end)) = super::directives::directive_start(&line.text) {
            return self.directive(m, name, end, None);
        }
        let (mut nodes, blank_finish) = self.comment(m, line, marker_end);
        nodes.extend(errors);
        Construct::Done(nodes, blank_finish)
    }

    /// `Body.anonymous` and `Explicit.anonymous`: an anonymous target
    /// (`__ uri`); `first` is set in state `Body`.
    pub(super) fn anonymous(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        first: bool,
    ) -> Outcome<'s> {
        let end = anonymous(&line.text).unwrap_or(2);
        let (target, blank_finish) = self.anonymous_target(m, line, end);
        let construct = Construct::Done(target.into_iter().collect(), blank_finish);
        self.explicit_finish(m, construct, Ctx::Explicit { first })
    }

    /// `Body.footnote`: a manually numbered (`[1]`), auto-numbered (`[#]`,
    /// `[#label]`) or auto-symbol (`[*]`) footnote.
    fn footnote(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        label: &str,
        end: usize,
    ) -> Construct<'s> {
        let srcline = self.machine_line(m);
        let (block, _, offset, blank_finish) = self.get_indented(m, false, None, Some(end));
        let span = Span::new(line.start, lines_span(self.lines(block)).end.max(line.end));
        let Some(footnote) = self.doc.new_node(NodeKind::Footnote, span) else {
            return Construct::Done(Vec::new(), blank_finish);
        };
        self.doc.set_line(footnote, srcline);
        let name = fully_normalize_name(label);
        let name = if let Some(auto_name) = name.strip_prefix('#') {
            self.doc.set_attr(footnote, "auto", AttrValue::Int(1));
            if !auto_name.is_empty() {
                self.doc
                    .list_attr_mut(footnote, "names")
                    .push(auto_name.into());
            }
            // `note_autofootnote`
            self.doc.set_id(footnote, None, srcline);
            self.doc.notes_mut().autofootnotes.push(footnote);
            auto_name.to_owned()
        } else if name == "*" {
            self.doc
                .set_attr(footnote, "auto", AttrValue::Str("*".into()));
            // `note_symbol_footnote`
            self.doc.set_id(footnote, None, srcline);
            self.doc.notes_mut().symbol_footnotes.push(footnote);
            String::new()
        } else {
            let span = Span::new(line.start, line.end);
            if let Some(id) = self.text_element(NodeKind::Label, label, span) {
                self.doc.append_child(footnote, id);
            }
            self.doc.list_attr_mut(footnote, "names").push(name.clone());
            // `note_footnote`
            self.doc.set_id(footnote, None, srcline);
            self.doc.notes_mut().footnotes.push(footnote);
            name
        };
        if name.is_empty() {
            self.doc.set_id(footnote, Some(footnote), srcline);
        } else {
            self.doc
                .note_explicit_target(footnote, Some(footnote), srcline);
        }
        self.labelled_content(m, footnote, block, offset, blank_finish, "Footnote")
    }

    /// `Body.citation`.
    fn citation(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        label: &str,
        end: usize,
    ) -> Construct<'s> {
        let srcline = self.machine_line(m);
        let (block, _, offset, blank_finish) = self.get_indented(m, false, None, Some(end));
        let span = Span::new(line.start, lines_span(self.lines(block)).end.max(line.end));
        let Some(citation) = self.doc.new_node(NodeKind::Citation, span) else {
            return Construct::Done(Vec::new(), blank_finish);
        };
        self.doc.set_line(citation, srcline);
        if let Some(id) = self.text_element(NodeKind::Label, label, Span::new(line.start, line.end))
        {
            self.doc.append_child(citation, id);
        }
        let name = fully_normalize_name(label);
        self.doc.list_attr_mut(citation, "names").push(name);
        self.doc.notes_mut().citations.push(citation);
        self.doc
            .note_explicit_target(citation, Some(citation), srcline);
        self.labelled_content(m, citation, block, offset, blank_finish, "Citation")
    }

    /// The content of a footnote or citation: a nested parse of `block`, or
    /// a warning if it is empty.
    fn labelled_content(
        &mut self,
        m: &Machine<'s>,
        node: NodeId,
        block: super::Block,
        offset: isize,
        blank_finish: bool,
        what: &str,
    ) -> Construct<'s> {
        if block.is_empty() {
            let msg = format!("{what} content expected.");
            if let Some(id) = self.report(m, Level::Warning, &msg, None) {
                self.doc.append_child(node, id);
            }
            return Construct::Done(vec![node], blank_finish);
        }
        let child = Machine::nested(block, offset, node, State::Body);
        Construct::Nested(vec![node], child, blank_finish)
    }

    /// `Body.comment`: everything indented after the `..` marker.
    fn comment(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        marker_end: usize,
    ) -> (Vec<NodeId>, bool) {
        let next_blank = self.is_next_line_blank(m);
        let rest = line.text.chars().skip(marker_end).collect::<String>();
        if next_blank && py_strip(&rest).is_empty() {
            // An empty comment, which does not swallow an indented block that
            // follows the blank line ("a tiny but practical wart").
            let span = Span::new(line.start, line.end);
            let nodes = self.text_element(NodeKind::Comment, "", span);
            return (nodes.into_iter().collect(), true);
        }
        if next_blank && rest.starts_with("end of inclusion from \"") {
            // The end of a file `include` inserted (or a comment that looks
            // like it, as in docutils).
            self.include_log.pop();
            return (Vec::new(), true);
        }
        let (block, _, _, blank_finish) = self.get_indented(m, false, None, Some(marker_end));
        let lines = self.lines(block);
        let len = lines.len() - lines.iter().rev().take_while(|l| l.is_blank()).count();
        let lines = lines.get(..len).unwrap_or_default();
        let text = super::join_lines(lines);
        let span = Span::new(line.start, lines_span(lines).end.max(line.end));
        let nodes = self.text_element(NodeKind::Comment, &text, span);
        (nodes.into_iter().collect(), blank_finish)
    }
}

/// docutils' `explicit_markup` pattern, `\.\.( +|$)`: the end of the match,
/// in characters.
pub(super) fn explicit_markup(line: &str) -> Option<usize> {
    let rest = line.strip_prefix("..")?;
    if rest.is_empty() {
        return Some(2);
    }
    let spaces = rest.bytes().take_while(|&b| b == b' ').count();
    (spaces > 0).then_some(2 + spaces)
}

/// docutils' `anonymous` pattern, `__( +|$)`: the end of the match, in
/// characters.
pub(super) fn anonymous(line: &str) -> Option<usize> {
    let rest = line.strip_prefix("__")?;
    let spaces = rest.bytes().take_while(|&b| b == b' ').count();
    (spaces > 0 || rest.is_empty()).then_some(2 + spaces)
}

/// docutils' hyperlink target pattern, `\.\.[ ]+_(?![ ]|$)`: the end of the
/// match, in characters.
fn hyperlink_target_start(line: &str) -> Option<usize> {
    let (rest, start) = after_marker(line)?;
    let name = rest.strip_prefix('_')?;
    (!name.is_empty() && !name.starts_with(' ')).then_some(start + 1)
}

/// docutils' substitution definition pattern, `\.\.[ ]+\|(?![ ]|$)`: the
/// end of the match, in characters.
fn substitution_start(line: &str) -> Option<usize> {
    let (rest, start) = after_marker(line)?;
    let name = rest.strip_prefix('|')?;
    (!name.is_empty() && !name.starts_with(' ')).then_some(start + 1)
}

/// `\.\.[ ]+`, the start of every explicit construct but comments: the
/// rest of the line and the number of characters before it.
fn after_marker(line: &str) -> Option<(&str, usize)> {
    let rest = line.strip_prefix("..")?;
    let spaces = rest.bytes().take_while(|&b| b == b' ').count();
    (spaces > 0).then(|| (rest.get(spaces..).unwrap_or_default(), 2 + spaces))
}

/// `\[(LABEL)\]([ ]+|$)` after the explicit markup start, where `is_label`
/// decides whether the text between the brackets is a valid label: the label
/// and the end of the match, in characters.
fn bracketed(line: &str, is_label: impl Fn(&str) -> bool) -> Option<(&str, usize)> {
    let (rest, start) = after_marker(line)?;
    let rest = rest.strip_prefix('[')?;
    let close = rest.find(']')?;
    let label = rest.get(..close)?;
    let after = rest.get(close + 1..)?;
    let spaces = after.bytes().take_while(|&b| b == b' ').count();
    if !is_label(label) || (spaces == 0 && !after.is_empty()) {
        return None;
    }
    Some((label, start + crate::lines::char_len(label) + 2 + spaces))
}

/// docutils' footnote pattern: `[0-9]+`, `#`, `#` plus a simple name, or
/// `*` in brackets.
fn footnote_label(line: &str) -> Option<(&str, usize)> {
    bracketed(line, |label| {
        let auto = label.strip_prefix('#');
        (!label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()))
            || label == "*"
            || auto.is_some_and(|name| name.is_empty() || simplename(name) == name.len())
    })
}

/// docutils' citation pattern: a simple name in brackets.
fn citation_label(line: &str) -> Option<(&str, usize)> {
    bracketed(line, |label| {
        !label.is_empty() && simplename(label) == label.len()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_markup_marker() {
        assert_eq!(explicit_markup(".."), Some(2));
        assert_eq!(explicit_markup("..  comment"), Some(4));
        assert_eq!(explicit_markup("..comment"), None);
        assert_eq!(explicit_markup("..."), None);
        assert_eq!(explicit_markup(". ."), None);
        assert_eq!(anonymous("__"), Some(2));
        assert_eq!(anonymous("__  uri"), Some(4));
        assert_eq!(anonymous("__uri"), None);
        assert_eq!(hyperlink_target_start(".. _a: b"), Some(4));
        assert_eq!(hyperlink_target_start(".. _ a"), None);
        assert_eq!(hyperlink_target_start(".. _"), None);
    }

    #[test]
    fn footnote_and_citation_labels() {
        assert_eq!(footnote_label(".. [1] text"), Some(("1", 7)));
        assert_eq!(footnote_label("..  [#]"), Some(("#", 7)));
        assert_eq!(footnote_label(".. [#note.x]  a"), Some(("#note.x", 14)));
        assert_eq!(footnote_label(".. [*] a"), Some(("*", 7)));
        assert_eq!(footnote_label(".. [1]a"), None);
        assert_eq!(footnote_label(".. [1a]"), None);
        assert_eq!(footnote_label("..[1]"), None);
        assert_eq!(citation_label(".. [cit.a] x"), Some(("cit.a", 11)));
        assert_eq!(citation_label(".. [_cit]"), None);
        assert_eq!(citation_label(".. [c it]"), None);
        assert_eq!(citation_label(".. [\u{e9}] x"), Some(("\u{e9}", 7)));
    }
}
