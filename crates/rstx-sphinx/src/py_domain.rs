// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's Python domain (`domains/python`): `py:function`, `py:class`,
//! `py:method` and the other object directives (also without `py:`, the
//! default domain), `py:module` and `py:currentmodule`.
//!
//! Signatures are parsed as Sphinx parses them: the name and its prefix
//! (`py_sig_re`), the parameters with Python's grammar (`pyexpr`), else
//! with Sphinx's fallback that splits them at commas, and annotations into
//! cross-references to their names.

use rstx_core::__private::{is_py_word, repr, strip};
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, FinishContext,
    OptionKind, OptionValue,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

use crate::docfields::{FieldType, XrefContext};
use crate::domains::Objects;
use crate::ids::{make_id, make_plain_id};
use crate::index::entry_repr;
use crate::objects::{AfterContent, Describe, FLAGS, Flags, Object, append_name};
use crate::pyexpr::{self, Constant, Expr, Kind as ParamKind};

/// What a directive describes, by the Sphinx class that describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `PyFunction` (`decorator`: `PyDecoratorFunction`).
    Function { decorator: bool },
    /// `PyVariable` (`data`).
    Data,
    /// `PyClasslike` (`class`, `exception`).
    Class,
    /// `PyMethod` and its variants.
    Method {
        classmethod: bool,
        staticmethod: bool,
        decorator: bool,
    },
    /// `PyAttribute`.
    Attribute,
    /// `PyProperty`.
    Property,
    /// `PyTypeAlias` (`type`).
    TypeAlias,
}

/// The directives: their names and what they describe.
const DIRECTIVES: &[(&str, &str, Kind)] = &[
    ("function", "function", Kind::Function { decorator: false }),
    ("data", "data", Kind::Data),
    ("class", "class", Kind::Class),
    ("exception", "exception", Kind::Class),
    (
        "method",
        "method",
        Kind::Method {
            classmethod: false,
            staticmethod: false,
            decorator: false,
        },
    ),
    (
        "classmethod",
        "method",
        Kind::Method {
            classmethod: true,
            staticmethod: false,
            decorator: false,
        },
    ),
    (
        "staticmethod",
        "method",
        Kind::Method {
            classmethod: false,
            staticmethod: true,
            decorator: false,
        },
    ),
    ("attribute", "attribute", Kind::Attribute),
    ("property", "property", Kind::Property),
    ("type", "type", Kind::TypeAlias),
    ("decorator", "function", Kind::Function { decorator: true }),
    (
        "decoratormethod",
        "method",
        Kind::Method {
            classmethod: false,
            staticmethod: false,
            decorator: true,
        },
    ),
];

/// Registers the directives, also without `py:`.
pub(crate) fn register(extensions: &mut Extensions) {
    for &(name, objtype, kind) in DIRECTIVES {
        let directive = || Object(Py { objtype, kind });
        extensions.add_directive(&format!("py:{name}"), directive());
        extensions.add_directive(name, directive());
    }
    for name in ["py:module", "module"] {
        extensions.add_directive(name, Module);
    }
    for name in ["py:currentmodule", "currentmodule"] {
        extensions.add_directive(name, CurrentModule);
    }
}

/// The Python context (`ref_context['py:...']`).
#[derive(Default)]
struct Context {
    /// `py:module`.
    module: Option<String>,
    /// `py:modules`: the modules before the `module` options of the
    /// descriptions being parsed.
    modules: Vec<Option<String>>,
    /// `py:class`.
    class: Option<String>,
    /// `py:classes`: the classes whose members are being described.
    classes: Vec<String>,
    /// The prefix of the last signature (`handle_signature`'s second
    /// result).
    prefix: String,
}

/// An object directive of the domain (`PyObject`).
#[derive(Debug, Clone, Copy)]
struct Py {
    objtype: &'static str,
    kind: Kind,
}

/// A text option.
fn text_option(cx: &DirectiveContext<'_>, name: &str) -> Option<String> {
    match cx.option(name) {
        Some(OptionValue::Str(value)) => Some(value.clone()),
        _ => None,
    }
}

/// The module of the description: its `module` option, else the current.
fn module_of(cx: &mut DirectiveContext<'_>) -> Option<String> {
    text_option(cx, "module").or_else(|| cx.with_data(|c: &mut Context| c.module.clone()))
}

impl Py {
    fn has(cx: &DirectiveContext<'_>, name: &str) -> bool {
        cx.option(name).is_some()
    }

