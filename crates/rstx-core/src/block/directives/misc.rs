// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Miscellaneous directives (docutils' `directives/misc.py`).

use super::{Call, DirectiveError, Run, Spec};
use crate::block::explicit::After;
use crate::block::{Machine, Parser};
use crate::diagnostics::Level;
use crate::tree::{AttrValue, NodeId, NodeKind};

pub(super) const REPLACE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

impl<'s> Parser<'s, '_> {
    /// The `replace` directive: the content, one paragraph, becomes the
    /// substitution's text.
    pub(super) fn replace(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        if call.substitution.is_none() {
            return Err(DirectiveError::error(format!(
                "Invalid context: the \"{}\" directive can only be used within a substitution \
                 definition.",
                call.name
            )));
        }
        call.assert_has_content()?;
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        Ok(Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Replace {
                element,
                name: call.name.clone(),
                lineno: call.lineno,
            },
        })
    }

    /// The rest of `Replace.run` after the nested parse into `element`:
    /// the paragraph's children, after the system messages.
    pub(in crate::block) fn finish_replace(
        &mut self,
        m: &Machine<'s>,
        element: NodeId,
        name: &str,
        lineno: isize,
    ) -> Vec<NodeId> {
        let mut paragraph = None;
        let mut messages = Vec::new();
        for elem in self.doc.take_children(element) {
            match self.doc.get(elem).map(crate::tree::Node::kind) {
                Some(NodeKind::Paragraph) if paragraph.is_none() => paragraph = Some(elem),
                Some(NodeKind::SystemMessage) => {
                    self.doc
                        .set_attr(elem, "backrefs", AttrValue::List(Vec::new()));
                    messages.push(elem);
                }
                _ => {
                    let msg = format!(
                        "Error in \"{name}\" directive: may contain a single paragraph only."
                    );
                    return self
                        .report(m, Level::Error, &msg, Some(lineno))
                        .into_iter()
                        .collect();
                }
            }
        }
        if let Some(paragraph) = paragraph {
            messages.extend(self.doc.take_children(paragraph));
        }
        messages
    }
}
