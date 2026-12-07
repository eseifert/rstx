// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' pseudo-XML format, byte for byte.
//!
//! This is the format docutils uses in its own test suite, which makes it the
//! basis of rstx's conformance tests. Rules, as in docutils:
//!
//! * each element is a start tag on its own line, indented four spaces per level;
//! * attributes are sorted by name; empty lists are left out;
//! * list values are joined with spaces, escaping `\` and space with `\`;
//! * text is not escaped; each of its lines is indented;
//! * a `pending` node lists its transform and details after its children.

use std::fmt::{self, Write};

use rstx_core::{AttrValue, Document, NodeId, NodeKind};

const INDENT: &str = "    ";

/// Writes `doc` as pseudo-XML.
///
/// # Errors
///
/// Only errors returned by `out` itself.
pub fn write(doc: &Document, out: &mut impl Write) -> fmt::Result {
    // Explicit stack instead of recursion: depth is bounded only by the tree.
    // `true` marks the end of a node, after its children.
    let mut stack = vec![(doc.root(), 0usize, false)];
    while let Some((id, level, end)) = stack.pop() {
        if end {
            write_pending(doc, id, level, out)?;
            continue;
        }
        write_node(doc, id, level, out)?;
        if doc.pending(id).is_some() {
            stack.push((id, level, true));
        }
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, level + 1, false)));
    }
    Ok(())
}

/// The internal attributes of a `pending` node (docutils'
/// `pending.pformat`).
fn write_pending(doc: &Document, id: NodeId, level: usize, out: &mut impl Write) -> fmt::Result {
    let Some(pending) = doc.pending(id) else {
        return Ok(());
    };
    let mut line = |text: &str| {
        write_indent(level + 1, out)?;
        out.write_str(text)?;
        out.write_char('\n')
    };
    line(".. internal attributes:")?;
    line(&format!(
        "     .transform: {}",
        pending.transform.docutils_name()
    ))?;
    line("     .details:")?;
    for (name, value) in &pending.details {
        line(&format!("       {name}: {value}"))?;
    }
    Ok(())
}

/// Renders `doc` as a pseudo-XML string.
pub fn to_string(doc: &Document) -> String {
    let mut s = String::new();
    // Writing into a String cannot fail.
    let _ = write(doc, &mut s);
    s
}

fn write_node(doc: &Document, id: NodeId, level: usize, out: &mut impl Write) -> fmt::Result {
    let Some(node) = doc.get(id) else {
        return Ok(());
    };
    if node.kind() == NodeKind::Text {
        for line in py_splitlines(node.text().unwrap_or_default()) {
            write_indent(level, out)?;
            out.write_str(line)?;
            out.write_char('\n')?;
        }
        return Ok(());
    }
    write_indent(level, out)?;
    out.write_char('<')?;
    out.write_str(node.kind().name())?;
    let mut attrs: Vec<_> = node.attrs().iter().collect();
    attrs.sort_by(|a, b| a.name.cmp(&b.name));
    for attr in attrs {
        match &attr.value {
            // docutils leaves out its basic list attributes when they are
            // empty (`Element.is_not_default`), but no other attributes.
            AttrValue::List(items)
                if items.is_empty()
                    && matches!(
                        attr.name.as_str(),
                        "ids" | "classes" | "names" | "dupnames" | "backrefs"
                    ) => {}
            AttrValue::List(items) => {
                write!(out, " {}=\"", attr.name)?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.write_char(' ')?;
                    }
                    for c in item.chars() {
                        if c == '\\' || c == ' ' {
                            out.write_char('\\')?;
                        }
                        out.write_char(c)?;
                    }
                }
                out.write_char('"')?;
            }
            AttrValue::Str(s) => write!(out, " {}=\"{s}\"", attr.name)?,
            AttrValue::Int(n) => write!(out, " {}=\"{n}\"", attr.name)?,
            AttrValue::Bool(b) => write!(out, " {}=\"{}\"", attr.name, u8::from(*b))?,
            // docutils' "boolean attribute".
            AttrValue::None => write!(out, " {}=\"True\"", attr.name)?,
            _ => {}
        }
    }
    out.write_str(">\n")
}

fn write_indent(level: usize, out: &mut impl Write) -> fmt::Result {
    for _ in 0..level {
        out.write_str(INDENT)?;
    }
    Ok(())
}

/// Python's `str.splitlines()` (without keeping the line ends).
fn py_splitlines(s: &str) -> impl Iterator<Item = &str> {
    let mut rest = s;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        for (i, c) in rest.char_indices() {
            let len = match c {
                '\r' if rest.get(i + 1..i + 2) == Some("\n") => 2,
                '\n'
                | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'..='\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}' => c.len_utf8(),
                _ => continue,
            };
            let line = rest.get(..i).unwrap_or_default();
            rest = rest.get(i + len..).unwrap_or_default();
            return Some(line);
        }
        let line = rest;
        rest = "";
        Some(line)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstx_core::{ParseOptions, parse};

    #[test]
    fn empty_document() {
        let doc = parse("", &ParseOptions::default()).unwrap();
        assert_eq!(to_string(&doc), "<document source=\"<string>\">\n");
    }

    #[test]
    fn paragraphs() {
        let doc = parse("a < b\nc\n\nd\n", &ParseOptions::default()).unwrap();
        assert_eq!(
            to_string(&doc),
            "<document source=\"<string>\">\n    <paragraph>\n        a < b\n        c\n    <paragraph>\n        d\n"
        );
    }

    #[test]
    fn splitlines() {
        let v: Vec<_> = py_splitlines("a\r\nb\n\nc\u{2028}").collect();
        assert_eq!(v, ["a", "b", "", "c"]);
        assert_eq!(py_splitlines("").count(), 0);
    }
}
