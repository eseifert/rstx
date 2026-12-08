// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/misc.py`: the `class` directive's pending
//! transform and the post-processing of transitions.

use crate::hash::HashMap;
use std::collections::VecDeque;

use crate::diagnostics::Level;
use crate::pending::Detail;
use crate::tree::{AttrValue, Document, Node, NodeId, NodeKind};

/// docutils' `Invisible` elements.
fn is_invisible(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Comment | NodeKind::SubstitutionDefinition | NodeKind::Target | NodeKind::Pending
    )
}

/// Whether docutils' content model of `kind` includes body elements (it
/// prints `nodes.Body`).
fn has_body_content(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Admonition
            | K::Attention
            | K::BlockQuote
            | K::Caution
            | K::Citation
            | K::Compound
            | K::Container
            | K::Danger
            | K::Definition
            | K::Description
            | K::Document
            | K::Entry
            | K::Error
            | K::FieldBody
            | K::Footer
            | K::Footnote
            | K::Header
            | K::Hint
            | K::Important
            | K::Legend
            | K::ListItem
            | K::Note
            | K::Section
            | K::Sidebar
            | K::SystemMessage
            | K::Tip
            | K::Topic
            | K::Warning
    )
}

fn kind(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(Node::kind)
}

/// `ClassAttribute`: the classes of a `class` directive without content go
/// to the next element that is visible (a following sibling of the pending
/// node or of one of its ancestors); without one, the pending node becomes
/// an error.
///
/// `next` is [`next_elements`] of the document before the first `class`
/// transform ran; as these only remove pending nodes or replace them by
/// system messages, which are skipped, it stays right while they run.
pub(super) fn class_attribute(doc: &mut Document, pending: NodeId, next: &HashMap<NodeId, NodeId>) {
    let classes = match doc.pending(pending).and_then(|p| p.detail("class")) {
        Some(Detail::List(classes)) => classes.clone(),
        _ => Vec::new(),
    };
    let mut cur = pending;
    while let Some(parent) = doc.get(cur).and_then(Node::parent) {
        if let Some(&element) = next.get(&cur) {
            doc.list_attr_mut(element, "classes").extend(classes);
            doc.detach(pending);
            return;
        }
        cur = parent;
    }
    let directive = match doc.pending(pending).and_then(|p| p.detail("directive")) {
        Some(Detail::Str(name)) => name.clone(),
        _ => String::new(),
    };
    let msg = format!("No suitable element following \"{directive}\" directive");
    let line = doc.get(pending).and_then(Node::line).or(doc.end_line());
    let span = doc.span_of(pending);
    let Some(error) = doc.system_message(Level::Error, &msg, line, span) else {
        return;
    };
    let raw = doc.rawsource(pending).to_owned();
    if let Some(literal) = doc.new_node(NodeKind::LiteralBlock, span) {
        doc.set_attr(literal, "xml:space", AttrValue::Str("preserve".into()));
        if !raw.is_empty() {
            doc.append_text(literal, raw, span);
        }
        doc.append_child(error, literal);
    }
    doc.replace_self(pending, &[error]);
}

/// For each node, the first of its following siblings that the `class`
/// directive applies to: neither invisible nor a system message. Looking
/// them up one directive after another took time quadratic in the number
/// of directives and invisible elements.
pub(super) fn next_elements(doc: &Document) -> HashMap<NodeId, NodeId> {
    let mut next_elements = HashMap::default();
    let root = doc.root();
    for parent in std::iter::once(root).chain(doc.descendants(root)) {
        let children: Vec<NodeId> = doc.children(parent).collect();
        let mut next = None;
        for &child in children.iter().rev() {
            if let Some(next) = next {
                next_elements.insert(child, next);
            }
            if kind(doc, child).is_some_and(|k| !is_invisible(k) && k != NodeKind::SystemMessage) {
                next = Some(child);
            }
        }
    }
    next_elements
}

/// One level of docutils' `findall` while it iterates: Python's iteration
/// over the children of `parent`, which is at `current` and goes on with
/// `rest`. Changes to the list during the iteration are next to its
/// position, so they take constant time in a deque.
struct Frame {
    parent: NodeId,
    current: Option<NodeId>,
    rest: VecDeque<NodeId>,
}

impl Frame {
    fn new(doc: &Document, parent: NodeId) -> Self {
        Frame {
            parent,
            current: None,
            rest: doc.children(parent).collect(),
        }
    }
}

/// docutils' iteration over the document's nodes, emulated: changes to a
/// list of children that is being iterated affect what comes next, as in
/// Python.
struct Walk {
    stack: Vec<Frame>,
}

impl Walk {
    /// Removes `node` from its parent, in the tree and in the iteration.
    fn remove(&mut self, doc: &mut Document, node: NodeId) {
        let Some(parent) = doc.get(node).and_then(Node::parent) else {
            return;
        };
        for frame in self.stack.iter_mut().filter(|f| f.parent == parent) {
            if let Some(i) = frame.rest.iter().position(|&c| c == node) {
                frame.rest.remove(i);
            } else {
                // Removing the current element or one before it shifts the
                // rest, so the next one is skipped.
                if frame.current == Some(node) {
                    frame.current = None;
                }
                frame.rest.pop_front();
            }
        }
        doc.detach(node);
    }

