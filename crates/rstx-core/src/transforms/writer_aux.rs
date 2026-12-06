// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/writer_aux.py`: transforms some writers ask for.

use crate::options::ParseOptions;
use crate::tree::{Document, Node, NodeKind};

/// The class name of an admonition element, which is also the key of the
/// label of a specific one.
fn admonition(kind: NodeKind) -> Option<&'static str> {
    Some(match kind {
        NodeKind::Admonition => "admonition",
        NodeKind::Attention => "attention",
        NodeKind::Caution => "caution",
        NodeKind::Danger => "danger",
        NodeKind::Error => "error",
        NodeKind::Hint => "hint",
        NodeKind::Important => "important",
        NodeKind::Note => "note",
        NodeKind::Tip => "tip",
        NodeKind::Warning => "warning",
        _ => return None,
    })
}

/// `Admonitions`: specific admonitions (`note`, ...) become generic ones
/// with the label of the document's language as title; every admonition
/// gets its element name as a class.
pub(super) fn admonitions(doc: &mut Document, opts: &ParseOptions) {
    let line = doc.end_line();
    let language = doc.language(&opts.language_code, line);
    let root = doc.root();
    let kinds = NodeKind::ALL
        .iter()
        .copied()
        .filter(|&k| admonition(k).is_some())
        .collect::<Vec<_>>();
    for node in doc.descendants_of(root, &kinds) {
        let Some(name) = doc.get(node).map(Node::kind).and_then(admonition) else {
            continue;
        };
        doc.list_attr_mut(node, "classes").push(name.to_owned());
        if name == "admonition" {
            continue;
        }
        let label = language.label(name);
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
