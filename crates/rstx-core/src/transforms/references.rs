// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/references.py`: substitutions, footnotes and
//! hyperlinks.

use std::collections::HashMap;

use crate::diagnostics::Level;
use crate::lines::py_isspace;
use crate::options::ParseOptions;
use crate::tree::{AttrValue, Document, NodeId, NodeKind};

/// docutils' default `line_length_limit`, which also limits the text of a
/// substitution definition.
const LINE_LENGTH_LIMIT: usize = 10_000;

/// `Substitutions`: each substitution reference is replaced by a copy of
/// the contents of its definition; references in those contents are
/// replaced in turn. Unknown and circular references become problematic
/// nodes with an error.
pub(super) fn substitutions(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    let mut refs: Vec<NodeId> = doc
        .descendants(root)
        .into_iter()
        .filter(|&n| {
            doc.get(n)
                .is_some_and(|n| n.kind() == NodeKind::SubstitutionReference)
        })
        .collect();
    // Definitions a definition's references were expanded from.
    let mut nested: HashMap<String, Vec<String>> = HashMap::new();
    // The reference a nested reference was copied for (`ref-origin`).
    let mut origin: HashMap<NodeId, NodeId> = HashMap::new();
    let mut expanded = 0usize;
    let mut i = 0;
    while let Some(&reference) = refs.get(i) {
        i += 1;
        let refname = doc
            .str_attr(reference, "refname")
            .unwrap_or_default()
            .to_owned();
        let key = if doc.substitution_def(&refname).is_some() {
            Some(refname.clone())
        } else {
            doc.substitution_name(&refname.to_lowercase())
        };
        let Some((key, def)) = key.and_then(|k| doc.substitution_def(&k).map(|d| (k, d))) else {
            let msg = format!("Undefined substitution referenced: \"{refname}\".");
            let line = doc.source_line_of(reference);
            problematic(doc, reference, Level::Error, &msg, line);
            continue;
        };
        let size = doc.astext(def).chars().count();
        if size > LINE_LENGTH_LIMIT {
            let msg = format!("Substitution definition \"{key}\" exceeds the line-length-limit.");
            let line = doc.end_line();
            problematic(doc, reference, Level::Error, &msg, line);
            continue;
        }
        // rstx's guard against substitutions that expand exponentially.
        expanded = expanded.saturating_add(size);
        if expanded > opts.limits.max_substitution_bytes {
            let msg = format!("Substitution \"{key}\" exceeds the expansion size limit.");
            let line = doc.source_line_of(reference);
            problematic(doc, reference, Level::Error, &msg, line);
            continue;
        }
        let Some(parent) = doc.get(reference).and_then(crate::tree::Node::parent) else {
            continue;
        };
        let has = |name: &str| doc.get(def).is_some_and(|n| n.attr(name).is_some());
        let (ltrim, rtrim) = (has("ltrim") || has("trim"), has("rtrim") || has("trim"));
        let siblings: Vec<NodeId> = doc.children(parent).collect();
        let index = siblings.iter().position(|&c| c == reference).unwrap_or(0);
        if ltrim && let Some(&prev) = index.checked_sub(1).and_then(|i| siblings.get(i)) {
            trim_text(doc, prev, false);
        }
        if rtrim && let Some(&next) = siblings.get(index + 1) {
            trim_text(doc, next, true);
        }
        let Some(copy) = doc.deep_copy(def) else {
            return;
        };
        // Nested references are replaced in turn; one whose definition is
        // already being expanded within itself is circular.
        let mut circular = false;
        for nested_ref in doc.descendants(copy) {
            if doc.get(nested_ref).map(crate::tree::Node::kind)
                != Some(NodeKind::SubstitutionReference)
            {
                continue;
            }
            let name = doc
                .str_attr(nested_ref, "refname")
                .unwrap_or_default()
                .to_lowercase();
            // docutils fails on an undefined nested reference; rstx reports
            // it like any other.
            if let Some(nested_name) = doc.substitution_name(&name) {
                let keys = nested.entry(nested_name.clone()).or_default();
                if keys.contains(&nested_name) {
                    circular = true;
                    break;
                }
                keys.push(key.clone());
            }
            origin.insert(nested_ref, reference);
            refs.push(nested_ref);
        }
        if circular {
            circular_reference(doc, reference, &refname, &origin);
            continue;
        }
        let children = doc.take_children(copy);
        doc.replace_self(reference, &children);
    }
}

