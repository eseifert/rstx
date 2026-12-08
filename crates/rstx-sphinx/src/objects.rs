// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `ObjectDescription` (`directives/__init__.py`), the base of
//! the directives that describe objects: what the domains share, with the
//! parts that differ in [`Describe`].

use rstx_core::__private::strip;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, FinishContext, OptionKind,
};

use crate::docfields::{FieldType, XrefContext};

/// What runs after the content of a description was parsed.
pub(crate) type AfterContent = Box<dyn FnOnce(&mut FinishContext<'_>)>;
use rstx_core::{AttrValue, NodeId, NodeKind};

/// The flags of `ObjectDescription`, with their old names after them.
pub(crate) const FLAGS: &[&str] = &[
    "no-index",
    "no-index-entry",
    "no-contents-entry",
    "no-typesetting",
    "noindex",
    "noindexentry",
    "nocontentsentry",
];

/// The flags a description was given.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flags {
    pub(crate) no_index: bool,
    pub(crate) no_index_entry: bool,
}

/// What an object directive does in its own way (the methods a subclass of
/// `ObjectDescription` overrides).
pub(crate) trait Describe: Send + Sync + 'static {
    /// The domain (empty for none) and the object type.
    fn names(&self) -> (&'static str, &'static str);

    /// The options besides the flags (`option_spec`), with the flags.
    fn spec(&self, spec: DirectiveSpec) -> DirectiveSpec {
        FLAGS
            .iter()
            .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag))
    }

    /// `handle_signature`: fills the signature node and returns the
    /// object's name, or `None` for Sphinx's `ValueError`.
    fn handle_signature(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        signature: &str,
    ) -> Option<String>;

    /// `_object_hierarchy_parts` and `_toc_entry_name`: the parts of the
    /// name of the signature `node` and its entry in tables of contents.
    fn toc(&self, _cx: &mut DirectiveContext<'_>, _node: NodeId) -> (Vec<String>, String) {
        (Vec::new(), String::new())
    }

    /// `add_target_and_index`: the ids of the signature, its index entries
    /// and the noted object.
    fn add_target_and_index(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        name: &str,
        flags: Flags,
        entries: &mut Vec<String>,
    );

    /// `before_content`, with the names of the objects, and what
    /// `after_content` does.
    fn before_content(
        &self,
        _cx: &mut DirectiveContext<'_>,
        _names: &[String],
    ) -> Option<AfterContent> {
        None
    }

    /// The doc fields of the domain (`doc_field_types`).
    fn field_types(&self) -> &'static [FieldType] {
        &[]
    }

    /// The domain and attributes of the cross-references of doc fields,
    /// when the content was parsed.
    fn field_xrefs(&self) -> fn(&mut FinishContext<'_>) -> XrefContext {
        |_| XrefContext {
            domain: "",
            attrs: Vec::new(),
        }
    }

    /// `transform_content`, before the content is parsed into `content`.
    fn content_start(&self, _cx: &mut DirectiveContext<'_>, _content: NodeId) {}
}

/// An object directive of the domain object `D`.
pub(crate) struct Object<D>(pub(crate) D);

impl<D: Describe> Directive for Object<D> {
    fn spec(&self) -> DirectiveSpec {
        self.0.spec(
            DirectiveSpec::new()
                .arguments(1, 0)
                .final_argument_whitespace(true)
                .content(true),
        )
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        Ok(run(&self.0, cx))
    }
}

