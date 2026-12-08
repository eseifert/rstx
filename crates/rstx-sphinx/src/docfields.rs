// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's doc fields (`util/docfields.py`): the field lists in the
//! content of an object's description (`:param x:`, `:type x:`,
//! `:raises E:`, `:returns:`, ...) become grouped fields (`Parameters`,
//! `Raises`, ...) with cross-references to the types, as the
//! `DocFieldTransformer` makes them. The Python domain's fields split
//! types at Sphinx's delimiters (`PyXrefMixin`).

use rstx_core::hash::HashMap;

use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, FinishContext,
};
use rstx_core::{AttrValue, NodeId, NodeKind};

/// The directive whose content is a docstring, which `rstx::docstring`
/// puts docstrings in.
const DOCSTRING_DIRECTIVE: &str = "rstx-docstring";

/// Registers the directive of docstrings.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive(DOCSTRING_DIRECTIVE, Docstring);
}

/// `.. rstx-docstring::`: its content, a Python docstring, parsed in its
/// place with the Python domain's doc fields transformed, as in the
/// content of autodoc's descriptions.
struct Docstring;

impl Directive for Docstring {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let Some(holder) = cx.new_element(NodeKind::Container) else {
            return Ok(Vec::new());
        };
        cx.parse_content(holder);
        cx.then(move |fx| {
            let xrefs = XrefContext {
                domain: "py",
                attrs: vec![
                    ("py:module", AttrValue::None),
                    ("py:class", AttrValue::None),
                ],
            };
            transform_all(fx, holder, PYTHON, &xrefs);
            fx.unwrap(holder);
        });
        Ok(vec![holder])
    }
}

/// How a field is shown (Sphinx's `Field`, `GroupedField`, `TypedField`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// One field with its argument (`Field`).
    Single,
    /// All fields of the type in a list (`GroupedField`).
    Grouped,
    /// Grouped, with the types of the arguments (`TypedField`).
    Typed,
}

/// A type of doc field.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FieldType {
    pub(crate) name: &'static str,
    pub(crate) label: &'static str,
    pub(crate) names: &'static [&'static str],
    /// The names of the fields that give the types of a typed field's
    /// arguments.
    pub(crate) typenames: &'static [&'static str],
    pub(crate) has_arg: bool,
    pub(crate) shape: Shape,
    pub(crate) can_collapse: bool,
    /// The role of cross-references to the argument, the types and the
    /// body (empty for none).
    pub(crate) rolename: &'static str,
    pub(crate) typerolename: &'static str,
    pub(crate) bodyrolename: &'static str,
}

/// The doc fields of the Python domain (`PyObject.doc_field_types`).
pub(crate) const PYTHON: &[FieldType] = &[
    FieldType {
        name: "parameter",
        label: "Parameters",
        names: &[
            "param",
            "parameter",
            "arg",
            "argument",
            "keyword",
            "kwarg",
            "kwparam",
        ],
        typenames: &["paramtype", "type"],
        has_arg: true,
        shape: Shape::Typed,
        can_collapse: true,
        rolename: "",
        typerolename: "class",
        bodyrolename: "",
    },
    FieldType {
        name: "variable",
        label: "Variables",
        names: &["var", "ivar", "cvar"],
        typenames: &["vartype"],
        has_arg: true,
        shape: Shape::Typed,
        can_collapse: true,
        rolename: "",
        typerolename: "class",
        bodyrolename: "",
    },
    FieldType {
        name: "exceptions",
        label: "Raises",
        names: &["raises", "raise", "exception", "except"],
        typenames: &[],
        has_arg: true,
        shape: Shape::Grouped,
        can_collapse: true,
        rolename: "exc",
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
        bodyrolename: "class",
    },
];

