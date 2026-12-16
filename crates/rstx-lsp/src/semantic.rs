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
//!
//! The code of literal blocks in a language (`code-block`, `code`, a
//! `highlight` directive's language for `::` blocks) and of doctest blocks
//! gets the tokens of rubricator's lexer for it, mapped onto the standard
//! token types, so that editors highlight it as rstx's writers do.

use lsp_types::{SemanticToken, SemanticTokenModifier, SemanticTokenType, SemanticTokensLegend};
use rstx::{AttrValue, Node, NodeId, NodeKind};
use rubricator::{Lexer, Token};

use crate::analysis::{Analysis, astext};

/// The token types, in the order of the legend.
const TYPES: [SemanticTokenType; 14] = [
    SemanticTokenType::MACRO,
    SemanticTokenType::PROPERTY,
    SemanticTokenType::FUNCTION,
    SemanticTokenType::VARIABLE,
    SemanticTokenType::STRING,
    SemanticTokenType::COMMENT,
    SemanticTokenType::KEYWORD,
    SemanticTokenType::NUMBER,
    SemanticTokenType::OPERATOR,
    SemanticTokenType::TYPE,
    SemanticTokenType::CLASS,
    SemanticTokenType::NAMESPACE,
    SemanticTokenType::DECORATOR,
    SemanticTokenType::REGEXP,
];

/// The indices of [`TYPES`]. The first six are the markup's; code uses
/// them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A directive's name; in code, a preprocessor directive.
    Macro = 0,
    /// A directive's option or a field's name; in code, an attribute.
    Property = 1,
    /// A role's name; in code, a function.
    Function = 2,
    /// A reference, target, label or substitution; in code, a variable.
    Variable = 3,
    /// An inline literal; in code, a string.
    String = 4,
    Comment = 5,
    Keyword = 6,
    Number = 7,
    Operator = 8,
    Type = 9,
    Class = 10,
    Namespace = 11,
    Decorator = 12,
    Regexp = 13,
}

/// The bits of the modifiers, in the order of the legend.
const DECLARATION: u8 = 1;
const READONLY: u8 = 2;
const DEFAULT_LIBRARY: u8 = 4;

/// The legend the server announces.
pub(crate) fn legend() -> SemanticTokensLegend {
    SemanticTokensLegend {
        token_types: TYPES.to_vec(),
        token_modifiers: vec![
            SemanticTokenModifier::DECLARATION,
            SemanticTokenModifier::READONLY,
            SemanticTokenModifier::DEFAULT_LIBRARY,
        ],
    }
}

/// A token before painting: a byte range, its type and modifiers.
struct Paint {
    start: usize,
    end: usize,
    kind: Kind,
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
    fn paint(&mut self, start: usize, end: usize, kind: Kind, modifiers: u8) {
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
            NodeKind::Comment => self.paint(start, end, Kind::Comment, 0),
            NodeKind::Literal if !xref => self.paint(start, end, Kind::String, 0),
            _ if xref => self.paint(start, end, Kind::Variable, 0),
            NodeKind::Reference
            | NodeKind::FootnoteReference
            | NodeKind::CitationReference
            | NodeKind::PendingXref => self.paint(start, end, Kind::Variable, 0),
            // An inline target, `` _`name` ``.
            NodeKind::Target if source.starts_with("_`") => {
                self.paint(start, end, Kind::Variable, DECLARATION);
            }
            NodeKind::FieldName if source.starts_with(':') => {
                if let Some(end) = field_name_end(source.lines().next().unwrap_or_default()) {
                    self.paint(start, start + end, Kind::Property, 0);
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
                self.paint(start, start + len + 2, Kind::Function, 0);
            }
        }
        if let Some(rest) = source.strip_suffix(':')
            && let Some(colon) = rest.rfind("`:")
        {
            let name = rest.get(colon + 2..).unwrap_or_default();
            if !name.is_empty() && name_len(name) == name.len() {
                self.paint(start + colon + 1, start + source.len(), Kind::Function, 0);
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
            self.paint(
                start + at,
                start + at + 1 + len,
                Kind::Variable,
                DECLARATION,
            );
            return;
        }
        if rest.starts_with('[') {
            if let Some(close) = rest.find(']') {
                self.paint(
                    start + at,
                    start + at + close + 1,
                    Kind::Variable,
                    DECLARATION,
                );
            }
            return;
        }
        if rest.starts_with('|') {
            // `.. |name| directive::`
            let Some(close) = rest.get(1..).and_then(|r| r.find('|')) else {
                return;
            };
            self.paint(
                start + at,
                start + at + close + 2,
                Kind::Variable,
                DECLARATION,
            );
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
        self.paint(start + at, start + at + len, Kind::Macro, 0);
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
                self.paint(from, from + end, Kind::Property, 0);
            }
            offset += line.len();
        }
    }
}

