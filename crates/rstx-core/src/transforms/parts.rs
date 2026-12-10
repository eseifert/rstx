// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/parts.py`: section numbers and tables of
//! contents, which the `sectnum` and `contents` directives ask for.

use crate::hash::HashMap;

use crate::pending::Detail;
use crate::tree::{AttrValue, Document, Node, NodeId, NodeKind};

fn kind(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(Node::kind)
}

/// The sections among the children of each element, which `sectnum` and
/// `contents` look for. Collecting them for each of these directives took
/// time quadratic in their number; as the transforms do not add or remove
/// sections, the lists stay right while they run.
pub(super) struct Sections(HashMap<NodeId, Vec<NodeId>>);

impl Sections {
    pub(super) fn new(doc: &Document) -> Self {
        let mut sections: HashMap<NodeId, Vec<NodeId>> = HashMap::default();
        for section in doc.descendants_of(doc.root(), &[NodeKind::Section]) {
            if let Some(parent) = doc.get(section).and_then(Node::parent) {
                sections.entry(parent).or_default().push(section);
            }
        }
        Sections(sections)
    }

    /// The sections among the children of `node`, in order.
    fn of(&self, node: NodeId) -> &[NodeId] {
        self.0.get(&node).map_or(&[], Vec::as_slice)
    }
}

/// `SectNum`: numbers the section titles, below `depth` levels, from
/// `start`, with `prefix` and `suffix`, or, `by_writer`, keeps the depth and
/// start for the writer; the pending node goes away.
pub(super) fn sect_num(doc: &mut Document, pending: NodeId, sections: &Sections, by_writer: bool) {
    let detail =
        |doc: &Document, name: &str| doc.pending(pending).and_then(|p| p.detail(name)).cloned();
    let depth = match detail(doc, "depth") {
        Some(Detail::Int(depth)) => depth,
        _ => i64::MAX,
    };
    let start = match detail(doc, "start") {
        Some(Detail::Int(start)) => start,
        _ => 1,
    };
    let text = |name: &str| match detail(doc, name) {
        Some(Detail::Str(s)) => s,
        _ => String::new(),
    };
    let (prefix, suffix) = (text("prefix"), text("suffix"));
    doc.detach(pending);
    if by_writer {
        let depth = (depth != i64::MAX).then_some(depth);
        doc.notes_mut().sectnum_by_writer = Some((depth, start));
        return;
    }
    let numbering = Numbering {
        depth,
        start,
        prefix,
        suffix,
    };
    // `update_section_numbers`, with an explicit stack.
    let root = doc.root();
    let mut stack = vec![(root, Vec::<String>::new(), 0i64)];
    while let Some((node, numbers, depth)) = stack.pop() {
        let depth = depth + 1;
        let first = if numbers.is_empty() {
            numbering.start
        } else {
            1
        };
        let mut children = Vec::new();
        for (number, &section) in (first..).zip(sections.of(node)) {
            let mut numbers = numbers.clone();
            numbers.push(number.to_string());
            numbering.number(doc, section, &numbers);
            if depth < numbering.depth {
                children.push((section, numbers, depth));
            }
        }
        stack.extend(children.into_iter().rev());
    }
}

struct Numbering {
    depth: i64,
    start: i64,
    prefix: String,
    suffix: String,
}

impl Numbering {
    /// Puts the number into the title of `section`.
    fn number(&self, doc: &mut Document, section: NodeId, numbers: &[String]) {
        let Some(title) = doc.children(section).next() else {
            return;
        };
        let span = doc.span_of(title);
        let Some(generated) = doc.new_node(NodeKind::Generated, span) else {
            return;
        };
        let text = format!(
            "{}{}{}\u{a0}\u{a0}\u{a0}",
            self.prefix,
            numbers.join("."),
            self.suffix
        );
        doc.append_text(generated, text, span);
        doc.list_attr_mut(generated, "classes")
            .push("sectnum".into());
        match doc.children(title).next() {
            Some(first) => doc.insert_before(title, first, generated),
            None => doc.append_child(title, generated),
        }
        doc.set_attr(title, "auto", AttrValue::Int(1));
    }
}

/// Where table of contents entries link back from the section titles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Backlinks {
    Entry,
    Top,
    None,
}

