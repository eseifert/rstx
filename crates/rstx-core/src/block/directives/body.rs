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
        self.set_option_attrs(rubric, call);
        self.doc.set_line(rubric, line);
        self.add_name(m, rubric, call);
        let mut nodes = vec![rubric];
        nodes.extend(messages);
        Run::Done(nodes)
    }

    /// Sets the options as attributes of `node`, like docutils' node
    /// constructors with `**normalize_options(self.options)`: `class`
    /// becomes `classes`, and `name` is left to `add_name`. (In a
    /// substitution definition, this includes the `alt` preset.)
    pub(super) fn set_option_attrs(&mut self, node: NodeId, call: &Call) {
        for (name, value) in &call.options {
            let (name, value) = match (*name, value) {
                ("name", _) => continue,
                ("class", value) => ("classes", value),
                (name, value) => (name, value),
            };
            let value = match value {
                OptValue::Str(s) => AttrValue::Str(s.clone()),
                OptValue::List(l) => AttrValue::List(l.clone()),
                OptValue::Int(i) => AttrValue::Int(*i),
            };
            self.doc.set_attr(node, name, value);
        }
    }
}
