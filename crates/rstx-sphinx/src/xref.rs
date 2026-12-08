// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Cross-references (Sphinx's `XRefRole` in `roles.py`, the roles of the
//! standard, Python and C domains, and `ReferencesResolver` in
//! `transforms/post_transforms/__init__.py`).
//!
//! A cross-reference role makes a `pending_xref` element around the text
//! it shows. After the transforms, the resolver replaces each with a
//! reference, if the document has its target (a label for `:ref:`) or the
//! host's [`XrefResolver`](rstx_core::XrefResolver) knows it, or else
//! with the text it shows, with Sphinx's warning.

use std::collections::HashMap;

use rstx_core::__private::{repr, strip};
use rstx_core::extension::{
    DocumentTransform, Extensions, Role, RoleContext, RoleError, TransformContext,
};
use rstx_core::{AttrValue, Document, Level, NodeId, NodeKind, XrefRequest};

use crate::text::{collapse_whitespace, reference_parts, unescape};

/// How a role turns its title and target into the reference's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// `XRefRole.process_link`: whitespace in the target collapsed.
    Plain,
    /// `PyXRefRole`: `~` shows the last part only, `.` searches more
    /// specific namespaces first.
    Python,
    /// `CXRefRole`: `~` shows the last part only.
    C,
    /// `CPPXRefRole`: `~` shows the part after the last `::` only.
    Cpp,
    /// `JSXRefRole`: as `PyXRefRole`, and the reference remembers the
    /// current module and object.
    Js,
    /// `TokenXRefRole`: `~` shows the part after a `:`.
    Token,
}

/// Sphinx's `XRefRole` with its options.
#[derive(Debug, Clone, Copy)]
struct XrefRole {
    /// The domain (`std`, `py`, ...), or empty for `any`.
    domain: &'static str,
    /// The type of reference.
    kind: &'static str,
    /// The element of the shown text: `literal` or `inline`.
    inner: NodeKind,
    lowercase: bool,
    fix_parens: bool,
    warn_dangling: bool,
    link: Link,
    /// The element of the reference: `pending_xref`, or
    /// `download_reference` for `:download:`.
    node: NodeKind,
    /// `EnvVarXRefRole`: an index entry and a target before the reference.
    envvar: bool,
}

impl XrefRole {
    const fn new(domain: &'static str, kind: &'static str, link: Link) -> Self {
        XrefRole {
            domain,
            kind,
            inner: NodeKind::Literal,
            lowercase: false,
            fix_parens: false,
            warn_dangling: false,
            link,
            node: NodeKind::PendingXref,
            envvar: false,
        }
    }

    const fn envvar(mut self) -> Self {
        self.envvar = true;
        self
    }

    const fn download(mut self) -> Self {
        self.node = NodeKind::DownloadReference;
        self
    }

    const fn inline(mut self) -> Self {
        self.inner = NodeKind::Inline;
        self
    }

    const fn lowercase(mut self) -> Self {
        self.lowercase = true;
        self
    }

    const fn parens(mut self) -> Self {
        self.fix_parens = true;
        self
    }

    const fn warn(mut self) -> Self {
        self.warn_dangling = true;
        self
    }
}

/// The roles of the standard domain (`domains/std`).
const STD: &[XrefRole] = &[
    XrefRole::new("std", "option", Link::Plain).warn(),
    XrefRole::new("std", "confval", Link::Plain).warn(),
    XrefRole::new("std", "envvar", Link::Plain).envvar(),
    XrefRole::new("std", "token", Link::Token),
    XrefRole::new("std", "term", Link::Plain).inline().warn(),
    XrefRole::new("std", "ref", Link::Plain)
        .inline()
        .lowercase()
        .warn(),
    XrefRole::new("std", "numref", Link::Plain)
        .lowercase()
        .warn(),
    XrefRole::new("std", "keyword", Link::Plain).warn(),
    XrefRole::new("std", "doc", Link::Plain).inline().warn(),
];

/// The roles of the reStructuredText domain (`domains/rst.py`).
const RST: &[XrefRole] = &[
    XrefRole::new("rst", "dir", Link::Plain),
    XrefRole::new("rst", "role", Link::Plain),
];