/// `ObjectDescription.run`: an `index` with the object's index entries and
/// a `desc` with a `desc_signature` for each line of the argument and the
/// content in a `desc_content`.
fn run(describe: &impl Describe, cx: &mut DirectiveContext<'_>) -> Vec<NodeId> {
    let (domain, objtype) = describe.names();
    let (Some(index), Some(desc)) = (
        cx.new_element(NodeKind::Index),
        cx.new_element(NodeKind::Desc),
    ) else {
        return Vec::new();
    };
    let flag = |cx: &DirectiveContext<'_>, new: &str, old: &str| {
        cx.option(new).is_some() || cx.option(old).is_some()
    };
    let flags = Flags {
        no_index: flag(cx, "no-index", "noindex"),
        no_index_entry: flag(cx, "no-index-entry", "noindexentry"),
    };
    let no_typesetting = cx.option("no-typesetting").is_some();
    cx.set_attr(desc, "domain", AttrValue::Str(domain.to_owned()));
    cx.set_attr(desc, "objtype", AttrValue::Str(objtype.to_owned()));
    cx.set_attr(desc, "desctype", AttrValue::Str(objtype.to_owned()));
    for (new, old, value) in [
        ("no-index", "noindex", flags.no_index),
        ("no-index-entry", "noindexentry", flags.no_index_entry),
        (
            "no-contents-entry",
            "nocontentsentry",
            flag(cx, "no-contents-entry", "nocontentsentry"),
        ),
    ] {
        cx.set_attr(desc, new, AttrValue::Bool(value));
        cx.set_attr(desc, old, AttrValue::Bool(value));
    }
    cx.set_attr(desc, "no-typesetting", AttrValue::Bool(no_typesetting));
    if !domain.is_empty() {
        cx.add_class(desc, domain);
    }
    cx.add_class(desc, objtype);
    let mut entries = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let argument = cx.arguments().first().cloned().unwrap_or_default();
    for signature in argument.replace("\\\n", "").split('\n') {
        let signature = strip(signature);
        let Some(node) = cx.append_element(desc, NodeKind::DescSignature) else {
            break;
        };
        for class in ["sig", "sig-object", domain] {
            if !class.is_empty() {
                cx.add_class(node, class);
            }
        }
        let name = describe.handle_signature(cx, node, signature);
        let (parts, toc_name) = describe.toc(cx, node);
        // An empty tuple, which docutils writes, unlike an empty list.
        let parts = if parts.is_empty() {
            AttrValue::Str(String::new())
        } else {
            AttrValue::List(parts)
        };
        cx.set_attr(node, "_toc_parts", parts);
        cx.set_attr(node, "_toc_name", AttrValue::Str(toc_name));
        let Some(name) = name else {
            // `signode.clear(); signode += desc_name(sig, sig)`.
            append_name(cx, node, NodeKind::DescName, signature);
            continue;
        };
        if !names.contains(&name) {
            if !flags.no_index {
                describe.add_target_and_index(cx, node, &name, flags, &mut entries);
            }
            names.push(name);
        }
    }
    cx.set_attr(index, "entries", AttrValue::List(entries));
    let Some(content) = cx.append_element(desc, NodeKind::DescContent) else {
        return vec![index, desc];
    };
    let after = describe.before_content(cx, &names);
    describe.content_start(cx, content);
    cx.parse_content(content);
    // `DocFieldTransformer`, then `after_content`.
    let fields = describe.field_types();
    let field_xrefs = describe.field_xrefs();
    if after.is_some() || !fields.is_empty() {
        cx.then(move |fx| {
            if !fields.is_empty() {
                let xrefs = field_xrefs(fx);
                crate::docfields::transform_all(fx, content, fields, &xrefs);
            }
            if let Some(after) = after {
                after(fx);
            }
        });
    }
    if no_typesetting {
        return no_typesetting_nodes(cx, index, desc);
    }
    vec![index, desc]
}

/// Appends a `desc_name`, `desc_addname` or `desc_annotation` with `text`
/// to `node`, and returns it.
pub(crate) fn append_name(
    cx: &mut DirectiveContext<'_>,
    node: NodeId,
    kind: NodeKind,
    text: &str,
) -> Option<NodeId> {
    let name = cx.append_element(node, kind)?;
    let classes: &[&str] = match kind {
        NodeKind::DescName => &["sig-name", "descname"],
        NodeKind::DescAddname => &["sig-prename", "descclassname"],
        _ => &[],
    };
    for class in classes {
        cx.add_class(name, class);
    }
    cx.set_attr(name, "xml:space", AttrValue::Str("preserve".to_owned()));
    if !text.is_empty() {
        cx.append_text(name, text);
    }
    Some(name)
}

/// The nodes of a `no-typesetting` description: the index and a target
/// with the ids of the description, if it has any.
fn no_typesetting_nodes(cx: &mut DirectiveContext<'_>, index: NodeId, desc: NodeId) -> Vec<NodeId> {
    let doc = cx.document();
    let mut ids = Vec::new();
    let mut stack = vec![desc];
    while let Some(id) = stack.pop() {
        if let Some(AttrValue::List(own)) = doc.get(id).and_then(|n| n.attr("ids")) {
            ids.extend(own.iter().cloned());
        }
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    if ids.is_empty() {
        return vec![index];
    }
    let Some(target) = cx.new_element(NodeKind::Target) else {
        return vec![index];
    };
    cx.set_attr(target, "ids", AttrValue::List(ids));
    vec![index, target]
}