/// The error about a circular substitution: replaces the definition that
/// contains `reference`, or else `reference`.
fn circular_reference(
    doc: &mut Document,
    reference: NodeId,
    refname: &str,
    origin: &HashMap<NodeId, NodeId>,
) {
    let parent = doc.get(reference).and_then(crate::tree::Node::parent);
    if let Some(def) = parent.filter(|&p| {
        doc.get(p).map(crate::tree::Node::kind) == Some(NodeKind::SubstitutionDefinition)
    }) {
        let line = doc
            .get(def)
            .and_then(crate::tree::Node::line)
            .or(doc.end_line());
        let span = doc.span_of(def);
        let msg = "Circular substitution definition detected:";
        let Some(msg) = doc.system_message(Level::Error, msg, line, span) else {
            return;
        };
        let raw = doc.rawsource(def).to_owned();
        if let Some(literal) = doc.new_node(NodeKind::LiteralBlock, span) {
            doc.set_attr(literal, "xml:space", AttrValue::Str("preserve".into()));
            if !raw.is_empty() {
                doc.append_text(literal, raw, span);
            }
            doc.append_child(msg, literal);
        }
        doc.replace_self(def, &[msg]);
        return;
    }
    // The reference in the document that the expansion started from.
    let mut first = reference;
    while let Some(&from) = origin.get(&first) {
        first = from;
    }
    let msg = format!("Circular substitution definition referenced: \"{refname}\".");
    let line = doc.source_line_of(first);
    problematic(doc, reference, Level::Error, &msg, line);
}

/// `SectionIDs`: without `legacy_ids`, sections get their ids now.
pub(super) fn section_ids(doc: &mut Document) {
    if doc.legacy_ids() {
        return;
    }
    let root = doc.root();
    for node in doc.descendants(root) {
        if doc.get(node).map(crate::tree::Node::kind) == Some(NodeKind::Section) {
            let line = doc.source_line_of(node);
            doc.set_id(node, None, line);
        }
    }
}

/// Replaces `reference` by a problematic node (with its raw source) that
/// refers to a new error `message` about it.
fn problematic(
    doc: &mut Document,
    reference: NodeId,
    level: Level,
    message: &str,
    line: Option<usize>,
) {
    let span = doc.span_of(reference);
    let Some(msg) = doc.system_message(level, message, line, span) else {
        return;
    };
    let msg_id = doc.set_id(msg, None, line);
    let Some(prb) = doc.new_node(NodeKind::Problematic, span) else {
        return;
    };
    let raw = doc.rawsource(reference).to_owned();
    if !raw.is_empty() {
        doc.append_text(prb, raw, span);
    }
    doc.set_attr(prb, "refid", AttrValue::Str(msg_id));
    let prb_id = doc.set_id(prb, None, line);
    doc.list_attr_mut(msg, "backrefs").push(prb_id);
    doc.replace_self(reference, &[prb]);
}

/// Strips whitespace from the end (`start`: the start) of text node `id`.
fn trim_text(doc: &mut Document, id: NodeId, start: bool) {
    let Some(text) = doc.get(id).and_then(crate::tree::Node::text) else {
        return;
    };
    let trimmed = if start {
        text.trim_start_matches(py_isspace)
    } else {
        text.trim_end_matches(py_isspace)
    };
    let trimmed = trimmed.to_owned();
    doc.set_text(id, trimmed);
}
