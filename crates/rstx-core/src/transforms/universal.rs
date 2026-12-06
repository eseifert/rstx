// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/universal.py`: transforms for any document.

use crate::options::ParseOptions;
use crate::tree::{AttrValue, Document, NodeId, NodeKind};

/// `Messages`: system messages from parsing or transforms that are not in
/// the tree go into a section of their own at the end.
pub(super) fn messages(doc: &mut Document) {
    let loose: Vec<NodeId> = doc
        .parse_messages()
        .iter()
        .chain(doc.transform_messages())
        .copied()
        .filter(|&msg| doc.get(msg).is_some_and(|n| n.parent().is_none()))
        .collect();
    if loose.is_empty() {
        return;
    }
    let span = doc.span_of(doc.root());
    let Some(section) = doc.new_node(NodeKind::Section, span) else {
        return;
    };
    doc.list_attr_mut(section, "classes")
        .push("system-messages".into());
    if let Some(title) = doc.append(section, NodeKind::Title, span) {
        doc.append_text(title, "Docutils System Messages".into(), span);
    }
    for msg in loose {
        doc.append_child(section, msg);
    }
    doc.clear_transform_messages();
    let root = doc.root();
    doc.append_child(root, section);
}

/// `FilterMessages`: removes system messages below the report level,
/// turns `problematic` nodes that refer to them into text, and removes a
/// system messages section that is left empty.
pub(super) fn filter_messages(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    let mut removed: Vec<String> = Vec::new();
    for node in doc.descendants(root) {
        let Some(n) = doc
            .get(node)
            .filter(|n| n.kind() == NodeKind::SystemMessage)
        else {
            continue;
        };
        let level = match n.attr("level") {
            Some(AttrValue::Int(level)) => *level,
            _ => continue,
        };
        if level >= i64::from(opts.report_level) {
            continue;
        }
        let ids = doc.list_attr(node, "ids").to_vec();
        doc.detach(node);
        for id in ids {
            doc.unregister_id(&id);
            removed.push(id);
        }
    }
    for node in doc.descendants(root) {
        let is_removed_ref = doc
            .get(node)
            .filter(|n| n.kind() == NodeKind::Problematic)
            .and_then(|_| doc.str_attr(node, "refid"))
            .is_some_and(|refid| removed.iter().any(|id| id == refid));
        if is_removed_ref {
            let text = doc.astext(node);
            let span = doc.span_of(node);
            if let Some(text) = doc.new_text(text, span) {
                doc.replace(node, text);
            }
        }
    }
    for node in doc.descendants(root) {
        let empty_messages_section = doc.get(node).is_some_and(|n| n.kind() == NodeKind::Section)
            && doc
                .list_attr(node, "classes")
                .iter()
                .any(|c| c == "system-messages")
            && doc.children(node).count() == 1;
        if empty_messages_section {
            doc.detach(node);
        }
    }
}

/// `TestMessages`: appends the transform messages that are not in the tree
/// to the document, for testing.
pub(super) fn test_messages(doc: &mut Document) {
    let root = doc.root();
    for msg in doc.transform_messages().to_vec() {
        if doc.get(msg).is_some_and(|n| n.parent().is_none()) {
            doc.append_child(root, msg);
        }
    }
}

/// `StripComments`: removes comments, if the option asks for it.
pub(super) fn strip_comments(doc: &mut Document, opts: &ParseOptions) {
    if !opts.strip_comments {
        return;
    }
    let root = doc.root();
    for node in doc.descendants(root) {
        if doc.get(node).is_some_and(|n| n.kind() == NodeKind::Comment) {
            doc.detach(node);
        }
    }
}

/// `StripClassesAndElements`: removes the elements with any of the classes
/// `strip_elements_with_classes`, then the classes `strip_classes`.
pub(super) fn strip_classes_and_elements(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    if !opts.strip_elements_with_classes.is_empty() {
        let strip: Vec<NodeId> = doc
            .descendants(root)
            .into_iter()
            .filter(|&n| {
                doc.list_attr(n, "classes")
                    .iter()
                    .any(|c| opts.strip_elements_with_classes.contains(c))
            })
            .collect();
        for node in strip {
            doc.detach(node);
        }
    }
    if opts.strip_classes.is_empty() {
        return;
    }
    for node in std::iter::once(root).chain(doc.descendants(root)) {
        if doc.get(node).is_some_and(|n| n.kind() != NodeKind::Text) {
            for class in &opts.strip_classes {
                let classes = doc.list_attr_mut(node, "classes");
                if let Some(i) = classes.iter().position(|c| c == class) {
                    classes.remove(i);
                }
            }
        }
    }
}
