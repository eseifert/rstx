// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Admonitions (docutils' `directives/admonitions.py`): `note`, `warning`
//! and the others, and the generic `admonition` with its own title.

use super::{CLASS_NAME, Call, DirectiveError, Run, Spec};
use crate::block::{Machine, Parser};
use crate::names::make_id;
use crate::tree::{AttrValue, NodeKind};

/// The specific admonitions (`note`, `warning`, ...).
pub(super) const ADMONITION: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: true,
    options: CLASS_NAME,
    content: true,
};

/// The generic `admonition`, whose argument is its title.
pub(super) const GENERIC_ADMONITION: Spec = Spec {
    required: 1,
    ..ADMONITION
};

impl<'s> Parser<'s, '_> {
    /// `BaseAdmonition.run`: an admonition of `kind` with the content
    /// parsed into it.
    pub(super) fn admonition(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        kind: NodeKind,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let Some(node) = self.doc.new_node(kind, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.set_option_attrs(node, call);
        self.add_name(m, node, call);
        let line = self.source_line(m, Some(call.lineno));
        self.doc.set_line(node, line);
        if kind == NodeKind::Admonition {
            let text = call.arguments.first().map_or("", String::as_str);
            if let Some(title) = self.doc.append(node, NodeKind::Title, call.span) {
                self.doc.set_line(title, line);
                for msg in self.inline_text(m, title, text, call.span, line) {
                    self.doc.append_child(node, msg);
                }
            }
            if call.option("class").is_none() {
                let class = format!("admonition-{}", make_id(text));
                self.doc
                    .set_attr(node, "classes", AttrValue::List(vec![class]));
            }
        }
        Ok(Run::Nested {
            nodes: vec![node],
            node,
            content: call.content,
            offset: call.content_offset,
        })
    }
}