/// The domain's context for the cross-references of fields: its domain
/// and the attributes of its `pending_xref`s (`py:module`, `py:class`).
pub(crate) struct XrefContext {
    pub(crate) domain: &'static str,
    pub(crate) attrs: Vec<(&'static str, AttrValue)>,
}

/// An entry of the new field list (`_transform_step_1`).
enum Entry {
    /// A field kept as it is.
    Field(NodeId),
    /// A field of a type, with its argument and content.
    Single(FieldType, String, Vec<NodeId>),
    /// The fields of a grouped type.
    Group(FieldType, Vec<(String, Vec<NodeId>)>),
}

/// `DocFieldTransformer.transform_all`: transforms the field lists among
/// the children of `content`.
pub(crate) fn transform_all(
    fx: &mut FinishContext<'_>,
    content: NodeId,
    types: &[FieldType],
    xrefs: &XrefContext,
) {
    let lists: Vec<NodeId> = fx
        .document()
        .children(content)
        .filter(|&c| kind(fx, c) == Some(NodeKind::FieldList))
        .collect();
    for list in lists {
        if xrefs.domain == "py" {
            filter_meta_fields(fx, list);
        }
        transform(fx, list, types, xrefs);
    }
}

fn kind(fx: &FinishContext<'_>, id: NodeId) -> Option<NodeKind> {
    fx.document().get(id).map(rstx_core::Node::kind)
}

/// The text of `id` and its descendants.
fn astext(fx: &FinishContext<'_>, id: NodeId) -> String {
    let doc = fx.document();
    let mut text = String::new();
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        if let Some(t) = doc.get(id).and_then(|n| n.text()) {
            text.push_str(t);
        }
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    text
}

/// `filter_meta_fields`: removes the `:meta ...:` fields.
fn filter_meta_fields(fx: &mut FinishContext<'_>, list: NodeId) {
    let fields: Vec<NodeId> = fx.document().children(list).collect();
    for field in fields {
        let Some(name) = fx.document().children(field).next() else {
            continue;
        };
        let name = astext(fx, name);
        let name = name.trim();
        if name == "meta" || name.starts_with("meta ") {
            fx.remove(field);
        }
    }
}

/// Python's `str.split(None, 1)` of a field name: the type and argument.
fn split_name(name: &str) -> (&str, &str) {
    let name = name.trim_start();
    match name.find(char::is_whitespace) {
        Some(i) => (
            name.get(..i).unwrap_or_default(),
            name.get(i..).unwrap_or_default().trim_start(),
        ),
        None => (name, ""),
    }
}

/// `DocFieldTransformer.transform`: replaces the field list `list`.
fn transform(fx: &mut FinishContext<'_>, list: NodeId, types: &[FieldType], xrefs: &XrefContext) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut groups: HashMap<&'static str, usize> = HashMap::default();
    let mut argtypes: HashMap<&'static str, HashMap<String, Vec<NodeId>>> = HashMap::default();
    let fields: Vec<NodeId> = fx.document().children(list).collect();
    for field in fields {
        let mut children = fx.document().children(field);
        let (Some(name), Some(body)) = (children.next(), children.next()) else {
            entries.push(Entry::Field(field));
            continue;
        };
        let name_text = astext(fx, name);
        let (type_name, arg) = split_name(&name_text);
        let typemap = types.iter().find_map(|t| {
            if t.names.contains(&type_name) {
                Some((*t, false))
            } else if t.shape == Shape::Typed && t.typenames.contains(&type_name) {
                Some((*t, true))
            } else {
                None
            }
        });
        let paragraph = single_paragraph(fx, body);
        let content: Vec<NodeId> = fx.document().children(paragraph.unwrap_or(body)).collect();
        let Some((field_type, is_typefield)) = typemap.filter(|(t, _)| t.has_arg != arg.is_empty())
        else {
            // An unknown field, kept with its name capitalised.
            unknown_field(
                fx,
                (name, body, paragraph),
                &content,
                (type_name, arg),
                typemap,
                xrefs,
            );
            entries.push(Entry::Field(field));
            continue;
        };
        if is_typefield {
            let content: Vec<NodeId> = content
                .into_iter()
                .filter(|&c| is_inline_or_text(fx, c))
                .collect();
            if !content.is_empty() {
                argtypes
                    .entry(field_type.name)
                    .or_default()
                    .insert(arg.to_owned(), content);
            }
            continue;
        }
        let mut arg = arg.to_owned();
        if field_type.shape == Shape::Typed
            && let Some((argtype, argname)) = rsplit_whitespace(&arg)
        {
            let (argtype, argname) = (argtype.to_owned(), argname.to_owned());
            if let Some(text) = fx.new_text(&argtype) {
                argtypes
                    .entry(field_type.name)
                    .or_default()
                    .insert(argname.clone(), vec![text]);
            }
            arg = argname;
        }
        if field_type.shape == Shape::Single {
            entries.push(Entry::Single(field_type, arg, content));
        } else if let Some(&i) = groups.get(field_type.name) {
            if let Some(Entry::Group(_, items)) = entries.get_mut(i) {
                items.push((arg, content));
            }
        } else {
            groups.insert(field_type.name, entries.len());
            entries.push(Entry::Group(field_type, vec![(arg, content)]));
        }
    }
    // `_transform_step_2`
    let Some(new_list) = fx.new_element(NodeKind::FieldList) else {
        return;
    };
    for entry in entries {
        let field = match entry {
            Entry::Field(field) => {
                fx.remove(field);
                Some(field)
            }
            Entry::Single(field_type, arg, content) => {
                make_field(fx, field_type, &arg, &content, xrefs)
            }
            Entry::Group(field_type, items) => {
                let types = argtypes.remove(field_type.name).unwrap_or_default();
                make_grouped_field(fx, field_type, items, types, xrefs)
            }
        };
        if let Some(field) = field {
            fx.append_child(new_list, field);
        }
    }
    fx.insert_before(list, new_list);
    fx.remove(list);
}

/// A field of no known type (or with an argument where its type takes
/// none): its name capitalised, and a type field's type as
/// cross-references.
fn unknown_field(
    fx: &mut FinishContext<'_>,
    (name, body, paragraph): (NodeId, NodeId, Option<NodeId>),
    content: &[NodeId],
    (type_name, arg): (&str, &str),
    typemap: Option<(FieldType, bool)>,
    xrefs: &XrefContext,
) {
    let mut chars = type_name.chars();
    let mut new_name: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    new_name.push_str(chars.as_str());
    if !arg.is_empty() {
        new_name.push(' ');
        new_name.push_str(arg);
    }
    replace_first_child_text(fx, name, &new_name);
    // A type field whose argument is missing: its type as
    // cross-references.
    if let Some((typed, true)) = typemap
        && let [only] = content
        && kind(fx, *only) == Some(NodeKind::Text)
    {
        let target = astext(fx, *only);
        let new = make_xrefs(fx, typed.typerolename, xrefs, &target, Inner::Text, true);
        let holder = match paragraph {
            Some(p) => p,
            None => match fx.new_element(NodeKind::Paragraph) {
                Some(p) => {
                    fx.append_child(body, p);
                    p
                }
                None => return,
            },
        };
        fx.remove(*only);
        for node in new {
            fx.append_child(holder, node);
        }
    }
}

/// `_is_single_paragraph`: the paragraph that is the body's content
/// (besides system messages).
fn single_paragraph(fx: &FinishContext<'_>, body: NodeId) -> Option<NodeId> {
    let mut children = fx.document().children(body);
    let first = children.next()?;
    if kind(fx, first) != Some(NodeKind::Paragraph) {
        return None;
    }
    children
        .all(|c| kind(fx, c) == Some(NodeKind::SystemMessage))
        .then_some(first)
}

/// Whether `id` is text or an inline element.
fn is_inline_or_text(fx: &FinishContext<'_>, id: NodeId) -> bool {
    use NodeKind as K;
    matches!(
        kind(fx, id),
        Some(
            K::Text
                | K::Emphasis
                | K::Strong
                | K::Literal
                | K::Reference
                | K::FootnoteReference
                | K::CitationReference
                | K::SubstitutionReference
                | K::TitleReference
                | K::Abbreviation
                | K::Acronym
                | K::Superscript
                | K::Subscript
                | K::Math
                | K::Image
                | K::Inline
                | K::Problematic
                | K::Generated
                | K::Target
                | K::PendingXref
                | K::LiteralEmphasis
                | K::LiteralStrong
                | K::Manpage
                | K::Index
                | K::DownloadReference
        )
    )
}

/// `fieldarg.rsplit(None, 1)`: the type and name of a typed argument.
fn rsplit_whitespace(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_end();
    let i = text.rfind(char::is_whitespace)?;
    let head = text.get(..i)?.trim_end();
    let tail = text.get(i..)?.trim_start();
    (!head.is_empty() && !tail.is_empty()).then_some((head.trim_start(), tail))
}

/// Replaces the first child of `name` with a text node.
fn replace_first_child_text(fx: &mut FinishContext<'_>, name: NodeId, text: &str) {
    let first = fx.document().children(name).next();
    let Some(new) = fx.new_text(text) else {
        return;
    };
    match first {
        Some(first) => {
            fx.insert_before(first, new);
            fx.remove(first);
        }
        None => {
            fx.append_child(name, new);
        }
    }
}

/// The element that shows the text of a cross-reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inner {
    Text,
    Emphasis,
    LiteralEmphasis,
    LiteralStrong,
}