/// The roles of the Python domain (`domains/python`), the default domain.
const PY: &[XrefRole] = &[
    XrefRole::new("py", "data", Link::Python),
    XrefRole::new("py", "exc", Link::Python),
    XrefRole::new("py", "func", Link::Python).parens(),
    XrefRole::new("py", "deco", Link::Python),
    XrefRole::new("py", "class", Link::Python),
    XrefRole::new("py", "const", Link::Python),
    XrefRole::new("py", "attr", Link::Python),
    XrefRole::new("py", "type", Link::Python),
    XrefRole::new("py", "meth", Link::Python).parens(),
    XrefRole::new("py", "mod", Link::Python),
    XrefRole::new("py", "obj", Link::Python),
];

/// The roles of the C domain (`domains/c`), without `expr` and `texpr`.
const C: &[XrefRole] = &[
    XrefRole::new("c", "member", Link::C),
    XrefRole::new("c", "data", Link::C),
    XrefRole::new("c", "var", Link::C),
    XrefRole::new("c", "func", Link::C).parens(),
    XrefRole::new("c", "macro", Link::C),
    XrefRole::new("c", "struct", Link::C),
    XrefRole::new("c", "union", Link::C),
    XrefRole::new("c", "enum", Link::C),
    XrefRole::new("c", "enumerator", Link::C),
    XrefRole::new("c", "type", Link::C),
];

/// The roles of the C++ domain (`domains/cpp`), without `expr` and
/// `texpr`.
const CPP: &[XrefRole] = &[
    XrefRole::new("cpp", "any", Link::Cpp),
    XrefRole::new("cpp", "class", Link::Cpp),
    XrefRole::new("cpp", "struct", Link::Cpp),
    XrefRole::new("cpp", "union", Link::Cpp),
    XrefRole::new("cpp", "func", Link::Cpp).parens(),
    XrefRole::new("cpp", "member", Link::Cpp),
    XrefRole::new("cpp", "var", Link::Cpp),
    XrefRole::new("cpp", "type", Link::Cpp),
    XrefRole::new("cpp", "concept", Link::Cpp),
    XrefRole::new("cpp", "enum", Link::Cpp),
    XrefRole::new("cpp", "enumerator", Link::Cpp),
];

/// The roles of the JavaScript domain (`domains/javascript.py`).
const JS: &[XrefRole] = &[
    XrefRole::new("js", "func", Link::Js).parens(),
    XrefRole::new("js", "meth", Link::Js).parens(),
    XrefRole::new("js", "class", Link::Js),
    XrefRole::new("js", "data", Link::Js),
    XrefRole::new("js", "attr", Link::Js),
    XrefRole::new("js", "mod", Link::Js),
];

/// Registers the roles and the resolver. Sphinx looks a role without a
/// domain up in the default domain (Python), then in the standard
/// domain; registering the standard domain's first lets the Python
/// domain's take their place.
pub(crate) fn register(extensions: &mut Extensions) {
    for roles in [STD, PY, C, CPP, JS, RST] {
        for &role in roles {
            extensions.add_role(&format!("{}:{}", role.domain, role.kind), role);
        }
    }
    for roles in [STD, PY] {
        for &role in roles {
            extensions.add_role(role.kind, role);
        }
    }
    extensions.add_role("any", XrefRole::new("", "any", Link::Plain).warn());
    // `MathReferenceRole`s, whose references belong to the math domain.
    extensions.add_role("math:numref", XrefRole::new("math", "numref", Link::Plain));
    extensions.add_role("eq", XrefRole::new("", "eq", Link::Plain).warn());
    extensions.add_role(
        "download",
        XrefRole::new("", "download", Link::Plain).download(),
    );
    extensions.add_transform(ReferencesResolver);
}

