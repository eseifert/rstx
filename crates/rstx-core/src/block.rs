// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Block-level parser.
//!
//! **M0 placeholder.** It only recognises paragraphs (runs of non-blank lines).
//! The real parser (M1) is a line-based state machine with an explicit stack
//! instead of recursion, so deeply nested input cannot overflow the call stack.
//! It will handle sections, lists, field and option lists, literal, line and
//! doctest blocks, block quotes, grid and simple tables, and explicit markup.

use crate::inline;
use crate::lines::Line;
use crate::tree::{Document, NodeId, NodeKind, Span};

/// Parses `lines` into body elements appended to `parent`.
pub(crate) fn parse_body(doc: &mut Document, parent: NodeId, lines: &[Line<'_>]) {
    let mut rest = lines;
    loop {
        // Skip blank lines between blocks.
        let first = rest
            .iter()
            .position(|l| !l.is_blank())
            .unwrap_or(rest.len());
        rest = rest.get(first..).unwrap_or_default();
        if rest.is_empty() {
            break;
        }
        let len = rest.iter().position(Line::is_blank).unwrap_or(rest.len());
        let (block, tail) = rest.split_at(len);
        if paragraph(doc, parent, block).is_none() {
            break; // node limit reached
        }
        rest = tail;
    }
}

fn paragraph(doc: &mut Document, parent: NodeId, block: &[Line<'_>]) -> Option<()> {
    let (first, last) = (block.first()?, block.last()?);
    let span = Span::new(first.start, last.end);
    let para = doc.append(parent, NodeKind::Paragraph, span)?;
    inline::parse_text(doc, para, block)
}