/// A node of `inner` with `text`.
fn inner_node(fx: &mut FinishContext<'_>, inner: Inner, text: &str) -> Option<NodeId> {
    let kind = match inner {
        Inner::Text => return fx.new_text(text),
        Inner::Emphasis => NodeKind::Emphasis,
        Inner::LiteralEmphasis => NodeKind::LiteralEmphasis,
        Inner::LiteralStrong => NodeKind::LiteralStrong,
    };
    let node = fx.new_element(kind)?;
    if let Some(t) = fx.new_text(text) {
        fx.append_child(node, t);
    }
    Some(node)
}

/// The length of the delimiter of `PyXrefMixin._delimiters_re` at the
/// start of `text`:
/// `\s*[\[\]\(\),](?:\s*o[rf]\s)?\s*|\s+o[rf]\s+|\s*\|\s*|\.\.\.`.
fn delimiter(text: &str) -> Option<usize> {
    let ws = |s: &str| s.len() - s.trim_start_matches(char::is_whitespace).len();
    let lead = ws(text);
    let rest = text.get(lead..)?;
    if rest.starts_with(['[', ']', '(', ')', ',']) {
        let mut end = lead + 1;
        let after = text.get(end..)?;
        let inner = ws(after);
        let word = after.get(inner..)?;
        if (word.starts_with("or") || word.starts_with("of"))
            && word
                .get(2..)
                .and_then(|w| w.chars().next())
                .is_some_and(char::is_whitespace)
        {
            let space = word
                .get(2..)
                .and_then(|w| w.chars().next())
                .map_or(1, char::len_utf8);
            end += inner + 2 + space;
        }
        end += ws(text.get(end..)?);
        return Some(end);
    }
    if lead > 0
        && (rest.starts_with("or") || rest.starts_with("of"))
        && rest
            .get(2..)
            .and_then(|w| w.chars().next())
            .is_some_and(char::is_whitespace)
    {
        let after = rest.get(2..)?;
        let trailing = ws(after);
        return Some(lead + 2 + trailing);
    }
    if rest.starts_with('|') {
        return Some(lead + 1 + ws(rest.get(1..)?));
    }
    if text.starts_with("...") {
        return Some(3);
    }
    None
}

