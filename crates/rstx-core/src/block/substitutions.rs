// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Substitution definitions: docutils' `Body.substitution_def` and the
//! `SubstitutionDef` state (`.. |name| directive:: ...`).
//!
//! The text after the name is parsed by a nested machine in state
//! `SubstitutionDef`, which runs an embedded directive (or nothing); the
//! inline nodes it produces become the definition's content.

use std::borrow::Cow;

use super::explicit::{After, Construct, Ctx};
use super::{Indented, Machine, Outcome, Parser, State, join_lines, lines_span};
use crate::diagnostics::Level;
use crate::escape::{escape2null, unescape};
use crate::lines::{Line, py_isspace, py_strip};
use crate::names::whitespace_normalize_name;
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

/// A substitution definition waiting for its contents.
pub(super) struct Pending {
    node: NodeId,
    /// The name as written (escaped with `escape2null`).
    subname: String,
    blocktext: String,
    srcline: Option<usize>,
    span: Span,
}

impl<'s> Parser<'s, '_> {
    /// `Body.substitution_def`; `end` is the end of `.. |` in characters.
    /// `None` is docutils' `MarkupError` for a malformed definition.
    pub(super) fn substitution_def(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        end: usize,
    ) -> Option<Construct<'s>> {
        let srcline = self.machine_line(m);
        let how = Indented {
            strip_indent: false,
            first_indent: Some(end),
            ..Indented::default()
        };
        let (block, _, mut offset, blank_finish) = self.get_indented_with(m, how);
        let mut block: Vec<Line<'s>> = self.lines(block).to_vec();
        let marker: String = line.text.chars().take(end).collect();
        let blocktext = format!("{marker}{}", join_lines(&block));
        let span = Span::new(line.start, lines_span(&block).end.max(line.end));
        // Find the end of the name, which may continue on the next lines.
        let mut escaped: Vec<char> = crate::lines::chars(&escape2null(&block.first()?.text));
        let mut index = 0;
        let (name, match_end) = loop {
            if let Some(found) = match_substitution(&escaped) {
                break found;
            }
            index += 1;
            let next = escape2null(py_strip(&block.get(index)?.text));
            escaped.push(' ');
            escaped.extend(next.chars());
        };
        block.drain(..index);
        if let Some(first) = block.first_mut() {
            // The rest of the line after the name (docutils computes this
            // from the end of the line, with Python's slice clamping).
            let stripped: Vec<char> = crate::lines::chars(py_strip(&first.text));
            let from_end = escaped.len() - match_end;
            let start = stripped.len().saturating_sub(from_end);
            let rest: String = stripped.get(start..).unwrap_or_default().iter().collect();
            first.text = Cow::Owned(rest);
        }
        if block.first().is_some_and(|l| l.text.is_empty()) {
            block.remove(0);
            offset += 1;
        }
        while block.last().is_some_and(Line::is_blank) {
            block.pop();
        }
        let shown = unescape(&name);
        let Some(first) = block.first_mut() else {
            let msg = format!("Substitution definition \"{shown}\" missing contents.");
            let error = self.message_with_text(Level::Warning, &msg, srcline, span, &blocktext);
            return Some(Construct::Done(error.into_iter().collect(), blank_finish));
        };
        first.text = Cow::Owned(py_strip(&first.text).to_owned());
        let node = self.doc.new_node(NodeKind::SubstitutionDefinition, span)?;
        self.doc.set_line(node, srcline);
        self.doc.set_rawsource(node, blocktext.clone());
        self.doc
            .list_attr_mut(node, "names")
            .push(whitespace_normalize_name(&name));
        let input = self.add_buffer(block);
        let mut child = Machine::nested(input, offset, node, State::SubstitutionDef);
        child.connected = false;
        child.blank_finish = blank_finish;
        let pending = Pending {
            node,
            subname: name,
            blocktext,
            srcline,
            span,
        };
        Some(Construct::Deferred(
            child,
            After::SubstitutionDef(Box::new(pending)),
            blank_finish,
        ))
    }

    /// `SubstitutionDef.embedded_directive`: runs the directive with the
    /// substitution name as preset for the `alt` option.
    pub(super) fn embedded_directive(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        let Some((name, end)) = super::directives::embedded_directive(&line.text) else {
            return Outcome::Eof;
        };
        let alt = self
            .doc
            .list_attr(m.node, "names")
            .first()
            .cloned()
            .unwrap_or_default();
        let construct = self.directive(m, name, end, Some(alt));
        self.explicit_finish(m, construct, Ctx::Embedded)
    }

    /// The rest of `Body.substitution_def` after the nested parse: keeps
    /// the inline content, moves everything else to the parent, and checks
    /// what is not allowed in a substitution definition.
    pub(super) fn finish_substitution_def(&mut self, m: &Machine<'s>, st: &Pending) -> Vec<NodeId> {
        let node = st.node;
        for child in self.doc.take_children(node) {
            let keep = self
                .doc
                .get(child)
                .is_some_and(|n| n.kind() == NodeKind::Text || n.kind().is_inline());
            let target = if keep { node } else { m.node };
            self.doc.append_child(target, child);
        }
        let shown = unescape(&st.subname);
        for el in self.doc.descendants(node) {
            let Some(kind) = self.doc.get(el).map(crate::tree::Node::kind) else {
                continue;
            };
            if kind == NodeKind::Text {
                continue;
            }
            if kind == NodeKind::Problematic {
                let msg = "Problematic content in substitution definition";
                let error =
                    self.message_with_text(Level::Error, msg, st.srcline, st.span, &st.blocktext);
                if let Some(error) = error
                    && let Some(quote) = self.doc.append(error, NodeKind::BlockQuote, st.span)
                    && let Some(para) = self.doc.append(quote, NodeKind::Paragraph, st.span)
                {
                    for child in self.doc.take_children(node) {
                        self.doc.append_child(para, child);
                    }
                }
                return error.into_iter().collect();
            }
            if let Some(illegal) = self.disallowed_in_substitution(el, kind) {
                let msg = format!("{illegal} are not supported in a substitution definition.");
                let error =
                    self.message_with_text(Level::Error, &msg, st.srcline, st.span, &st.blocktext);
                return error.into_iter().collect();
            }
        }
        if self.doc.children(node).next().is_none() {
            let msg = format!("Substitution definition \"{shown}\" empty or invalid.");
            let error =
                self.message_with_text(Level::Warning, &msg, st.srcline, st.span, &st.blocktext);
            return error.into_iter().collect();
        }
        self.doc.note_substitution_def(node, &st.subname, m.node);
        vec![node]
    }

    /// `Body.disallowed_inside_substitution_definitions`.
    fn disallowed_in_substitution(&self, node: NodeId, kind: NodeKind) -> Option<&'static str> {
        let truthy = |name: &str| {
            self.doc
                .get(node)
                .and_then(|n| n.attr(name))
                .is_some_and(|v| match v {
                    AttrValue::Bool(b) => *b,
                    AttrValue::Int(i) => *i != 0,
                    AttrValue::Str(s) => !s.is_empty(),
                    AttrValue::List(l) => !l.is_empty(),
                    AttrValue::None => false,
                })
        };
        if kind == NodeKind::Reference && truthy("anonymous") {
            return Some("Anonymous references");
        }
        if kind == NodeKind::FootnoteReference && truthy("auto") {
            return Some("References to auto-numbered and auto-symbol footnotes");
        }
        if truthy("names") || truthy("ids") {
            return Some("Targets (names and identifiers)");
        }
        None
    }

    /// A detached system message with an explicit line and a literal block
    /// with `text`.
    fn message_with_text(
        &mut self,
        level: Level,
        message: &str,
        line: Option<usize>,
        span: Span,
        text: &str,
    ) -> Option<NodeId> {
        let msg = self.doc.system_message(level, message, line, span)?;
        if let Some(literal) = self.text_element(NodeKind::LiteralBlock, text, span) {
            self.doc.append_child(msg, literal);
        }
        Some(msg)
    }
}

