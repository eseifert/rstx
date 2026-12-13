// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The document tree as JavaScript objects in the shape of unist (the
//! syntax trees of the unified ecosystem): `type`, `children`, `value`
//! for text, and `position`, whose offsets are UTF-16 indexes into the
//! JavaScript string of the source, so that `source.slice(start, end)`
//! works.

use js_sys::{Array, Object, Reflect};
use rstx::{AttrValue, Diagnostic, Document, Level, NodeId, NodeKind};
use wasm_bindgen::JsValue;

/// Converts byte offsets into the source (UTF-8) into UTF-16 offsets,
/// lines and columns.
pub(crate) struct Positions<'a> {
    doc: &'a Document,
    /// The UTF-16 offset of each byte offset of the source, and of its end.
    utf16: Vec<u32>,
}

impl<'a> Positions<'a> {
    pub(crate) fn new(doc: &'a Document) -> Self {
        let source = doc.source();
        let mut utf16 = Vec::with_capacity(source.len() + 1);
        let mut units = 0u32;
        for c in source.chars() {
            for _ in 0..c.len_utf8() {
                utf16.push(units);
            }
            units += c.len_utf16() as u32;
        }
        utf16.push(units);
        Positions { doc, utf16 }
    }

    fn utf16(&self, offset: usize) -> u32 {
        let last = self.utf16.len().saturating_sub(1);
        self.utf16.get(offset.min(last)).copied().unwrap_or(0)
    }

    /// A unist point: 1-based line and column (in UTF-16 units) and the
    /// 0-based UTF-16 offset.
    fn point(&self, offset: usize) -> Object {
        let (line, column) = self.doc.line_col(offset);
        let at = self.utf16(offset);
        let line_start = self.utf16(offset.saturating_sub(column));
        let point = Object::new();
        set(&point, "line", line_number(line));
        set(&point, "column", f64::from(at - line_start + 1));
        set(&point, "offset", f64::from(at));
        point
    }

    /// A unist position: the start and end points of a span.
    pub(crate) fn position(&self, span: rstx::Span) -> Object {
        let position = Object::new();
        set(&position, "start", self.point(span.start));
        set(&position, "end", self.point(span.end));
        position
    }
}

/// A line number as a JavaScript number.
fn line_number(line: usize) -> f64 {
    f64::from(u32::try_from(line).unwrap_or(u32::MAX))
}

fn set(object: &Object, key: &str, value: impl Into<JsValue>) {
    // Setting a property of a plain object cannot fail.
    let _ = Reflect::set(object, &JsValue::from_str(key), &value.into());
}

fn attribute(value: &AttrValue) -> JsValue {
    match value {
        AttrValue::Str(s) => JsValue::from_str(s),
        AttrValue::List(items) => items
            .iter()
            .map(|s| JsValue::from_str(s))
            .collect::<Array>()
            .into(),
        #[allow(clippy::cast_precision_loss)]
        AttrValue::Int(n) => JsValue::from_f64(*n as f64),
        AttrValue::Bool(b) => JsValue::from_bool(*b),
        _ => JsValue::NULL,
    }
}

/// The node `id` and its descendants. The tree is walked without
/// recursion, as it may be deep.
pub(crate) fn node(positions: &Positions<'_>, id: NodeId) -> Object {
    let doc = positions.doc;
    let make = |id: NodeId| {
        let object = Object::new();
        let Some(node) = doc.get(id) else {
            return object;
        };
        // Text is unist's "text"; elements have docutils' names, none of
        // which is "text".
        let name = if node.kind() == NodeKind::Text {
            "text"
        } else {
            node.kind().name()
        };
        set(&object, "type", name);
        if let Some(text) = node.text() {
            set(&object, "value", text);
        }
        if !node.attrs().is_empty() {
            let attributes = Object::new();
            for a in node.attrs() {
                set(&attributes, &a.name, attribute(&a.value));
            }
            set(&object, "attributes", attributes);
        }
        set(&object, "position", positions.position(node.span()));
        object
    };
    let root = make(id);
    // Each entry: a node's id, and the array its children go into.
    let mut stack = vec![(id, root.clone())];
    while let Some((id, object)) = stack.pop() {
        if doc.get(id).is_some_and(|n| n.kind() == NodeKind::Text) {
            continue;
        }
        let children = Array::new();
        for child in doc.children(id) {
            let child_object = make(child);
            children.push(&child_object);
            stack.push((child, child_object));
        }
        set(&object, "children", children);
    }
    root
}

fn severity(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
        _ => "severe",
    }
}

/// A diagnostic: `level` (docutils' number), `severity` (its name),
/// `message`, `position`, and `line` and `file` if known.
pub(crate) fn diagnostic(positions: &Positions<'_>, d: &Diagnostic) -> Object {
    let object = Object::new();
    set(&object, "level", f64::from(d.level as u8));
    set(&object, "severity", severity(d.level));
    set(&object, "message", d.message.as_str());
    set(&object, "position", positions.position(d.span));
    if let Some(line) = d.line {
        set(&object, "line", line_number(line));
    }
    if let Some(file) = &d.source {
        set(&object, "file", file.as_str());
    }
    object
}
