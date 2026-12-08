// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's JavaScript domain (`domains/javascript.py`): `js:function`,
//! `js:method`, `js:class`, `js:data`, `js:attribute` and `js:module`,
//! with the nesting of objects in classes and modules, and the objects the
//! domain's roles refer to (`JavaScriptDomain.find_obj`).

use std::collections::HashMap;

use rstx_core::__private::strip;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, FinishContext,
    OptionKind,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

use crate::docfields::{FieldType, Shape, XrefContext};
use crate::ids::{make_id, make_plain_id};
use crate::index::entry_repr;
use crate::objects::{AfterContent, Describe, FLAGS, Flags, Object, append_name};
use crate::py_domain::{parameter_list, pseudo_arguments, sig};

/// The directives of the objects: name, and whether it describes a
/// callable (`JSCallable`) and nests (`JSConstructor`).
const DIRECTIVES: &[(&str, bool, bool)] = &[
    ("function", true, false),
    ("method", true, false),
    ("class", true, true),
    ("data", false, false),
    ("attribute", false, false),
];

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    for &(objtype, callable, nesting) in DIRECTIVES {
        let directive = Object(Js {
            objtype,
            callable,
            nesting,
        });
        extensions.add_directive(&format!("js:{objtype}"), directive);
    }
    extensions.add_directive("js:module", Module);
}

/// The objects the document describes and the JavaScript context
/// (`ref_context['js:...']`).
#[derive(Default)]
pub(crate) struct JsObjects {
    /// The ids of the objects, by full name (`objects`).
    objects: HashMap<String, String>,
    /// `js:module`.
    pub(crate) module: Option<String>,
    /// `js:object`: the object whose members are being described.
    pub(crate) object: Option<String>,
    /// `js:objects`: the classes whose members are being described.
    objects_stack: Vec<String>,
    /// The prefix of the last signature (`handle_signature`'s second
    /// result).
    prefix: Option<String>,
}

impl JsObjects {
    /// `find_obj`: the full name and id of the object `name` that a
    /// reference in `module` and `prefix` refers to; the most specific
    /// name first if `specific`, else the least.
    pub(crate) fn find(
        &self,
        module: Option<&str>,
        prefix: Option<&str>,
        name: &str,
        specific: bool,
    ) -> Option<(String, String)> {
        let name = name.strip_suffix("()").unwrap_or(name);
        let (module, prefix) = (
            module.filter(|m| !m.is_empty()),
            prefix.filter(|p| !p.is_empty()),
        );
        let mut searches = Vec::new();
        if let (Some(module), Some(prefix)) = (module, prefix) {
            searches.push(format!("{module}.{prefix}.{name}"));
        }
        if let Some(module) = module {
            searches.push(format!("{module}.{name}"));
        }
        if let Some(prefix) = prefix {
            searches.push(format!("{prefix}.{name}"));
        }
        searches.push(name.to_owned());
        if !specific {
            searches.reverse();
        }
        // The last name found counts.
        searches.into_iter().rev().find_map(|search| {
            let id = self.objects.get(&search)?.clone();
            Some((search, id))
        })
    }
}

/// An object directive of the domain (`JSObject`).
#[derive(Debug, Clone, Copy)]
struct Js {
    objtype: &'static str,
    /// `has_arguments`.
    callable: bool,
    /// `allow_nesting`.
    nesting: bool,
}

impl Describe for Js {
    fn names(&self) -> (&'static str, &'static str) {
        ("js", self.objtype)
    }

