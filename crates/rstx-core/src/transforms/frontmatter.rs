// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/frontmatter.py`: the document title and subtitle,
//! section subtitles and the bibliographic fields.

use crate::options::ParseOptions;
use crate::tree::{AttrValue, Document, Node, NodeId, NodeKind};

/// docutils' `PreBibliographic` elements, which may precede the title.
fn is_prebibliographic(kind: Option<NodeKind>) -> bool {
    matches!(
        kind,
        Some(
            NodeKind::Comment
                | NodeKind::Decoration
                | NodeKind::Meta
                | NodeKind::Pending
                | NodeKind::Raw
                | NodeKind::SubstitutionDefinition
                | NodeKind::Subtitle
                | NodeKind::SystemMessage
                | NodeKind::Target
                | NodeKind::Title
        )
    )
}

fn kind(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(Node::kind)
}

/// `TitlePromoter.candidate_index`: the section to promote, which must be
/// the only child of `node` after the `PreBibliographic` ones, and its
/// index.
fn candidate(doc: &Document, node: NodeId) -> Option<(NodeId, usize)> {
    let children: Vec<NodeId> = doc.children(node).collect();
    let index = children
        .iter()
        .position(|&c| !is_prebibliographic(kind(doc, c)))?;
    let &section = children.get(index)?;
    (index + 1 == children.len() && kind(doc, section) == Some(NodeKind::Section))
        .then_some((section, index))
}

/// docutils' `update_all_atts_concatenating(source, replace=True,
/// and_source=True)`: the list attributes of `source` are appended to those
/// of `target` (without duplicates), the others replace `target`'s.
fn take_attributes(doc: &mut Document, target: NodeId, source: NodeId) {
    let attrs = doc
        .get(source)
        .map(|n| n.attrs().to_vec())
        .unwrap_or_default();
    for attr in attrs {
        match attr.value {
            AttrValue::List(values)
                if matches!(attr.name.as_str(), "ids" | "classes" | "names" | "dupnames") =>
            {
                let list = doc.list_attr_mut(target, &attr.name);
                for value in values {
                    if !list.contains(&value) {
                        list.push(value);
                    }
                }
            }
            value => doc.set_attr(target, &attr.name, value),
        }
    }
}

/// Replaces the children of `node` with `children`.
fn set_children(doc: &mut Document, node: NodeId, children: &[NodeId]) {
    doc.take_children(node);
    for &child in children {
        doc.append_child(node, child);
    }
}

/// `TitlePromoter.promote_title`: the title of the lone top-level section
/// becomes `node`'s, and the section's contents its own.
fn promote_title(doc: &mut Document, node: NodeId) -> bool {
    let Some((section, index)) = candidate(doc, node) else {
        return false;
    };
    take_attributes(doc, node, section);
    let section_children = doc.take_children(section);
    let before: Vec<NodeId> = doc.children(node).take(index).collect();
    let mut children: Vec<NodeId> = section_children.iter().take(1).copied().collect();
    children.extend(before);
    children.extend(section_children.iter().skip(1));
    set_children(doc, node, &children);
    true
}

/// `TitlePromoter.promote_subtitle`: the title of the lone subsection
/// becomes `node`'s subtitle, and the subsection's contents its own.
fn promote_subtitle(doc: &mut Document, node: NodeId) -> bool {
    let Some((subsection, index)) = candidate(doc, node) else {
        return false;
    };
    let Some(subtitle) = doc.new_node(NodeKind::Subtitle, doc.span_of(subsection)) else {
        return false;
    };
    take_attributes(doc, subtitle, subsection);
    let sub_children = doc.take_children(subsection);
    if let Some(&title) = sub_children.first() {
        for child in doc.take_children(title) {
            doc.append_child(subtitle, child);
        }
    }
    let current: Vec<NodeId> = doc.children(node).collect();
    let mut children: Vec<NodeId> = current.iter().take(1).copied().collect();
    children.push(subtitle);
    children.extend(current.get(1..index).unwrap_or_default());
    children.extend(sub_children.iter().skip(1));
    set_children(doc, node, &children);
    true
}

/// `DocTitle`: the title (and subtitle) of a lone top-level section become
/// the document's, and the document's `title` attribute defaults to it.
pub(super) fn doc_title(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    if opts.doctitle_xform && promote_title(doc, root) {
        promote_subtitle(doc, root);
    }
    // `set_metadata`
    if doc.get(root).is_some_and(|n| n.attr("title").is_none())
        && let Some(first) = doc.children(root).next()
        && kind(doc, first) == Some(NodeKind::Title)
    {
        let title = doc.astext(first);
        doc.set_attr(root, "title", AttrValue::Str(title));
    }
}

/// `SectionSubTitle`: the title of a section's lone subsection becomes its
/// subtitle.
pub(super) fn section_sub_title(doc: &mut Document, opts: &ParseOptions) {
    if !opts.sectsubtitle_xform {
        return;
    }
    // Sections in document order, each looked at before its contents (which
    // the promotion changes).
    let root = doc.root();
    let mut stack: Vec<NodeId> = doc.children(root).collect();
    stack.reverse();
    while let Some(node) = stack.pop() {
        if kind(doc, node) == Some(NodeKind::Section) {
            promote_subtitle(doc, node);
        }
        let start = stack.len();
        stack.extend(doc.children(node));
        stack.get_mut(start..).unwrap_or_default().reverse();
    }
}