impl Collector<'_> {
    /// The tokens of the code in `node`, a literal or doctest block whose
    /// source is `start..end`, if its language has a lexer.
    fn code(&mut self, node: &Node, code: &str, start: usize, end: usize) {
        let Some(lexer) = code_lexer(node, code) else {
            return;
        };
        let Some(lines) = code_lines(self.text, start, end, code) else {
            return;
        };
        // The offsets in `code` where its lines start.
        let mut line_starts = vec![0];
        line_starts.extend(code.match_indices('\n').map(|(i, _)| i + 1));
        // The lexer drops line ends at the start.
        let mut at = code.len() - code.trim_start_matches('\n').len();
        for (token, piece) in lexer.highlight(code).iter() {
            // Past the end only the line end the lexer adds.
            if code.get(at..at + piece.len()) != Some(piece) {
                break;
            }
            if let Some((kind, modifiers)) = code_type(token) {
                let mut from = at;
                for part in piece.split('\n') {
                    let line = line_starts.partition_point(|&s| s <= from) - 1;
                    if let (Some(&source), Some(&line_start)) =
                        (lines.get(line), line_starts.get(line))
                    {
                        let begin = source + from - line_start;
                        self.paint(begin, begin + part.len(), kind, modifiers);
                    }
                    from += part.len() + 1;
                }
            }
            at += piece.len();
        }
    }
}

/// The lexer of the code in `node`: Python sessions for a doctest block,
/// otherwise the language of a literal block, Sphinx's `language` attribute
/// or docutils' classes `code LANGUAGE`, as rstx's highlighting picks it.
fn code_lexer(node: &Node, code: &str) -> Option<Lexer> {
    if node.kind() == NodeKind::DoctestBlock {
        return Lexer::by_name("pycon");
    }
    let language = match (node.attr("language"), node.attr("classes")) {
        (Some(AttrValue::Str(language)), _) => language.as_str(),
        (_, Some(AttrValue::List(classes))) if classes.first().is_some_and(|c| c == "code") => {
            classes.get(1)?.as_str()
        }
        _ => return None,
    };
    let language = match language {
        "py" | "python" | "py3" | "python3" | "default" if code.starts_with(">>>") => "pycon",
        "py" | "python" | "py3" | "python3" | "default" => "python",
        "pycon3" => "pycon",
        "none" => return None,
        "guess" => return Lexer::guess(code),
        language => language,
    };
    Lexer::by_name(language)
}

/// Where each line of `code`, the text of a node whose source is
/// `start..end` in `text`, starts in `text`. The code is the end of the
/// source (a literal block, or a directive's content after its options),
/// each line indented, so the lines are matched from the end; `None` if
/// one does not match, as for code read from a file.
fn code_lines(text: &str, start: usize, end: usize, code: &str) -> Option<Vec<usize>> {
    let source = text.get(start..end)?;
    let mut offset = start;
    let mut sources = Vec::new();
    for line in source.split_inclusive('\n') {
        sources.push((offset, line.trim_end()));
        offset += line.len();
    }
    while sources.last().is_some_and(|(_, line)| line.is_empty()) {
        sources.pop();
    }
    let code_lines: Vec<&str> = code.trim_end_matches('\n').split('\n').collect();
    let mut starts = vec![0; code_lines.len()];
    for (i, line) in code_lines.iter().enumerate().rev() {
        let (offset, source) = sources.pop()?;
        let indent = source.strip_suffix(line.trim_end())?;
        if !indent.chars().all(char::is_whitespace) {
            return None;
        }
        *starts.get_mut(i)? = offset + indent.len();
    }
    Some(starts)
}