    /// Inserts the detached `node` into `parent` after `after`.
    fn insert_after(&mut self, doc: &mut Document, parent: NodeId, after: NodeId, node: NodeId) {
        match doc.get(after).and_then(Node::next_sibling) {
            Some(next) => doc.insert_before(parent, next, node),
            None => doc.append_child(parent, node),
        }
        for frame in self.stack.iter_mut().filter(|f| f.parent == parent) {
            // The transform inserts only after the current element or the
            // one after it (a transition it moved there).
            if frame.current == Some(after) {
                frame.rest.push_front(node);
            } else if let Some(i) = frame.rest.iter().position(|&c| c == after) {
                frame.rest.insert(i + 1, node);
            }
        }
    }
}

/// docutils' `transition.ignored_siblings`.
fn ignored_sibling(kind: Option<NodeKind>) -> bool {
    matches!(
        kind,
        Some(
            NodeKind::Decoration
                | NodeKind::Meta
                | NodeKind::Pending
                | NodeKind::SubstitutionDefinition
                | NodeKind::Subtitle
                | NodeKind::Target
                | NodeKind::Title
        )
    )
}

/// `Transitions`: transitions that end a section move up the tree; those
/// at the start or end of the document or a section, after another one, or
/// outside the document or a section get a warning.
pub(super) fn transitions(doc: &mut Document) {
    if !doc.made(NodeKind::Transition) {
        return;
    }
    let root = doc.root();
    let mut walk = Walk {
        stack: vec![Frame::new(doc, root)],
    };
    while let Some(frame) = walk.stack.last_mut() {
        let Some(node) = frame.rest.pop_front() else {
            walk.stack.pop();
            continue;
        };
        frame.current = Some(node);
        if kind(doc, node) == Some(NodeKind::Transition) {
            visit_transition(doc, &mut walk, node);
        }
        if doc.children(node).next().is_some() {
            walk.stack.push(Frame::new(doc, node));
        }
    }
}

/// `Transitions.visit_transition`.
fn visit_transition(doc: &mut Document, walk: &mut Walk, node: NodeId) {
    let Some(parent) = doc.get(node).and_then(Node::parent) else {
        return;
    };
    let (mut begin, mut end, mut follow) = (false, false, false);
    if matches!(
        kind(doc, parent),
        Some(NodeKind::Document | NodeKind::Section)
    ) {
        // `transition.validate_position`, through the links: the siblings
        // are looked at up to the next one that is not ignored, which keeps
        // the work for all transitions linear.
        let prev = doc.get(node).and_then(Node::prev_sibling);
        follow = prev.is_some_and(|p| kind(doc, p) == Some(NodeKind::Transition));
        let only_ignored = |mut sibling: Option<NodeId>, forward: bool| loop {
            let Some(s) = sibling else {
                return true;
            };
            if !ignored_sibling(kind(doc, s)) {
                return false;
            }
            sibling = doc.get(s).and_then(|n| {
                if forward {
                    n.next_sibling()
                } else {
                    n.prev_sibling()
                }
            });
        };
        begin = only_ignored(prev, false);
        end = only_ignored(doc.get(node).and_then(Node::next_sibling), true);
    } else {
        warn(
            doc,
            walk,
            node,
            "Transition only valid as child of <document> or <section>.",
        );
    }
    if end {
        // Move the transition after the closest ancestor that is not the
        // last child of its parent.
        let mut sibling = parent;
        let mut moved = false;
        while let Some(up) = doc.get(sibling).and_then(Node::parent) {
            if doc.get(sibling).and_then(Node::next_sibling).is_some() {
                walk.remove(doc, node);
                walk.insert_after(doc, up, sibling, node);
                moved = true;
                break;
            }
            sibling = up;
        }
        if !moved {
            warn(doc, walk, node, "Transition at the end of the document.");
        }
    }
    if begin {
        let tag = doc
            .get(node)
            .and_then(Node::parent)
            .and_then(|p| doc.get(p))
            .map_or("", |p| p.kind().name());
        warn(
            doc,
            walk,
            node,
            &format!("Transition at the start of the {tag}."),
        );
    } else if follow {
        warn(
            doc,
            walk,
            node,
            "At least one body element should separate transitions.",
        );
    }
}

/// `Transitions.warn`: a warning about `node`, inserted after it if its
/// parent may contain body elements.
fn warn(doc: &mut Document, walk: &mut Walk, node: NodeId, message: &str) {
    let line = doc.source_line_of(node);
    let span = doc.span_of(node);
    let Some(warning) = doc.system_message(Level::Warning, message, line, span) else {
        return;
    };
    if let Some(parent) = doc.get(node).and_then(Node::parent)
        && kind(doc, parent).is_some_and(has_body_content)
    {
        walk.insert_after(doc, parent, node, warning);
    }
}
