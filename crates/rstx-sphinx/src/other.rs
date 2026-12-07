// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's directives for body elements (`directives/other.py` and
//! `directives/admonitions.py`): `seealso` and `centered`.

use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionKind, OptionValue,
};
use rstx_core::{NodeId, NodeKind};

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("seealso", SeeAlso);
    extensions.add_directive("centered", Centered);
}

/// Sphinx's `SeeAlso`, an admonition (docutils' `BaseAdmonition`) whose
/// element is `seealso`.
struct SeeAlso;

impl Directive for SeeAlso {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .final_argument_whitespace(true)
            .option("class", OptionKind::Class)
            .option("name", OptionKind::Unchanged)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        if cx.content().is_empty() {
            return Err(DirectiveError::error(format!(
                "Content block expected for the \"{}\" directive; none found.",
                cx.name()
            )));
        }
        let Some(node) = cx.new_element(NodeKind::Seealso) else {
            return Ok(Vec::new());
        };
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(node, &class);
            }
        }
        cx.add_name(node);
        cx.parse_content(node);
        Ok(vec![node])
    }
}

/// Sphinx's `Centered`: the argument, parsed for inline markup, in a
/// `centered` element.
struct Centered;

impl Directive for Centered {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let Some(node) = cx.new_element(NodeKind::Centered) else {
            return Ok(Vec::new());
        };
        let text = cx.arguments().first().cloned().unwrap_or_default();
        let messages = cx.parse_inline(node, &text);
        Ok(std::iter::once(node).chain(messages).collect())
    }
}