    fn spec(&self, spec: DirectiveSpec) -> DirectiveSpec {
        FLAGS
            .iter()
            .chain(&["single-line-parameter-list"])
            .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag))
    }

    fn handle_signature(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        signature: &str,
    ) -> Option<String> {
        let signature = strip(signature);
        let (member, arglist) = match signature.split_once('(') {
            Some((member, rest)) if signature.ends_with(')') => (
                strip(member),
                Some(strip(rest.get(..rest.len() - 1).unwrap_or_default())),
            ),
            _ => (signature, None),
        };
        let (mut prefix, module) =
            cx.with_data(|c: &mut JsObjects| (c.object.clone(), c.module.clone()));
        let (member_prefix, name) = member.rsplit_once('.').unwrap_or(("", member));
        if !member_prefix.is_empty() {
            prefix = Some(match prefix {
                Some(prefix) => format!("{prefix}.{member_prefix}"),
                None => member_prefix.to_owned(),
            });
        }
        let fullname = match &prefix {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}.{name}"),
            _ => name.to_owned(),
        };
        let value = |v: &Option<String>| v.clone().map_or(AttrValue::None, AttrValue::Str);
        cx.set_attr(node, "module", value(&module));
        cx.set_attr(node, "object", value(&prefix));
        cx.set_attr(node, "fullname", AttrValue::Str(fullname.clone()));
        if self.nesting {
            // `JSConstructor.get_display_prefix`.
            if let Some(annotation) = cx.append_element(node, NodeKind::DescAnnotation) {
                cx.set_attr(
                    annotation,
                    "xml:space",
                    AttrValue::Str("preserve".to_owned()),
                );
                sig(cx, annotation, NodeKind::DescSigKeyword, "class");
                sig(cx, annotation, NodeKind::DescSigSpace, " ");
            }
        }
        let shown_prefix = prefix
            .clone()
            .filter(|p| !p.is_empty())
            .or_else(|| module.clone().filter(|m| !m.is_empty()));
        if let Some(shown_prefix) = shown_prefix
            && let Some(addname) = append_name(cx, node, NodeKind::DescAddname, "")
        {
            for part in shown_prefix.split('.') {
                sig(cx, addname, NodeKind::DescSigName, part);
                sig(cx, addname, NodeKind::DescSigPunctuation, ".");
            }
        }
        if let Some(desc_name) = append_name(cx, node, NodeKind::DescName, "") {
            sig(cx, desc_name, NodeKind::DescSigName, name);
        }
        if self.callable {
            match arglist {
                Some(arglist) if !arglist.is_empty() => pseudo_arguments(cx, node, arglist),
                _ => {
                    parameter_list(cx, node, false);
                }
            }
        }
        cx.with_data(|c: &mut JsObjects| c.prefix = prefix);
        Some(fullname)
    }

    fn toc(&self, cx: &mut DirectiveContext<'_>, node: NodeId) -> (Vec<String>, String) {
        let doc = cx.document();
        let Some(n) = doc.get(node) else {
            return (Vec::new(), String::new());
        };
        let Some(AttrValue::Str(fullname)) = n.attr("fullname") else {
            return (Vec::new(), String::new());
        };
        let mut parts = match n.attr("module") {
            Some(AttrValue::Str(module)) if !module.is_empty() => vec![module.clone()],
            _ => Vec::new(),
        };
        parts.extend(fullname.split('.').map(str::to_owned));
        let parens = if matches!(self.objtype, "function" | "method") {
            "()"
        } else {
            ""
        };
        // `toc_object_entries_show_parents` is `domain` by default.
        (parts, format!("{fullname}{parens}"))
    }

    fn add_target_and_index(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        name: &str,
        flags: Flags,
        entries: &mut Vec<String>,
    ) {
        let module = cx.with_data(|c: &mut JsObjects| c.module.clone());
        let fullname = match module.as_deref().filter(|m| !m.is_empty()) {
            Some(module) => format!("{module}.{name}"),
            None => name.to_owned(),
        };
        let id = make_plain_id(cx, &fullname);
        cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
        cx.note_explicit_target(node);
        note_object(cx, &fullname, self.objtype, &id);
        if flags.no_index_entry {
            return;
        }
        let object = match cx.document().get(node).and_then(|n| n.attr("object")) {
            Some(AttrValue::Str(object)) if !object.is_empty() => Some(object.clone()),
            _ => None,
        };
        // `get_index_text`.
        let text = match (self.objtype, object) {
            ("function", None) => format!("{name}() (built-in function)"),
            ("function", Some(object)) => format!("{name}() ({object} method)"),
            ("class", _) => format!("{name}() (class)"),
            ("data", _) => format!("{name} (global variable or constant)"),
            ("attribute", object) => {
                format!("{name} ({} attribute)", object.as_deref().unwrap_or("None"))
            }
            _ => return,
        };
        entries.push(entry_repr(&("single".to_owned(), text, id, "", None)));
    }

    fn before_content(
        &self,
        cx: &mut DirectiveContext<'_>,
        names: &[String],
    ) -> Option<AfterContent> {
        let nesting = self.nesting;
        let last = names.last().cloned();
        cx.with_data(|c: &mut JsObjects| {
            let prefix = match last {
                Some(fullname) if nesting => Some(fullname),
                Some(_) => c
                    .prefix
                    .as_deref()
                    .map(|p| p.trim_matches('.').to_owned())
                    .filter(|p| !p.is_empty()),
                None => None,
            };
            if let Some(prefix) = prefix.filter(|p| !p.is_empty()) {
                c.object = Some(prefix.clone());
                if nesting {
                    c.objects_stack.push(prefix);
                }
            }
        });
        // `after_content`.
        Some(Box::new(move |fx| {
            fx.with_data(|c: &mut JsObjects| {
                if nesting {
                    c.objects_stack.pop();
                }
                c.object = c.objects_stack.last().cloned();
            });
        }))
    }

    fn field_types(&self) -> &'static [FieldType] {
        if self.callable { CALLABLE } else { &[] }
    }

    fn field_xrefs(&self) -> fn(&mut FinishContext<'_>) -> XrefContext {
        |fx| {
            let (module, object) =
                fx.with_data(|c: &mut JsObjects| (c.module.clone(), c.object.clone()));
            XrefContext {
                domain: "js",
                attrs: vec![
                    ("js:object", object.map_or(AttrValue::None, AttrValue::Str)),
                    ("js:module", module.map_or(AttrValue::None, AttrValue::Str)),
                ],
            }
        }
    }
}