    /// `get_signature_prefix`: the keywords before the name.
    fn prefix_keywords(&self, cx: &DirectiveContext<'_>) -> Vec<&'static str> {
        let has = |name| Self::has(cx, name);
        let mut words = Vec::new();
        match self.kind {
            Kind::Function { .. } => {
                if has("async") {
                    words.push("async");
                }
            }
            Kind::Class => {
                if has("final") {
                    words.push("final");
                }
                if has("abstract") {
                    words.push("abstract");
                }
                words.push(self.objtype);
            }
            Kind::Method {
                classmethod,
                staticmethod,
                ..
            } => {
                if has("final") {
                    words.push("final");
                }
                if has("abstract") || has("abstractmethod") {
                    words.push("abstractmethod");
                }
                if has("async") {
                    words.push("async");
                }
                if classmethod || has("classmethod") {
                    words.push("classmethod");
                }
                if staticmethod || has("staticmethod") {
                    words.push("static");
                }
            }
            Kind::Property => {
                if has("abstract") || has("abstractmethod") {
                    words.push("abstract");
                }
                if has("classmethod") {
                    words.push("class");
                }
                words.push("property");
            }
            Kind::TypeAlias => words.push("type"),
            Kind::Data | Kind::Attribute => {}
        }
        words
    }

    /// `needs_arglist`.
    fn needs_arglist(&self) -> bool {
        matches!(
            self.kind,
            Kind::Function { decorator: false }
                | Kind::Method {
                    decorator: false,
                    ..
                }
        )
    }

    /// `get_index_text`, for all but functions.
    fn index_text(&self, cx: &DirectiveContext<'_>, module: Option<&str>, name: &str) -> String {
        let member = |what: &str| match name.rsplit_once('.') {
            Some((class, member)) => {
                let class = module.map_or_else(|| class.to_owned(), |m| format!("{m}.{class}"));
                format!("{member} ({class} {what})")
            }
            None => module.map_or_else(|| name.to_owned(), |m| format!("{name} (in module {m})")),
        };
        match self.kind {
            Kind::Function { .. } => String::new(),
            Kind::Data => module.map_or_else(
                || format!("{name} (built-in variable)"),
                |m| format!("{name} (in module {m})"),
            ),
            Kind::Class if self.objtype == "exception" => name.to_owned(),
            Kind::Class => module.map_or_else(
                || format!("{name} (built-in class)"),
                |m| format!("{name} (class in {m})"),
            ),
            Kind::Method {
                classmethod,
                staticmethod,
                ..
            } => match name.rsplit_once('.') {
                Some((class, method)) => {
                    let class = module.map_or_else(|| class.to_owned(), |m| format!("{m}.{class}"));
                    let what = if classmethod || Self::has(cx, "classmethod") {
                        "class method"
                    } else if staticmethod || Self::has(cx, "staticmethod") {
                        "static method"
                    } else {
                        "method"
                    };
                    format!("{method}() ({class} {what})")
                }
                None => module.map_or_else(
                    || format!("{name}()"),
                    |m| format!("{name}() (in module {m})"),
                ),
            },
            Kind::Attribute => member("attribute"),
            Kind::Property => member("property"),
            Kind::TypeAlias => match name.rsplit_once('.') {
                Some((class, alias)) => {
                    let class = module.map_or_else(|| class.to_owned(), |m| format!("{m}.{class}"));
                    format!("{alias} (type alias in {class})")
                }
                None => member(""),
            },
        }
    }
}

impl Describe for Py {
    fn names(&self) -> (&'static str, &'static str) {
        ("py", self.objtype)
    }