/// `re.split(_delimiters_re, target)` without empty pieces: the pieces
/// and whether each is a delimiter.
fn split_delimiters(target: &str) -> Vec<(&str, bool)> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < target.len() {
        match target.get(i..).and_then(delimiter) {
            Some(len) => {
                if i > start {
                    pieces.push((target.get(start..i).unwrap_or_default(), false));
                }
                pieces.push((target.get(i..i + len).unwrap_or_default(), true));
                i += len;
                start = i;
            }
            None => {
                i += target
                    .get(i..)
                    .and_then(|r| r.chars().next())
                    .map_or(1, char::len_utf8);
            }
        }
    }
    if start < target.len() {
        pieces.push((target.get(start..).unwrap_or_default(), false));
    }
    pieces
}

/// `PyXrefMixin.make_xrefs` (`Field.make_xrefs` outside the Python domain):
/// the cross-references to `target`, split at the delimiters, shown in
/// `inner` (or as text, with `split_text`).
fn make_xrefs(
    fx: &mut FinishContext<'_>,
    rolename: &str,
    xrefs: &XrefContext,
    target: &str,
    inner: Inner,
    split_text: bool,
) -> Vec<NodeId> {
    let pieces = if xrefs.domain == "py" {
        split_delimiters(target)
    } else {
        vec![(target, false)]
    };
    let mut nodes = Vec::new();
    let mut in_literal = false;
    for (piece, is_delimiter) in pieces {
        let inner = if split_text { Inner::Text } else { inner };
        let node = if in_literal || is_delimiter {
            inner_node(fx, inner, piece)
        } else {
            make_xref(fx, rolename, xrefs, piece, inner)
        };
        nodes.extend(node);
        if matches!(piece, "Literal" | "typing.Literal" | "~typing.Literal") {
            in_literal = true;
        }
    }
    nodes
}

