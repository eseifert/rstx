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
        // The references among the new nodes are noted by their names.
        for child in children {
            if matches!(
                doc.get(child).map(crate::tree::Node::kind),
                Some(
                    NodeKind::Reference | NodeKind::FootnoteReference | NodeKind::CitationReference
                )
            ) {
                doc.note_refname(child);
            }
        }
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

/// docutils' `Footnotes.symbols`.
const SYMBOLS: &[char] = &[
    '*', '\u{2020}', '\u{2021}', '\u{a7}', '\u{b6}', '#', '\u{2660}', '\u{2665}', '\u{2666}',
    '\u{2663}',
];

fn is_resolved(doc: &Document, node: NodeId) -> bool {
    doc.notes().resolved.contains(&node)
}

fn mark_resolved(doc: &mut Document, node: NodeId) {
    doc.notes_mut().resolved.insert(node);
}

fn has_attr(doc: &Document, node: NodeId, name: &str) -> bool {
    doc.get(node).is_some_and(|n| n.attr(name).is_some())
}

fn first_id(doc: &Document, node: NodeId) -> String {
    doc.list_attr(node, "ids")
        .first()
        .cloned()
        .unwrap_or_default()
}

/// Inserts a label with `text` as the first child of `footnote`.
fn insert_label(doc: &mut Document, footnote: NodeId, text: String) {
    let span = doc.span_of(footnote);
    let Some(label) = doc.new_node(NodeKind::Label, span) else {
        return;
    };
    doc.append_text(label, text, span);
    match doc.children(footnote).next() {
        Some(first) => doc.insert_before(footnote, first, label),
        None => doc.append_child(footnote, label),
    }
}

/// Points `reference` at `note` (with id `id`) and back.
fn link_reference(doc: &mut Document, reference: NodeId, note: NodeId, id: &str) {
    doc.set_attr(reference, "refid", AttrValue::Str(id.to_owned()));
    doc.note_refid(reference);
    let back = first_id(doc, reference);
    doc.list_attr_mut(note, "backrefs").push(back);
}

/// `Footnotes`: numbers the auto-numbered footnotes and their references,
/// gives the auto-symbol ones their symbols, and links the labelled ones
/// and citations with their references.
pub(super) fn footnotes(doc: &mut Document) {
    let start = doc.notes().autofootnote_start;
    let mut labels = Vec::new();
    let next = number_footnotes(doc, start, &mut labels);
    doc.notes_mut().autofootnote_start = next;
    number_footnote_references(doc, &labels);
    symbolize_footnotes(doc);
    resolve_footnotes_and_citations(doc);
}

/// `Footnotes.number_footnotes`: returns the next number.
fn number_footnotes(doc: &mut Document, mut number: usize, labels: &mut Vec<String>) -> usize {
    for footnote in doc.notes().autofootnotes.clone() {
        let label = loop {
            let label = number.to_string();
            number += 1;
            if !doc.has_nameid(&label) {
                break label;
            }
        };
        insert_label(doc, footnote, label.clone());
        let id = first_id(doc, footnote);
        for name in doc.list_attr(footnote, "names").to_vec() {
            let refs = doc
                .notes()
                .footnote_refs
                .get(&name)
                .cloned()
                .unwrap_or_default();
            for reference in refs {
                let span = doc.span_of(reference);
                doc.append_text(reference, label.clone(), span);
                doc.remove_attr(reference, "refname");
                link_reference(doc, reference, footnote, &id);
                mark_resolved(doc, reference);
            }
        }
        if doc.list_attr(footnote, "names").is_empty()
            && doc.list_attr(footnote, "dupnames").is_empty()
        {
            doc.list_attr_mut(footnote, "names").push(label.clone());
            let line = doc.source_line_of(footnote);
            doc.note_explicit_target(footnote, Some(footnote), line);
            labels.push(label);
        }
    }
    number
}

/// `Footnotes.number_footnote_references`.
fn number_footnote_references(doc: &mut Document, labels: &[String]) {
    let refs = doc.notes().autofootnote_refs.clone();
    let mut i = 0;
    for &reference in &refs {
        if is_resolved(doc, reference) || has_attr(doc, reference, "refid") {
            continue;
        }
        let Some(label) = labels.get(i) else {
            let n = labels.len();
            let s = if n > 1 { "s" } else { "" };
            let msg = format!(
                "Too many autonumbered footnote references: only {n} corresponding footnote{s} \
                 available."
            );
            let rest = refs.get(i..).unwrap_or_default();
            too_many(doc, reference, &msg, rest, "refname");
            break;
        };
        let span = doc.span_of(reference);
        doc.append_text(reference, label.clone(), span);
        let id = doc.nameid(label).unwrap_or_default();
        if let Some(footnote) = doc.node_with_id(&id) {
            link_reference(doc, reference, footnote, &id);
        }
        mark_resolved(doc, reference);
        i += 1;
    }
}

