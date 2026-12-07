// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The object directives of Sphinx's standard domain (`domains/std`):
//! `program`, `option` (`cmdoption`), `envvar` and `confval`, and the
//! generic `describe` (`object`) of `directives/__init__.py`.

use std::collections::HashMap;

use rstx_core::__private::strip;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionKind, OptionValue,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

use crate::ids::make_id;
use crate::index::entry_repr;

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("program", Program);
    for name in ["option", "cmdoption"] {
        extensions.add_directive(name, Object::new("std", name, Kind::Option));
    }
    extensions.add_directive("envvar", Object::new("std", "envvar", Kind::EnvVar));
    extensions.add_directive("confval", Object::new("std", "confval", Kind::ConfVal));
    for name in ["describe", "object"] {
        extensions.add_directive(name, Object::new("", name, Kind::Generic));
    }
}

/// The standard domain's state: the current program and the objects the
/// document describes.
#[derive(Default)]
pub(crate) struct StdObjects {
    /// The program of the options described after `program`
    /// (`ref_context['std:program']`).
    pub(crate) program: Option<String>,
    /// The ids of the options, by program and name (`progoptions`).
    pub(crate) options: HashMap<(Option<String>, String), String>,
    /// The ids of the other objects, by type and name (`objects`).
    pub(crate) objects: HashMap<(&'static str, String), String>,
}

/// Python's `re.sub(r'\s+', replacement, text)`.
fn collapse(text: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !space {
                out.push_str(replacement);
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out
}

/// Sphinx's `Program`: sets the program of the options described after
/// it (`None` for none).
struct Program;

impl Directive for Program {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let argument = cx.arguments().first().cloned().unwrap_or_default();
        let program = collapse(strip(&argument), "-");
        let program = (program != "None").then_some(program);
        cx.with_data(|std: &mut StdObjects| std.program = program);
        Ok(Vec::new())
    }
}

/// What an object directive describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `Cmdoption`: command line options.
    Option,
    /// `EnvVar`: an environment variable.
    EnvVar,
    /// `ConfigurationValue`: a configuration value.
    ConfVal,
    /// `ObjectDescription` itself: anything, without a target.
    Generic,
}

/// An object directive (Sphinx's `ObjectDescription`): an `index` with the
/// object's index entries and a `desc` with a `desc_signature` for each
/// line of the argument and the content in a `desc_content`.
#[derive(Debug, Clone, Copy)]
struct Object {
    domain: &'static str,
    objtype: &'static str,
    kind: Kind,
}

impl Object {
    const fn new(domain: &'static str, objtype: &'static str, kind: Kind) -> Self {
        Object {
            domain,
            objtype,
            kind,
        }
    }
}

/// The flags of `ObjectDescription`, with their old names.
const FLAGS: &[&str] = &[
    "no-index",
    "no-index-entry",
    "no-contents-entry",
    "no-typesetting",
    "noindex",
    "noindexentry",
    "nocontentsentry",
];