/// The token type of a Pygments token type, by its name's parts
/// (`literal.string.double`); `None` for those editors leave plain, such
/// as punctuation, plain names and text.
fn code_type(token: Token) -> Option<(Kind, u8)> {
    let mut parts = token.long_classes();
    let (first, second, third) = (parts.next()?, parts.next(), parts.next());
    Some(match (first, second) {
        ("keyword", Some("type")) => (Kind::Type, 0),
        ("keyword", _) | ("operator", Some("word")) | ("name", Some("tag")) => (Kind::Keyword, 0),
        ("name", Some("function")) => (Kind::Function, 0),
        ("name", Some("builtin")) if third == Some("pseudo") => (Kind::Variable, DEFAULT_LIBRARY),
        ("name", Some("builtin")) => (Kind::Function, DEFAULT_LIBRARY),
        ("name", Some("class" | "exception")) => (Kind::Class, 0),
        ("name", Some("namespace")) => (Kind::Namespace, 0),
        ("name", Some("decorator")) => (Kind::Decorator, 0),
        ("name", Some("attribute" | "property")) => (Kind::Property, 0),
        ("name", Some("variable")) => (Kind::Variable, 0),
        ("name", Some("constant")) => (Kind::Variable, READONLY),
        ("literal", Some("string")) if third == Some("regex") => (Kind::Regexp, 0),
        ("literal", Some("string")) => (Kind::String, 0),
        ("literal", Some("number")) => (Kind::Number, 0),
        ("comment", Some("preproc" | "preprocfile")) => (Kind::Macro, 0),
        ("comment", _) => (Kind::Comment, 0),
        ("operator", _) => (Kind::Operator, 0),
        _ => return None,
    })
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
        if matches!(node.kind(), NodeKind::LiteralBlock | NodeKind::DoctestBlock) {
            let code = astext(doc, id);
            // The span of a directive's literal block (`code-block`)
            // includes the directive; that of a `::` block is the code.
            let source = text.get(span.start..span.end).unwrap_or_default();
            let first = source.lines().next().unwrap_or_default();
            if source.starts_with(".. ") && !code.starts_with(first) {
                collector.explicit(span.start, source);
            }
            collector.code(node, &code, span.start, span.end);
        }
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
    fn decoded(text: &str) -> Vec<(u32, u32, String, Kind, u8)> {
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
            Kind::Macro,
            Kind::Property,
            Kind::Function,
            Kind::Variable,
            Kind::String,
            Kind::Comment,
            Kind::Keyword,
            Kind::Number,
            Kind::Operator,
            Kind::Type,
            Kind::Class,
            Kind::Namespace,
            Kind::Decorator,
            Kind::Regexp,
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
            (0, 3, "_label", Kind::Variable, DECLARATION),
            (2, 4, ":ref:", Kind::Function, 0),
            (2, 9, "`label`", Kind::Variable, 0),
            (2, 18, "``lit``", Kind::String, 0),
            (2, 27, "`ref <http://x.org>`_", Kind::Variable, 0),
            (2, 53, "[#f]_", Kind::Variable, 0),
            (4, 3, "[#f]", Kind::Variable, DECLARATION),
            (6, 3, "|sub|", Kind::Variable, DECLARATION),
            (6, 9, "image", Kind::Macro, 0),
            (7, 3, ":alt:", Kind::Property, 0),
            (9, 3, "note", Kind::Macro, 0),
            (10, 3, ":class:", Kind::Property, 0),
            (12, 0, ".. a comment", Kind::Comment, 0),
            (13, 3, "on two lines", Kind::Comment, 0),
            (15, 0, ":field:", Kind::Property, 0),
            // No markup in a literal block: Python, Sphinx's default.
            (19, 3, "..", Kind::Operator, 0),
        ];
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(l, c, s, t, m)| (l, c, s.to_owned(), t, m))
            .collect();
        assert_eq!(tokens, expected);
    }

    #[test]
    fn tokens_of_code() {
        let text = "\
.. code-block:: python
   :linenos:

   def f(x):  # c
       return \"s\"

.. code:: c

   int x = 1;

.. highlight:: rust

::

    fn main() {}

>>> 1
1

.. code-block:: none

   def plain(): pass

.. code-block:: nolang

   def plain(): pass
";
        let tokens = decoded(text);
        let expected = [
            (0, 3, "code-block", Kind::Macro, 0),
            (1, 3, ":linenos:", Kind::Property, 0),
            (3, 3, "def", Kind::Keyword, 0),
            (3, 7, "f", Kind::Function, 0),
            (3, 14, "# c", Kind::Comment, 0),
            (4, 7, "return", Kind::Keyword, 0),
            (4, 14, "\"s\"", Kind::String, 0),
            (6, 3, "code", Kind::Macro, 0),
            (8, 3, "int", Kind::Type, 0),
            (8, 9, "=", Kind::Operator, 0),
            (8, 11, "1", Kind::Number, 0),
            (14, 4, "fn", Kind::Keyword, 0),
            (14, 7, "main", Kind::Function, 0),
            // A doctest block is a Python session.
            (16, 4, "1", Kind::Number, 0),
            (19, 3, "code-block", Kind::Macro, 0),
            (23, 3, "code-block", Kind::Macro, 0),
        ];
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(l, c, s, t, m)| (l, c, s.to_owned(), t, m))
            .collect();
        assert_eq!(tokens, expected);
    }

    #[test]
    fn code_must_match_its_source() {
        // Code that is not the end of the source (as from a file) gets no
        // tokens.
        assert_eq!(code_lines("x\n   a = 1\n", 0, 11, "b = 2"), None);
        assert_eq!(code_lines("x\n   a = 1\n\n", 0, 12, "a = 1"), Some(vec![5]));
        assert_eq!(
            code_lines("::\n\n   a\n\n     b\n", 0, 17, "a\n\n  b"),
            Some(vec![7, 9, 13])
        );
    }
}
