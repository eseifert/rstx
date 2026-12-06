// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/writer_aux.py`: transforms some writers ask for.

use crate::tree::{Document, Node, NodeKind};

/// The class name of an admonition element and docutils' English label of
/// a specific one.
fn admonition(kind: NodeKind) -> Option<(&'static str, Option<&'static str>)> {
    Some(match kind {
        NodeKind::Admonition => ("admonition", None),
        NodeKind::Attention => ("attention", Some("Attention!")),
        NodeKind::Caution => ("caution", Some("Caution!")),
        NodeKind::Danger => ("danger", Some("!DANGER!")),
        NodeKind::Error => ("error", Some("Error")),
        NodeKind::Hint => ("hint", Some("Hint")),
        NodeKind::Important => ("important", Some("Important")),
        NodeKind::Note => ("note", Some("Note")),
        NodeKind::Tip => ("tip", Some("Tip")),
        NodeKind::Warning => ("warning", Some("Warning")),
        _ => return None,
    })
}

/// `Admonitions`: specific admonitions (`note`, ...) become generic ones
/// with a title; every admonition gets its element name as a class.
pub(super) fn admonitions(doc: &mut Document) {
    let root = doc.root();
    for node in doc.descendants(root) {
        let Some((name, label)) = doc.get(node).map(Node::kind).and_then(admonition) else {
            continue;
        };
        doc.list_attr_mut(node, "classes").push(name.to_owned());
        let Some(label) = label else {
            continue;
        };
        let span = doc.span_of(node);
        let Some(generic) = doc.new_node(NodeKind::Admonition, span) else {
            return;
        };
        let attrs = doc
            .get(node)
            .map(|n| n.attrs().to_vec())
            .unwrap_or_default();
        for attr in attrs {
            doc.set_attr(generic, &attr.name, attr.value);
        }
        if let Some(title) = doc.append(generic, NodeKind::Title, span) {
            doc.append_text(title, label.to_owned(), span);
        }
        // The children move; nested admonitions are still visited, as the
        // list of nodes was made before.
        for child in doc.take_children(node) {
            doc.append_child(generic, child);
        }
        doc.replace_self(node, &[generic]);
    }
}
