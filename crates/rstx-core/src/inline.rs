// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inline markup parser.
//!
//! **Placeholder.** It emits the text as one text node. The real parser will
//! be a single pass implementing docutils' inline markup recognition rules:
//! start-string and end-string context, backslash escapes, interpreted text
//! and roles, references, and substitution references.

use crate::tree::{Document, NodeId, Span};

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
    let _ = line;
    if !text.is_empty() {
        let _ = doc.append_text(parent, text.into(), span);
    }
    Vec::new()
}