    fn spec(&self, spec: DirectiveSpec) -> DirectiveSpec {
        let mut spec = FLAGS
            .iter()
            .chain(&[
                "single-line-parameter-list",
                "single-line-type-parameter-list",
            ])
            .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag));
        for name in ["module", "canonical", "annotation"] {
            spec = spec.option(name, OptionKind::Unchanged);
        }
        let (flags, texts): (&[&str], &[&str]) = match self.kind {
            Kind::Function { .. } => (&["async"], &[]),
            Kind::Data | Kind::Attribute => (&[], &["type", "value"]),
            Kind::Class => (&["abstract", "final"], &[]),
            Kind::Method { .. } => (
                &[
                    "abstract",
                    "abstractmethod",
                    "async",
                    "classmethod",
                    "final",
                    "staticmethod",
                ],
                &[],
            ),
            Kind::Property => (&["abstract", "abstractmethod", "classmethod"], &["type"]),
            Kind::TypeAlias => (&[], &[]),
        };
        for flag in flags {
            spec = spec.option(flag, OptionKind::Flag);
        }
        for name in texts {
            spec = spec.option(name, OptionKind::Unchanged);
        }
        spec
    }

    fn handle_signature(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        signature: &str,
    ) -> Option<String> {
        let parts = split_signature(signature)?;
        let module = module_of(cx);
        let class = cx.with_data(|c: &mut Context| c.class.clone());
        let mut prefix = parts.prefix.to_owned();
        let name = parts.name;
        let (fullname, classname, add_module) = match &class {
            Some(class)
                if !prefix.is_empty()
                    && (prefix == *class || prefix.starts_with(&format!("{class}."))) =>
            {
                let fullname = format!("{prefix}{name}");
                prefix = String::from(
                    prefix
                        .get(class.len()..)
                        .unwrap_or_default()
                        .trim_start_matches('.'),
                );
                (fullname, class.clone(), false)
            }
            Some(class) if !prefix.is_empty() => {
                (format!("{class}.{prefix}{name}"), class.clone(), false)
            }
            Some(class) => (format!("{class}.{name}"), class.clone(), false),
            None if !prefix.is_empty() => (
                format!("{prefix}{name}"),
                prefix.trim_end_matches('.').to_owned(),
                true,
            ),
            None => (name.to_owned(), String::new(), true),
        };
        let module_value = module.clone().map_or(AttrValue::None, AttrValue::Str);
        cx.set_attr(node, "module", module_value);
        cx.set_attr(node, "class", AttrValue::Str(classname));
        cx.set_attr(node, "fullname", AttrValue::Str(fullname.clone()));
        if matches!(
            self.kind,
            Kind::Function { decorator: true }
                | Kind::Method {
                    decorator: true,
                    ..
                }
        ) {
            append_name(cx, node, NodeKind::DescAddname, "@");
        }
        let keywords = self.prefix_keywords(cx);
        if !keywords.is_empty()
            && let Some(annotation) = cx.append_element(node, NodeKind::DescAnnotation)
        {
            cx.set_attr(
                annotation,
                "xml:space",
                AttrValue::Str("preserve".to_owned()),
            );
            for word in keywords {
                sig(cx, annotation, NodeKind::DescSigKeyword, word);
                sig(cx, annotation, NodeKind::DescSigSpace, " ");
            }
        }
        if !prefix.is_empty() {
            append_name(cx, node, NodeKind::DescAddname, &prefix);
        } else if let Some(module) = module.as_ref().filter(|_| add_module) {
            append_name(cx, node, NodeKind::DescAddname, &format!("{module}."));
        }
        append_name(cx, node, NodeKind::DescName, name);
        if let Some(types) = parts.type_params {
            type_params(cx, node, types);
        }
        match parts.arglist {
            Some(arglist) if !arglist.is_empty() => arguments(cx, node, arglist),
            _ if self.needs_arglist() => {
                if let Some(list) = cx.append_element(node, NodeKind::DescParameterlist) {
                    cx.set_attr(list, "xml:space", AttrValue::Str("preserve".to_owned()));
                }
            }
            _ => {}
        }
        if let Some(returns) = parts.returns.filter(|r| !r.is_empty())
            && let Some(node) = cx.append_element(node, NodeKind::DescReturns)
        {
            cx.set_attr(node, "xml:space", AttrValue::Str("preserve".to_owned()));
            annotation(cx, node, returns);
        }
        if let Some(text) = text_option(cx, "annotation").filter(|a| !a.is_empty()) {
            let parent = annotation_node(cx, node);
            sig(cx, parent, NodeKind::DescSigSpace, " ");
            cx.append_text(parent, &text);
        }
        self.typed_annotations(cx, node);
        cx.with_data(|c: &mut Context| c.prefix = prefix);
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
        let module = module_of(cx);
        let fullname = module
            .as_ref()
            .map_or_else(|| name.to_owned(), |m| format!("{m}.{name}"));
        let id = make_plain_id(cx, &fullname);
        cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
        cx.note_explicit_target(node);
        note_object(cx, &fullname, &id, false);
        if self.kind != Kind::TypeAlias
            && let Some(canonical) = text_option(cx, "canonical").filter(|c| !c.is_empty())
        {
            note_object(cx, &canonical, &id, true);
        }
        if flags.no_index_entry {
            return;
        }
        let text = self.index_text(cx, module.as_deref(), name);
        if !text.is_empty() {
            entries.push(entry_repr(&(
                "single".to_owned(),
                text,
                id.clone(),
                "",
                None,
            )));
        }
        if let Kind::Function { .. } = self.kind {
            // `PyFunction.add_target_and_index`.
            let (kind, text) = match &module {
                Some(module) => ("single", format!("{name}() (in module {module})")),
                None => ("pair", format!("built-in function; {name}()")),
            };
            entries.push(entry_repr(&(kind.to_owned(), text, id, "", None)));
        }
    }

    fn before_content(
        &self,
        cx: &mut DirectiveContext<'_>,
        names: &[String],
    ) -> Option<AfterContent> {
        let nesting = self.kind == Kind::Class;
        let module_option = text_option(cx, "module");
        let last = names.last().cloned();
        cx.with_data(|c: &mut Context| {
            let prefix = match last {
                Some(fullname) if nesting => Some(fullname),
                Some(_) if !c.prefix.is_empty() => Some(c.prefix.trim_matches('.').to_owned()),
                _ => None,
            };
            if let Some(prefix) = prefix.filter(|p| !p.is_empty()) {
                c.class = Some(prefix.clone());
                if nesting {
                    c.classes.push(prefix);
                }
            }
            if let Some(module) = &module_option {
                let previous = c.module.replace(module.clone());
                c.modules.push(previous);
            }
        });
        // `after_content`.
        let has_module = module_option.is_some();
        Some(Box::new(move |fx| {
            fx.with_data(|c: &mut Context| {
                if nesting {
                    c.classes.pop();
                }
                c.class = c.classes.last().cloned();
                if has_module {
                    c.module = c.modules.pop().flatten();
                }
            });
        }))
    }

    fn field_types(&self) -> &'static [FieldType] {
        crate::docfields::PYTHON
    }

    fn field_xrefs(&self) -> fn(&mut FinishContext<'_>) -> XrefContext {
        |fx| {
            let (module, class) =
                fx.with_data(|c: &mut Context| (c.module.clone(), c.class.clone()));
            XrefContext {
                domain: "py",
                attrs: vec![
                    ("py:module", module.map_or(AttrValue::None, AttrValue::Str)),
                    ("py:class", class.map_or(AttrValue::None, AttrValue::Str)),
                ],
            }
        }
    }
}

