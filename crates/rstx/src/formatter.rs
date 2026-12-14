// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Formatting: changes to the source that keep the document as it is.
//!
//! The formatter edits the source rather than writing the tree anew, which
//! would lose what leaves no node (`include`, `role`, `default-role`,
//! comments' layout, the markup chosen) and change every line. It makes
//! section titles' underlines as long as their titles (and over- and
//! underlines as long as the longer of them and the title), removes
//! whitespace at the ends of lines, and ends the text with one line end.
//! [`format()`] parses the result and refuses it unless its tree equals the
//! original's apart from system messages (those the formatting fixes); the
//! language server and `rstx fmt` format with it.
//!
//! ```
//! use rstx::formatter::{FormatOptions, format};
//!
//! let src = "Title\n====\n\nText.  \n";
//! let formatted = format(src, &rstx::ParseOptions::default(), &FormatOptions::default())?;
//! assert_eq!(formatted, "Title\n=====\n\nText.\n");
//! # Ok::<(), rstx::formatter::FormatError>(())
//! ```

use std::fmt;
use std::ops::Range;

use crate::{AttrValue, Document, Host, InputError, NodeId, NodeKind, ParseOptions};

/// What the formatter changes; all of it by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormatOptions {
    /// Remove whitespace at the ends of lines.
    pub trim_trailing_whitespace: bool,
    /// End the text with exactly one line end (unless it is empty).
    pub final_newline: bool,
    /// Make the adornments of section titles as long as their titles.
    pub titles: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        FormatOptions {
            trim_trailing_whitespace: true,
            final_newline: true,
            titles: true,
        }
    }
}

/// A change of the source: the bytes of `range` become `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Edit {
    /// The byte range of the source that is replaced.
    pub range: Range<usize>,
    /// The new text.
    pub text: String,
}

/// Why [`format()`] gives no result.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormatError {
    /// The parser refused the input.
    Input(InputError),
    /// The formatted text would parse to another document, so the source
    /// is left as it is (a bug of the formatter, reported as an error).
    Changed,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::Input(e) => e.fmt(f),
            FormatError::Changed => {
                f.write_str("the formatted text would parse to another document")
            }
        }
    }
}

impl std::error::Error for FormatError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FormatError::Input(e) => Some(e),
            FormatError::Changed => None,
        }
    }
}

impl From<InputError> for FormatError {
    fn from(e: InputError) -> Self {
        FormatError::Input(e)
    }
}

/// Formats `src`, parsed with `opts`: the formatted text, the same as `src`
/// if it needs no change.
///
/// # Errors
///
/// [`FormatError::Input`] if the parser refuses `src`, and
/// [`FormatError::Changed`] if the formatted text would parse to another
/// document.
pub fn format(
    src: &str,
    opts: &ParseOptions,
    options: &FormatOptions,
) -> Result<String, FormatError> {
    format_with(src, opts, &Host::default(), options)
}

/// Formats `src` as [`format()`] does, parsed with what the host supplies
/// (such as the files that `include` reads, whose content is part of both
/// trees that are compared).
///
/// # Errors
///
/// As [`format()`].
pub fn format_with(
    src: &str,
    opts: &ParseOptions,
    host: &Host<'_>,
    options: &FormatOptions,
) -> Result<String, FormatError> {
    let doc = crate::parse_with(src, opts, host)?;
    let edits = edits(&doc, options);
    if edits.is_empty() {
        return Ok(src.to_owned());
    }
    let formatted = apply(src, &edits);
    let again = crate::parse_with(&formatted, opts, host)?;
    if same_tree(&doc, &again) {
        Ok(formatted)
    } else {
        Err(FormatError::Changed)
    }
}

