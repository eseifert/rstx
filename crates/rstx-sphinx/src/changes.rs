// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The version directives (Sphinx's `domains/changeset.py`):
//! `versionadded`, `versionchanged`, `deprecated` and `versionremoved`,
//! also spelt `version-added` and so on.

use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, FinishContext,
};
use rstx_core::{AttrValue, NodeId, NodeKind};

/// The names of the directives, the type they give their node, the label
/// and the class of the label.
const KINDS: &[(&str, &str, &str, &str)] = &[
    ("versionadded", "versionadded", "Added in version", "added"),
    ("version-added", "versionadded", "Added in version", "added"),
    (
        "versionchanged",
        "versionchanged",
        "Changed in version",
        "changed",
    ),
    (
        "version-changed",
        "versionchanged",
        "Changed in version",
        "changed",
    ),
    (
        "deprecated",
        "deprecated",
        "Deprecated since version",
        "deprecated",
    ),
    (
        "version-deprecated",
        "deprecated",
        "Deprecated since version",
        "deprecated",
    ),
    (
        "versionremoved",
        "versionremoved",
        "Removed in version",
        "removed",
    ),
    (
        "version-removed",
        "versionremoved",
        "Removed in version",
        "removed",
    ),
];

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    for &(name, kind, label, class) in KINDS {
        extensions.add_directive(name, VersionChange { kind, label, class });
    }
}

/// Sphinx's `VersionChange`: a `versionmodified` element with a label, the
/// explanation in the argument and the content.
struct VersionChange {
    kind: &'static str,
    label: &'static str,
    class: &'static str,
}

impl Directive for VersionChange {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 1)
            .final_argument_whitespace(true)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let Some(node) = cx.new_element(NodeKind::VersionModified) else {
            return Ok(Vec::new());
        };
        let version = cx.arguments().first().cloned().unwrap_or_default();
        cx.set_attr(node, "type", AttrValue::Str(self.kind.to_owned()));
        cx.set_attr(node, "version", AttrValue::Str(version.clone()));
        let mut nodes = vec![node];
        if let Some(explanation) = cx.arguments().get(1).cloned()
            && let Some(paragraph) = cx.append_element(node, NodeKind::Paragraph)
        {
            nodes.extend(cx.parse_inline(paragraph, &explanation));
        }
        if !cx.content().is_empty() {
            cx.parse_content(node);
        }
        let label = format!("{} {version}", self.label);
        let class = self.class;
        cx.then(move |fx| add_label(fx, node, &label, class));
        Ok(nodes)
    }
}

/// Puts the label at the start of the first paragraph, or of a new one.
fn add_label(fx: &mut FinishContext<'_>, node: NodeId, label: &str, class: &str) {
    let doc = fx.document();
    let first = doc.children(node).next();
    let starts_with_paragraph = first
        .and_then(|id| doc.get(id))
        .is_some_and(|n| n.kind() == NodeKind::Paragraph);
    let text = if first.is_some() {
        format!("{label}: ")
    } else {
        format!("{label}.")
    };
    let Some(inline) = fx.new_element(NodeKind::Inline) else {
        return;
    };
    fx.add_class(inline, "versionmodified");
    fx.add_class(inline, class);
    if let Some(text) = fx.new_text(&text) {
        fx.append_child(inline, text);
    }
    match first {
        Some(paragraph) if starts_with_paragraph => {
            match fx.document().children(paragraph).next() {
                Some(start) => fx.insert_before(start, inline),
                None => fx.append_child(paragraph, inline),
            };
        }
        _ => {
            let Some(paragraph) = fx.new_element(NodeKind::Paragraph) else {
                return;
            };
            fx.append_child(paragraph, inline);
            match first {
                Some(first) => fx.insert_before(first, paragraph),
                None => fx.append_child(node, paragraph),
            };
        }
    }
}