impl Py {
    /// The `type`, `value` and `canonical` options of variables,
    /// attributes, properties and type aliases, as annotations.
    fn typed_annotations(&self, cx: &mut DirectiveContext<'_>, node: NodeId) {
        let typed = matches!(self.kind, Kind::Data | Kind::Attribute | Kind::Property);
        if typed && let Some(kind) = text_option(cx, "type").filter(|t| !t.is_empty()) {
            let parent = annotation_node(cx, node);
            sig(cx, parent, NodeKind::DescSigPunctuation, ":");
            sig(cx, parent, NodeKind::DescSigSpace, " ");
            annotation(cx, parent, &kind);
        }
        if matches!(self.kind, Kind::Data | Kind::Attribute)
            && let Some(value) = text_option(cx, "value").filter(|v| !v.is_empty())
        {
            let parent = annotation_node(cx, node);
            sig(cx, parent, NodeKind::DescSigSpace, " ");
            sig(cx, parent, NodeKind::DescSigPunctuation, "=");
            sig(cx, parent, NodeKind::DescSigSpace, " ");
            cx.append_text(parent, &value);
        }
        if self.kind == Kind::TypeAlias
            && let Some(canonical) = text_option(cx, "canonical").filter(|c| !c.is_empty())
        {
            let parent = annotation_node(cx, node);
            sig(cx, parent, NodeKind::DescSigSpace, " ");
            sig(cx, parent, NodeKind::DescSigPunctuation, "=");
            sig(cx, parent, NodeKind::DescSigSpace, " ");
            annotation(cx, parent, &canonical);
        }
    }
}

/// A new `desc_annotation` at the end of `node` (or `node` itself if it
/// cannot be made).
fn annotation_node(cx: &mut DirectiveContext<'_>, node: NodeId) -> NodeId {
    match cx.append_element(node, NodeKind::DescAnnotation) {
        Some(annotation) => {
            cx.set_attr(
                annotation,
                "xml:space",
                AttrValue::Str("preserve".to_owned()),
            );
            annotation
        }
        None => node,
    }
}

/// `PythonDomain.note_object`, with Sphinx's warning about a duplicate.
fn note_object(cx: &mut DirectiveContext<'_>, name: &str, id: &str, aliased: bool) {
    let duplicate = cx.with_data(|o: &mut Objects| o.note("py", name, id, aliased));
    if duplicate {
        // Sphinx names the other document; here it is this one.
        let message = format!(
            "duplicate object description of {name}, other instance in this document, use \
             :no-index: for one of them"
        );
        cx.diagnostic(Level::Warning, &message);
    }
}

/// Appends a signature element of `kind` (a `desc_sig_*`) with `text`.
pub(crate) fn sig(
    cx: &mut DirectiveContext<'_>,
    parent: NodeId,
    kind: NodeKind,
    text: &str,
) -> Option<NodeId> {
    let node = cx.append_element(parent, kind)?;
    let class = match kind {
        NodeKind::DescSigSpace => "w",
        NodeKind::DescSigName => "n",
        NodeKind::DescSigOperator => "o",
        NodeKind::DescSigPunctuation => "p",
        NodeKind::DescSigKeyword => "k",
        NodeKind::DescSigKeywordType => "kt",
        NodeKind::DescSigLiteralNumber => "m",
        NodeKind::DescSigLiteralString => "s",
        NodeKind::DescSigLiteralChar => "sc",
        _ => "",
    };
    if !class.is_empty() {
        cx.add_class(node, class);
    }
    if !text.is_empty() {
        cx.append_text(node, text);
    }
    Some(node)
}

/// The parts of a signature (`py_sig_re`).
struct Signature<'a> {
    prefix: &'a str,
    name: &'a str,
    type_params: Option<&'a str>,
    arglist: Option<&'a str>,
    returns: Option<&'a str>,
}

/// `py_sig_re.match(signature)`:
/// `^([\w.]*\.)?(\w+)\s*(?:\[\s*(.*?)\s*])?(?:\(\s*(.*)\s*\)(?:\s*->\s*(.*))?)?$`.
fn split_signature(signature: &str) -> Option<Signature<'_>> {
    let end = signature
        .find(|c: char| !(is_py_word(c) || c == '.'))
        .unwrap_or(signature.len());
    let head = signature.get(..end)?;
    let (prefix, name) = match head.rfind('.') {
        Some(dot) => (head.get(..=dot)?, head.get(dot + 1..)?),
        None => ("", head),
    };
    if name.is_empty() {
        return None;
    }
    let rest = signature.get(end..)?.trim_start();
    if let Some(after) = rest.strip_prefix('[') {
        // The first `]` after which the rest matches.
        for (i, _) in after.match_indices(']') {
            if let Some((arglist, returns)) = args_tail(after.get(i + 1..)?) {
                let types = strip_ws(after.get(..i)?);
                return Some(Signature {
                    prefix,
                    name,
                    type_params: Some(types),
                    arglist,
                    returns,
                });
            }
        }
        return None;
    }
    let (arglist, returns) = args_tail(rest)?;
    Some(Signature {
        prefix,
        name,
        type_params: None,
        arglist,
        returns,
    })
}

/// `(?:\(\s*(.*)\s*\)(?:\s*->\s*(.*))?)?$` on `rest`: the arguments and
/// the return annotation.
#[allow(clippy::type_complexity)]
fn args_tail(rest: &str) -> Option<(Option<&str>, Option<&str>)> {
    if rest.is_empty() {
        return Some((None, None));
    }
    let inner = rest.strip_prefix('(')?;
    // The last `)` after which only `\s*->\s*(.*)` or nothing follows.
    let mut found = None;
    for (i, _) in inner.match_indices(')') {
        let after = inner.get(i + 1..)?;
        if after.is_empty() {
            found = Some((i, None));
        } else if let Some(returns) = after.trim_start().strip_prefix("->") {
            found = Some((i, Some(returns.trim_start())));
        }
    }
    let (close, returns) = found?;
    let arglist = inner.get(..close)?.trim_start();
    Some((Some(arglist), returns))
}

/// `s.strip()` of the whitespace a regular expression's `\s*` takes.
fn strip_ws(text: &str) -> &str {
    text.trim_matches(char::is_whitespace)
}