/// The edits that format `doc`'s source ([`Document::source`]): byte
/// ranges and their new text, in order and not overlapping. Apply them with
/// [`apply`], and keep the result only if it parses to the same document
/// ([`same_tree`]), as [`format()`] does.
pub fn edits(doc: &Document, options: &FormatOptions) -> Vec<Edit> {
    let text = doc.source();
    let lines = lines(text);
    let mut new_lines: Vec<Option<String>> = vec![None; lines.len()];
    if options.titles {
        for (i, new) in titles(doc, &lines) {
            if let Some(slot) = new_lines.get_mut(i) {
                *slot = Some(new);
            }
        }
    }
    let mut out = Vec::new();
    for (i, &(start, end)) in lines.iter().enumerate() {
        let old = text.get(start..end).unwrap_or_default();
        let mut new = new_lines.get_mut(i).and_then(Option::take);
        if options.trim_trailing_whitespace {
            let current = new.as_deref().unwrap_or(old);
            let trimmed = current.trim_end_matches([' ', '\t']);
            if trimmed.len() != current.len() {
                new = Some(trimmed.to_owned());
            }
        }
        if let Some(new) = new.filter(|n| n != old) {
            out.push(Edit {
                range: start..end,
                text: new,
            });
        }
    }
    if options.final_newline {
        // The text's end: one line end after the last line with text.
        let last = lines
            .iter()
            .rposition(|&(s, e)| text.get(s..e).is_some_and(|l| !l.trim().is_empty()));
        if let Some(&(_, end)) = last.and_then(|i| lines.get(i)) {
            let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if text.get(end..) != Some(newline) {
                out.retain(|e| e.range.start <= end);
                out.push(Edit {
                    range: end..text.len(),
                    text: newline.to_owned(),
                });
            }
        }
    }
    out
}

/// `text` with `edits` (in order, not overlapping) applied.
pub fn apply(text: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for edit in edits {
        out.push_str(text.get(at..edit.range.start).unwrap_or_default());
        out.push_str(&edit.text);
        at = edit.range.end;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    out
}

/// The lines of `text`: their byte ranges without line ends.
fn lines(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        out.push((start, start + content.len()));
        start += line.len();
    }
    out
}

/// Whether `line` is a section adornment: one punctuation character
/// repeated.
fn is_adornment(line: &str) -> bool {
    let mut chars = line.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_punctuation() && line.len() > 1 && chars.all(|d| d == c))
}