impl XrefRole {
    /// `process_link`: adjusts the title and target as the domain's role
    /// does; whether the target is specific (Python's leading dot).
    fn process_link(&self, explicit: bool, title: &mut String, target: &mut String) -> bool {
        let mut specific = false;
        match self.link {
            Link::Plain => *target = collapse_whitespace(target),
            Link::Python | Link::Js => {
                if !explicit {
                    *title = String::from(title.trim_start_matches('.'));
                    *target = String::from(target.trim_start_matches('~'));
                    if let Some(rest) = title.strip_prefix('~') {
                        *title = String::from(last_part(rest, '.'));
                    }
                }
                if let Some(rest) = target.strip_prefix('.') {
                    *target = String::from(rest);
                    specific = true;
                }
            }
            Link::C => {
                if !explicit {
                    *title = anonymous_names(title);
                    *target = String::from(target.trim_start_matches('~'));
                    if let Some(rest) = title.strip_prefix('~') {
                        *title = String::from(last_part(rest, '.'));
                    }
                }
            }
            Link::Cpp => {
                if !explicit {
                    *title = anonymous_names(title);
                }
                if self.kind == "any" {
                    // The parentheses of functions are added when the
                    // reference is resolved.
                    if !explicit && let Some(rest) = title.strip_suffix("()") {
                        *title = rest.to_owned();
                    }
                    if let Some(rest) = target.strip_suffix("()") {
                        *target = rest.to_owned();
                    }
                }
                if !explicit {
                    *target = String::from(target.trim_start_matches('~'));
                    if let Some(rest) = title.strip_prefix('~') {
                        *title = rest.rsplit("::").next().unwrap_or(rest).to_owned();
                    }
                }
            }
            Link::Token => {
                *target = String::from(target.trim_start_matches('~'));
                if !explicit && let Some(rest) = title.strip_prefix('~') {
                    *title = match rest.split_once(':') {
                        Some((_, after)) => after.to_owned(),
                        None => rest.to_owned(),
                    };
                }
            }
        }
        specific
    }
}

impl Role for XrefRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let classes: Vec<String> = if self.domain.is_empty() {
            vec!["xref".to_owned(), self.kind.to_owned()]
        } else {
            vec![
                "xref".to_owned(),
                self.domain.to_owned(),
                format!("{}-{}", self.domain, self.kind),
            ]
        };
        let source = cx.source_text().to_owned();
        if let Some(rest) = source.strip_prefix('!') {
            // `create_non_xref_node`: no reference, only the text.
            let mut text = unescape(rest);
            if self.fix_parens && !text.ends_with("()") {
                text.push_str("()");
            }
            return Ok(inner_node(cx, self.inner, &text, &classes)
                .into_iter()
                .collect());
        }
        let parts = reference_parts(&source);
        let (mut title, mut target, explicit) = (parts.title, parts.target, parts.explicit);
        if self.lowercase {
            target = target.to_lowercase();
        }
        if self.fix_parens {
            if !explicit && !title.ends_with("()") {
                title.push_str("()");
            }
            if let Some(stripped) = target.strip_suffix("()") {
                target = String::from(stripped);
            }
        }
        let specific = self.process_link(explicit, &mut title, &mut target);
        if self.domain == "py" && self.kind == "deco" {
            // `_PyDecoXRefRole`
            title = format!("@{title}");
        }
        let Some(node) = cx.new_element(self.node) else {
            return Ok(Vec::new());
        };
        // `MathReferenceRole.result_nodes`: `eq` is of the math domain.
        let refdomain = if self.kind == "eq" {
            "math"
        } else {
            self.domain
        };
        cx.set_attr(node, "refdomain", AttrValue::Str(refdomain.to_owned()));
        cx.set_attr(node, "reftype", AttrValue::Str(self.kind.to_owned()));
        cx.set_attr(node, "refexplicit", AttrValue::Bool(explicit));
        cx.set_attr(node, "refwarn", AttrValue::Bool(self.warn_dangling));
        if specific {
            cx.set_attr(node, "refspecific", AttrValue::Bool(true));
        }
        cx.set_attr(node, "reftarget", AttrValue::Str(target.clone()));
        if self.link == Link::Js {
            let (module, object) = cx.with_data(|js: &mut crate::js_domain::JsObjects| {
                (js.module.clone(), js.object.clone())
            });
            for (name, value) in [("js:object", object), ("js:module", module)] {
                cx.set_attr(node, name, value.map_or(AttrValue::None, AttrValue::Str));
            }
        }
        if self.kind == "option" {
            // `OptionXRefRole`: the current program.
            let program =
                cx.with_data(|std: &mut crate::std_domain::StdObjects| std.program.clone());
            if let Some(program) = program {
                cx.set_attr(node, "std:program", AttrValue::Str(program));
            }
        }
        if let Some(inner) = inner_node(cx, self.inner, &title, &classes) {
            cx.append_child(node, inner);
        }
        if !self.envvar {
            return Ok(vec![node]);
        }
        Ok(envvar_index(cx, &target)
            .into_iter()
            .flatten()
            .chain([node])
            .collect())
    }
}

