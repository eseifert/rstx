// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inline markup parser.
//!
//! **M0 placeholder.** It emits the block's text as one text node. The real
//! parser (M1) is a single pass implementing docutils' inline markup
//! recognition rules: start-string and end-string context, backslash escapes,
//! interpreted text and roles, references, and substitution references.

use crate::lines::Line;
use crate::tree::{Document, NodeId, Span};

/// Parses the text of `lines` and appends the result to `parent`.
pub(crate) fn parse_text(doc: &mut Document, parent: NodeId, lines: &[Line<'_>]) -> Option<()> {
    let (first, last) = (lines.first()?, lines.last()?);
    let mut text = String::with_capacity(last.end.saturating_sub(first.start));
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(&line.text);
    }
    doc.append_text(parent, text, Span::new(first.start, last.end))?;
    Some(())
}
