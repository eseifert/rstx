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
use crate::objects::{Describe, FLAGS, Flags, Object, append_name};

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("program", Program);
    for name in ["option", "cmdoption"] {
        extensions.add_directive(name, StdObject::new("std", name, Kind::Option));
    }
    extensions.add_directive("envvar", StdObject::new("std", "envvar", Kind::EnvVar));
    extensions.add_directive("confval", StdObject::new("std", "confval", Kind::ConfVal));
    for name in ["describe", "object"] {
        extensions.add_directive(name, StdObject::new("", name, Kind::Generic));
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

/// What an object directive of the standard domain describes.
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

/// An object of the standard domain (or of none, for `describe`).
#[derive(Debug, Clone, Copy)]
struct StdObject {
    domain: &'static str,
    objtype: &'static str,
    kind: Kind,
}

impl StdObject {
    const fn new(domain: &'static str, objtype: &'static str, kind: Kind) -> Object<Self> {
        Object(StdObject {
            domain,
            objtype,
            kind,
        })
    }
}

impl Describe for StdObject {
    fn names(&self) -> (&'static str, &'static str) {
        (self.domain, self.objtype)
    }

    fn spec(&self, spec: DirectiveSpec) -> DirectiveSpec {
        if self.kind != Kind::ConfVal {
            return FLAGS
                .iter()
                .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag));
        }
        // `ConfigurationValue` has no old names of the flags.
        FLAGS
            .iter()
            .take(4)
            .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag))
            .option("type", OptionKind::UnchangedRequired)
            .option("default", OptionKind::UnchangedRequired)
    }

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

    fn toc(&self, cx: &mut DirectiveContext<'_>, node: NodeId) -> (Vec<String>, String) {
        let fullname = match cx.document().get(node).and_then(|n| n.attr("fullname")) {
            Some(AttrValue::Str(name)) if self.kind == Kind::ConfVal => name.clone(),
            _ => return (Vec::new(), String::new()),
        };
        (vec![fullname.clone()], fullname)
    }

    fn add_target_and_index(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        name: &str,
        _flags: Flags,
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
    fn content_start(&self, cx: &mut DirectiveContext<'_>, content: NodeId) {
        if self.kind != Kind::ConfVal {
            return;
        }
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