/// `_parse_type_list`, for type parameters that are names.
fn type_params(cx: &mut DirectiveContext<'_>, node: NodeId, types: &str) {
    let names: Vec<&str> = types.split(',').map(strip_ws).collect();
    let simple = names
        .iter()
        .all(|n| !n.is_empty() && n.chars().all(is_py_word));
    if !simple {
        let message = format!(
            "could not parse tp_list ({}): rstx parses only names",
            repr(types)
        );
        cx.diagnostic(Level::Warning, &message);
        return;
    }
    let Some(list) = cx.append_element(node, NodeKind::DescTypeParameterList) else {
        return;
    };
    cx.set_attr(list, "multi_line_parameter_list", AttrValue::Bool(false));
    cx.set_attr(list, "multi_line_trailing_comma", AttrValue::Bool(true));
    cx.set_attr(list, "xml:space", AttrValue::Str("preserve".to_owned()));
    for name in names {
        if let Some(param) = cx.append_element(list, NodeKind::DescTypeParameter) {
            cx.set_attr(param, "xml:space", AttrValue::Str("preserve".to_owned()));
            sig(cx, param, NodeKind::DescSigName, name);
        }
    }
}

/// A new parameter list at the end of `node`.
pub(crate) fn parameter_list(
    cx: &mut DirectiveContext<'_>,
    node: NodeId,
    attrs: bool,
) -> Option<NodeId> {
    let list = cx.append_element(node, NodeKind::DescParameterlist)?;
    if attrs {
        cx.set_attr(list, "multi_line_parameter_list", AttrValue::Bool(false));
        cx.set_attr(list, "multi_line_trailing_comma", AttrValue::Bool(true));
    }
    cx.set_attr(list, "xml:space", AttrValue::Str("preserve".to_owned()));
    Some(list)
}

/// A new parameter at the end of `list`.
fn parameter(cx: &mut DirectiveContext<'_>, list: NodeId) -> Option<NodeId> {
    let param = cx.append_element(list, NodeKind::DescParameter)?;
    cx.set_attr(param, "xml:space", AttrValue::Str("preserve".to_owned()));
    Some(param)
}

/// `_parse_arglist`, or `_pseudo_parse_arglist` where Python would not
/// parse the parameters or Sphinx not write them.
fn arguments(cx: &mut DirectiveContext<'_>, node: NodeId, arglist: &str) {
    let params = pyexpr::parse_params(arglist).and_then(|params| {
        // Defaults and annotations as Sphinx writes them.
        let text = |e: &Option<Expr>| -> Result<Option<String>, pyexpr::Error> {
            e.as_ref()
                .map(|e| {
                    pyexpr::unparse(e).map_err(|name| {
                        pyexpr::Error::Unsupported(format!("Unable to parse {name} object"))
                    })
                })
                .transpose()
        };
        params
            .into_iter()
            .map(|p| {
                Ok((
                    p.kind,
                    p.name.clone(),
                    text(&p.annotation)?,
                    text(&p.default)?,
                ))
            })
            .collect::<Result<Vec<_>, _>>()
    });
    let params = match params {
        Ok(params) => params,
        Err(error) => {
            if let pyexpr::Error::Unsupported(message) = error {
                let message = format!("could not parse arglist ({}): {message}", repr(arglist));
                cx.diagnostic(Level::Warning, &message);
            }
            pseudo_arguments(cx, node, arglist);
            return;
        }
    };
    let Some(list) = parameter_list(cx, node, true) else {
        return;
    };
    let mut previous: Option<ParamKind> = None;
    for (kind, name, annotation_text, default) in params {
        if kind != ParamKind::PositionalOnly && previous == Some(ParamKind::PositionalOnly) {
            separator(cx, list, "/");
        }
        if kind == ParamKind::KeywordOnly
            && matches!(
                previous,
                None | Some(ParamKind::PositionalOrKeyword | ParamKind::PositionalOnly)
            )
        {
            separator(cx, list, "*");
        }
        let Some(param) = parameter(cx, list) else {
            return;
        };
        match kind {
            ParamKind::VarPositional => {
                sig(cx, param, NodeKind::DescSigOperator, "*");
            }
            ParamKind::VarKeyword => {
                sig(cx, param, NodeKind::DescSigOperator, "**");
            }
            _ => {}
        }
        sig(cx, param, NodeKind::DescSigName, &name);
        if let Some(text) = &annotation_text {
            sig(cx, param, NodeKind::DescSigPunctuation, ":");
            sig(cx, param, NodeKind::DescSigSpace, " ");
            if let Some(holder) = sig(cx, param, NodeKind::DescSigName, "") {
                annotation(cx, holder, text);
            }
        }
        if let Some(default) = default {
            if annotation_text.is_some() {
                sig(cx, param, NodeKind::DescSigSpace, " ");
                sig(cx, param, NodeKind::DescSigOperator, "=");
                sig(cx, param, NodeKind::DescSigSpace, " ");
            } else {
                sig(cx, param, NodeKind::DescSigOperator, "=");
            }
            default_value(cx, param, &default);
        }
        previous = Some(kind);
    }
    if previous == Some(ParamKind::PositionalOnly) {
        separator(cx, list, "/");
    }
}

/// The `inline` of a default value.
fn default_value(cx: &mut DirectiveContext<'_>, param: NodeId, text: &str) {
    if let Some(inline) = cx.append_element(param, NodeKind::Inline) {
        cx.add_class(inline, "default_value");
        cx.set_attr(inline, "support_smartquotes", AttrValue::Bool(false));
        cx.append_text(inline, text);
    }
}

