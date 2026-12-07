// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's directives for body elements (`directives/other.py` and
//! `directives/admonitions.py`): `seealso`, `centered`, `hlist`, `acks`
//! and `tabularcolumns`.

use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, FinishContext,
    OptionKind, OptionValue,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    for name in ["sectionauthor", "moduleauthor", "codeauthor"] {
        extensions.add_directive(name, Author);
    }
    for name in ["cssclass", "rst-class"] {
        extensions.add_directive_alias(name, "class");
    }
    extensions.add_directive("seealso", SeeAlso);
    extensions.add_directive("centered", Centered);
    extensions.add_directive("hlist", HList);
    extensions.add_directive("acks", Acks);
    extensions.add_directive("tabularcolumns", TabularColumns);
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

/// The single bullet list the content of `holder` must be, as Sphinx's
/// `hlist` and `acks` want it; `None` (with Sphinx's warning) otherwise.
fn single_bullet_list(fx: &mut FinishContext<'_>, holder: NodeId, name: &str) -> Option<NodeId> {
    let doc = fx.document();
    let mut children = doc.children(holder);
    let list = match (children.next(), children.next()) {
        (Some(list), None)
            if doc.get(list).map(rstx_core::Node::kind) == Some(NodeKind::BulletList) =>
        {
            Some(list)
        }
        _ => None,
    };
    if list.is_none() {
        fx.diagnostic(Level::Warning, &format!(".. {name} content is not a list"));
    }
    list
}

/// Sphinx's `HList`: the items of the content's bullet list distributed
/// over columns (2 by default).
struct HList;

impl Directive for HList {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .option("columns", OptionKind::Int)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let columns = match cx.option("columns") {
            Some(OptionValue::Int(n)) => *n,
            _ => 2,
        };
        // Sphinx divides by the number of columns.
        let Ok(columns) = usize::try_from(columns) else {
            return Err(DirectiveError::error("integer division or modulo by zero"));
        };
        if columns == 0 {
            return Err(DirectiveError::error("integer division or modulo by zero"));
        }
        let (Some(hlist), Some(holder)) = (
            cx.new_element(NodeKind::Hlist),
            cx.new_element(NodeKind::Container),
        ) else {
            return Ok(Vec::new());
        };
        cx.set_attr(hlist, "ncolumns", AttrValue::Str(columns.to_string()));
        cx.parse_content(holder);
        cx.then(move |fx| {
            let Some(list) = single_bullet_list(fx, holder, "hlist") else {
                fx.discard(hlist);
                return;
            };
            let items: Vec<NodeId> = fx.document().children(list).collect();
            let (per_column, more) = (items.len() / columns, items.len() % columns);
            let mut items = items.into_iter();
            for column in 0..columns {
                let count = per_column + usize::from(column < more);
                let (Some(col), Some(bullets)) = (
                    fx.new_element(NodeKind::Hlistcol),
                    fx.new_element(NodeKind::BulletList),
                ) else {
                    return;
                };
                for item in items.by_ref().take(count) {
                    fx.remove(item);
                    fx.append_child(bullets, item);
                }
                fx.append_child(col, bullets);
                fx.append_child(hlist, col);
            }
        });
        Ok(vec![hlist])
    }
}

/// Sphinx's `Acks`: the content's bullet list in an `acks` element.
struct Acks;

impl Directive for Acks {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let (Some(acks), Some(holder)) = (
            cx.new_element(NodeKind::Acks),
            cx.new_element(NodeKind::Container),
        ) else {
            return Ok(Vec::new());
        };
        cx.parse_content(holder);
        cx.then(move |fx| {
            let Some(list) = single_bullet_list(fx, holder, "acks") else {
                fx.discard(acks);
                return;
            };
            fx.remove(list);
            fx.append_child(acks, list);
        });
        Ok(vec![acks])
    }
}

/// Sphinx's `TabularColumns`: the LaTeX column specification of the next
/// table, which only LaTeX output uses.
struct TabularColumns;

impl Directive for TabularColumns {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let spec = cx.arguments().first().cloned().unwrap_or_default();
        let Some(node) = cx.new_element(NodeKind::TabularColSpec) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "spec", AttrValue::Str(spec));
        Ok(vec![node])
    }
}

/// Sphinx's `Author` (`sectionauthor`, `moduleauthor`, `codeauthor`):
/// nothing, as Sphinx shows authors only with its `show_authors` setting,
/// off by default.
struct Author;

impl Directive for Author {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
    }

    fn run(&self, _: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        Ok(Vec::new())
    }
}