/// `Contents`: the pending node becomes a nested bullet list of the
/// sections of the document, or of the section that contains it (`local`).
pub(super) fn contents(
    doc: &mut Document,
    pending: NodeId,
    sections: &Sections,
    toc_backlinks: crate::TocBacklinks,
    toc_by_writer: bool,
) {
    let Some(topic) = doc.get(pending).and_then(Node::parent) else {
        return;
    };
    let line = doc.source_line_of(topic);
    let toc_id = doc.set_id(topic, None, line);
    // The writer makes the table of contents.
    if toc_by_writer {
        return;
    }
    let details = doc.pending(pending).cloned();
    let detail = |name: &str| details.as_ref().and_then(|p| p.detail(name)).cloned();
    let start = if detail("local").is_some() {
        let mut node = doc.get(topic).and_then(Node::parent);
        while let Some(n) =
            node.filter(|&n| !matches!(kind(doc, n), Some(NodeKind::Section | NodeKind::Document)))
        {
            node = doc.get(n).and_then(Node::parent);
        }
        node.unwrap_or(doc.root())
    } else {
        doc.root()
    };
    let backlinks = match detail("backlinks") {
        Some(Detail::Str(b)) if b == "top" => Backlinks::Top,
        Some(Detail::Str(b)) if b == "entry" => Backlinks::Entry,
        Some(_) => Backlinks::None,
        None => match toc_backlinks {
            crate::TocBacklinks::Top => Backlinks::Top,
            crate::TocBacklinks::None => Backlinks::None,
            _ => Backlinks::Entry,
        },
    };
    let depth = match detail("depth") {
        Some(Detail::Int(depth)) => depth,
        _ => i64::MAX,
    };
    let builder = Builder {
        backlinks,
        depth,
        toc_id,
        sections,
    };
    match builder.build(doc, start, 1) {
        Some(list) => doc.replace_self(pending, &[list]),
        None => {
            doc.detach(topic);
        }
    }
}

struct Builder<'a> {
    backlinks: Backlinks,
    depth: i64,
    toc_id: String,
    sections: &'a Sections,
}

impl Builder<'_> {
    /// `Contents.build_contents`: the bullet list for the sections of
    /// `node` (recursion is bounded by the depth of the sections).
    fn build(&self, doc: &mut Document, node: NodeId, level: i64) -> Option<NodeId> {
        let mut entries = Vec::new();
        let mut auto = false;
        for &section in self.sections.of(node) {
            let Some(title) = doc.children(section).next() else {
                continue;
            };
            auto = doc.get(title).is_some_and(|t| t.attr("auto").is_some());
            let span = doc.span_of(title);
            let reference = doc.new_node(NodeKind::Reference, span)?;
            let section_id = doc
                .list_attr(section, "ids")
                .first()
                .cloned()
                .unwrap_or_default();
            doc.set_attr(reference, "refid", AttrValue::Str(section_id));
            for child in entry_text(doc, title) {
                doc.append_child(reference, child);
            }
            let line = doc.source_line_of(section);
            let ref_id = doc.set_id_with_prefix(reference, None, line, Some("toc-entry"));
            let paragraph = doc.new_node(NodeKind::Paragraph, span)?;
            doc.append_child(paragraph, reference);
            let item = doc.new_node(NodeKind::ListItem, span)?;
            doc.append_child(item, paragraph);
            let has_reference = doc
                .descendants(title)
                .into_iter()
                .any(|n| kind(doc, n) == Some(NodeKind::Reference));
            if !has_reference {
                match self.backlinks {
                    Backlinks::Entry => doc.set_attr(title, "refid", AttrValue::Str(ref_id)),
                    Backlinks::Top => {
                        doc.set_attr(title, "refid", AttrValue::Str(self.toc_id.clone()));
                    }
                    Backlinks::None => {}
                }
            }
            if level < self.depth
                && let Some(sub) = self.build(doc, section, level + 1)
            {
                doc.append_child(item, sub);
            }
            entries.push(item);
        }
        if entries.is_empty() {
            return None;
        }
        let span = doc.span_of(node);
        let list = doc.new_node(NodeKind::BulletList, span)?;
        for entry in entries {
            doc.append_child(list, entry);
        }
        if auto {
            doc.list_attr_mut(list, "classes").push("auto-toc".into());
        }
        Some(list)
    }
}

/// `Contents.copy_and_filter` (`ContentsFilter`): a copy of the title's
/// contents without footnote and citation references, with images as their
/// alternative text, and with references, targets and problematic nodes
/// replaced by their contents.
fn entry_text(doc: &mut Document, title: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    for child in doc.children(title).collect::<Vec<_>>() {
        copy_filtered(doc, child, &mut out);
    }
    out
}

/// Appends the filtered copy of `node` to `out`.
fn copy_filtered(doc: &mut Document, node: NodeId, out: &mut Vec<NodeId>) {
    match kind(doc, node) {
        Some(NodeKind::CitationReference | NodeKind::FootnoteReference) | None => {}
        Some(NodeKind::Image) => {
            if let Some(alt) = doc.str_attr(node, "alt").map(str::to_owned) {
                let span = doc.span_of(node);
                out.extend(doc.new_text(alt, span));
            }
        }
        Some(NodeKind::Problematic | NodeKind::Reference | NodeKind::Target) => {
            for child in doc.children(node).collect::<Vec<_>>() {
                copy_filtered(doc, child, out);
            }
        }
        Some(NodeKind::Text) => out.extend(doc.deep_copy(node)),
        Some(_) => {
            let Some(copy) = doc.shallow_copy(node) else {
                return;
            };
            let mut children = Vec::new();
            for child in doc.children(node).collect::<Vec<_>>() {
                copy_filtered(doc, child, &mut children);
            }
            for child in children {
                doc.append_child(copy, child);
            }
            out.push(copy);
        }
    }
}
