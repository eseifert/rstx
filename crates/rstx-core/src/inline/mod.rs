// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inline markup parser: a port of docutils' `Inliner`.
//!
//! The text is searched for docutils' `initial` pattern (start-strings and
//! whole constructs such as `name_` and `[1]_`); each match is handled by
//! the method for its kind, which looks for the end-string and builds the
//! inline node, or reports the start-string as problematic. The text
//! between constructs becomes text nodes.
//!
//! Text between constructs is searched for standalone hyperlinks (docutils'
//! `implicit_inline`).
//!
//! Inline nodes get the span of the whole text block for now.

mod chars;
mod scan;
mod uri;

use crate::diagnostics::Level;
use crate::escape::{escape2null, unescape};
use crate::names::{fully_normalize_name, whitespace_normalize_name};
use crate::tree::{AttrValue, Document, NodeId, NodeKind, Span};
use scan::{EndKind, Initial, Scanner, StartKind};

/// Parses the inline markup of `text` and appends the result to `parent`.
///
/// `line` is the line number to report problems at. Like docutils' inliner,
/// this returns the system messages it creates instead of placing them; the
/// caller attaches them where docutils does.
pub(crate) fn parse(
    doc: &mut Document,
    parent: NodeId,
    text: &str,
    span: Span,
    line: Option<usize>,
) -> Vec<NodeId> {
    let mut inliner = Inliner {
        doc,
        parent,
        span,
        line,
        sc: Scanner::new(&escape2null(text)),
    };
    let (nodes, messages) = inliner.parse();
    for id in nodes {
        inliner.doc.append_child(parent, id);
    }
    messages
}

/// What handling one match produced (docutils' `before, inlines,
/// remaining, sysmessages`): the text before the construct ends at
/// `before_end`, parsing continues at `next`.
struct Step {
    before_end: usize,
    inlines: Vec<NodeId>,
    next: usize,
    messages: Vec<NodeId>,
}

struct Inliner<'d> {
    doc: &'d mut Document,
    /// The element the nodes are for (docutils' `self.parent`).
    parent: NodeId,
    span: Span,
    line: Option<usize>,
    sc: Scanner,
}

