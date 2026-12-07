// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Formatting: changes to the source that keep the document as it is.
//!
//! The formatter edits the text rather than writing the tree anew, which
//! would lose what leaves no node (`include`, `role`, `default-role`,
//! comments' layout, the markup chosen) and change every line. It makes
//! section titles' underlines as long as their titles (and over- and
//! underlines as long as the longer of them and the title), removes
//! whitespace at the ends of lines, and ends the text with one line end.
//! The server parses the result and keeps it only if its tree equals the
//! original's apart from system messages (those the formatting fixes).

use rstx::{AttrValue, Document, NodeId, NodeKind};

use crate::analysis::Analysis;

/// What to change, from the client's formatting options.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Options {
    /// Remove whitespace at the ends of lines.
    pub(crate) trim_trailing_whitespace: bool,
    /// End the text with exactly one line end (unless it is empty).
    pub(crate) final_newline: bool,
    /// Fix the lengths of section titles' adornments.
    pub(crate) titles: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            trim_trailing_whitespace: true,
            final_newline: true,
            titles: true,
        }
    }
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
fn titles(analysis: &Analysis, lines: &[(usize, usize)]) -> Vec<(usize, String)> {
    let doc = &analysis.doc;
    let text = analysis.text.as_str();
    let mut out = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        stack.extend(doc.children(id));
        let Some(node) = doc.get(id) else {
            continue;
        };
        // Section titles; the document's title and subtitle were ones.
        let parent = node.parent().and_then(|p| doc.get(p)).map(rstx::Node::kind);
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
                let width = a.chars().count().max(rstx::column_width(b));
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
                let width = rstx::column_width(a).max(2);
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

/// The edits that format the document: byte ranges and their new text,
/// in order.
pub(crate) fn edits(analysis: &Analysis, options: Options) -> Vec<(usize, usize, String)> {
    let text = analysis.text.as_str();
    let lines = lines(text);
    let mut new_lines: Vec<Option<String>> = vec![None; lines.len()];
    if options.titles {
        for (i, new) in titles(analysis, &lines) {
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
            out.push((start, end, new));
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
                out.retain(|&(s, ..)| s <= end);
                out.push((end, text.len(), newline.to_owned()));
            }
        }
    }
    out
}

/// `text` with `edits` (in order, not overlapping) applied.
pub(crate) fn apply(text: &str, edits: &[(usize, usize, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end, new) in edits {
        out.push_str(text.get(at..*start).unwrap_or_default());
        out.push_str(new);
        at = *end;
    }
    out.push_str(text.get(at..).unwrap_or_default());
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
/// source positions.
pub(crate) fn same(a: &Document, b: &Document) -> bool {
    let (left, right) = (content(a), content(b));
    left.len() == right.len()
        && left.iter().zip(&right).all(|(&x, &y)| {
            let (Some(x_node), Some(y_node)) = (a.get(x), b.get(y)) else {
                return false;
            };
            let depth = |doc: &Document, mut id: NodeId| {
                let mut depth = 0;
                while let Some(parent) = doc.get(id).and_then(rstx::Node::parent) {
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
    use crate::index::{Encoding, LineIndex};

    fn analysis(text: &str) -> Analysis {
        let doc = rstx::parse(text, &rstx::ParseOptions::default()).unwrap();
        let index = LineIndex::new(text, Encoding::Utf8);
        Analysis {
            text: text.to_owned(),
            doc,
            index,
        }
    }

    fn format(text: &str) -> String {
        let a = analysis(text);
        let formatted = apply(text, &edits(&a, Options::default()));
        assert!(same(&a.doc, &analysis(&formatted).doc), "{formatted}");
        formatted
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
            let a = analysis(&text);
            let edits = edits(&a, Options::default());
            if edits.is_empty() {
                continue;
            }
            changed += 1;
            let formatted = apply(&text, &edits);
            let b = analysis(&formatted);
            assert!(same(&a.doc, &b.doc), "{}:\n{formatted}", path.display());
            assert_eq!(
                super::edits(&b, Options::default()),
                [],
                "{}",
                path.display()
            );
        }
        assert!(changed > 0);
    }

    #[test]
    fn compares_trees() {
        let a = analysis("Title\n====\n");
        let b = analysis("Title\n=====\n");
        assert!(same(&a.doc, &b.doc));
        assert!(!same(&a.doc, &analysis("Title\n=====\n\nx\n").doc));
        assert!(!same(&a.doc, &analysis("Titel\n=====\n").doc));
        // Too short to be an underline: a paragraph.
        assert!(!same(&a.doc, &analysis("Title\n===\n").doc));
    }
}