/// docutils' `explicit.patterns.substitution` at the start of `s` (escaped
/// with `escape2null`): a name that does not start with a space and does
/// not end with whitespace or an escape, `|`, then spaces or the end. The
/// name and the end of the match, in characters.
fn match_substitution(s: &[char]) -> Option<(String, usize)> {
    if s.first().is_none_or(|&c| c == ' ') {
        return None;
    }
    // The shortest name for which the rest matches (`.+?`).
    (1..s.len()).find_map(|e| {
        let last = *s.get(e - 1)?;
        if s.get(e) != Some(&'|') || last == '\0' || py_isspace(last) {
            return None;
        }
        let rest = s.get(e + 1..).unwrap_or_default();
        let spaces = rest.iter().take_while(|&&c| c == ' ').count();
        if spaces == 0 && !rest.is_empty() {
            return None;
        }
        let name = s.get(..e).unwrap_or_default().iter().collect();
        Some((name, e + 1 + spaces))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subst(text: &str) -> Option<(String, usize)> {
        match_substitution(&crate::lines::chars(text))
    }

    #[test]
    fn substitution_pattern() {
        assert_eq!(subst("name| image:: x"), Some(("name".into(), 6)));
        assert_eq!(subst("a|b| x"), Some(("a|b".into(), 5)));
        assert_eq!(subst("a b|"), Some(("a b".into(), 4)));
        assert_eq!(subst("a |b| x"), Some(("a |b".into(), 6)));
        assert_eq!(subst(" a| x"), None);
        assert_eq!(subst("a\0|| x"), Some(("a\0|".into(), 5)));
        assert_eq!(subst("name"), None);
    }
}