/// `make_xref`: a `pending_xref` of `rolename` to `target` around `inner`,
/// or only `inner` without a role.
fn make_xref(
    fx: &mut FinishContext<'_>,
    rolename: &str,
    xrefs: &XrefContext,
    target: &str,
    inner: Inner,
) -> Option<NodeId> {
    if rolename.is_empty() {
        return inner_node(fx, inner, target);
    }
    if xrefs.domain != "py" {
        return role_xref(fx, rolename, xrefs, target);
    }
    let xref = fx.new_element(NodeKind::PendingXref)?;
    fx.set_attr(xref, "refdomain", AttrValue::Str(xrefs.domain.to_owned()));
    fx.set_attr(xref, "refexplicit", AttrValue::Bool(false));
    let (mut reftype, mut reftarget, mut title) = (rolename.to_owned(), target.to_owned(), None);
    if xrefs.domain == "py" {
        fx.set_attr(xref, "refspecific", AttrValue::Bool(true));
        // `parse_reftarget`
        let (kind, parsed, shown) = parse_reftarget(target);
        if parsed != shown {
            reftype = String::from(kind);
            reftarget = parsed;
            title = Some(shown);
        }
    }
    for (name, value) in &xrefs.attrs {
        fx.set_attr(xref, name, value.clone());
    }
    fx.set_attr(xref, "reftype", AttrValue::Str(reftype));
    fx.set_attr(xref, "reftarget", AttrValue::Str(reftarget));
    // A shortened title is shown in emphasis where the text would be text.
    let (inner, text) = match title {
        Some(title) => (
            if inner == Inner::Text {
                Inner::Emphasis
            } else {
                inner
            },
            title,
        ),
        None => (inner, target.to_owned()),
    };
    if let Some(node) = inner_node(fx, inner, &text) {
        fx.append_child(xref, node);
    }
    Some(xref)
}

