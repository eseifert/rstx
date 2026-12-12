// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives and roles of extensions the subset does not know: kept as
//! they are, not reported as errors as docutils and Sphinx do, since a
//! document for Sphinx often uses extensions.

use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionValue, Role,
    RoleContext, RoleError,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

/// Registers the fallback directive.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.set_fallback_directive(Unknown);
    extensions.set_fallback_role(UnknownRole);
}

/// An unknown directive: a `generic` element with the directive's name
/// (`directive`), its argument (`arguments`) and options (`option-NAME`,
/// as a colon would make `option` an XML namespace prefix),
/// and its content, unparsed, in a literal block in the language `none`;
/// with an info diagnostic.
struct Unknown;

impl Directive for Unknown {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(0, 1)
            .final_argument_whitespace(true)
            .any_options(true)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let name = cx.name().to_owned();
        cx.diagnostic(
            Level::Info,
            &format!("Unknown directive type \"{name}\"; kept as it is."),
        );
        let Some(node) = cx.new_element(NodeKind::Generic) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "directive", AttrValue::Str(name));
        if let Some(argument) = cx.arguments().first().cloned() {
            cx.set_attr(node, "arguments", AttrValue::Str(argument));
        }
        let options: Vec<(String, String)> = cx
            .options()
            .map(|(name, value)| {
                let value = match value {
                    OptionValue::Str(s) => s.clone(),
                    _ => String::new(),
                };
                (name.to_owned(), value)
            })
            .collect();
        for (name, value) in options {
            cx.set_attr(node, &format!("option-{name}"), AttrValue::Str(value));
        }
        if !cx.content().is_empty() {
            let content = cx.content().join("\n");
            if let Some(literal) = cx.append_element(node, NodeKind::LiteralBlock) {
                cx.set_attr(literal, "xml:space", AttrValue::Str("preserve".to_owned()));
                // The content's language is unknown.
                cx.set_attr(literal, "language", AttrValue::Str("none".to_owned()));
                cx.append_text(literal, &content);
            }
        }
        Ok(vec![node])
    }
}

/// An unknown role: an `inline` element with the role's name (`role`) and
/// its text, with an info diagnostic.
struct UnknownRole;

impl Role for UnknownRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let name = cx.name().to_owned();
        cx.diagnostic(
            Level::Info,
            &format!("Unknown interpreted text role \"{name}\"; kept as it is."),
        );
        let Some(node) = cx.new_element(NodeKind::Inline) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "role", AttrValue::Str(name));
        let text = cx.text().to_owned();
        cx.append_text(node, &text);
        Ok(vec![node])
    }
}
