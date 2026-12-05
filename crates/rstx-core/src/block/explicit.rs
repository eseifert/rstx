// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Explicit markup: docutils' `Body.explicit_markup` and the `Explicit`
//! state for the constructs that follow the first one.
//!
//! An explicit markup block starts with `..` and is a footnote, citation,
//! hyperlink target, substitution definition, directive or, if it is none of
//! these, a comment.

use super::{Machine, Outcome, Parser, Resume, State, lines_span};
use crate::lines::{Line, py_strip};
use crate::tree::{NodeId, NodeKind, Span};

/// What parsing one explicit construct produced.
pub(super) enum Construct {
    /// Finished nodes for the parent, and whether the construct ended with a
    /// blank line.
    Done(Vec<NodeId>, bool),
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
        self.explicit_finish(m, construct, true)
    }

    /// `Explicit.explicit_markup`: a further construct of the block.
    pub(super) fn explicit_next(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let construct = self.explicit_construct(m, line);
        self.explicit_finish(m, construct, false)
    }

    /// Appends a construct's nodes to `m`'s node and continues; `first` is
    /// set for the construct that starts the block (in state `Body`).
    fn explicit_finish(
        &mut self,
        m: &mut Machine<'s>,
        construct: Construct,
        first: bool,
    ) -> Outcome<'s> {
        match construct {
            Construct::Done(nodes, blank_finish) => {
                for id in nodes {
                    self.doc.append_child(m.node, id);
                }
                Self::explicit_continue(m, blank_finish, first)
            }
        }
    }

    /// What follows a parsed construct: `Body.explicit_list` after the first
    /// one, the next line in state `Explicit` after the others.
    pub(super) fn explicit_continue(
        m: &mut Machine<'s>,
        blank_finish: bool,
        first: bool,
    ) -> Outcome<'s> {
        if first {
            let child = m.nested_list(m.node, State::Explicit, blank_finish);
            Outcome::Push(
                child,
                Resume::ListRest {
                    name: "Explicit markup",
                },
            )
        } else {
            m.blank_finish = blank_finish;
            Outcome::Next(m.state)
        }
    }

    /// `Body.explicit_construct`: determines which construct the current
    /// line starts and parses it. Constructs that are not recognised (yet)
    /// are comments.
    fn explicit_construct(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Construct {
        let marker_end = explicit_markup(&line.text).unwrap_or(2);
        self.comment(m, line, marker_end)
    }

    /// `Body.comment`: everything indented after the `..` marker.
    fn comment(&mut self, m: &mut Machine<'s>, line: &Line<'s>, marker_end: usize) -> Construct {
        let next_blank = self
            .lines(m.input)
            .get(usize::try_from(m.line_offset + 1).unwrap_or(usize::MAX))
            .is_none_or(Line::is_blank);
        let rest = line.text.chars().skip(marker_end).collect::<String>();
        if next_blank && py_strip(&rest).is_empty() {
            // An empty comment, which does not swallow an indented block that
            // follows the blank line ("a tiny but practical wart").
            let span = Span::new(line.start, line.end);
            let nodes = self.text_element(NodeKind::Comment, "", span);
            return Construct::Done(nodes.into_iter().collect(), true);
        }
        let (block, _, _, blank_finish) = self.get_indented(m, false, None, Some(marker_end));
        let lines = self.lines(block);
        let len = lines.len() - lines.iter().rev().take_while(|l| l.is_blank()).count();
        let lines = lines.get(..len).unwrap_or_default();
        let text = super::join_lines(lines);
        let span = Span::new(line.start, lines_span(lines).end.max(line.end));
        let nodes = self.text_element(NodeKind::Comment, &text, span);
        Construct::Done(nodes.into_iter().collect(), blank_finish)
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
    }
}