/// `Field.make_xref` outside the Python domain, which runs the domain's
/// role (here the JavaScript domain's `JSXRefRole` or the C domain's
/// `CExprRole`): an `inline` around the role's `pending_xref` to `target`
/// (or the expression).
fn role_xref(
    fx: &mut FinishContext<'_>,
    rolename: &str,
    xrefs: &XrefContext,
    target: &str,
) -> Option<NodeId> {
    let mut title = target.trim_start_matches('.').to_owned();
    if let Some(rest) = title.strip_prefix('~') {
        title = rest.rsplit('.').next().unwrap_or(rest).to_owned();
    }
    let reftarget = target.trim_start_matches('~');
    let (reftarget, specific) = match reftarget.strip_prefix('.') {
        Some(rest) => (rest.to_owned(), true),
        None => (reftarget.to_owned(), false),
    };
    let holder = fx.new_element(NodeKind::Inline)?;
    let domain = xrefs.domain;
    if matches!(rolename, "expr" | "texpr") {
        // The C domain's `CExprRole`, which keeps the text.
        let inline = fx.new_element(NodeKind::DescInline)?;
        let classes = [
            format!("{domain}-{rolename}"),
            "sig".to_owned(),
            "sig-inline".to_owned(),
            domain.to_owned(),
        ];
        fx.set_attr(inline, "classes", AttrValue::List(classes.to_vec()));
        fx.set_attr(inline, "domain", AttrValue::Str(domain.to_owned()));
        if let Some(text) = fx.new_text(target) {
            fx.append_child(inline, text);
        }
        fx.append_child(holder, inline);
        return Some(holder);
    }
    let xref = fx.new_element(NodeKind::PendingXref)?;
    fx.set_attr(xref, "refdomain", AttrValue::Str(domain.to_owned()));
    fx.set_attr(xref, "reftype", AttrValue::Str(rolename.to_owned()));
    fx.set_attr(xref, "refexplicit", AttrValue::Bool(false));
    fx.set_attr(xref, "refwarn", AttrValue::Bool(false));
    if specific {
        fx.set_attr(xref, "refspecific", AttrValue::Bool(true));
    }
    for (name, value) in &xrefs.attrs {
        fx.set_attr(xref, name, value.clone());
    }
    fx.set_attr(xref, "reftarget", AttrValue::Str(reftarget));
    let literal = fx.new_element(NodeKind::Literal)?;
    let classes = [
        "xref".to_owned(),
        domain.to_owned(),
        format!("{domain}-{rolename}"),
    ];
    fx.set_attr(literal, "classes", AttrValue::List(classes.to_vec()));
    if let Some(text) = fx.new_text(&title) {
        fx.append_child(literal, text);
    }
    fx.append_child(xref, literal);
    fx.append_child(holder, xref);
    Some(holder)
}

/// `parse_reftarget`: the type, target and title of a reference.
fn parse_reftarget(target: &str) -> (&'static str, String, String) {
    let last = |t: &str| t.rsplit('.').next().unwrap_or(t).to_owned();
    let (target, title) = if let Some(rest) = target.strip_prefix('.') {
        (rest.to_owned(), rest.to_owned())
    } else if let Some(rest) = target.strip_prefix('~') {
        (rest.to_owned(), last(rest))
    } else if let Some(rest) = target.strip_prefix("typing.") {
        (target.to_owned(), rest.to_owned())
    } else {
        (target.to_owned(), target.to_owned())
    };
    let kind = if target == "None" || target.starts_with("typing.") {
        "obj"
    } else {
        "class"
    };
    (kind, target, title)
}

/// A new field with `label` (and `arg` after it) and the body `body`.
fn field(fx: &mut FinishContext<'_>, name_nodes: Vec<NodeId>, body: NodeId) -> Option<NodeId> {
    let field = fx.new_element(NodeKind::Field)?;
    let name = fx.new_element(NodeKind::FieldName)?;
    for node in name_nodes {
        fx.append_child(name, node);
    }
    let field_body = fx.new_element(NodeKind::FieldBody)?;
    fx.append_child(field_body, body);
    fx.append_child(field, name);
    fx.append_child(field, field_body);
    Some(field)
}

/// Moves `nodes` to the end of `parent`.
fn move_to(fx: &mut FinishContext<'_>, parent: NodeId, nodes: &[NodeId]) {
    for &node in nodes {
        fx.remove(node);
        fx.append_child(parent, node);
    }
}

/// `Field.make_field`.
fn make_field(
    fx: &mut FinishContext<'_>,
    field_type: FieldType,
    arg: &str,
    content: &[NodeId],
    xrefs: &XrefContext,
) -> Option<NodeId> {
    let mut name_nodes: Vec<NodeId> = fx.new_text(field_type.label).into_iter().collect();
    if !arg.is_empty() {
        name_nodes.extend(fx.new_text(" "));
        name_nodes.extend(make_xrefs(
            fx,
            field_type.rolename,
            xrefs,
            arg,
            Inner::Text,
            false,
        ));
    }
    let paragraph = fx.new_element(NodeKind::Paragraph)?;
    let single_text = match content {
        [only] if kind(fx, *only) == Some(NodeKind::Text) => true,
        [only] if kind(fx, *only) == Some(NodeKind::Inline) => {
            let mut children = fx.document().children(*only);
            matches!(
                (children.next(), children.next()),
                (Some(c), None) if kind(fx, c) == Some(NodeKind::Text)
            )
        }
        _ => false,
    };
    if single_text && !field_type.bodyrolename.is_empty() {
        let target = content.first().map(|&c| astext(fx, c)).unwrap_or_default();
        for &node in content {
            fx.remove(node);
        }
        for node in make_xrefs(
            fx,
            field_type.bodyrolename,
            xrefs,
            &target,
            Inner::Text,
            true,
        ) {
            fx.append_child(paragraph, node);
        }
    } else {
        move_to(fx, paragraph, content);
    }
    field(fx, name_nodes, paragraph)
}

