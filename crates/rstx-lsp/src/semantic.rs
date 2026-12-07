// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Semantic tokens: the markup the parser recognised, so that an editor
//! highlights what rstx parses rather than what a pattern guesses.
//!
//! Tokens come from the spans of the tree's nodes: directive names and
//! options, role names, references, targets and their names, footnote and
//! citation labels, substitution definitions, inline literals, comments
//! and field names. Each is painted over the characters of its span, the
//! shorter over the longer, so that a role's name inside a reference wins;
//! the painted runs of each line are the tokens.

use lsp_types::{SemanticToken, SemanticTokenModifier, SemanticTokenType, SemanticTokensLegend};
use rstx::{AttrValue, NodeId, NodeKind};

use crate::analysis::Analysis;

/// The token types, in the order of the legend.
const TYPES: [SemanticTokenType; 6] = [
    SemanticTokenType::MACRO,
    SemanticTokenType::PROPERTY,
    SemanticTokenType::FUNCTION,
    SemanticTokenType::VARIABLE,
    SemanticTokenType::STRING,
    SemanticTokenType::COMMENT,
];

/// The indices of [`TYPES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Type {
    /// A directive's name.
    Directive = 0,
    /// A directive's option or a field's name.
    Property = 1,
    /// A role's name.
    Role = 2,
    /// A reference, target, label or substitution.
    Name = 3,
    /// An inline literal.
    Literal = 4,
    Comment = 5,
}

/// The bit of the `declaration` modifier.
const DECLARATION: u8 = 1;

/// The legend the server announces.
pub(crate) fn legend() -> SemanticTokensLegend {
    SemanticTokensLegend {
        token_types: TYPES.to_vec(),
        token_modifiers: vec![SemanticTokenModifier::DECLARATION],
    }
}

/// A token before painting: a byte range, its type and modifiers.
struct Paint {
    start: usize,
    end: usize,
    kind: Type,
    modifiers: u8,
}

/// Whether `c` may be part of a directive, option or role name.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '+')
}

/// The length of the name at the start of `text`, without trailing colons
/// (a role name ends at the colon before its backquote).
fn name_len(text: &str) -> usize {
    let len: usize = text
        .chars()
        .take_while(|&c| is_name_char(c))
        .map(char::len_utf8)
        .sum();
    text.get(..len).map_or(0, |n| n.trim_end_matches(':').len())
}

