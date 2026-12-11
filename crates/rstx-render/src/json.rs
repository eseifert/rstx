// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The document tree as JSON, in the versioned format that `docs/json.md`
//! in rstx's repository describes: every node with its type, source span,
//! attributes and children, and every diagnostic.
//!
//! ```
//! let doc = rstx_core::parse("Hi *there*\n", &Default::default()).unwrap();
//! let json = rstx_render::json::to_string(&doc);
//! assert!(json.starts_with(r#"{"schema_version":1,"document":{"type":"document""#));
//! ```
//!
//! With the `serde` feature of `rstx-core`, serializing a document with
//! `serde_json` gives the same output.

use std::fmt::{self, Write};

use rstx_core::{AttrValue, Detail, Document, NodeId, NodeKind, Span};

/// The version of the format.
pub const SCHEMA_VERSION: u32 = 1;

/// Writes `doc` as JSON.
///
/// # Errors
///
/// Only errors returned by `out` itself.
pub fn write(doc: &Document, out: &mut impl Write) -> fmt::Result {
    write!(out, "{{\"schema_version\":{SCHEMA_VERSION},\"document\":")?;
    write_tree(doc, out)?;
    out.write_str(",\"diagnostics\":[")?;
    for (i, d) in doc.diagnostics().iter().enumerate() {
        if i > 0 {
            out.write_char(',')?;
        }
        write!(out, "{{\"level\":{},\"type\":", d.level as u8)?;
        write_str(d.level.as_str(), out)?;
        out.write_str(",\"message\":")?;
        write_str(&d.message, out)?;
        out.write_str(",\"span\":")?;
        write_span(d.span, out)?;
        if let Some(line) = d.line {
            write!(out, ",\"line\":{line}")?;
        }
        if let Some(source) = &d.source {
            out.write_str(",\"source\":")?;
            write_str(source, out)?;
        }
        out.write_char('}')?;
    }
    out.write_str("]}")
}

/// Renders `doc` as a JSON string.
pub fn to_string(doc: &Document) -> String {
    let mut s = String::new();
    // Writing into a String cannot fail.
    let _ = write(doc, &mut s);
    s
}

/// Writes the nodes, with an explicit stack instead of recursion.
fn write_tree(doc: &Document, out: &mut impl Write) -> fmt::Result {
    // `None` closes the children of a node and the node.
    let mut stack = vec![Some((doc.root(), true))];
    while let Some(entry) = stack.pop() {
        let Some((id, first)) = entry else {
            out.write_str("]}")?;
            continue;
        };
        if !first {
            out.write_char(',')?;
        }
        let Some(node) = doc.get(id) else {
            continue;
        };
        out.write_str("{\"type\":")?;
        write_str(node.kind().name(), out)?;
        out.write_str(",\"span\":")?;
        write_span(node.span(), out)?;
        if node.kind() == NodeKind::Text {
            out.write_str(",\"text\":")?;
            write_str(node.text().unwrap_or_default(), out)?;
        }
        let mut attrs: Vec<_> = node
            .attrs()
            .iter()
            .filter(|a| !matches!(&a.value, AttrValue::List(items) if items.is_empty()))
            .collect();
        if !attrs.is_empty() {
            attrs.sort_by(|a, b| a.name.cmp(&b.name));
            out.write_str(",\"attributes\":{")?;
            for (i, attr) in attrs.iter().enumerate() {
                if i > 0 {
                    out.write_char(',')?;
                }
                write_str(&attr.name, out)?;
                out.write_char(':')?;
                write_value(&attr.value, out)?;
            }
            out.write_char('}')?;
        }
        if let Some(pending) = doc.pending(id) {
            out.write_str(",\"pending\":{\"transform\":")?;
            write_str(pending.transform.docutils_name(), out)?;
            out.write_str(",\"details\":{")?;
            for (i, (name, detail)) in pending.details.iter().enumerate() {
                if i > 0 {
                    out.write_char(',')?;
                }
                write_str(name, out)?;
                out.write_char(':')?;
                write_detail(detail, out)?;
            }
            out.write_str("}}")?;
        }
        let children: Vec<NodeId> = doc.children(id).collect();
        if children.is_empty() {
            out.write_char('}')?;
            continue;
        }
        out.write_str(",\"children\":[")?;
        stack.push(None);
        stack.extend(
            children
                .iter()
                .enumerate()
                .rev()
                .map(|(i, &c)| Some((c, i == 0))),
        );
    }
    Ok(())
}

fn write_span(span: Span, out: &mut impl Write) -> fmt::Result {
    write!(out, "[{},{}]", span.start, span.end)
}

fn write_value(value: &AttrValue, out: &mut impl Write) -> fmt::Result {
    match value {
        AttrValue::Str(s) => write_str(s, out),
        AttrValue::List(items) => write_list(items, out),
        AttrValue::Int(n) => write!(out, "{n}"),
        AttrValue::Bool(b) => write!(out, "{b}"),
        _ => out.write_str("null"),
    }
}

fn write_detail(detail: &Detail, out: &mut impl Write) -> fmt::Result {
    match detail {
        Detail::Str(s) => write_str(s, out),
        Detail::Int(n) => write!(out, "{n}"),
        Detail::List(items) => write_list(items, out),
        _ => out.write_str("null"),
    }
}

fn write_list(items: &[String], out: &mut impl Write) -> fmt::Result {
    out.write_char('[')?;
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.write_char(',')?;
        }
        write_str(item, out)?;
    }
    out.write_char(']')
}

/// A JSON string, escaped as `serde_json` escapes it.
pub(crate) fn write_str(s: &str, out: &mut impl Write) -> fmt::Result {
    out.write_char('"')?;
    let mut start = 0;
    // Everything escaped is ASCII, so the bytes of other characters are
    // copied in runs.
    for (i, &b) in s.as_bytes().iter().enumerate() {
        let escape = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            0x08 => "\\b",
            b'\t' => "\\t",
            b'\n' => "\\n",
            0x0c => "\\f",
            b'\r' => "\\r",
            0..0x20 => "",
            _ => continue,
        };
        out.write_str(s.get(start..i).unwrap_or_default())?;
        if escape.is_empty() {
            write!(out, "\\u{:04x}", u32::from(b))?;
        } else {
            out.write_str(escape)?;
        }
        start = i + 1;
    }
    out.write_str(s.get(start..).unwrap_or_default())?;
    out.write_char('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_str(s: &str) -> String {
        let mut out = String::new();
        write_str(s, &mut out).unwrap();
        out
    }

    #[test]
    fn escapes_like_serde_json() {
        assert_eq!(json_str("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(json_str("\u{8}\t\n\u{c}\r"), r#""\b\t\n\f\r""#);
        assert_eq!(json_str("\0\u{1f}\u{7f}é"), "\"\\u0000\\u001f\u{7f}é\"");
    }

    #[test]
    fn writes_the_tree() {
        let doc = rstx_core::parse("Hi *there*\n", &rstx_core::ParseOptions::default()).unwrap();
        assert_eq!(
            to_string(&doc),
            concat!(
                r##"{"schema_version":1,"document":{"type":"document","span":[0,11],"##,
                r##""attributes":{"source":"<string>"},"children":[{"type":"paragraph","span":[0,10],"##,
                r##""children":[{"type":"#text","span":[0,3],"text":"Hi "},"##,
                r##"{"type":"emphasis","span":[3,10],"children":"##,
                r##"[{"type":"#text","span":[3,10],"text":"there"}]}]}]},"diagnostics":[]}"##
            )
        );
    }
}