/// `_positional_only_separator` and `_keyword_only_separator`.
fn separator(cx: &mut DirectiveContext<'_>, list: NodeId, which: &str) {
    let Some(param) = parameter(cx, list) else {
        return;
    };
    let Some(op) = cx.append_element(param, NodeKind::DescSigOperator) else {
        return;
    };
    let (class, explanation) = if which == "/" {
        (
            "positional-only-separator",
            "Positional-only parameter separator (PEP 570)",
        )
    } else {
        (
            "keyword-only-separator",
            "Keyword-only parameters separator (PEP 3102)",
        )
    };
    // Before the class of `desc_sig_operator`, as Sphinx gives them.
    cx.add_class(op, class);
    cx.add_class(op, "o");
    if let Some(abbreviation) = cx.append_element(op, NodeKind::Abbreviation) {
        cx.set_attr(
            abbreviation,
            "explanation",
            AttrValue::Str(explanation.to_owned()),
        );
        cx.append_text(abbreviation, which);
    }
}

/// `_pseudo_parse_arglist`: parameters split at commas, optional ones in
/// brackets; if the brackets do not match, the whole list as one.
pub(crate) fn pseudo_arguments(cx: &mut DirectiveContext<'_>, node: NodeId, arglist: &str) {
    // Built apart, as Sphinx discards a list whose brackets do not match.
    let mut plan: Vec<Pseudo> = Vec::new();
    let mut depth = 0usize;
    let mut valid = true;
    for argument in arglist.split(',') {
        let mut argument = strip(argument);
        let (mut opens, mut closes) = (0, 0);
        while let Some(rest) = argument.strip_prefix('[') {
            plan.push(Pseudo::Open);
            depth += 1;
            argument = strip(rest);
        }
        while let Some(rest) = argument.strip_prefix(']') {
            plan.push(Pseudo::Close);
            if depth == 0 {
                valid = false;
            }
            depth = depth.saturating_sub(1);
            argument = strip(rest);
        }
        while argument.ends_with(']') && !argument.ends_with("[]") {
            closes += 1;
            argument = strip(argument.get(..argument.len() - 1).unwrap_or_default());
        }
        while let Some(rest) = argument.strip_suffix('[') {
            opens += 1;
            argument = strip(rest);
        }
        if !argument.is_empty() {
            plan.push(Pseudo::Param(argument.to_owned()));
        }
        for _ in 0..opens {
            plan.push(Pseudo::Open);
            depth += 1;
        }
        for _ in 0..closes {
            plan.push(Pseudo::Close);
            if depth == 0 {
                valid = false;
            }
            depth = depth.saturating_sub(1);
        }
    }
    if !valid || depth != 0 {
        if let Some(list) = parameter_list(cx, node, false)
            && let Some(param) = parameter(cx, list)
        {
            cx.append_text(param, arglist);
        }
        return;
    }
    let Some(list) = parameter_list(cx, node, true) else {
        return;
    };
    let mut stack = vec![list];
    for step in plan {
        let Some(&top) = stack.last() else {
            return;
        };
        match step {
            Pseudo::Open => {
                if let Some(optional) = cx.append_element(top, NodeKind::DescOptional) {
                    cx.set_attr(optional, "xml:space", AttrValue::Str("preserve".to_owned()));
                    stack.push(optional);
                }
            }
            Pseudo::Close => {
                stack.pop();
            }
            Pseudo::Param(argument) => pseudo_parameter(cx, top, &argument),
        }
    }
}

/// A step of the pseudo-parser.
enum Pseudo {
    Open,
    Close,
    Param(String),
}

/// A parameter of the pseudo-parser: `name[: annotation][=default]`.
fn pseudo_parameter(cx: &mut DirectiveContext<'_>, list: NodeId, argument: &str) {
    let (with_annotation, default) = argument.split_once('=').unwrap_or((argument, ""));
    let (name, annotation_text) = with_annotation
        .split_once(':')
        .unwrap_or((with_annotation, ""));
    let Some(param) = parameter(cx, list) else {
        return;
    };
    sig(cx, param, NodeKind::DescSigName, strip(name));
    if !annotation_text.is_empty() {
        sig(cx, param, NodeKind::DescSigPunctuation, ":");
        sig(cx, param, NodeKind::DescSigSpace, " ");
        if let Some(holder) = sig(cx, param, NodeKind::DescSigName, "") {
            annotation(cx, holder, strip(annotation_text));
        }
    }
    if !default.is_empty() {
        if !annotation_text.is_empty() {
            sig(cx, param, NodeKind::DescSigSpace, " ");
        }
        sig(cx, param, NodeKind::DescSigOperator, "=");
        if !annotation_text.is_empty() {
            sig(cx, param, NodeKind::DescSigSpace, " ");
        }
        default_value(cx, param, strip(default));
    }
}

/// A piece of a parsed annotation.
#[derive(Debug, Clone, PartialEq)]
enum Ann {
    /// A name, which becomes a cross-reference.
    Text(String),
    /// Text in `Literal[...]`, kept as text.
    Literal(String),
    /// A `desc_sig_*` element of a kind with its text.
    Sig(NodeKind, String),
}

impl Ann {
    fn text(&self) -> &str {
        match self {
            Ann::Text(t) | Ann::Literal(t) | Ann::Sig(_, t) => t,
        }
    }
}

fn punct(text: &str) -> Ann {
    Ann::Sig(NodeKind::DescSigPunctuation, text.to_owned())
}

