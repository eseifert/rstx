// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives for document parts (docutils' `directives/parts.py`) and
//! `target-notes` (`directives/references.py`). They leave pending nodes
//! that transforms replace once the whole document is parsed.

use super::body::invalid_pseudo_section_parent;
use super::{CLASS, Call, Conv, DirectiveError, OptValue, Run, Spec};
use crate::block::{Machine, Parser};
use crate::names::fully_normalize_name;
use crate::pending::{Detail, Pending, Transform};
use crate::tree::{Node, NodeId, NodeKind, Span};

pub(super) const CONTENTS: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: &[
        ("depth", Conv::NonnegativeInt),
        ("local", Conv::Flag),
        ("backlinks", Conv::Choice(&["top", "entry", "none"])),
        CLASS,
    ],
    content: false,
};

pub(super) const SECTNUM: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[
        ("depth", Conv::Int),
        ("start", Conv::Int),
        ("prefix", Conv::UnchangedRequired),
        ("suffix", Conv::UnchangedRequired),
    ],
    content: false,
};

pub(super) const DECORATION: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

pub(super) const TARGET_NOTES: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[CLASS],
    content: false,
};

/// docutils' English label of the table of contents
/// (`languages.en.labels['contents']`).
const CONTENTS_LABEL: &str = "Contents";

/// The options of `call` as the details of a pending node
/// (`pending.details.update(self.options)`).
fn details(call: &Call) -> Vec<(String, Detail)> {
    call.options
        .iter()
        .filter_map(|(name, value)| {
            let detail = match value {
                OptValue::None => Detail::None,
                OptValue::Str(s) => Detail::Str(s.clone()),
                OptValue::Int(n) => Detail::Int(*n),
                OptValue::List(items) => Detail::List(items.clone()),
                // No option of these directives has such values.
                OptValue::IntList(_) => return None,
            };
            Some(((*name).to_owned(), detail))
        })
        .collect()
}

impl<'s> Parser<'s, '_> {
    /// The `contents` directive: a topic with the title and a pending node
    /// for the table of contents.
    pub(super) fn contents(&mut self, m: &Machine<'s>, call: &Call) -> Result<Run, DirectiveError> {
        let parent = self.doc.get(m.node).map(crate::tree::Node::kind);
        let allowed = matches!(
            parent,
            Some(NodeKind::Document | NodeKind::Section | NodeKind::Sidebar)
        );
        if !allowed && parent.is_some_and(invalid_pseudo_section_parent) {
            return Err(DirectiveError::error(format!(
                "The \"{}\" directive may not be used within topics or body elements.",
                call.name
            )));
        }
        let local = call.option("local").is_some();
        let Some(topic) = self.doc.new_node(NodeKind::Topic, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        let mut messages = Vec::new();
        let name = if let Some(title_text) = call.arguments.first() {
            if let Some(title) = self.doc.append(topic, NodeKind::Title, call.span) {
                let line = self.source_line(m, Some(call.lineno));
                messages = self.inline_text(m, title, title_text, call.span, line);
            }
            self.doc.astext(topic)
        } else {
            if !local && let Some(title) = self.doc.append(topic, NodeKind::Title, call.span) {
                self.doc
                    .append_text(title, CONTENTS_LABEL.to_owned(), call.span);
            }
            CONTENTS_LABEL.to_owned()
        };
        let classes = self.doc.list_attr_mut(topic, "classes");
        classes.push("contents".into());
        if let Some(OptValue::List(extra)) = call.option("class") {
            classes.extend(extra.iter().cloned());
        }
        if local {
            classes.push("local".into());
        }
        // docutils sets the topic's line to the one before the state
        // machine's current line.
        let line = self.machine_line(m).map(|l| l.saturating_sub(1));
        self.doc.set_line(topic, line);
        let name = fully_normalize_name(&name);
        if !self.doc.has_name(&name) {
            self.doc.list_attr_mut(topic, "names").push(name);
        }
        let fallback = self.source_line(m, None);
        self.doc.note_implicit_target(topic, None, fallback);
        let mut details = details(call);
        for (name, value) in &mut details {
            // The `backlinks` value "none" is `None`.
            if name == "backlinks" && *value == Detail::Str("none".into()) {
                *value = Detail::None;
            }
        }
        let pending = Pending::new(Transform::Contents, details);
        if let Some(pending) = self.doc.new_pending(pending, call.span) {
            self.doc.append_child(topic, pending);
        }
        let mut nodes = vec![topic];
        nodes.extend(messages);
        Ok(Run::Done(nodes))
    }

    /// The `header` or `footer` directive (`kind`): the content is parsed
    /// into the document's header or footer.
    pub(super) fn decoration(
        &mut self,
        call: &Call,
        kind: NodeKind,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let Some(decoration) = self.get_decoration(call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        let children: Vec<NodeId> = self.doc.children(decoration).collect();
        let existing = match kind {
            NodeKind::Header => children.first(),
            _ => children.last(),
        };
        let node = match existing {
            Some(&node) if self.doc.get(node).map(Node::kind) == Some(kind) => Some(node),
            _ => self.doc.new_node(kind, call.span).inspect(|&node| {
                match children.first().filter(|_| kind == NodeKind::Header) {
                    Some(&first) => self.doc.insert_before(decoration, first, node),
                    None => self.doc.append_child(decoration, node),
                }
            }),
        };
        let Some(node) = node else {
            return Ok(Run::Done(Vec::new()));
        };
        Ok(Run::Nested {
            nodes: Vec::new(),
            node,
            content: call.content,
            offset: call.content_offset,
        })
    }

    /// docutils' `document.get_decoration`: the document's `decoration`,
    /// created before the first child that is not a title or `meta`.
    fn get_decoration(&mut self, span: Span) -> Option<NodeId> {
        if let Some(decoration) = self.decoration {
            return Some(decoration);
        }
        let decoration = self.doc.new_node(NodeKind::Decoration, span)?;
        let root = self.doc.root();
        let next = self.doc.children(root).find(|&c| {
            !matches!(
                self.doc.get(c).map(Node::kind),
                Some(NodeKind::Title | NodeKind::Subtitle | NodeKind::Rubric | NodeKind::Meta)
            )
        });
        match next {
            Some(next) => self.doc.insert_before(root, next, decoration),
            None => self.doc.append_child(root, decoration),
        }
        self.decoration = Some(decoration);
        Some(decoration)
    }

    /// The `sectnum` directive: a pending node for section numbering.
    pub(super) fn sectnum(&mut self, call: &Call) -> Run {
        self.pending_directive(Transform::SectNum, call)
    }

    /// The `target-notes` directive: a pending node for the footnotes
    /// listing the external targets.
    pub(super) fn target_notes(&mut self, call: &Call) -> Run {
        self.pending_directive(Transform::TargetNotes, call)
    }

    /// A pending node for `transform` with the options of `call`.
    fn pending_directive(&mut self, transform: Transform, call: &Call) -> Run {
        let pending = Pending::new(transform, details(call));
        Run::Done(
            self.doc
                .new_pending(pending, call.span)
                .into_iter()
                .collect(),
        )
    }
}