impl Directive for Object {
    fn spec(&self) -> DirectiveSpec {
        let mut spec = DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
            .content(true);
        if self.kind == Kind::ConfVal {
            // `ConfigurationValue` has no old names.
            for flag in FLAGS.iter().take(4) {
                spec = spec.option(flag, OptionKind::Flag);
            }
            spec = spec
                .option("type", OptionKind::UnchangedRequired)
                .option("default", OptionKind::UnchangedRequired);
        } else {
            for flag in FLAGS {
                spec = spec.option(flag, OptionKind::Flag);
            }
        }
        spec
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let (Some(index), Some(desc)) = (
            cx.new_element(NodeKind::Index),
            cx.new_element(NodeKind::Desc),
        ) else {
            return Ok(Vec::new());
        };
        let flag = |cx: &DirectiveContext<'_>, new: &str, old: &str| {
            cx.option(new).is_some() || cx.option(old).is_some()
        };
        let no_index = flag(cx, "no-index", "noindex");
        let no_typesetting = cx.option("no-typesetting").is_some();
        let flags = [
            ("no-index", "noindex", no_index),
            (
                "no-index-entry",
                "noindexentry",
                flag(cx, "no-index-entry", "noindexentry"),
            ),
            (
                "no-contents-entry",
                "nocontentsentry",
                flag(cx, "no-contents-entry", "nocontentsentry"),
            ),
        ];
        cx.set_attr(desc, "domain", AttrValue::Str(self.domain.to_owned()));
        cx.set_attr(desc, "objtype", AttrValue::Str(self.objtype.to_owned()));
        cx.set_attr(desc, "desctype", AttrValue::Str(self.objtype.to_owned()));
        for (new, old, value) in flags {
            cx.set_attr(desc, new, AttrValue::Bool(value));
            cx.set_attr(desc, old, AttrValue::Bool(value));
        }
        cx.set_attr(desc, "no-typesetting", AttrValue::Bool(no_typesetting));
        if !self.domain.is_empty() {
            cx.add_class(desc, self.domain);
        }
        cx.add_class(desc, self.objtype);
        let mut entries = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let argument = cx.arguments().first().cloned().unwrap_or_default();
        for signature in argument.replace("\\\n", "").split('\n') {
            let signature = strip(signature);
            let Some(node) = cx.append_element(desc, NodeKind::DescSignature) else {
                break;
            };
            for class in ["sig", "sig-object", self.domain] {
                if !class.is_empty() {
                    cx.add_class(node, class);
                }
            }
            let name = self.handle_signature(cx, node, signature);
            // The parts of the name for tables of contents.
            let parts = match (&name, self.kind) {
                (Some(name), Kind::ConfVal) => AttrValue::List(vec![name.clone()]),
                _ => AttrValue::Str(String::new()),
            };
            let toc_name = match (&name, self.kind) {
                (Some(name), Kind::ConfVal) => name.clone(),
                _ => String::new(),
            };
            cx.set_attr(node, "_toc_parts", parts);
            cx.set_attr(node, "_toc_name", AttrValue::Str(toc_name));
            let Some(name) = name else {
                // `signode.clear(); signode += desc_name(sig, sig)`.
                append_name(cx, node, NodeKind::DescName, signature);
                continue;
            };
            if !names.contains(&name) {
                if !no_index {
                    self.add_target_and_index(cx, node, &name, &mut entries);
                }
                names.push(name);
            }
        }
        cx.set_attr(index, "entries", AttrValue::List(entries));
        let Some(content) = cx.append_element(desc, NodeKind::DescContent) else {
            return Ok(vec![index, desc]);
        };
        if self.kind == Kind::ConfVal {
            Self::fields(cx, content);
        }
        cx.parse_content(content);
        if no_typesetting {
            return Ok(no_typesetting_nodes(cx, index, desc));
        }
        Ok(vec![index, desc])
    }
}

impl Object {
    /// `handle_signature`: fills the signature node and returns the
    /// object's name, or `None` for Sphinx's `ValueError`.
    fn handle_signature(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        signature: &str,
    ) -> Option<String> {
        match self.kind {
            Kind::Option => option_signature(cx, node, signature),
            Kind::EnvVar | Kind::ConfVal => {
                append_name(cx, node, NodeKind::DescName, signature);
                let name = collapse(signature, " ");
                if self.kind == Kind::ConfVal {
                    cx.set_attr(node, "fullname", AttrValue::Str(name.clone()));
                }
                Some(name)
            }
            Kind::Generic => None,
        }
    }

    /// `add_target_and_index`: the ids of the signature, its index entries
    /// and the noted object.
    fn add_target_and_index(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        name: &str,
        entries: &mut Vec<String>,
    ) {
        if self.kind == Kind::Option {
            option_targets(cx, node, entries);
            return;
        }
        let id = make_id(cx, self.objtype, name);
        cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
        cx.note_explicit_target(node);
        let (kind, entry) = match self.kind {
            Kind::ConfVal => ("pair", format!("{name}; configuration value")),
            _ => ("single", format!("environment variable; {name}")),
        };
        entries.push(entry_repr(&(kind.to_owned(), entry, id.clone(), "", None)));
        let objtype = if self.kind == Kind::ConfVal {
            "confval"
        } else {
            "envvar"
        };
        let duplicate = cx.with_data(|std: &mut StdObjects| {
            std.objects.insert((objtype, name.to_owned()), id).is_some()
        });
        if duplicate {
            // Sphinx names the other document; here it is this one.
            let message = format!(
                "duplicate {objtype} description of {name}, other instance in this document"
            );
            cx.diagnostic(Level::Warning, &message);
        }
    }