fn space() -> Ann {
    Ann::Sig(NodeKind::DescSigSpace, " ".to_owned())
}

fn bit_or() -> Vec<Ann> {
    vec![space(), punct("|"), space()]
}

/// `_parse_annotation`'s `unparse`, or `Err` for its `SyntaxError`.
fn unparse_annotation(expr: &Expr) -> Result<Vec<Ann>, ()> {
    let separated = |items: &[Expr]| -> Result<Vec<Ann>, ()> {
        let mut out = Vec::new();
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push(punct(","));
                out.push(space());
            }
            out.extend(unparse_annotation(item)?);
        }
        Ok(out)
    };
    Ok(match expr {
        Expr::Attribute(value, attr) => {
            let first = unparse_annotation(value)?;
            let first = first.first().map_or("", Ann::text);
            vec![Ann::Text(format!("{first}.{attr}"))]
        }
        Expr::BinOp(left, "|", right) => {
            let mut out = unparse_annotation(left)?;
            out.extend(bit_or());
            out.extend(unparse_annotation(right)?);
            out
        }
        Expr::Constant(constant) => vec![match constant {
            Constant::Ellipsis => punct("..."),
            Constant::True | Constant::False => {
                Ann::Sig(NodeKind::DescSigKeyword, pyexpr::constant_repr(constant))
            }
            Constant::Int(text) => Ann::Sig(
                NodeKind::DescSigLiteralNumber,
                pyexpr::int_value(text).unwrap_or_else(|| text.clone()),
            ),
            Constant::Str(_) => Ann::Sig(
                NodeKind::DescSigLiteralString,
                pyexpr::constant_repr(constant),
            ),
            other => Ann::Text(pyexpr::constant_repr(other)),
        }],
        Expr::Starred(value) => {
            let mut out = vec![Ann::Sig(NodeKind::DescSigOperator, "*".to_owned())];
            out.extend(unparse_annotation(value)?);
            out
        }
        Expr::UnaryOp(op @ ("~" | "-"), operand) => {
            let mut out = vec![punct(op)];
            out.extend(unparse_annotation(operand)?);
            out
        }
        Expr::List(items) => {
            let mut out = vec![punct("[")];
            out.extend(separated(items)?);
            out.push(punct("]"));
            out
        }
        Expr::Name(name) => vec![Ann::Text(name.clone())],
        Expr::Subscript(value, slice) => unparse_subscript(value, slice)?,
        Expr::Tuple(items) if items.is_empty() => vec![punct("("), punct(")")],
        Expr::Tuple(items) => separated(items)?,
        Expr::Call(func, args, keywords) => {
            let mut inner = Vec::new();
            for arg in args {
                inner.extend(unparse_annotation(arg)?);
                inner.push(punct(","));
                inner.push(space());
            }
            for (name, value) in keywords {
                let name = name.as_ref().ok_or(())?;
                inner.push(Ann::Sig(NodeKind::DescSigName, name.clone()));
                inner.push(Ann::Sig(NodeKind::DescSigOperator, "=".to_owned()));
                inner.extend(unparse_annotation(value)?);
                inner.push(punct(","));
                inner.push(space());
            }
            inner.truncate(inner.len().saturating_sub(2));
            let mut out = unparse_annotation(func)?;
            out.push(punct("("));
            out.extend(inner);
            out.push(punct(")"));
            out
        }
        _ => return Err(()),
    })
}

/// `_parse_annotation`'s `unparse` of a subscript (`Optional` and
/// `Union` written with `|`, the text in `Literal[...]` kept as text).
fn unparse_subscript(value: &Expr, slice: &Expr) -> Result<Vec<Ann>, ()> {
    if let Expr::Name(name) = value
        && matches!(name.as_str(), "Optional" | "Union")
    {
        let mut out = Vec::new();
        match slice {
            Expr::Tuple(items) => {
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.extend(bit_or());
                    }
                    out.extend(unparse_annotation(item)?);
                }
            }
            slice => out.extend(unparse_annotation(slice)?),
        }
        if name == "Optional" {
            out.extend(bit_or());
            out.push(Ann::Text("None".to_owned()));
        }
        return Ok(out);
    }
    let mut out = unparse_annotation(value)?;
    out.push(punct("["));
    out.extend(unparse_annotation(slice)?);
    out.push(punct("]"));
    if out
        .first()
        .is_some_and(|a| matches!(a, Ann::Text(t) if t == "Literal" || t == "typing.Literal"))
    {
        for item in out.iter_mut().skip(1) {
            if let Ann::Text(text) = item {
                *item = Ann::Literal(std::mem::take(text));
            }
        }
    }
    Ok(out)
}

/// `_parse_annotation`: appends the nodes of `annotation` to `parent`:
/// names as cross-references.
fn annotation(cx: &mut DirectiveContext<'_>, parent: NodeId, annotation: &str) {
    let Ok(items) = pyexpr::parse_expression(annotation)
        .map_err(|_| ())
        .and_then(|e| unparse_annotation(&e))
    else {
        type_xref(cx, parent, annotation, false);
        return;
    };
    // Names become cross-references; `~` before one shows only its last
    // part and is left out.
    let mut out: Vec<(Ann, bool)> = Vec::new();
    for item in items {
        match item {
            Ann::Text(text) if !text.trim().is_empty() => {
                let tilde = matches!(out.last(), Some((Ann::Sig(NodeKind::DescSigPunctuation, t), _)) if t == "~");
                if tilde {
                    out.pop();
                }
                out.push((Ann::Text(text), tilde));
            }
            Ann::Text(text) => out.push((Ann::Literal(text), false)),
            item => out.push((item, false)),
        }
    }
    for (item, suppress) in out {
        match item {
            Ann::Text(text) => type_xref(cx, parent, &text, suppress),
            Ann::Literal(text) => {
                cx.append_text(parent, &text);
            }
            Ann::Sig(kind, text) => {
                sig(cx, parent, kind, &text);
            }
        }
    }
}

