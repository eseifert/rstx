// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's transforms of the document (`transforms/__init__.py`) that do
//! not belong to a directive or role.

use rstx_core::extension::{DocumentTransform, Extensions, TransformContext};
use rstx_core::{NodeId, NodeKind};

/// Registers the transforms.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_transform(AutoNumbering);
    extensions.add_transform(DefaultSubstitutions);
    extensions.add_transform(FilterSystemMessages);
}

/// Sphinx's `DefaultSubstitutions`: `|version|`, `|release|`, `|today|`
/// and `|translation progress|`, unless the document defines them, become
/// what Sphinx makes of them without a configuration: empty, the date of
/// [`ParseOptions::date`](rstx_core::ParseOptions::date) (if it is set) and
/// Sphinx's text for a document that is not translated.
struct DefaultSubstitutions;

impl DocumentTransform for DefaultSubstitutions {
    /// Before docutils' `Substitutions`.
    fn priority(&self) -> u32 {
        210
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut defined = Vec::new();
        let mut references = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get(id) else {
                continue;
            };
            match node.kind() {
                NodeKind::SubstitutionDefinition => {
                    if let Some(rstx_core::AttrValue::List(names)) = node.attr("names") {
                        defined.extend(names.iter().cloned());
                    }
                }
                NodeKind::SubstitutionReference => {
                    if let Some(rstx_core::AttrValue::Str(name)) = node.attr("refname") {
                        references.push((id, name.clone()));
                    }
                }
                _ => {}
            }
            stack.extend(doc.children(id));
        }
        let date = cx.options().date;
        for (id, name) in references {
            if defined.contains(&name) {
                continue;
            }
            let text = match name.as_str() {
                "version" | "release" => String::new(),
                "translation progress" => "no translated elements!".to_owned(),
                "today" => match date {
                    Some(date) => rstx_core::__private::strftime("%b %d, %Y", date),
                    None => continue,
                },
                _ => continue,
            };
            let span = cx
                .document()
                .get(id)
                .map(rstx_core::Node::span)
                .unwrap_or_default();
            let text = cx.new_text(&text, span);
            cx.replace(id, &text.into_iter().collect::<Vec<_>>());
        }
    }
}

/// Sphinx's `FilterSystemMessages`: unless
/// [`ParseOptions::keep_warnings`](rstx_core::ParseOptions::keep_warnings)
/// is on (Sphinx's `keep_warnings`, off by default), system messages are
/// removed from the document, after every other transform. They remain
/// diagnostics; unlike docutils' `FilterMessages`, the `problematic` nodes
/// that refer to them stay.
struct FilterSystemMessages;

impl DocumentTransform for FilterSystemMessages {
    fn priority(&self) -> u32 {
        999
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        if cx.options().keep_warnings {
            return;
        }
        let doc = cx.document();
        let mut messages = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            if doc.get(id).map(rstx_core::Node::kind) == Some(NodeKind::SystemMessage) {
                messages.push(id);
                continue;
            }
            stack.extend(doc.children(id));
        }
        for id in messages {
            cx.remove(id);
        }
    }
}

/// Sphinx's `AutoNumbering`: figures, tables and code blocks with a
/// caption or title get an id, so that they can be referred to.
struct AutoNumbering;

impl DocumentTransform for AutoNumbering {
    fn priority(&self) -> u32 {
        210
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut numbered = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get(id) else {
                continue;
            };
            let enumerable = matches!(
                node.kind(),
                NodeKind::Figure | NodeKind::Table | NodeKind::Container
            );
            let titled = || {
                doc.children(id).any(|c| {
                    doc.get(c)
                        .is_some_and(|n| matches!(n.kind(), NodeKind::Caption | NodeKind::Title))
                })
            };
            let has_ids = matches!(node.attr("ids"), Some(rstx_core::AttrValue::List(ids)) if !ids.is_empty());
            if enumerable && !has_ids && titled() {
                numbered.push(id);
            }
            let children: Vec<NodeId> = doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        for id in numbered {
            cx.set_id(id);
        }
    }
}