/// The error about more references than footnotes: the references from
/// `rest` on that are neither resolved nor have attribute `skip` become
/// problematic nodes.
fn too_many(doc: &mut Document, reference: NodeId, message: &str, rest: &[NodeId], skip: &str) {
    let line = doc.source_line_of(reference);
    let span = doc.span_of(reference);
    let Some(msg) = doc.system_message(Level::Error, message, line, span) else {
        return;
    };
    let msg_id = doc.set_id(msg, None, line);
    for &other in rest {
        if is_resolved(doc, other) || has_attr(doc, other, skip) {
            continue;
        }
        let span = doc.span_of(other);
        let Some(prb) = doc.new_node(NodeKind::Problematic, span) else {
            return;
        };
        let raw = doc.rawsource(other).to_owned();
        if !raw.is_empty() {
            doc.append_text(prb, raw, span);
        }
        doc.set_attr(prb, "refid", AttrValue::Str(msg_id.clone()));
        let prb_id = doc.set_id(prb, None, line);
        doc.list_attr_mut(msg, "backrefs").push(prb_id);
        doc.replace_self(other, &[prb]);
    }
}

/// `Footnotes.symbolize_footnotes`.
fn symbolize_footnotes(doc: &mut Document) {
    let mut labels = Vec::new();
    let footnotes = doc.notes().symbol_footnotes.clone();
    for &footnote in &footnotes {
        let start = doc.notes().symbol_footnote_start;
        let (reps, index) = (start / SYMBOLS.len(), start % SYMBOLS.len());
        let symbol = SYMBOLS.get(index).copied().unwrap_or('*');
        let label: String = std::iter::repeat_n(symbol, reps + 1).collect();
        labels.push(label.clone());
        insert_label(doc, footnote, label);
        doc.notes_mut().symbol_footnote_start += 1;
        let line = doc.source_line_of(footnote);
        doc.set_id(footnote, None, line);
    }
    let refs = doc.notes().symbol_footnote_refs.clone();
    for (i, &reference) in refs.iter().enumerate() {
        let Some(label) = labels.get(i) else {
            let msg = format!(
                "Too many symbol footnote references: only {} corresponding footnotes available.",
                labels.len()
            );
            let rest = refs.get(i..).unwrap_or_default();
            too_many(doc, reference, &msg, rest, "refid");
            break;
        };
        let span = doc.span_of(reference);
        doc.append_text(reference, label.clone(), span);
        if let Some(&footnote) = footnotes.get(i) {
            let id = first_id(doc, footnote);
            link_reference(doc, reference, footnote, &id);
        }
    }
}

/// `Footnotes.resolve_footnotes_and_citations`: links the manually
/// labelled footnotes and the citations with their references.
fn resolve_footnotes_and_citations(doc: &mut Document) {
    for footnote in doc.notes().footnotes.clone() {
        for label in doc.list_attr(footnote, "names").to_vec() {
            if let Some(refs) = doc.notes().footnote_refs.get(&label).cloned() {
                resolve_references(doc, footnote, &refs);
            }
        }
    }
    for citation in doc.notes().citations.clone() {
        for label in doc.list_attr(citation, "names").to_vec() {
            if let Some(refs) = doc.notes().citation_refs.get(&label).cloned() {
                resolve_references(doc, citation, &refs);
            }
        }
    }
}

/// `Footnotes.resolve_references`.
fn resolve_references(doc: &mut Document, note: NodeId, refs: &[NodeId]) {
    let id = first_id(doc, note);
    for &reference in refs {
        if is_resolved(doc, reference) {
            continue;
        }
        doc.remove_attr(reference, "refname");
        doc.set_attr(reference, "refid", AttrValue::Str(id.clone()));
        let back = first_id(doc, reference);
        doc.list_attr_mut(note, "backrefs").push(back);
        mark_resolved(doc, reference);
    }
    mark_resolved(doc, note);
}