/// The end of a field or option name that starts after the colon at the
/// start of `text`: the next colon followed by whitespace or the end, not
/// escaped.
fn field_name_end(line: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in line.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            ':' => {
                let after = line.get(i + 1..)?;
                if after.is_empty() || after.starts_with(char::is_whitespace) {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The tokens of the markup that starts at `start`: an explicit markup
/// block (`.. `), a role (`:name:`) or a field name.
struct Collector<'a> {
    text: &'a str,
    paints: Vec<Paint>,
}

impl Collector<'_> {
    fn paint(&mut self, start: usize, end: usize, kind: Type, modifiers: u8) {
        if start < end && end <= self.text.len() {
            self.paints.push(Paint {
                start,
                end,
                kind,
                modifiers,
            });
        }
    }

    /// A node of `kind` with the source `start..end`; `xref`: whether it
    /// is a cross-reference (resolved or not).
    fn node(&mut self, kind: NodeKind, start: usize, end: usize, xref: bool) {
        let Some(source) = self.text.get(start..end) else {
            return;
        };
        match kind {
            NodeKind::Comment => self.paint(start, end, Type::Comment, 0),
            NodeKind::Literal if !xref => self.paint(start, end, Type::Literal, 0),
            _ if xref => self.paint(start, end, Type::Name, 0),
            NodeKind::Reference
            | NodeKind::FootnoteReference
            | NodeKind::CitationReference
            | NodeKind::PendingXref => self.paint(start, end, Type::Name, 0),
            // An inline target, `` _`name` ``.
            NodeKind::Target if source.starts_with("_`") => {
                self.paint(start, end, Type::Name, DECLARATION);
            }
            NodeKind::FieldName if source.starts_with(':') => {
                if let Some(end) = field_name_end(source.lines().next().unwrap_or_default()) {
                    self.paint(start, start + end, Type::Property, 0);
                }
            }
            _ => {}
        }
        // Literal text has no markup.
        let literal = matches!(
            kind,
            NodeKind::Comment
                | NodeKind::LiteralBlock
                | NodeKind::DoctestBlock
                | NodeKind::MathBlock
                | NodeKind::Raw
        );
        if literal {
            return;
        }
        if source.starts_with(':') || source.ends_with(':') {
            self.role(start, source);
        }
        if let Some(rest) = source.strip_prefix("..")
            && rest.starts_with([' ', '\t'])
        {
            self.explicit(start, source);
        }
    }

    /// The role names of interpreted text with the source `source` at
    /// `start`: `:name:` before or after the backquotes.
    fn role(&mut self, start: usize, source: &str) {
        if let Some(rest) = source.strip_prefix(':') {
            let len = name_len(rest);
            if len > 0 && rest.get(len..).is_some_and(|r| r.starts_with(":`")) {
                self.paint(start, start + len + 2, Type::Role, 0);
            }
        }
        if let Some(rest) = source.strip_suffix(':')
            && let Some(colon) = rest.rfind("`:")
        {
            let name = rest.get(colon + 2..).unwrap_or_default();
            if !name.is_empty() && name_len(name) == name.len() {
                self.paint(start + colon + 1, start + source.len(), Type::Role, 0);
            }
        }
    }

    /// An explicit markup block with the source `source` at `start`.
    fn explicit(&mut self, start: usize, source: &str) {
        let first = source.lines().next().unwrap_or_default();
        let after = first.get(2..).unwrap_or_default();
        let mut at = 2 + after.len() - after.trim_start().len();
        let rest = first.get(at..).unwrap_or_default();
        if let Some(name) = rest.strip_prefix('_') {
            // `.. _name:`, `` .. _`name`: ``, `.. __:`
            let len = match name.strip_prefix('`') {
                Some(quoted) => quoted.find('`').map_or(0, |i| i + 2),
                None => field_name_end(&format!(":{name}")).map_or(0, |e| e - 2),
            };
            self.paint(start + at, start + at + 1 + len, Type::Name, DECLARATION);
            return;
        }
        if rest.starts_with('[') {
            if let Some(close) = rest.find(']') {
                self.paint(start + at, start + at + close + 1, Type::Name, DECLARATION);
            }
            return;
        }
        if rest.starts_with('|') {
            // `.. |name| directive::`
            let Some(close) = rest.get(1..).and_then(|r| r.find('|')) else {
                return;
            };
            self.paint(start + at, start + at + close + 2, Type::Name, DECLARATION);
            let after = rest.get(close + 2..).unwrap_or_default();
            at += close + 2 + after.len() - after.trim_start().len();
        }
        let rest = first.get(at..).unwrap_or_default();
        let len = name_len(rest);
        let directive = rest
            .get(len..)
            .is_some_and(|r| r.trim_start_matches(' ').starts_with("::"));
        if len == 0 || !directive {
            return;
        }
        self.paint(start + at, start + at + len, Type::Directive, 0);
        // The options: lines starting with `:` up to the first blank line.
        let mut offset = start + first.len();
        for line in source
            .get(first.len()..)
            .unwrap_or_default()
            .split_inclusive('\n')
        {
            let content = line.trim_end_matches(['\n', '\r']);
            if offset > start + first.len() && content.trim().is_empty() {
                break;
            }
            let trimmed = content.trim_start();
            let indent = content.len() - trimmed.len();
            if trimmed.starts_with(':')
                && let Some(end) = field_name_end(trimmed)
            {
                let from = offset + indent;
                self.paint(from, from + end, Type::Property, 0);
            }
            offset += line.len();
        }
    }
}

/// The semantic tokens of the document.
pub(crate) fn tokens(analysis: &Analysis) -> Vec<SemanticToken> {
    let doc = &analysis.doc;
    let text = analysis.text.as_str();
    let mut collector = Collector {
        text,
        paints: Vec::new(),
    };
    let mut stack: Vec<NodeId> = vec![doc.root()];
    while let Some(id) = stack.pop() {
        stack.extend(doc.children(id));
        let Some(node) = doc.get(id) else {
            continue;
        };
        if id == doc.root() || node.kind() == NodeKind::Text {
            continue;
        }
        let span = node.span();
        let xref = matches!(node.attr("classes"), Some(AttrValue::List(c)) if c.iter().any(|c| c == "xref"));
        collector.node(node.kind(), span.start, span.end, xref);
    }
    // Paint the longer tokens first, so that shorter ones inside them win.
    let mut paints = collector.paints;
    paints.sort_by_key(|p| std::cmp::Reverse(p.end - p.start));
    // Per byte: 0 for none, else the type plus one and the modifiers.
    let mut canvas = vec![(0_u8, 0_u8); text.len()];
    for paint in paints {
        if let Some(bytes) = canvas.get_mut(paint.start..paint.end) {
            bytes.fill((paint.kind as u8 + 1, paint.modifiers));
        }
    }
    let mut out = Vec::new();
    let (mut last_line, mut last_start) = (0_u32, 0_u32);
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let mut runs = Vec::new();
        let mut i = 0;
        while i < content.len() {
            let paint = canvas.get(line_start + i).copied().unwrap_or_default();
            let mut j = i + 1;
            while j < content.len() && canvas.get(line_start + j).copied() == Some(paint) {
                j += 1;
            }
            if paint.0 != 0 {
                // Without the whitespace at either end.
                let run = content.get(i..j).unwrap_or_default();
                let lead = run.len() - run.trim_start().len();
                let trimmed = run.trim();
                if !trimmed.is_empty() {
                    runs.push((line_start + i + lead, trimmed.len(), paint));
                }
            }
            i = j;
        }
        for (start, len, (kind, modifiers)) in runs {
            let from = analysis.index.position(text, start);
            let to = analysis.index.position(text, start + len);
            let delta_line = from.line - last_line;
            let delta_start = if delta_line == 0 {
                from.character - last_start
            } else {
                from.character
            };
            out.push(SemanticToken {
                delta_line,
                delta_start,
                length: to.character.saturating_sub(from.character),
                token_type: u32::from(kind - 1),
                token_modifiers_bitset: u32::from(modifiers),
            });
            (last_line, last_start) = (from.line, from.character);
        }
        line_start += line.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{Encoding, LineIndex};

    /// The tokens of `text` as (line, column, text, type, modifiers).
    fn decoded(text: &str) -> Vec<(u32, u32, String, Type, u8)> {
        let mut opts = rstx::ParseOptions::default();
        opts.dialect = rstx::Dialect::SphinxSubset;
        let doc = rstx::parse(text, &opts).unwrap();
        let index = LineIndex::new(text, Encoding::Utf8);
        let analysis = Analysis {
            text: text.to_owned(),
            doc,
            index,
        };
        let lines: Vec<&str> = text.lines().collect();
        let (mut line, mut column) = (0, 0);
        let types = [
            Type::Directive,
            Type::Property,
            Type::Role,
            Type::Name,
            Type::Literal,
            Type::Comment,
        ];
        tokens(&analysis)
            .into_iter()
            .map(|t| {
                if t.delta_line > 0 {
                    column = 0;
                }
                line += t.delta_line;
                column += t.delta_start;
                let l = lines[line as usize];
                let s = &l[column as usize..(column + t.length) as usize];
                (
                    line,
                    column,
                    s.to_owned(),
                    types[t.token_type as usize],
                    t.token_modifiers_bitset as u8,
                )
            })
            .collect()
    }

    #[test]
    fn tokens_of_markup() {
        let text = "\
.. _label:

See :ref:`label`, ``lit``, `ref <http://x.org>`_ and [#f]_.

.. [#f] Foot.

.. |sub| image:: a.png
   :alt: A

.. note:: Text
   :class: x

.. a comment
   on two lines

:field: value

::

   .. note:: literal
";
        let tokens = decoded(text);
        let expected = [
            (0, 3, "_label", Type::Name, DECLARATION),
            (2, 4, ":ref:", Type::Role, 0),
            (2, 9, "`label`", Type::Name, 0),
            (2, 18, "``lit``", Type::Literal, 0),
            (2, 27, "`ref <http://x.org>`_", Type::Name, 0),
            (2, 53, "[#f]_", Type::Name, 0),
            (4, 3, "[#f]", Type::Name, DECLARATION),
            (6, 3, "|sub|", Type::Name, DECLARATION),
            (6, 9, "image", Type::Directive, 0),
            (7, 3, ":alt:", Type::Property, 0),
            (9, 3, "note", Type::Directive, 0),
            (10, 3, ":class:", Type::Property, 0),
            (12, 0, ".. a comment", Type::Comment, 0),
            (13, 3, "on two lines", Type::Comment, 0),
            (15, 0, ":field:", Type::Property, 0),
        ];
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(l, c, s, t, m)| (l, c, s.to_owned(), t, m))
            .collect();
        assert_eq!(tokens, expected);
    }
}