/// `type_to_xref`: a cross-reference to the type `target`.
fn type_xref(cx: &mut DirectiveContext<'_>, parent: NodeId, target: &str, suppress_prefix: bool) {
    // `parse_reftarget`
    let last = |t: &str| t.rsplit('.').next().unwrap_or(t).to_owned();
    let (target, title, specific) = if let Some(rest) = target.strip_prefix('.') {
        (rest.to_owned(), rest.to_owned(), true)
    } else if let Some(rest) = target.strip_prefix('~') {
        (rest.to_owned(), last(rest), false)
    } else if suppress_prefix {
        (target.to_owned(), last(target), false)
    } else if let Some(rest) = target.strip_prefix("typing.") {
        (target.to_owned(), rest.to_owned(), false)
    } else {
        (target.to_owned(), target.to_owned(), false)
    };
    let kind = if target == "None" || target.starts_with("typing.") {
        "obj"
    } else {
        "class"
    };
    let module = cx.with_data(|c: &mut Context| c.module.clone());
    let class = cx.with_data(|c: &mut Context| c.class.clone());
    let Some(xref) = cx.append_element(parent, NodeKind::PendingXref) else {
        return;
    };
    cx.set_attr(xref, "refdomain", AttrValue::Str("py".to_owned()));
    cx.set_attr(xref, "reftype", AttrValue::Str(kind.to_owned()));
    cx.set_attr(xref, "reftarget", AttrValue::Str(target));
    cx.set_attr(xref, "refspecific", AttrValue::Bool(specific));
    cx.set_attr(
        xref,
        "py:module",
        module.map_or(AttrValue::None, AttrValue::Str),
    );
    cx.set_attr(
        xref,
        "py:class",
        class.map_or(AttrValue::None, AttrValue::Str),
    );
    cx.append_text(xref, &title);
}

/// Sphinx's `PyModule`: the current module, a target and index entry for
/// it, and the nodes of its content.
struct Module;

impl Directive for Module {
    fn spec(&self) -> DirectiveSpec {
        let mut spec = DirectiveSpec::new().arguments(1, 0).content(true);
        for name in ["platform", "synopsis"] {
            spec = spec.option(name, OptionKind::Unchanged);
        }
        for flag in [
            "no-index",
            "no-index-entry",
            "no-contents-entry",
            "no-typesetting",
            "noindex",
            "nocontentsentry",
            "deprecated",
        ] {
            spec = spec.option(flag, OptionKind::Flag);
        }
        spec
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let name = strip(cx.arguments().first().map_or("", String::as_str)).to_owned();
        let no_index = cx.option("no-index").is_some() || cx.option("noindex").is_some();
        let module = name.clone();
        cx.with_data(|c: &mut Context| c.module = Some(module));
        let mut nodes = Vec::new();
        if !no_index {
            let id = make_id(cx, "module", &name);
            if cx.option("no-index-entry").is_none()
                && let Some(index) = cx.new_element(NodeKind::Index)
            {
                let entry = entry_repr(&(
                    "pair".to_owned(),
                    format!("module; {name}"),
                    id.clone(),
                    "",
                    None,
                ));
                cx.set_attr(index, "entries", AttrValue::List(vec![entry]));
                nodes.push(index);
            }
            if let Some(target) = cx.new_element(NodeKind::Target) {
                cx.set_attr(target, "ids", AttrValue::List(vec![id.clone()]));
                cx.set_attr(target, "ismod", AttrValue::Bool(true));
                cx.note_explicit_target(target);
                nodes.push(target);
            }
            note_object(cx, &name, &id, false);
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

/// Sphinx's `PyCurrentModule`: the current module (`None` for none).
struct CurrentModule;

impl Directive for CurrentModule {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().arguments(1, 0)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let name = strip(cx.arguments().first().map_or("", String::as_str)).to_owned();
        let module = (name != "None").then_some(name);
        cx.with_data(|c: &mut Context| c.module = module);
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_signatures() {
        #[allow(clippy::type_complexity)]
        fn parts(s: &str) -> Option<(&str, &str, Option<&str>, Option<&str>, Option<&str>)> {
            split_signature(s).map(|p| (p.prefix, p.name, p.type_params, p.arglist, p.returns))
        }
        assert_eq!(parts("f"), Some(("", "f", None, None, None)));
        assert_eq!(
            parts("a.b.f(x, y) -> int"),
            Some(("a.b.", "f", None, Some("x, y"), Some("int")))
        );
        assert_eq!(
            parts("f[T]( a )"),
            Some(("", "f", Some("T"), Some("a "), None))
        );
        // The last parenthesis closes the arguments, as in Sphinx.
        assert_eq!(
            parts("f(a) -> g(b)"),
            Some(("", "f", None, Some("a) -> g(b"), None))
        );
        assert_eq!(parts("f(a)x"), None);
        assert_eq!(parts("a.(x)"), None);
        assert_eq!(parts("f()"), Some(("", "f", None, Some(""), None)));
    }
}