/// The new adornment lines of the section titles: line indices (into
/// [`lines`]) and their new text.
fn titles(doc: &Document, lines: &[(usize, usize)]) -> Vec<(usize, String)> {
    let text = doc.source();
    let mut out = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        stack.extend(doc.children(id));
        let Some(node) = doc.get(id) else {
            continue;
        };
        // Section titles; the document's title and subtitle were ones.
        let parent = node
            .parent()
            .and_then(|p| doc.get(p))
            .map(crate::Node::kind);
        let title = match node.kind() {
            NodeKind::Title => matches!(parent, Some(NodeKind::Section | NodeKind::Document)),
            NodeKind::Subtitle => parent == Some(NodeKind::Document),
            _ => false,
        };
        if !title {
            continue;
        }
        let span = node.span();
        let first = lines.partition_point(|&(_, end)| end < span.start);
        let line = |i: usize| -> Option<&str> {
            let &(start, end) = lines.get(i)?;
            text.get(start..end)
        };
        let Some(&(first_start, _)) = lines.get(first) else {
            continue;
        };
        if first_start != span.start {
            continue;
        }
        let (Some(a), Some(b), c) = (line(first), line(first + 1), line(first + 2)) else {
            continue;
        };
        let a = a.trim_end_matches([' ', '\t']);
        let b = b.trim_end_matches([' ', '\t']);
        let c = c.map(|c| c.trim_end_matches([' ', '\t']));
        let within = |i: usize| lines.get(i).is_some_and(|&(_, end)| end <= span.end);
        match c {
            // Overline, title and underline.
            Some(c) if within(first + 2) && is_adornment(a) && a == c && !b.contains('\t') => {
                let Some(ch) = a.chars().next() else {
                    continue;
                };
                let width = a.chars().count().max(crate::column_width(b));
                let new: String = std::iter::repeat_n(ch, width).collect();
                if new != a {
                    out.push((first, new.clone()));
                    out.push((first + 2, new));
                }
            }
            // Title and underline.
            _ if within(first + 1) && is_adornment(b) && !a.contains('\t') => {
                let Some(ch) = b.chars().next() else {
                    continue;
                };
                // A title of one character needs an adornment of two.
                let width = crate::column_width(a).max(2);
                let new: String = std::iter::repeat_n(ch, width).collect();
                if new != b {
                    out.push((first + 1, new));
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether an attribute value names a system message or problematic
/// node, whose numbers change when messages go.
fn is_message_id(value: &str) -> bool {
    value.starts_with("system-message-") || value.starts_with("problematic-")
}

/// The attributes of a node to compare.
fn compared(value: &AttrValue) -> AttrValue {
    match value {
        AttrValue::List(items) => AttrValue::List(
            items
                .iter()
                .filter(|i| !is_message_id(i))
                .cloned()
                .collect(),
        ),
        AttrValue::Str(s) if is_message_id(s) => AttrValue::Str(String::new()),
        other => other.clone(),
    }
}

/// The nodes of `doc` in pre-order, without system messages.
fn content(doc: &Document) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if doc
            .get(id)
            .is_some_and(|n| n.kind() == NodeKind::SystemMessage)
        {
            continue;
        }
        out.push(id);
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

/// Whether two documents are the same apart from system messages and
/// source positions: the check that formatting did not change a document.
pub fn same_tree(a: &Document, b: &Document) -> bool {
    let (left, right) = (content(a), content(b));
    left.len() == right.len()
        && left.iter().zip(&right).all(|(&x, &y)| {
            let (Some(x_node), Some(y_node)) = (a.get(x), b.get(y)) else {
                return false;
            };
            let depth = |doc: &Document, mut id: NodeId| {
                let mut depth = 0;
                while let Some(parent) = doc.get(id).and_then(crate::Node::parent) {
                    depth += 1;
                    id = parent;
                }
                depth
            };
            x_node.kind() == y_node.kind()
                && x_node.text() == y_node.text()
                && depth(a, x) == depth(b, y)
                && x_node.attrs().len() == y_node.attrs().len()
                && x_node
                    .attrs()
                    .iter()
                    .zip(y_node.attrs())
                    .all(|(p, q)| p.name == q.name && compared(&p.value) == compared(&q.value))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Document {
        crate::parse(text, &ParseOptions::default()).unwrap()
    }

    fn format(text: &str) -> String {
        super::format(text, &ParseOptions::default(), &FormatOptions::default()).unwrap()
    }

    #[test]
    fn fixes_title_adornments() {
        assert_eq!(
            format("Title\n====\n\nText.  \n\n\n"),
            "Title\n=====\n\nText.\n"
        );
        assert_eq!(
            format("=====\n Long title\n=====\n\nSub\n--------\n\nText\n"),
            "===========\n Long title\n===========\n\nSub\n---\n\nText\n"
        );
        assert_eq!(format("日本語\n====\n\nx\n"), "日本語\n======\n\nx\n");
        // Literal blocks keep what looks like titles.
        let text = "::\n\n   Title\n   =\n";
        assert_eq!(format(text), text);
        // Already formatted.
        let text = "=====\nTitle\n=====\n\nA\n--\n\nText.\r\n";
        assert_eq!(format(text), text);
    }

    #[test]
    fn keeps_line_ends() {
        assert_eq!(format("A  \r\nB\r\n\r\n"), "A\r\nB\r\n");
        assert_eq!(format(""), "");
        assert_eq!(format("\n\n"), "\n\n");
    }

    /// The `.rst` files below `dir`.
    fn rst_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rst_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rst") {
                out.push(path);
            }
        }
    }

    #[test]
    fn formats_the_corpus_without_changing_it() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
        let mut files = Vec::new();
        rst_files(&root, &mut files);
        let mut changed = 0;
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let a = parse(&text);
            let edits = edits(&a, &FormatOptions::default());
            if edits.is_empty() {
                continue;
            }
            changed += 1;
            let formatted = apply(&text, &edits);
            let b = parse(&formatted);
            assert!(same_tree(&a, &b), "{}:\n{formatted}", path.display());
            assert_eq!(
                super::edits(&b, &FormatOptions::default()),
                [],
                "{}",
                path.display()
            );
        }
        assert!(changed > 0);
    }

    #[test]
    fn compares_trees() {
        let a = parse("Title\n====\n");
        let b = parse("Title\n=====\n");
        assert!(same_tree(&a, &b));
        assert!(!same_tree(&a, &parse("Title\n=====\n\nx\n")));
        assert!(!same_tree(&a, &parse("Titel\n=====\n")));
        // Too short to be an underline: a paragraph.
        assert!(!same_tree(&a, &parse("Title\n===\n")));
    }
}