    /// `ConfigurationValue.transform_content`: the `type` and `default`
    /// options as a field list at the start of the content.
    fn fields(cx: &mut DirectiveContext<'_>, content: NodeId) {
        let fields: Vec<(&str, String)> = [("Type", "type"), ("Default", "default")]
            .into_iter()
            .filter_map(|(label, option)| match cx.option(option) {
                Some(OptionValue::Str(value)) => Some((label, value.clone())),
                _ => None,
            })
            .collect();
        if fields.is_empty() {
            return;
        }
        let Some(list) = cx.append_element(content, NodeKind::FieldList) else {
            return;
        };
        for (label, value) in fields {
            let Some(field) = cx.append_element(list, NodeKind::Field) else {
                return;
            };
            if let Some(name) = cx.append_element(field, NodeKind::FieldName) {
                cx.append_text(name, label);
            }
            if let Some(body) = cx.append_element(field, NodeKind::FieldBody) {
                for message in cx.parse_inline(body, &value) {
                    cx.append_child(list, message);
                }
            }
        }
    }
}

/// Appends a `desc_name` or `desc_addname` with `text` to `node`.
fn append_name(cx: &mut DirectiveContext<'_>, node: NodeId, kind: NodeKind, text: &str) {
    let Some(name) = cx.append_element(node, kind) else {
        return;
    };
    let class = if kind == NodeKind::DescName {
        ["sig-name", "descname"]
    } else {
        ["sig-prename", "descclassname"]
    };
    for class in class {
        cx.add_class(name, class);
    }
    cx.set_attr(name, "xml:space", AttrValue::Str("preserve".to_owned()));
    if !text.is_empty() {
        cx.append_text(name, text);
    }
}

/// `Cmdoption.handle_signature`: the options of `signature`, separated by
/// `, `, each a name and its arguments; the first name, if any.
fn option_signature(
    cx: &mut DirectiveContext<'_>,
    node: NodeId,
    signature: &str,
) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for option in signature.split(", ") {
        let option = strip(option);
        // `option_desc_re`: `((?:/|--|-|\+)?[^\s=]+)(=?\s*.*)`.
        let end = option
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(option.len());
        if end == 0 {
            let message = format!(
                "Malformed option description {}, should look like \"opt\", \"-opt args\", \
                 \"--opt args\", \"/opt args\" or \"+opt args\"",
                rstx_core::__private::repr(option)
            );
            cx.diagnostic(Level::Warning, &message);
            continue;
        }
        let (mut name, mut args) = option.split_at(end);
        let bracketed;
        if name.ends_with('[') && args.ends_with(']') {
            // An optional value in brackets, as in `foo[=bar]`.
            name = name.get(..name.len() - 1).unwrap_or_default();
            bracketed = format!("[{args}");
            args = &bracketed;
        }
        if !names.is_empty() {
            append_name(cx, node, NodeKind::DescAddname, ", ");
        }
        append_name(cx, node, NodeKind::DescName, name);
        append_name(cx, node, NodeKind::DescAddname, args);
        names.push(name.to_owned());
    }
    let first = names.first().cloned()?;
    cx.set_attr(node, "allnames", AttrValue::List(names));
    Some(first)
}

/// `Cmdoption.add_target_and_index`: an id for each option of the
/// signature, the options noted for `:option:`, and index entries.
fn option_targets(cx: &mut DirectiveContext<'_>, node: NodeId, entries: &mut Vec<String>) {
    let program = cx.with_data(|std: &mut StdObjects| std.program.clone());
    let names = match cx.document().get(node).and_then(|n| n.attr("allnames")) {
        Some(AttrValue::List(names)) => names.clone(),
        _ => Vec::new(),
    };
    let mut ids = Vec::new();
    for name in &names {
        let mut prefix = "cmdoption".to_owned();
        if let Some(program) = &program {
            prefix = format!("{prefix}-{program}");
        }
        if !name.starts_with(['-', '/']) {
            prefix.push_str("-arg");
        }
        ids.push(make_id(cx, &prefix, name));
    }
    cx.set_attr(node, "ids", AttrValue::List(ids.clone()));
    cx.note_explicit_target(node);
    let Some(first) = ids.first().cloned() else {
        return;
    };
    cx.with_data(|std: &mut StdObjects| {
        for name in &names {
            std.options
                .insert((program.clone(), name.clone()), first.clone());
        }
    });
    let description = match &program {
        Some(program) => format!("{program} command line option"),
        None => "command line option".to_owned(),
    };
    for name in names {
        entries.push(entry_repr(&(
            "pair".to_owned(),
            format!("{description}; {name}"),
            first.clone(),
            "",
            None,
        )));
    }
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