/// `EnvVarXRefRole.result_nodes`: an index entry for the environment
/// variable `target` and its target.
fn envvar_index(cx: &mut RoleContext<'_>, target: &str) -> Option<[NodeId; 2]> {
    let id = format!("index-{}", cx.with_data(crate::index::Serial::next));
    let entries = [target.to_owned(), format!("environment variable; {target}")]
        .map(|value| crate::index::entry_repr(&("single".to_owned(), value, id.clone(), "", None)));
    let index = cx.new_element(NodeKind::Index)?;
    let anchor = cx.new_element(NodeKind::Target)?;
    cx.set_attr(index, "entries", AttrValue::List(entries.to_vec()));
    cx.set_attr(anchor, "ids", AttrValue::List(vec![id]));
    cx.note_explicit_target(anchor);
    Some([index, anchor])
}

/// An element of `kind` with `text` and `classes`.
fn inner_node(
    cx: &mut RoleContext<'_>,
    kind: NodeKind,
    text: &str,
    classes: &[String],
) -> Option<NodeId> {
    let node = cx.new_element(kind)?;
    for class in classes {
        cx.add_class(node, class);
    }
    if !text.is_empty() {
        cx.append_text(node, text);
    }
    Some(node)
}

/// The part of `text` after the last `separator`.
fn last_part(text: &str, separator: char) -> &str {
    text.rsplit_once(separator).map_or(text, |(_, last)| last)
}

