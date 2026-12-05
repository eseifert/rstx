// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Body element directives (docutils' `directives/body.py`).

use super::{CLASS_NAME, Call, OptValue, Run, Spec};
use crate::block::{Machine, Parser};
use crate::tree::{AttrValue, NodeId, NodeKind};

pub(super) const RUBRIC: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: CLASS_NAME,
    content: false,
};

impl<'s> Parser<'s, '_> {
    /// The `rubric` directive: an informal heading.
    pub(super) fn rubric(&mut self, m: &Machine<'s>, call: &Call) -> Run {
        let text = call.arguments.first().map_or("", String::as_str);
        let Some(rubric) = self.doc.new_node(NodeKind::Rubric, call.span) else {
            return Run::Done(Vec::new());
        };
        let line = self.source_line(m, Some(call.lineno));
        let messages = self.inline_text(m, rubric, text, call.span, line);
        self.set_classes(rubric, call);
        self.doc.set_line(rubric, line);
        self.add_name(m, rubric, call);
        let mut nodes = vec![rubric];
        nodes.extend(messages);
        Run::Done(nodes)
    }

    /// Sets the `classes` of `node` from the `class` option (docutils'
    /// `normalize_options` and the node constructor).
    pub(super) fn set_classes(&mut self, node: NodeId, call: &Call) {
        if let Some(OptValue::List(classes)) = call.option("class") {
            self.doc
                .set_attr(node, "classes", AttrValue::List(classes.clone()));
        }
    }
}