/// `JavaScriptDomain.note_object`, with Sphinx's warning about a
/// duplicate.
fn note_object(cx: &mut DirectiveContext<'_>, fullname: &str, objtype: &str, id: &str) {
    let duplicate = cx.with_data(|c: &mut JsObjects| {
        c.objects
            .insert(fullname.to_owned(), id.to_owned())
            .is_some()
    });
    if duplicate {
        // Sphinx names the other document; here it is this one.
        let message = format!(
            "duplicate {objtype} description of {fullname}, other {objtype} in this document"
        );
        cx.diagnostic(Level::Warning, &message);
    }
}

/// The doc fields of callables (`JSCallable.doc_field_types`).
const CALLABLE: &[FieldType] = &[
    FieldType {
        name: "arguments",
        label: "Arguments",
        names: &["argument", "arg", "parameter", "param"],
        typenames: &["paramtype", "type"],
        has_arg: true,
        shape: Shape::Typed,
        can_collapse: false,
        rolename: "",
        typerolename: "class",
        bodyrolename: "",
    },
    FieldType {
        name: "errors",
        label: "Throws",
        names: &["throws"],
        typenames: &[],
        has_arg: true,
        shape: Shape::Grouped,
        can_collapse: true,
        rolename: "class",
        typerolename: "",
        bodyrolename: "",
    },
    FieldType {
        name: "returnvalue",
        label: "Returns",
        names: &["returns", "return"],
        typenames: &[],
        has_arg: false,
        shape: Shape::Single,
        can_collapse: false,
        rolename: "",
        typerolename: "",
        bodyrolename: "",
    },
    FieldType {
        name: "returntype",
        label: "Return type",
        names: &["rtype"],
        typenames: &[],
        has_arg: false,
        shape: Shape::Single,
        can_collapse: false,
        rolename: "",
        typerolename: "",
        bodyrolename: "",
    },
];

/// Sphinx's `JSModule`: the current module, an index entry and a target
/// for it, and the nodes of its content.
struct Module;

impl Directive for Module {
    fn spec(&self) -> DirectiveSpec {
        [
            "no-index",
            "no-index-entry",
            "no-contents-entry",
            "no-typesetting",
            "noindex",
            "nocontentsentry",
        ]
        .iter()
        .fold(
            DirectiveSpec::new().arguments(1, 0).content(true),
            |spec, flag| spec.option(flag, OptionKind::Flag),
        )
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let name = strip(cx.arguments().first().map_or("", String::as_str)).to_owned();
        let no_index = cx.option("no-index").is_some() || cx.option("noindex").is_some();
        let module = name.clone();
        cx.with_data(|c: &mut JsObjects| c.module = Some(module));
        let mut nodes = Vec::new();
        if !no_index {
            let id = make_id(cx, "module", &name);
            note_object(cx, &name, "module", &id);
            if cx.option("no-index-entry").is_none()
                && let Some(index) = cx.new_element(NodeKind::Index)
            {
                let text = format!("{name} (module)");
                let entry = entry_repr(&("single".to_owned(), text, id.clone(), "", None));
                cx.set_attr(index, "entries", AttrValue::List(vec![entry]));
                nodes.push(index);
            }
            if let Some(target) = cx.new_element(NodeKind::Target) {
                cx.set_attr(target, "ids", AttrValue::List(vec![id]));
                cx.set_attr(target, "ismod", AttrValue::Bool(true));
                cx.note_explicit_target(target);
                nodes.push(target);
            }
        }
        if !cx.content().is_empty()
            && let Some(holder) = cx.new_element(NodeKind::Container)
        {
            cx.parse_content(holder);
            nodes.push(holder);
            cx.then(move |fx| fx.unwrap(holder));
        }
        Ok(nodes)
    }
}