/// `GroupedField.make_field` and `TypedField.make_field`.
fn make_grouped_field(
    fx: &mut FinishContext<'_>,
    field_type: FieldType,
    items: Vec<(String, Vec<NodeId>)>,
    mut types: HashMap<String, Vec<NodeId>>,
    xrefs: &XrefContext,
) -> Option<NodeId> {
    let name_nodes: Vec<NodeId> = fx.new_text(field_type.label).into_iter().collect();
    let collapse = items.len() == 1 && field_type.can_collapse;
    let mut paragraphs = Vec::new();
    for (arg, content) in items {
        let paragraph = fx.new_element(NodeKind::Paragraph)?;
        for node in make_xrefs(
            fx,
            field_type.rolename,
            xrefs,
            &arg,
            Inner::LiteralStrong,
            false,
        ) {
            fx.append_child(paragraph, node);
        }
        let is_typed = field_type.shape == Shape::Typed;
        if is_typed && let Some(argtype) = types.remove(&arg) {
            if let Some(t) = fx.new_text(" (") {
                fx.append_child(paragraph, t);
            }
            match argtype.as_slice() {
                [only] if kind(fx, *only) == Some(NodeKind::Text) => {
                    let name = astext(fx, *only);
                    let rolename = field_type.typerolename;
                    for node in
                        make_xrefs(fx, rolename, xrefs, &name, Inner::LiteralEmphasis, false)
                    {
                        fx.append_child(paragraph, node);
                    }
                }
                nodes => move_to(fx, paragraph, nodes),
            }
            if let Some(t) = fx.new_text(")") {
                fx.append_child(paragraph, t);
            }
        }
        let has_content = content.iter().any(|&c| !astext(fx, c).trim().is_empty());
        if !is_typed || has_content {
            if let Some(t) = fx.new_text(" -- ") {
                fx.append_child(paragraph, t);
            }
            move_to(fx, paragraph, &content);
        }
        paragraphs.push(paragraph);
    }
    if collapse && let [paragraph] = paragraphs.as_slice() {
        return field(fx, name_nodes, *paragraph);
    }
    let list = fx.new_element(NodeKind::BulletList)?;
    for paragraph in paragraphs {
        let item = fx.new_element(NodeKind::ListItem)?;
        fx.append_child(item, paragraph);
        fx.append_child(list, item);
    }
    field(fx, name_nodes, list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_at_sphinx_delimiters() {
        fn pieces(t: &str) -> Vec<&str> {
            split_delimiters(t).into_iter().map(|(p, _)| p).collect()
        }
        assert_eq!(pieces("~mod.Thing or None"), ["~mod.Thing", " or ", "None"]);
        assert_eq!(pieces("int, optional"), ["int", ", ", "optional"]);
        assert_eq!(
            pieces("list[float] | None"),
            ["list", "[", "float", "] ", "| ", "None"]
        );
        assert_eq!(
            pieces("Tuple[int, ...]"),
            ["Tuple", "[", "int", ", ", "...", "]"]
        );
        assert_eq!(
            pieces("dict(str, or int)"),
            ["dict", "(", "str", ", or ", "int", ")"]
        );
        assert_eq!(pieces("order"), ["order"]);
    }

    #[test]
    fn splits_names() {
        assert_eq!(split_name("param str x"), ("param", "str x"));
        assert_eq!(split_name("returns"), ("returns", ""));
        assert_eq!(
            rsplit_whitespace("list of int  x"),
            Some(("list of int", "x"))
        );
        assert_eq!(rsplit_whitespace("x"), None);
    }
}
