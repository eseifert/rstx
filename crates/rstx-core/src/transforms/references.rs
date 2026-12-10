// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/references.py`: substitutions, footnotes and
//! hyperlinks.

use crate::hash::{HashMap, HashSet};
use std::fmt::Write as _;

use crate::diagnostics::Level;
use crate::lines::py_isspace;
use crate::names::NameOwner;
use crate::options::ParseOptions;
use crate::tree::{AttrValue, Document, NodeId, NodeKind};

/// `Substitutions`: each substitution reference is replaced by a copy of
/// the contents of its definition; references in those contents are
/// replaced in turn. Unknown and circular references become problematic
/// nodes with an error.
pub(super) fn substitutions(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    let mut refs = doc.descendants_of(root, &[NodeKind::SubstitutionReference]);
    // Definitions a definition's references were expanded from.
    let mut nested: HashMap<String, HashSet<String>> = HashMap::default();
    // The reference a nested reference was copied for (`ref-origin`).
    let mut origin: HashMap<NodeId, NodeId> = HashMap::default();
    // How deep nested references are in the expansion of the reference
    // they were copied for.
    let mut depths: HashMap<NodeId, u32> = HashMap::default();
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
        let depth = depths.get(&reference).copied().unwrap_or(0);
        if let Some((msg, at_end)) = expansion_error(doc, opts, (&key, def), depth, &mut expanded) {
            let line = if at_end {
                doc.end_line()
            } else {
                doc.source_line_of(reference)
            };
            problematic(doc, reference, Level::Error, &msg, line);
            continue;
        }
        let Some(node) = doc.get(reference).filter(|n| n.parent().is_some()) else {
            continue;
        };
        let (prev, next) = (node.prev_sibling(), node.next_sibling());
        let has = |name: &str| doc.get(def).is_some_and(|n| n.attr(name).is_some());
        let (ltrim, rtrim) = (has("ltrim") || has("trim"), has("rtrim") || has("trim"));
        if ltrim && let Some(prev) = prev {
            trim_text(doc, prev, false);
        }
        if rtrim && let Some(next) = next {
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
                keys.insert(key.clone());
            }
            origin.insert(nested_ref, reference);
            depths.insert(nested_ref, depth + 1);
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

/// The error, and whether it is reported at the end of the document
/// instead of the reference's line, if expanding the substitution `key` defined by `def` for a reference nested
/// `depth` levels deep breaks a limit; `expanded` is the size of the
/// expansions so far.
fn expansion_error(
    doc: &Document,
    opts: &ParseOptions,
    (key, def): (&str, NodeId),
    depth: u32,
    expanded: &mut usize,
) -> Option<(String, bool)> {
    let size = doc.astext(def).chars().count();
    if size > opts.line_length_limit {
        let msg = format!("Substitution definition \"{key}\" exceeds the line-length-limit.");
        return Some((msg, true));
    }
    // rstx's guard against substitutions that expand exponentially.
    *expanded = expanded.saturating_add(size);
    if *expanded > opts.limits.max_substitution_bytes {
        let msg = format!("Substitution \"{key}\" exceeds the expansion size limit.");
        return Some((msg, false));
    }
    // rstx's guard against nesting, which also ends circular expansions
    // that docutils does not detect.
    if depth > opts.limits.max_substitution_depth {
        let msg = format!(
            "Substitution \"{key}\" is nested too deeply (the limit is {}).",
            opts.limits.max_substitution_depth
        );
        return Some((msg, false));
    }
    None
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
    for node in doc.descendants_of(root, &[NodeKind::Section]) {
        let line = doc.source_line_of(node);
        doc.set_id(node, None, line);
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

/// The most times a symbol is repeated in a label.
///
/// docutils repeats the symbol once more for each round through the
/// symbols, so labels grow with the number of symbol footnotes, and their
/// text with its square: a few megabytes of them made terabytes. Labels
/// stay as docutils makes them for the first 100 symbol footnotes; later
/// ones repeat the longest labels.
const MAX_SYMBOL_REPEAT: usize = 10;

/// `Footnotes.symbolize_footnotes`.
fn symbolize_footnotes(doc: &mut Document) {
    let mut labels = Vec::new();
    let footnotes = doc.notes().symbol_footnotes.clone();
    for &footnote in &footnotes {
        let start = doc.notes().symbol_footnote_start;
        let (reps, index) = (start / SYMBOLS.len(), start % SYMBOLS.len());
        let symbol = SYMBOLS.get(index).copied().unwrap_or('*');
        let label: String =
            std::iter::repeat_n(symbol, (reps + 1).min(MAX_SYMBOL_REPEAT)).collect();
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

fn node_kind(doc: &Document, node: NodeId) -> Option<NodeKind> {
    doc.get(node).map(crate::tree::Node::kind)
}

fn str_attr(doc: &Document, node: NodeId, name: &str) -> Option<String> {
    doc.str_attr(node, name).map(str::to_owned)
}

/// The nodes of the document of `kind`, in document order.
fn all_of(doc: &Document, kind: NodeKind) -> Vec<NodeId> {
    doc.descendants_of(doc.root(), &[kind])
}

/// docutils' `TextElement` classes, whose targets are inline.
fn is_text_element(kind: Option<NodeKind>) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        Some(
            K::Abbreviation
                | K::Acronym
                | K::Address
                | K::Attribution
                | K::Author
                | K::Caption
                | K::CitationReference
                | K::Classifier
                | K::Comment
                | K::Contact
                | K::Copyright
                | K::Date
                | K::DoctestBlock
                | K::Emphasis
                | K::FieldName
                | K::FootnoteReference
                | K::Generated
                | K::Inline
                | K::Label
                | K::Line
                | K::Literal
                | K::LiteralBlock
                | K::Math
                | K::MathBlock
                | K::OptionArgument
                | K::OptionString
                | K::Organization
                | K::Paragraph
                | K::Problematic
                | K::Raw
                | K::Reference
                | K::Revision
                | K::Rubric
                | K::Status
                | K::Strong
                | K::Subscript
                | K::SubstitutionDefinition
                | K::SubstitutionReference
                | K::Subtitle
                | K::Superscript
                | K::Target
                | K::Term
                | K::Title
                | K::TitleReference
                | K::Version
        )
    )
}

/// The node after `node` in document order, its descendants excluded
/// (docutils' `next_node(ascend=True, descend=False)`).
fn following(doc: &Document, node: NodeId) -> Option<NodeId> {
    let mut cur = node;
    loop {
        if let Some(next) = doc.get(cur).and_then(crate::tree::Node::next_sibling) {
            return Some(next);
        }
        cur = doc.get(cur).and_then(crate::tree::Node::parent)?;
    }
}

/// The ids and names a target passes on to the next element, which it
/// took from the targets before it, with the targets whose ids and names
/// they were (docutils' `expect_referenced_by_*`). The lists are in
/// reverse order, so that the next target puts its own at the end.
#[derive(Default)]
struct Carried {
    ids: Vec<String>,
    names: Vec<String>,
    by_id: HashMap<String, NodeId>,
    by_name: HashMap<String, NodeId>,
}

impl Carried {
    /// Adds the ids and names of `target`, which come before those it
    /// took; the expectations keep the first target of a name or id.
    fn add_own(&mut self, doc: &Document, target: NodeId) {
        for id in doc.list_attr(target, "ids").iter().rev() {
            self.ids.push(id.clone());
            self.by_id.entry(id.clone()).or_insert(target);
        }
        for name in doc.list_attr(target, "names").iter().rev() {
            self.names.push(name.clone());
            self.by_name.entry(name.clone()).or_insert(target);
        }
    }

    /// Gives the ids and names to `next`.
    fn give(self, doc: &mut Document, next: NodeId) {
        for id in self.ids.iter().rev() {
            doc.set_id_owner(id, next);
        }
        doc.list_attr_mut(next, "ids")
            .extend(self.ids.into_iter().rev());
        doc.list_attr_mut(next, "names")
            .extend(self.names.into_iter().rev());
        let notes = doc.notes_mut();
        notes
            .expect_by_id
            .entry(next)
            .or_default()
            .extend(self.by_id);
        notes
            .expect_by_name
            .entry(next)
            .or_default()
            .extend(self.by_name);
    }
}

/// `PropagateTargets`: the names and ids of a block-level target without a
/// reference go to the next element, and the target refers to it.
///
/// A target before another one gives its names and ids to it, which gives
/// them on together with its own. docutils copies them at each step, which
/// takes time quadratic in the length of a chain of targets; here they are
/// moved along and given to an element only where the chain ends. The
/// targets in between, which end up without names and ids, do not keep
/// what they expected to be referenced by.
pub(super) fn propagate_targets(doc: &mut Document) {
    let mut carried: HashMap<NodeId, Carried> = HashMap::default();
    for target in all_of(doc, NodeKind::Target) {
        let received = carried.remove(&target);
        let parent = doc.get(target).and_then(crate::tree::Node::parent);
        let next = if parent.is_some_and(|p| is_text_element(node_kind(doc, p)))
            || ["refid", "refuri", "refname"]
                .iter()
                .any(|a| has_attr(doc, target, a))
        {
            None
        } else {
            let mut next = following(doc, target);
            while let Some(n) = next.filter(|&n| node_kind(doc, n) == Some(NodeKind::SystemMessage))
            {
                next = following(doc, n);
            }
            next
        };
        let next_kind = next.and_then(|n| node_kind(doc, n));
        let invisible_or_targetable = matches!(
            next_kind,
            Some(
                NodeKind::Comment
                    | NodeKind::SubstitutionDefinition
                    | NodeKind::Pending
                    | NodeKind::Footnote
                    | NodeKind::Citation
                    | NodeKind::Text
            )
        );
        let Some(next) = next.filter(|_| !invisible_or_targetable) else {
            // The target keeps what it received.
            if let Some(received) = received {
                received.give(doc, target);
            }
            continue;
        };
        let mut carry = received.unwrap_or_default();
        carry.add_own(doc, target);
        let first_id = carry.ids.last().cloned();
        if next_kind == Some(NodeKind::Target) {
            // `next` is handled after `target`, as the next target.
            if let Some(earlier) = carried.insert(next, carry) {
                earlier.give(doc, next);
            }
        } else {
            carry.give(doc, next);
        }
        if parent.is_some_and(|p| node_kind(doc, p) == Some(NodeKind::Figure))
            && next_kind == Some(NodeKind::Caption)
        {
            doc.detach(target);
            continue;
        }
        if let Some(first) = first_id {
            doc.set_attr(target, "refid", AttrValue::Str(first));
        }
        doc.set_attr(target, "ids", AttrValue::List(Vec::new()));
        doc.set_attr(target, "names", AttrValue::List(Vec::new()));
        doc.note_refid(target);
    }
}

/// Replaces `node` by a problematic node that refers to `msg` (with id
/// `msg_id`).
fn make_problematic(
    doc: &mut Document,
    node: NodeId,
    msg: NodeId,
    msg_id: &str,
    line: Option<usize>,
) {
    let span = doc.span_of(node);
    let Some(prb) = doc.new_node(NodeKind::Problematic, span) else {
        return;
    };
    let raw = doc.rawsource(node).to_owned();
    if !raw.is_empty() {
        doc.append_text(prb, raw, span);
    }
    doc.set_attr(prb, "refid", AttrValue::Str(msg_id.to_owned()));
    let prb_id = doc.set_id(prb, None, line);
    doc.list_attr_mut(msg, "backrefs").push(prb_id);
    doc.replace_self(node, &[prb]);
}

/// `AnonymousHyperlinks`: anonymous references refer to the anonymous
/// targets in order.
pub(super) fn anonymous_hyperlinks(doc: &mut Document) {
    let is_anonymous = |doc: &Document, n: NodeId| {
        matches!(
            doc.get(n).and_then(|n| n.attr("anonymous")),
            Some(AttrValue::Bool(true) | AttrValue::Int(1..))
        )
    };
    let refs: Vec<NodeId> = all_of(doc, NodeKind::Reference)
        .into_iter()
        .filter(|&n| is_anonymous(doc, n))
        .collect();
    let targets: Vec<NodeId> = all_of(doc, NodeKind::Target)
        .into_iter()
        .filter(|&n| is_anonymous(doc, n))
        .collect();
    if refs.len() != targets.len() {
        let message = format!(
            "Anonymous hyperlink mismatch: {} references but {} targets.\nSee \"backrefs\" \
             attribute for IDs.",
            refs.len(),
            targets.len()
        );
        let line = doc.end_line();
        let span = doc.span_of(doc.root());
        let Some(msg) = doc.system_message(Level::Error, &message, line, span) else {
            return;
        };
        let msg_id = doc.set_id(msg, None, line);
        for reference in refs {
            make_problematic(doc, reference, msg, &msg_id, line);
        }
        return;
    }
    for (reference, mut target) in refs.into_iter().zip(targets) {
        if has_attr(doc, reference, "refid") || has_attr(doc, reference, "refuri") {
            continue;
        }
        doc.mark_referenced(target);
        // Propagated targets refer to the element that has their ids.
        let mut hops = doc.len();
        loop {
            if let Some(uri) = str_attr(doc, target, "refuri") {
                doc.set_attr(reference, "refuri", AttrValue::Str(uri));
                mark_resolved(doc, reference);
                break;
            }
            if let Some(id) = doc.list_attr(target, "ids").first().cloned() {
                doc.set_attr(reference, "refid", AttrValue::Str(id));
                doc.note_refid(reference);
                break;
            }
            let next = str_attr(doc, target, "refid").and_then(|id| doc.node_with_id(&id));
            match (next, hops.checked_sub(1)) {
                (Some(next), Some(left)) => {
                    target = next;
                    hops = left;
                }
                _ => break,
            }
        }
    }
}

/// `IndirectHyperlinks`: indirect targets take the URI or id of the target
/// they refer to, and so do the references to them.
pub(super) fn indirect_hyperlinks(doc: &mut Document) {
    for target in doc.notes().indirect_targets.clone() {
        if !is_resolved(doc, target) {
            resolve_indirect_target(doc, target, &mut Vec::new());
        }
        resolve_indirect_references(doc, target, 0);
    }
}

/// `IndirectHyperlinks.resolve_indirect_target`; `chain` holds the targets
/// being resolved (docutils' `multiply_indirect`).
fn resolve_indirect_target(doc: &mut Document, target: NodeId, chain: &mut Vec<NodeId>) {
    let refname = str_attr(doc, target, "refname");
    let mut refid = str_attr(doc, target, "refid");
    let reftarget = match &refid {
        Some(id) if !id.is_empty() => doc.node_with_id(id),
        _ => {
            let name = refname.clone().unwrap_or_default();
            let reftarget = match doc.name_owner(&name) {
                Some(NameOwner::Unique(node)) => Some(node),
                _ => None,
            };
            refid = doc.nameid(&name);
            if let Some(r) = reftarget.filter(|_| refid.is_none()) {
                let line = doc.source_line_of(r);
                refid = Some(doc.set_id(r, None, line));
            }
            reftarget
        }
    };
    let Some(reftarget) = reftarget else {
        nonexistent_indirect_target(doc, target);
        return;
    };
    doc.note_referenced_by(reftarget, None, refid.as_deref());
    if node_kind(doc, reftarget) == Some(NodeKind::Target)
        && !is_resolved(doc, reftarget)
        && has_attr(doc, reftarget, "refname")
    {
        if chain.contains(&target) {
            indirect_target_error(doc, target, "forming a circular reference");
            return;
        }
        chain.push(target);
        resolve_indirect_target(doc, reftarget, chain);
        chain.pop();
    }
    if let Some(uri) = str_attr(doc, reftarget, "refuri") {
        doc.set_attr(target, "refuri", AttrValue::Str(uri));
        doc.remove_attr(target, "refid");
    } else if let Some(id) = str_attr(doc, reftarget, "refid") {
        doc.set_attr(target, "refid", AttrValue::Str(id));
        doc.note_refid(target);
    } else if !doc.list_attr(reftarget, "ids").is_empty() {
        doc.set_attr(target, "refid", AttrValue::Str(refid.unwrap_or_default()));
        doc.note_refid(target);
    } else {
        nonexistent_indirect_target(doc, target);
        return;
    }
    if refname.is_some() {
        doc.remove_attr(target, "refname");
    }
    mark_resolved(doc, target);
}

/// `IndirectHyperlinks.nonexistent_indirect_target`.
fn nonexistent_indirect_target(doc: &mut Document, target: NodeId) {
    let refname = str_attr(doc, target, "refname").unwrap_or_default();
    let explanation = if doc.name_owner(&refname) == Some(NameOwner::Duplicate) {
        "which is a duplicate, and cannot be used as a unique reference"
    } else {
        "which does not exist"
    };
    indirect_target_error(doc, target, explanation);
}

/// `IndirectHyperlinks.indirect_target_error`: an error about `target`,
/// whose references become problematic nodes.
fn indirect_target_error(doc: &mut Document, target: NodeId, explanation: &str) {
    let names = doc.list_attr(target, "names").to_vec();
    let ids = doc.list_attr(target, "ids").to_vec();
    let mut naming = names
        .first()
        .map(|n| format!("\"{n}\" "))
        .unwrap_or_default();
    let mut refs: Vec<NodeId> = Vec::new();
    for name in &names {
        refs.extend(doc.notes().refnames.get(name).into_iter().flatten());
    }
    for id in &ids {
        refs.extend(doc.notes().refids.get(id).into_iter().flatten());
    }
    if let Some(id) = ids.first() {
        let _ = write!(naming, "(id=\"{id}\")");
    }
    let refname = str_attr(doc, target, "refname").unwrap_or_default();
    let message = format!(
        "Indirect hyperlink target {naming} refers to target \"{refname}\", {explanation}."
    );
    let line = doc.source_line_of(target);
    let span = doc.span_of(target);
    let Some(msg) = doc.system_message(Level::Error, &message, line, span) else {
        return;
    };
    let msg_id = doc.set_id(msg, None, line);
    // `utils.uniq`
    let mut seen = Vec::new();
    for reference in refs {
        if !seen.contains(&reference) {
            seen.push(reference);
            make_problematic(doc, reference, msg, &msg_id, line);
        }
    }
    mark_resolved(doc, target);
}

/// `IndirectHyperlinks.resolve_indirect_references`: the references to
/// `target` take its URI or id.
fn resolve_indirect_references(doc: &mut Document, target: NodeId, depth: usize) {
    let (attname, value) = if let Some(id) = str_attr(doc, target, "refid") {
        ("refid", id)
    } else if let Some(uri) = str_attr(doc, target, "refuri") {
        ("refuri", uri)
    } else {
        return;
    };
    // Recursion over targets that refer to each other is bounded.
    if depth > doc.len() {
        return;
    }
    let names = doc.list_attr(target, "names").to_vec();
    let ids = doc.list_attr(target, "ids").to_vec();
    let groups = names
        .iter()
        .map(|n| {
            (
                n,
                "refname",
                doc.notes().refnames.get(n).cloned().unwrap_or_default(),
            )
        })
        .chain(ids.iter().map(|i| {
            (
                i,
                "refid",
                doc.notes().refids.get(i).cloned().unwrap_or_default(),
            )
        }))
        .collect::<Vec<_>>();
    for (key, attr, refs) in groups {
        if !refs.is_empty() {
            let (name, id) = if attr == "refname" {
                (Some(key.as_str()), None)
            } else {
                (None, Some(key.as_str()))
            };
            doc.note_referenced_by(target, name, id);
        }
        for reference in refs {
            if is_resolved(doc, reference) {
                continue;
            }
            doc.remove_attr(reference, attr);
            doc.set_attr(reference, attname, AttrValue::Str(value.clone()));
            if attname == "refid" {
                doc.note_refid(reference);
            }
            mark_resolved(doc, reference);
            if node_kind(doc, reference) == Some(NodeKind::Target) {
                resolve_indirect_references(doc, reference, depth + 1);
            }
        }
    }
}

/// `ExternalTargets`: references to a target with a URI take the URI.
pub(super) fn external_targets(doc: &mut Document) {
    for target in all_of(doc, NodeKind::Target) {
        let Some(uri) = str_attr(doc, target, "refuri") else {
            continue;
        };
        for name in doc.list_attr(target, "names").to_vec() {
            let refs = doc.notes().refnames.get(&name).cloned().unwrap_or_default();
            if !refs.is_empty() {
                doc.note_referenced_by(target, Some(&name), None);
            }
            for reference in refs {
                if is_resolved(doc, reference) {
                    continue;
                }
                doc.remove_attr(reference, "refname");
                doc.set_attr(reference, "refuri", AttrValue::Str(uri.clone()));
                mark_resolved(doc, reference);
            }
        }
    }
}

/// `InternalTargets`: references to a target without a URI or id refer to
/// its id.
pub(super) fn internal_targets(doc: &mut Document) {
    for target in all_of(doc, NodeKind::Target) {
        if has_attr(doc, target, "refuri") || has_attr(doc, target, "refid") {
            continue;
        }
        for name in doc.list_attr(target, "names").to_vec() {
            let refid = doc.nameid(&name).filter(|id| !id.is_empty());
            let refs = doc.notes().refnames.get(&name).cloned().unwrap_or_default();
            if !refs.is_empty() {
                doc.note_referenced_by(target, Some(&name), None);
            }
            for reference in refs {
                if is_resolved(doc, reference) {
                    continue;
                }
                if let Some(refid) = &refid {
                    doc.remove_attr(reference, "refname");
                    doc.set_attr(reference, "refid", AttrValue::Str(refid.clone()));
                }
                mark_resolved(doc, reference);
            }
        }
    }
}

/// `DanglingReferences`: references that are still unresolved refer to the
/// element of their name, or become problematic nodes with an error; then
/// unreferenced targets get an info message.
/// `CitationReferences`: citation references without a citation are left
/// for the writer (`use_bibtex`), which makes them BibTeX keys.
pub(super) fn citation_references(doc: &mut Document) {
    for node in all_of(doc, NodeKind::CitationReference) {
        if is_resolved(doc, node) {
            continue;
        }
        // Those with a matching target are resolved by
        // `DanglingReferences`.
        let refname = str_attr(doc, node, "refname");
        if refname.is_some_and(|name| doc.nameid(&name).is_some()) {
            continue;
        }
        if !doc.astext(node).is_empty() {
            doc.remove_attr(node, "refname");
            doc.notes_mut().resolved.insert(node);
        }
    }
}

pub(super) fn dangling_references(doc: &mut Document) {
    let root = doc.root();
    let kinds = [
        NodeKind::Reference,
        NodeKind::FootnoteReference,
        NodeKind::CitationReference,
    ];
    for node in doc.descendants_of(root, &kinds) {
        if doc.get(node).is_some_and(|n| n.parent().is_some()) {
            visit_reference(doc, node);
        }
    }
    for target in all_of(doc, NodeKind::Target) {
        if doc.is_referenced(target) || has_attr(doc, target, "anonymous") {
            continue;
        }
        let naming = doc
            .list_attr(target, "names")
            .first()
            .or_else(|| doc.list_attr(target, "ids").first())
            .cloned()
            .or_else(|| str_attr(doc, target, "refid"))
            .unwrap_or_default();
        let message = format!("Hyperlink target \"{naming}\" is not referenced.");
        let line = doc.source_line_of(target);
        let span = doc.span_of(target);
        let _ = doc.system_message(Level::Info, &message, line, span);
    }
}

/// `DanglingReferencesVisitor.visit_reference`.
fn visit_reference(doc: &mut Document, node: NodeId) {
    if is_resolved(doc, node) {
        return;
    }
    let Some(refname) = str_attr(doc, node, "refname") else {
        return;
    };
    let line = doc.source_line_of(node);
    let span = doc.span_of(node);
    // `nameids.get(refname, '')`: `None` for an unknown name, `Some(None)`
    // for a duplicate one.
    let id = doc.has_nameid(&refname).then(|| doc.nameid(&refname));
    let msg = match id {
        Some(Some(id)) if !id.is_empty() => {
            doc.remove_attr(node, "refname");
            doc.set_attr(node, "refid", AttrValue::Str(id.clone()));
            if let Some(owner) = doc.node_with_id(&id) {
                doc.note_referenced_by(owner, None, Some(&id));
            }
            mark_resolved(doc, node);
            return;
        }
        Some(None) => {
            let message = format!(
                "Duplicate target name, cannot be used as a unique reference: \"{refname}\"."
            );
            doc.system_message(Level::Error, &message, line, span)
        }
        _ => {
            let message = format!("Unknown target name: \"{refname}\".");
            let msg = doc.system_message(Level::Error, &message, line, span);
            if let Some(msg) = msg
                && (refname.contains('<') || refname.contains('>'))
            {
                let hint = embedding_hint(&refname);
                if let Some(paragraph) = doc.append(msg, NodeKind::Paragraph, span) {
                    doc.append_text(paragraph, hint, span);
                }
            }
            msg
        }
    };
    let Some(msg) = msg else {
        return;
    };
    let msg_id = doc.set_id(msg, None, line);
    let Some(prb) = doc.new_node(NodeKind::Problematic, span) else {
        return;
    };
    let raw = doc.rawsource(node).to_owned();
    if !raw.is_empty() {
        doc.append_text(prb, raw, span);
    }
    doc.set_attr(prb, "refid", AttrValue::Str(msg_id));
    let prb_id = match doc.list_attr(node, "ids").first() {
        Some(id) => id.clone(),
        None => doc.set_id(prb, None, line),
    };
    doc.list_attr_mut(msg, "backrefs").push(prb_id);
    doc.replace_self(node, &[prb]);
}

/// The hint about a reference name with angle brackets.
fn embedding_hint(refname: &str) -> String {
    let mut hint = String::from("Did you want to embed a URI or alias?");
    if !refname.contains('<') {
        hint.push_str("\nOpening bracket missing.");
    } else if !refname.contains(" <") {
        hint.push_str("\nThe embedded reference must be preceded by whitespace.");
    }
    if !refname.contains('>') {
        hint.push_str("\nClosing bracket missing.");
    } else if !refname.ends_with('>') {
        hint.push_str("\nThe embedded reference must be the last text before the end string.");
    }
    if refname.contains("< ") || refname.contains(" >") {
        hint.push_str("\nWhitespace around the embedded reference is not allowed.");
    }
    hint
}

/// `TargetNotes`: a footnote for each external target that is referred to
/// (and each anonymous reference with a URI), and a reference to it after
/// each reference.
pub(super) fn target_notes(doc: &mut Document, pending: NodeId, trim_space: bool) {
    let classes = match doc.pending(pending).and_then(|p| p.detail("class")) {
        Some(crate::pending::Detail::List(classes)) => classes.clone(),
        _ => Vec::new(),
    };
    let mut notes: Vec<(String, NodeId)> = Vec::new();
    let mut nodelist = Vec::new();
    for target in all_of(doc, NodeKind::Target) {
        let Some(uri) = str_attr(doc, target, "refuri") else {
            continue;
        };
        let mut refs = Vec::new();
        for name in doc.list_attr(target, "names") {
            refs.extend(
                doc.notes()
                    .refnames
                    .get(name)
                    .into_iter()
                    .flatten()
                    .copied(),
            );
        }
        if refs.is_empty() {
            continue;
        }
        target_footnote(
            doc,
            &uri,
            &refs,
            &classes,
            trim_space,
            &mut notes,
            &mut nodelist,
        );
    }
    for reference in all_of(doc, NodeKind::Reference) {
        let anonymous = matches!(
            doc.get(reference).and_then(|n| n.attr("anonymous")),
            Some(AttrValue::Bool(true) | AttrValue::Int(1..))
        );
        if let Some(uri) = str_attr(doc, reference, "refuri").filter(|_| anonymous) {
            target_footnote(
                doc,
                &uri,
                &[reference],
                &classes,
                trim_space,
                &mut notes,
                &mut nodelist,
            );
        }
    }
    doc.replace_self(pending, &nodelist);
}

/// `TargetNotes.make_target_footnote`: the footnote for `uri` (made once)
/// and references to it after each of `refs`.
fn target_footnote(
    doc: &mut Document,
    uri: &str,
    refs: &[NodeId],
    classes: &[String],
    trim_space: bool,
    notes: &mut Vec<(String, NodeId)>,
    nodelist: &mut Vec<NodeId>,
) {
    let span = refs.first().map(|&r| doc.span_of(r)).unwrap_or_default();
    let existing = notes.iter().find_map(|(u, f)| (u == uri).then_some(*f));
    let name = if let Some(footnote) = existing {
        doc.list_attr(footnote, "names")
            .first()
            .cloned()
            .unwrap_or_default()
    } else {
        let Some(footnote) = doc.new_node(NodeKind::Footnote, span) else {
            return;
        };
        let id = doc.set_id(footnote, None, None);
        // Upper case and a colon cannot come from the parser.
        let name = format!("TARGET_NOTE: {id}");
        doc.set_attr(footnote, "auto", AttrValue::Int(1));
        doc.set_attr(footnote, "names", AttrValue::List(vec![name.clone()]));
        if let Some(paragraph) = doc.append(footnote, NodeKind::Paragraph, span)
            && let Some(reference) = doc.append(paragraph, NodeKind::Reference, span)
        {
            doc.append_text(reference, uri.to_owned(), span);
            doc.set_attr(reference, "refuri", AttrValue::Str(uri.to_owned()));
        }
        // `note_autofootnote`
        doc.set_id(footnote, None, None);
        doc.notes_mut().autofootnotes.push(footnote);
        doc.note_explicit_target(footnote, Some(footnote), None);
        notes.push((uri.to_owned(), footnote));
        nodelist.push(footnote);
        name
    };
    for &reference in refs {
        if node_kind(doc, reference) == Some(NodeKind::Target) {
            continue;
        }
        let Some(parent) = doc.get(reference).and_then(crate::tree::Node::parent) else {
            continue;
        };
        let span = doc.span_of(reference);
        let Some(refnode) = doc.new_node(NodeKind::FootnoteReference, span) else {
            return;
        };
        doc.set_attr(refnode, "refname", AttrValue::Str(name.clone()));
        doc.set_attr(refnode, "auto", AttrValue::Int(1));
        doc.list_attr_mut(refnode, "classes")
            .extend(classes.iter().cloned());
        // `note_autofootnote_ref`, `note_footnote_ref`
        doc.set_id(refnode, None, None);
        doc.notes_mut().autofootnote_refs.push(refnode);
        doc.note_footnote_ref(refnode, None);
        // A space before the reference, unless such spaces are trimmed.
        let space = if trim_space {
            None
        } else if classes.is_empty() {
            doc.new_text(" ".into(), span)
        } else {
            doc.new_node(NodeKind::Inline, span).inspect(|&inline| {
                doc.append_text(inline, " ".into(), span);
                doc.set_attr(inline, "classes", AttrValue::List(classes.to_vec()));
            })
        };
        let next = doc.get(reference).and_then(crate::tree::Node::next_sibling);
        for node in space.into_iter().chain([refnode]) {
            match next {
                Some(next) => doc.insert_before(parent, next, node),
                None => doc.append_child(parent, node),
            }
        }
    }
}
