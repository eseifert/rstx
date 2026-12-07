// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `serde` serialization (feature `serde`) in the format of the JSON writer
//! (`docs/json.md` in rstx's repository): a [`Document`] serializes as the
//! whole versioned object, the other types as they appear in it.

use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};

use crate::diagnostics::{Diagnostic, Level};
use crate::pending::Detail;
use crate::tree::{AttrValue, Document, NodeId, NodeKind, Span};

/// The version of the format (the JSON writer's `SCHEMA_VERSION`).
const SCHEMA_VERSION: u32 = 1;

impl Serialize for Document {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("schema_version", &SCHEMA_VERSION)?;
        map.serialize_entry(
            "document",
            &NodeRef {
                doc: self,
                id: self.root(),
            },
        )?;
        map.serialize_entry("diagnostics", self.diagnostics())?;
        map.end()
    }
}

/// A node of a document, serialized with its descendants.
struct NodeRef<'a> {
    doc: &'a Document,
    id: NodeId,
}

impl Serialize for NodeRef<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        let Some(node) = self.doc.get(self.id) else {
            return map.end();
        };
        map.serialize_entry("type", &node.kind())?;
        map.serialize_entry("span", &node.span())?;
        if node.kind() == NodeKind::Text {
            map.serialize_entry("text", node.text().unwrap_or_default())?;
        }
        let mut attrs: Vec<_> = node
            .attrs()
            .iter()
            .filter(|a| !matches!(&a.value, AttrValue::List(items) if items.is_empty()))
            .map(|a| (a.name.as_str(), &a.value))
            .collect();
        if !attrs.is_empty() {
            attrs.sort_by(|a, b| a.0.cmp(b.0));
            map.serialize_entry("attributes", &Entries(&attrs))?;
        }
        if let Some(pending) = self.doc.pending(self.id) {
            let details: Vec<(&str, &Detail)> = pending
                .details
                .iter()
                .map(|(name, detail)| (name.as_str(), detail))
                .collect();
            map.serialize_entry(
                "pending",
                &Entries(&[
                    ("transform", Value::Str(pending.transform.docutils_name())),
                    ("details", Value::Details(&details)),
                ]),
            )?;
        }
        if self.doc.children(self.id).next().is_some() {
            map.serialize_entry(
                "children",
                &Children {
                    doc: self.doc,
                    id: self.id,
                },
            )?;
        }
        map.end()
    }
}

/// The children of a node.
struct Children<'a> {
    doc: &'a Document,
    id: NodeId,
}

impl Serialize for Children<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(None)?;
        for id in self.doc.children(self.id) {
            seq.serialize_element(&NodeRef { doc: self.doc, id })?;
        }
        seq.end()
    }
}

/// Named values, serialized as a map in the given order.
struct Entries<'a, V>(&'a [(&'a str, V)]);

impl<V: Serialize> Serialize for Entries<'_, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

/// A value of the `pending` object.
enum Value<'a> {
    Str(&'a str),
    Details(&'a [(&'a str, &'a Detail)]),
}

impl Serialize for Value<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Str(s) => serializer.serialize_str(s),
            Value::Details(details) => Entries(details).serialize(serializer),
        }
    }
}

impl Serialize for Detail {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Detail::Str(s) => serializer.serialize_str(s),
            Detail::Int(n) => serializer.serialize_i64(*n),
            Detail::List(items) => items.serialize(serializer),
            Detail::None => serializer.serialize_none(),
        }
    }
}

impl Serialize for AttrValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            AttrValue::Str(s) => serializer.serialize_str(s),
            AttrValue::List(items) => items.serialize(serializer),
            AttrValue::Int(n) => serializer.serialize_i64(*n),
            AttrValue::Bool(b) => serializer.serialize_bool(*b),
            AttrValue::None => serializer.serialize_none(),
        }
    }
}

/// A span serializes as `[start, end]`.
impl Serialize for Span {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        [self.start, self.end].serialize(serializer)
    }
}

/// A node kind serializes as its docutils name.
impl Serialize for NodeKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// A level serializes as its number, 0 (debug) to 4 (severe).
impl Serialize for Level {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(*self as u8)
    }
}

impl Serialize for Diagnostic {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("level", &self.level)?;
        map.serialize_entry("type", self.level.as_str())?;
        map.serialize_entry("message", &self.message)?;
        map.serialize_entry("span", &self.span)?;
        if let Some(line) = self.line {
            map.serialize_entry("line", &line)?;
        }
        if let Some(source) = &self.source {
            map.serialize_entry("source", source)?;
        }
        map.end()
    }
}