impl Inliner<'_> {
    /// docutils' `Inliner.parse`: the inline nodes and the system messages.
    fn parse(&mut self) -> (Vec<NodeId>, Vec<NodeId>) {
        let mut processed = Vec::new();
        let mut messages = Vec::new();
        // The start of the text not turned into nodes yet (`unprocessed`).
        let mut pending = 0;
        let mut r = 0;
        while r < self.sc.len() {
            let Some(m) = self.sc.initial(r) else {
                break;
            };
            let step = self.dispatch(r, m);
            messages.extend(step.messages);
            if !step.inlines.is_empty() {
                processed.extend(self.implicit_inline(pending, step.before_end));
                processed.extend(step.inlines);
                pending = step.next;
            }
            r = step.next;
        }
        processed.extend(self.implicit_inline(pending, self.sc.len()));
        (processed, messages)
    }

    fn dispatch(&mut self, r: usize, m: Initial) -> Step {
        match m {
            Initial::Start { kind, start, end } => match kind {
                StartKind::Emphasis => {
                    self.inline_obj(r, start, end, EndKind::Emphasis, NodeKind::Emphasis)
                        .0
                }
                StartKind::Strong => {
                    self.inline_obj(r, start, end, EndKind::Strong, NodeKind::Strong)
                        .0
                }
                StartKind::Literal => {
                    self.inline_obj(r, start, end, EndKind::Literal, NodeKind::Literal)
                        .0
                }
                StartKind::Target => self.inline_internal_target(r, start, end),
                StartKind::Substitution => self.substitution_reference(r, start, end),
            },
            Initial::Reference {
                start,
                name_end,
                end,
                anonymous,
            } => self.reference(start, name_end, end, anonymous),
            Initial::Footnote {
                start,
                label,
                end,
                citation,
            } => self.footnote_reference(start, label, end, citation),
            // Interpreted text and phrase references are not parsed yet.
            Initial::Backquote { end, .. } => Step {
                before_end: end,
                inlines: Vec::new(),
                next: end,
                messages: Vec::new(),
            },
        }
    }

    /// docutils' `quoted_start`: whether the start-string at `start..end`
    /// of the slice starting at `r` is enclosed in matching punctuation.
    fn quoted_start(&self, r: usize, start: usize, end: usize) -> bool {
        if start == r {
            return false;
        }
        let Some(poststart) = self.sc.s.get(end).copied() else {
            // At the end of the text: not quoted, but no start-string either.
            return true;
        };
        self.sc
            .s
            .get(start - 1)
            .is_some_and(|&prestart| chars::match_chars(prestart, poststart))
    }

    /// docutils' `inline_obj`: the construct from the start-string at
    /// `start..end` to the end-string, or a problematic start-string. Also
    /// returns the end-string.
    fn inline_obj(
        &mut self,
        r: usize,
        start: usize,
        end: usize,
        end_kind: EndKind,
        kind: NodeKind,
    ) -> (Step, String) {
        if self.quoted_start(r, start, end) {
            return (Self::no_markup(end), String::new());
        }
        if let Some(m) = self.sc.end(end_kind, end) {
            let mut text = self.sc.text(end, m.start);
            if kind == NodeKind::Literal {
                // `restore_backslashes`
                text = text.replace('\0', "\\");
            }
            let node = self.element(kind, &text);
            let step = Step {
                before_end: start,
                inlines: node.into_iter().collect(),
                next: m.end,
                messages: Vec::new(),
            };
            return (step, self.sc.text(m.start, m.end));
        }
        let name = kind.name();
        let msg = format!("Inline {name} start-string without end-string.");
        let raw = self.sc.text(start, end).replace('\0', "\\");
        (
            self.problematic_step(start, end, &raw, Level::Warning, &msg),
            String::new(),
        )
    }

    /// A start-string that is not markup: it stays text.
    fn no_markup(end: usize) -> Step {
        Step {
            before_end: end,
            inlines: Vec::new(),
            next: end,
            messages: Vec::new(),
        }
    }

    /// A problematic node for `start..end` with `text`, and a system message.
    fn problematic_step(
        &mut self,
        start: usize,
        end: usize,
        text: &str,
        level: Level,
        message: &str,
    ) -> Step {
        let msg = self
            .doc
            .system_message(level, message, self.line, self.span);
        let prb = msg.and_then(|msg| self.problematic(text, msg));
        Step {
            before_end: start,
            inlines: prb.into_iter().collect(),
            next: end,
            messages: msg.into_iter().collect(),
        }
    }

    /// docutils' `problematic`: a `problematic` node with `text` that refers
    /// to `message`, which refers back to it.
    fn problematic(&mut self, text: &str, message: NodeId) -> Option<NodeId> {
        let msgid = self.doc.set_id(message, Some(self.parent), self.line);
        let prb = self.element(NodeKind::Problematic, text)?;
        self.doc.set_attr(prb, "refid", AttrValue::Str(msgid));
        let prbid = self.doc.set_id(prb, None, self.line);
        self.doc.list_attr_mut(message, "backrefs").push(prbid);
        Some(prb)
    }

    /// docutils' `inline_internal_target`: `` _`name` ``.
    fn inline_internal_target(&mut self, r: usize, start: usize, end: usize) -> Step {
        let (step, _) = self.inline_obj(r, start, end, EndKind::Target, NodeKind::Target);
        if let [target] = step.inlines.as_slice()
            && self.kind(*target) == Some(NodeKind::Target)
        {
            let name = fully_normalize_name(&self.doc.astext(*target));
            self.doc.list_attr_mut(*target, "names").push(name);
            self.doc
                .note_explicit_target(*target, Some(self.parent), self.line);
        }
        step
    }

    /// docutils' `substitution_reference`: `|name|`, `|name|_` or
    /// `|name|__`.
    fn substitution_reference(&mut self, r: usize, start: usize, end: usize) -> Step {
        let (mut step, endstring) = self.inline_obj(
            r,
            start,
            end,
            EndKind::Substitution,
            NodeKind::SubstitutionReference,
        );
        if let [subref] = step.inlines.as_slice()
            && self.kind(*subref) == Some(NodeKind::SubstitutionReference)
        {
            let subref = *subref;
            let text = self.doc.astext(subref);
            // `note_substitution_ref`
            self.doc.set_attr(
                subref,
                "refname",
                AttrValue::Str(whitespace_normalize_name(&text)),
            );
            if endstring.ends_with('_')
                && let Some(reference) = self.doc.new_node(NodeKind::Reference, self.span)
            {
                if endstring.ends_with("__") {
                    self.doc
                        .set_attr(reference, "anonymous", AttrValue::Bool(true));
                } else {
                    let refname = fully_normalize_name(&text);
                    self.doc
                        .set_attr(reference, "refname", AttrValue::Str(refname));
                }
                self.doc.append_child(reference, subref);
                step.inlines = vec![reference];
            }
        }
        step
    }

    /// docutils' `footnote_reference`: `[1]_`, `[#]_`, `[#label]_`, `[*]_`
    /// or a citation reference `[label]_`.
    fn footnote_reference(
        &mut self,
        start: usize,
        (label_start, label_end): (usize, usize),
        end: usize,
        citation: bool,
    ) -> Step {
        let label = self.sc.text(label_start, label_end);
        let mut refname = fully_normalize_name(&label);
        let kind = if citation {
            NodeKind::CitationReference
        } else {
            NodeKind::FootnoteReference
        };
        let node = self.doc.new_node(kind, self.span);
        if let Some(node) = node {
            if citation {
                self.doc
                    .set_attr(node, "refname", AttrValue::Str(refname.clone()));
                self.append_text(node, &label);
                // `note_citation_ref`
                self.doc.set_id(node, None, self.line);
            } else {
                if refname.starts_with('#') {
                    refname.remove(0);
                    self.doc.set_attr(node, "auto", AttrValue::Int(1));
                    // `note_autofootnote_ref`
                    self.doc.set_id(node, None, self.line);
                } else if refname == "*" {
                    refname.clear();
                    self.doc.set_attr(node, "auto", AttrValue::Str("*".into()));
                    // `note_symbol_footnote_ref`
                    self.doc.set_id(node, None, self.line);
                } else {
                    self.append_text(node, &label);
                }
                if !refname.is_empty() {
                    self.doc.set_attr(node, "refname", AttrValue::Str(refname));
                    // `note_footnote_ref`
                    self.doc.set_id(node, None, self.line);
                }
            }
        }
        Step {
            before_end: start,
            inlines: node.into_iter().collect(),
            next: end,
            messages: Vec::new(),
        }
    }

    /// docutils' `reference` and `anonymous_reference`: `name_`, `name__`.
    fn reference(&mut self, start: usize, name_end: usize, end: usize, anonymous: bool) -> Step {
        let name = self.sc.text(start, name_end);
        let node = self.element(NodeKind::Reference, &name);
        if let Some(node) = node {
            self.doc.set_attr(
                node,
                "name",
                AttrValue::Str(whitespace_normalize_name(&name)),
            );
            if anonymous {
                self.doc.set_attr(node, "anonymous", AttrValue::Bool(true));
            } else {
                let refname = fully_normalize_name(&name);
                self.doc.set_attr(node, "refname", AttrValue::Str(refname));
            }
        }
        Step {
            before_end: start,
            inlines: node.into_iter().collect(),
            next: end,
            messages: Vec::new(),
        }
    }

    /// docutils' `implicit_inline` for the text `start..end`: standalone
    /// hyperlinks and text nodes. docutils recurses into the text before and
    /// after each hyperlink, searching each part as a string of its own;
    /// a work stack does the same here.
    fn implicit_inline(&mut self, start: usize, end: usize) -> Vec<NodeId> {
        enum Piece {
            Text(usize, usize),
            Uri(uri::UriMatch),
        }
        let mut pieces = Vec::new();
        let mut uris = uri::UriScanner::new(&self.sc.s);
        let mut work = vec![Piece::Text(start, end)];
        while let Some(piece) = work.pop() {
            let Piece::Text(lo, hi) = piece else {
                pieces.push(piece);
                continue;
            };
            if lo >= hi {
                continue;
            }
            match uris.search(lo, hi) {
                // An unknown scheme makes the whole part text (docutils'
                // `MarkupMismatch`).
                Some(m)
                    if m.scheme.is_none_or(|(a, b)| {
                        let scheme: String =
                            self.sc.s.get(a..b).unwrap_or_default().iter().collect();
                        uri::is_known_scheme(&scheme)
                    }) =>
                {
                    work.push(Piece::Text(m.end, hi));
                    work.push(Piece::Uri(m));
                    work.push(Piece::Text(lo, m.start));
                }
                _ => pieces.push(Piece::Text(lo, hi)),
            }
        }
        let mut nodes = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let node = match piece {
                Piece::Text(lo, hi) => {
                    let text = unescape(&self.sc.text(lo, hi));
                    self.text_node(&text)
                }
                Piece::Uri(m) => self.standalone_uri(m),
            };
            nodes.extend(node);
        }
        nodes
    }

    /// docutils' `standalone_uri`: a reference to the hyperlink.
    fn standalone_uri(&mut self, m: uri::UriMatch) -> Option<NodeId> {
        let text = self.sc.text(m.start, m.end);
        let scheme = if m.scheme.is_none() { "mailto:" } else { "" };
        let refuri = format!("{scheme}{}", unescape(&text));
        let node = self.element(NodeKind::Reference, &text)?;
        self.doc.set_attr(node, "refuri", AttrValue::Str(refuri));
        Some(node)
    }

    /// A detached text node (docutils `Text.astext()`: without escapes).
    fn text_node(&mut self, text: &str) -> Option<NodeId> {
        self.doc.new_text(text.to_owned(), self.span)
    }

    /// Appends text (with escapes) to `node`.
    fn append_text(&mut self, node: NodeId, text: &str) {
        let text = unescape(text);
        if !text.is_empty() {
            let _ = self.doc.append_text(node, text, self.span);
        }
    }

    /// A detached element of `kind` containing `text` (with escapes).
    fn element(&mut self, kind: NodeKind, text: &str) -> Option<NodeId> {
        let id = self.doc.new_node(kind, self.span)?;
        self.append_text(id, text);
        Some(id)
    }

    fn kind(&self, id: NodeId) -> Option<NodeKind> {
        self.doc.get(id).map(crate::tree::Node::kind)
    }
}