/// `anon_identifier_re.sub('[anonymous]', title)`: the C domain's
/// anonymous names (`@` and a name) shown as `[anonymous]`.
fn anonymous_names(title: &str) -> String {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(at) = rest.find('@') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at + 1..).unwrap_or_default();
        let len = after.find(|c: char| !is_name(c)).unwrap_or(after.len());
        if len == 0 {
            out.push('@');
        } else {
            out.push_str("[anonymous]");
        }
        rest = after.get(len..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// The text of `id` and its descendants, without raw content (Sphinx's
/// `clean_astext`).
fn clean_astext(doc: &Document, id: NodeId) -> String {
    let mut text = String::new();
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else {
            continue;
        };
        if node.kind() == NodeKind::Raw {
            continue;
        }
        if let Some(t) = node.text() {
            text.push_str(t);
        }
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    text
}

/// The labels of a document, as Sphinx's standard domain collects them.
#[derive(Default)]
struct Labels {
    /// Labels of sections and titled elements: their id and title.
    named: HashMap<String, (String, String)>,
    /// Every label: its id.
    anonymous: HashMap<String, String>,
}

impl Labels {
    /// `StandardDomain.process_doc`.
    fn collect(doc: &Document) -> Self {
        let mut labels = Labels::default();
        for name in doc.target_names() {
            let (true, Some(mut labelid)) = (name.explicit, name.id.map(str::to_owned)) else {
                continue;
            };
            let Some(mut node) = doc.element_with_id(&labelid) else {
                continue;
            };
            // docutils' `DocTitle` moves a section's ids to the document
            // and leaves the registry with the emptied section.
            let root = doc.root();
            if node != root
                && doc.get(node).and_then(rstx_core::Node::parent).is_none()
                && list_attr(doc, root, "ids").contains(&labelid)
            {
                node = root;
            }
            if kind(doc, node) == Some(NodeKind::Target)
                && let Some(refid) = str_attr(doc, node, "refid")
            {
                // An indirect hyperlink target.
                let Some(target) = doc.element_with_id(&refid) else {
                    continue;
                };
                node = target;
                labelid = list_attr(doc, node, "names")
                    .first()
                    .cloned()
                    .unwrap_or_default();
            }
            if kind(doc, node) == Some(NodeKind::Footnote)
                || str_attr(doc, node, "refuri").is_some()
            {
                continue;
            }
            labels
                .anonymous
                .insert(name.name.to_owned(), labelid.clone());
            let Some(title) = label_title(doc, node) else {
                continue;
            };
            labels.named.insert(name.name.to_owned(), (labelid, title));
        }
        labels
    }
}

/// The title a label of `node` shows, if it has one.
fn label_title(doc: &Document, node: NodeId) -> Option<String> {
    let first = |id: NodeId| doc.children(id).next();
    match kind(doc, node)? {
        NodeKind::Section => first(node).map(|title| clean_astext(doc, title)),
        // A label before the title of a document whose title docutils
        // made the document's (Sphinx turns `doctitle_xform` off).
        NodeKind::Document => first(node)
            .filter(|&title| kind(doc, title) == Some(NodeKind::Title))
            .map(|title| clean_astext(doc, title)),
        NodeKind::Rubric => Some(clean_astext(doc, node)),
        NodeKind::Figure | NodeKind::Table | NodeKind::Container => {
            let title = doc
                .children(node)
                .find(|&c| matches!(kind(doc, c), Some(NodeKind::Caption | NodeKind::Title)))?;
            Some(clean_astext(doc, title)).filter(|t| !t.is_empty())
        }
        _ => {
            let mut node = node;
            if matches!(
                kind(doc, node),
                Some(NodeKind::DefinitionList | NodeKind::FieldList)
            ) {
                node = first(node)?;
            }
            if matches!(
                kind(doc, node),
                Some(NodeKind::Field | NodeKind::DefinitionListItem)
            ) {
                node = first(node)?;
            }
            matches!(kind(doc, node), Some(NodeKind::Term | NodeKind::FieldName))
                .then(|| clean_astext(doc, node))
        }
    }
}

fn kind(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(rstx_core::Node::kind)
}

fn str_attr(doc: &Document, id: NodeId, name: &str) -> Option<String> {
    match doc.get(id)?.attr(name)? {
        AttrValue::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn bool_attr(doc: &Document, id: NodeId, name: &str) -> bool {
    matches!(
        doc.get(id).and_then(|n| n.attr(name)),
        Some(AttrValue::Bool(true))
    )
}

fn list_attr(doc: &Document, id: NodeId, name: &str) -> Vec<String> {
    match doc.get(id).and_then(|n| n.attr(name)) {
        Some(AttrValue::List(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// A cross-reference to resolve.
struct Pending {
    node: NodeId,
    /// The element with the text it shows.
    content: Option<NodeId>,
    domain: String,
    kind: String,
    target: String,
    explicit: bool,
    warn: bool,
}

/// What a cross-reference becomes.
enum Resolution {
    /// A reference to `refid` in the document, around a new `inline` with
    /// `text` and `classes`.
    Section {
        refid: String,
        text: String,
        classes: Vec<&'static str>,
    },
    /// A reference to `refid` around the shown text.
    /// `title` is the `reftitle`: the full name of a described object.
    Content {
        refid: String,
        title: Option<String>,
    },
    /// A reference to the equation `refid`, with its number as `text`.
    Equation { refid: String, text: String },
    /// The shown text, without a reference or warning.
    Text,
}

/// Sphinx's `ReferencesResolver`, for what one document has, then the
/// host's resolver.
struct ReferencesResolver;

impl DocumentTransform for ReferencesResolver {
    /// After docutils' transforms (Sphinx's post-transforms run when the
    /// document is written).
    fn priority(&self) -> u32 {
        900
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let labels = Labels::collect(doc);
        let mut pending = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            if kind(doc, id) == Some(NodeKind::PendingXref) {
                pending.push(Pending {
                    node: id,
                    content: doc.children(id).next(),
                    domain: str_attr(doc, id, "refdomain").unwrap_or_default(),
                    kind: str_attr(doc, id, "reftype").unwrap_or_default(),
                    target: str_attr(doc, id, "reftarget").unwrap_or_default(),
                    explicit: bool_attr(doc, id, "refexplicit"),
                    warn: bool_attr(doc, id, "refwarn"),
                });
            }
            let children: Vec<NodeId> = doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        for xref in pending {
            resolve(cx, &labels, &xref);
        }
    }
}

/// Resolves one cross-reference.
fn resolve(cx: &mut TransformContext<'_>, labels: &Labels, xref: &Pending) {
    let doc = cx.document();
    let shown = clean_astext(doc, xref.node);
    let resolution = match (xref.domain.as_str(), xref.kind.as_str()) {
        ("std", "ref") => resolve_ref(labels, xref, &shown),
        ("std", "numref") => resolve_numref(cx, labels, xref),
        ("std", "term") => cx
            .with_data(|terms: &mut crate::glossary::Terms| {
                // `_resolve_term_xref`: the term, else any case of it.
                terms
                    .exact
                    .get(&xref.target)
                    .or_else(|| terms.lower.get(&xref.target.to_lowercase()))
                    .cloned()
            })
            .map(|refid| Resolution::Content { refid, title: None }),
        ("std", "option") => {
            let program = str_attr(cx.document(), xref.node, "std:program");
            cx.with_data(|std: &mut crate::std_domain::StdObjects| {
                resolve_option(std, program.as_deref(), &xref.target)
            })
            .map(|refid| Resolution::Content { refid, title: None })
        }
        ("std", kind @ ("envvar" | "confval")) => {
            let kind = if kind == "envvar" {
                "envvar"
            } else {
                "confval"
            };
            cx.with_data(|std: &mut crate::std_domain::StdObjects| {
                std.objects.get(&(kind, xref.target.clone())).cloned()
            })
            .map(|refid| Resolution::Content { refid, title: None })
        }
        ("rst", kind @ ("dir" | "role")) => {
            // `objtypes_for_role`: the object types the role refers to.
            let objtypes: &[&str] = if kind == "dir" {
                &["directive", "directive:option"]
            } else {
                &["role"]
            };
            cx.with_data(|rst: &mut crate::rst_domain::RstObjects| {
                objtypes.iter().find_map(|&objtype| {
                    let refid = rst.objects.get(&(objtype, xref.target.clone()))?;
                    Some((refid.clone(), objtype))
                })
            })
            .map(|(refid, objtype)| Resolution::Content {
                refid,
                title: Some(format!("{} {objtype}", xref.target)),
            })
        }
        ("math", "numref" | "eq") => cx
            .with_data(|equations: &mut crate::patches::Equations| {
                equations.numbers.get(&xref.target).copied()
            })
            .map(|number| Resolution::Equation {
                refid: crate::patches::equation_id(&xref.target),
                text: format!("({number})"),
            }),
        ("std", "token") => cx
            .with_data(|tokens: &mut crate::productions::Tokens| {
                tokens.ids.get(&xref.target).cloned()
            })
            .map(|refid| Resolution::Content { refid, title: None }),
        ("std", "keyword") => {
            labels
                .named
                .get(&xref.target)
                .map(|(refid, _)| Resolution::Content {
                    refid: refid.clone(),
                    title: None,
                })
        }
        ("", "any") => resolve_ref(labels, &lowercased(xref), &shown),
        ("js", _) => resolve_js(cx, xref),
        // Objects the document describes.
        (domain @ ("py" | "c" | "cpp"), _) => cx
            .with_data(|objects: &mut crate::domains::Objects| objects.find(domain, &xref.target))
            .map(|(name, refid)| Resolution::Content {
                refid,
                title: Some(name),
            }),
        _ => None,
    };
    if let Some(resolution) = resolution {
        apply(cx, xref, resolution, xref.kind == "any");
        return;
    }
    let mut request = XrefRequest::new(&xref.domain, &xref.kind, &xref.target);
    request.title = xref.explicit.then_some(shown.as_str());
    if let Some(found) = cx.resolve_xref(&request) {
        external(cx, xref, &found);
        return;
    }
    if xref.warn {
        let message = missing_message(labels, xref);
        cx.diagnostic(Level::Warning, &message, xref.node);
    }
    apply(cx, xref, Resolution::Text, false);
}

/// `JavaScriptDomain.resolve_xref`: the object of the reference's module
/// and object.
fn resolve_js(cx: &mut TransformContext<'_>, xref: &Pending) -> Option<Resolution> {
    let doc = cx.document();
    let module = str_attr(doc, xref.node, "js:module");
    let object = str_attr(doc, xref.node, "js:object");
    let specific = bool_attr(doc, xref.node, "refspecific");
    cx.with_data(|js: &mut crate::js_domain::JsObjects| {
        js.find(module.as_deref(), object.as_deref(), &xref.target, specific)
    })
    .map(|(name, refid)| Resolution::Content {
        refid,
        title: Some(name),
    })
}

/// `StandardDomain._resolve_option_xref`: the id of the option `target`
/// of `program`, also for a target with a value (`-o=FILE`, `-o[=FILE]`,
/// `-o FILE`) or with the program's name and subcommands before it.
fn resolve_option(
    std: &crate::std_domain::StdObjects,
    program: Option<&str>,
    target: &str,
) -> Option<String> {
    let target = strip(target);
    let find = |program: Option<&str>, name: &str| {
        std.options
            .get(&(program.map(str::to_owned), name.to_owned()))
            .cloned()
    };
    if let Some(id) = find(program, target) {
        return Some(id);
    }
    for needle in ["=", "[=", " "] {
        if let Some((stem, _)) = target.split_once(needle)
            && let Some(id) = find(program, stem)
        {
            return Some(id);
        }
    }
    let mut commands: Vec<&str> = Vec::new();
    let mut rest = target;
    while let Some(start) = rest.find(char::is_whitespace) {
        let (command, after) = rest.split_at(start);
        commands.push(command);
        rest = after.trim_start_matches(char::is_whitespace);
        if let Some(id) = find(Some(&commands.join("-")), rest) {
            return Some(id);
        }
    }
    None
}

/// `xref` with its target lowercased (`:any:` tries `:ref:` so).
fn lowercased(xref: &Pending) -> Pending {
    Pending {
        target: xref.target.to_lowercase(),
        domain: xref.domain.clone(),
        kind: xref.kind.clone(),
        ..*xref
    }
}

/// `StandardDomain._resolve_ref_xref`.
fn resolve_ref(labels: &Labels, xref: &Pending, shown: &str) -> Option<Resolution> {
    let (refid, text) = if xref.explicit {
        (
            labels.anonymous.get(&xref.target)?.clone(),
            shown.to_owned(),
        )
    } else {
        labels.named.get(&xref.target)?.clone()
    };
    Some(Resolution::Section {
        refid,
        text,
        classes: vec!["std", "std-ref"],
    })
}

/// `StandardDomain._resolve_numref_xref` without numbered figures
/// (Sphinx's default `numfig = False`) and sections (which only a table of
/// contents numbers): the shown text, with a warning.
fn resolve_numref(
    cx: &mut TransformContext<'_>,
    labels: &Labels,
    xref: &Pending,
) -> Option<Resolution> {
    let refid = labels
        .named
        .get(&xref.target)
        .map(|(id, _)| id)
        .or_else(|| labels.anonymous.get(&xref.target))?;
    let doc = cx.document();
    let target = doc.element_with_id(refid)?;
    // `get_enumerable_node_type`
    let message = match kind(doc, target)? {
        NodeKind::Section => {
            format!("Failed to create a cross reference. Any number is not assigned: {refid}")
        }
        NodeKind::Figure | NodeKind::Table | NodeKind::Container => {
            "numfig is disabled. :numref: is ignored.".to_owned()
        }
        _ => return None,
    };
    cx.diagnostic(Level::Warning, &message, xref.node);
    Some(Resolution::Text)
}

/// Replaces the cross-reference with what it resolved to.
fn apply(cx: &mut TransformContext<'_>, xref: &Pending, resolution: Resolution, any: bool) {
    let span = cx
        .document()
        .get(xref.node)
        .map(rstx_core::Node::span)
        .unwrap_or_default();
    let new = match resolution {
        Resolution::Text => {
            let Some(content) = xref.content else {
                cx.replace(xref.node, &[]);
                return;
            };
            cx.remove(content);
            content
        }
        Resolution::Equation { refid, text } => {
            let Some(reference) = internal_reference(cx, &refid, span) else {
                return;
            };
            if let Some(text) = cx.new_text(&text, span) {
                cx.append_child(reference, text);
            }
            reference
        }
        Resolution::Content { refid, title } => {
            let Some(reference) = internal_reference(cx, &refid, span) else {
                return;
            };
            if let Some(title) = title {
                cx.set_attr(reference, "reftitle", AttrValue::Str(title));
            }
            if let Some(content) = xref.content {
                cx.remove(content);
                cx.append_child(reference, content);
            }
            reference
        }
        Resolution::Section {
            refid,
            text,
            mut classes,
        } => {
            let Some(reference) = internal_reference(cx, &refid, span) else {
                return;
            };
            if any {
                // `:any:` adds the role it resolved to.
                classes.extend(["std", "std-ref"]);
            }
            if let Some(inline) = cx.new_element(NodeKind::Inline, span) {
                // Sphinx repeats the classes for `:any:`.
                let classes = classes.into_iter().map(str::to_owned).collect();
                cx.set_attr(inline, "classes", AttrValue::List(classes));
                if let Some(text) = cx.new_text(&text, span) {
                    cx.append_child(inline, text);
                }
                cx.append_child(reference, inline);
            }
            reference
        }
    };
    cx.replace(xref.node, &[new]);
}

/// A reference to `refid` in the document.
fn internal_reference(
    cx: &mut TransformContext<'_>,
    refid: &str,
    span: rstx_core::Span,
) -> Option<NodeId> {
    let reference = cx.new_element(NodeKind::Reference, span)?;
    cx.set_attr(reference, "internal", AttrValue::Bool(true));
    cx.set_attr(reference, "refid", AttrValue::Str(refid.to_owned()));
    Some(reference)
}

/// Replaces the cross-reference with a reference to what the host
/// resolved it to: around the shown text, which becomes the host's title
/// unless the reference has its own.
fn external(cx: &mut TransformContext<'_>, xref: &Pending, found: &rstx_core::Xref) {
    let span = cx
        .document()
        .get(xref.node)
        .map(rstx_core::Node::span)
        .unwrap_or_default();
    let Some(reference) = cx.new_element(NodeKind::Reference, span) else {
        return;
    };
    cx.set_attr(reference, "internal", AttrValue::Bool(false));
    cx.set_attr(reference, "refuri", AttrValue::Str(found.uri.clone()));
    if let Some(content) = xref.content {
        cx.remove(content);
        if let (Some(title), false) = (&found.title, xref.explicit) {
            let texts: Vec<NodeId> = cx.document().children(content).collect();
            for text in texts {
                cx.remove(text);
            }
            if let Some(text) = cx.new_text(title, span) {
                cx.append_child(content, text);
            }
        }
        cx.append_child(reference, content);
    }
    cx.replace(xref.node, &[reference]);
}

/// Sphinx's warning about a cross-reference without target.
fn missing_message(labels: &Labels, xref: &Pending) -> String {
    let target = repr(&xref.target);
    match (xref.domain.as_str(), xref.kind.as_str()) {
        ("std", "ref") if labels.anonymous.contains_key(&xref.target) => {
            format!("Failed to create a cross reference. A title or caption not found: {target}")
        }
        ("std", "ref" | "numref") => format!("undefined label: {target}"),
        ("std", "term") => format!("term not in glossary: {target}"),
        ("std", "keyword") => format!("unknown keyword: {target}"),
        ("std", "doc") => format!("unknown document: {target}"),
        ("std", "option") => format!("unknown option: {target}"),
        ("math", "eq") => format!("equation not found: {}", xref.target),
        ("" | "std", kind) => format!("{} reference target not found: {}", repr(kind), xref.target),
        (domain, kind) => format!(
            "{domain}:{kind} reference target not found: {}",
            xref.target
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymous_c_names() {
        assert_eq!(anonymous_names("@a.b"), "[anonymous].b");
        assert_eq!(anonymous_names("x@ y@1z"), "x@ y[anonymous]");
    }
}
