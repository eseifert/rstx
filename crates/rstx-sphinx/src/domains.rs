// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The object directives of Sphinx's Python and C domains (`domains/python`
//! and `domains/c`): `py:function`, `py:class`, `c:function` and the like,
//! also without `py:` (the default domain).
//!
//! Unlike Sphinx, rstx does not parse signatures: a signature is kept as
//! text in a `desc_signature`, from which only the object's name is taken,
//! for its id and for cross-references to it. For the same reason, the C
//! expressions of `:c:expr:` and `:c:texpr:` are kept as text, as Sphinx
//! keeps those it cannot parse.

use std::collections::HashMap;

use rstx_core::__private::{is_py_word, sphinx_make_id, strip};
use rstx_core::Level;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionValue, Role,
    RoleContext, RoleError,
};
use rstx_core::{AttrValue, NodeId, NodeKind};

/// The object types of the Python domain, and whether their content may
/// describe members (Sphinx's `allow_nesting`).
const PY: &[(&str, bool)] = &[
    ("function", false),
    ("data", false),
    ("class", true),
    ("exception", true),
    ("method", false),
    ("classmethod", false),
    ("staticmethod", false),
    ("attribute", false),
    ("property", false),
    ("type", false),
    ("decorator", false),
    ("decoratormethod", false),
];

/// The object types of the C domain.
const C: &[&str] = &[
    "function",
    "member",
    "var",
    "macro",
    "struct",
    "union",
    "enum",
    "enumerator",
    "type",
];

/// Registers the directives, those of the Python domain also without
/// `py:`.
pub(crate) fn register(extensions: &mut Extensions) {
    for &(objtype, nesting) in PY {
        let directive = Object {
            domain: "py",
            objtype,
            nesting,
        };
        extensions.add_directive(&format!("py:{objtype}"), directive);
        extensions.add_directive(objtype, directive);
    }
    for name in ["py:module", "module"] {
        extensions.add_directive(name, Module { current: false });
    }
    for name in ["py:currentmodule", "currentmodule"] {
        extensions.add_directive(name, Module { current: true });
    }
    for &objtype in C {
        let directive = Object {
            domain: "c",
            objtype,
            nesting: false,
        };
        extensions.add_directive(&format!("c:{objtype}"), directive);
    }
    for (name, change) in [
        ("c:namespace", Namespace::Set),
        ("c:namespace-push", Namespace::Push),
        ("c:namespace-pop", Namespace::Pop),
    ] {
        extensions.add_directive(name, change);
    }
    extensions.add_role("c:expr", CExpr("c-expr"));
    extensions.add_role("c:texpr", CExpr("c-texpr"));
}

/// The objects the document describes and the Python context.
#[derive(Default)]
pub(crate) struct Objects {
    /// The ids of the objects, by domain and full name.
    pub(crate) ids: HashMap<(&'static str, String), String>,
    /// The current module (`py:module`, `py:currentmodule`).
    module: Option<String>,
    /// The classes whose members are being described.
    classes: Vec<String>,
    /// The C namespaces pushed (`c_namespace_stack`), by full name.
    c_namespaces: Vec<String>,
    /// The C namespace of the objects described (`c_parent_symbol`), by
    /// full name; `None` for the global scope.
    c_namespace: Option<String>,
}

impl Objects {
    /// The id of the object `target` of `domain`: its full name, else a
    /// name that ends with `.target`, if only one does.
    pub(crate) fn find(&self, domain: &str, target: &str) -> Option<(String, String)> {
        if let Some(id) = self.ids.get(&(domain_name(domain)?, target.to_owned())) {
            return Some((target.to_owned(), id.clone()));
        }
        let suffix = format!(".{target}");
        let mut found = self
            .ids
            .iter()
            .filter(|((d, name), _)| *d == domain && name.ends_with(&suffix));
        let first = found.next()?;
        found
            .next()
            .is_none()
            .then(|| (first.0.1.clone(), first.1.clone()))
    }
}

/// The static name of a domain whose objects are noted.
fn domain_name(domain: &str) -> Option<&'static str> {
    match domain {
        "py" => Some("py"),
        "c" => Some("c"),
        _ => None,
    }
}

/// An object directive (Sphinx's `ObjectDescription`): a `desc` with a
/// `desc_signature` for each line of the argument and the content in a
/// `desc_content`.
#[derive(Debug, Clone, Copy)]
struct Object {
    domain: &'static str,
    objtype: &'static str,
    nesting: bool,
}

impl Directive for Object {
    fn spec(&self) -> DirectiveSpec {
        // The options differ by domain and type; all are accepted.
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
            .any_options(true)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let noindex = ["no-index", "noindex"]
            .iter()
            .any(|o| cx.option(o).is_some());
        let module = match cx.option("module") {
            Some(OptionValue::Str(module)) => Some(module.clone()),
            _ => cx.with_data(|o: &mut Objects| o.module.clone()),
        };
        let classes = cx.with_data(|o: &mut Objects| o.classes.clone());
        let Some(desc) = cx.new_element(NodeKind::Desc) else {
            return Ok(Vec::new());
        };
        cx.set_attr(desc, "domain", AttrValue::Str(self.domain.to_owned()));
        cx.set_attr(desc, "objtype", AttrValue::Str(self.objtype.to_owned()));
        cx.set_attr(desc, "desctype", AttrValue::Str(self.objtype.to_owned()));
        cx.set_attr(desc, "noindex", AttrValue::Bool(noindex));
        cx.add_class(desc, self.domain);
        cx.add_class(desc, self.objtype);
        let argument = cx.arguments().first().cloned().unwrap_or_default();
        let mut first_name = None;
        for signature in argument.split('\n') {
            let signature = strip(signature);
            let Some(node) = cx.append_element(desc, NodeKind::DescSignature) else {
                break;
            };
            for class in ["sig", "sig-object", self.domain] {
                cx.add_class(node, class);
            }
            cx.append_text(node, signature);
            let name = match self.domain {
                "py" => python_name(signature, classes.last().map(String::as_str)),
                _ => c_name(signature),
            };
            let Some(name) = name else {
                continue;
            };
            let fullname = match (&module, self.domain) {
                (Some(module), "py") => format!("{module}.{name}"),
                (_, "c") => cx
                    .with_data(|o: &mut Objects| o.c_namespace.clone())
                    .map_or_else(|| name.clone(), |ns| format!("{ns}.{name}")),
                _ => name.clone(),
            };
            if let Some(module) = module.as_ref().filter(|_| self.domain == "py") {
                cx.set_attr(node, "module", AttrValue::Str(module.clone()));
            }
            cx.set_attr(node, "fullname", AttrValue::Str(name.clone()));
            first_name.get_or_insert(name);
            if noindex {
                continue;
            }
            let id = match self.domain {
                "py" => sphinx_make_id(&fullname),
                _ => format!("c.{}", sphinx_make_id(&fullname)),
            };
            if id.is_empty() || cx.document().element_with_id(&id).is_some() {
                continue;
            }
            cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
            cx.note_explicit_target(node);
            if let Some(domain) = domain_name(self.domain) {
                cx.with_data(|o: &mut Objects| o.ids.insert((domain, fullname), id));
            }
        }
        let Some(content) = cx.append_element(desc, NodeKind::DescContent) else {
            return Ok(vec![desc]);
        };
        cx.parse_content(content);
        // The members of a class are described in its content.
        if self.nesting
            && let Some(name) = first_name
        {
            cx.with_data(|o: &mut Objects| o.classes.push(name));
            cx.then(|fx| {
                fx.with_data(|o: &mut Objects| o.classes.pop());
            });
        }
        Ok(vec![desc])
    }
}

/// The name of a Python object, as Sphinx's `py_sig_re` takes it from a
/// signature (`prefix.name[type params](args) -> annotation`), within the
/// class `class` if there is one.
fn python_name(signature: &str, class: Option<&str>) -> Option<String> {
    let end = signature.find(['(', '[']).unwrap_or(signature.len());
    let head = strip(signature.get(..end)?);
    // `([\w.]*\.)?(\w+)`
    if head.is_empty() || !head.chars().all(|c| c == '.' || is_py_word(c)) {
        return None;
    }
    let (prefix, name) = match head.rsplit_once('.') {
        Some((prefix, name)) => (Some(prefix), name),
        None => (None, head),
    };
    if name.is_empty() {
        return None;
    }
    // `PyObject.handle_signature`
    Some(match (class, prefix) {
        (Some(class), Some(prefix))
            if prefix == class || prefix.starts_with(&format!("{class}.")) =>
        {
            format!("{prefix}.{name}")
        }
        (Some(class), Some(prefix)) => format!("{class}.{prefix}.{name}"),
        (Some(class), None) => format!("{class}.{name}"),
        (None, Some(prefix)) => format!("{prefix}.{name}"),
        (None, None) => name.to_owned(),
    })
}

/// The name of a C object: the last identifier before the parameters of a
/// function or macro, else the last identifier.
fn c_name(signature: &str) -> Option<String> {
    let head = signature.split('(').next().unwrap_or(signature);
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    let name = head
        .rsplit(|c: char| !is_name(c))
        .find(|part| !part.is_empty())?;
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        .then(|| name.to_owned())
}

/// `py:module` and `py:currentmodule`: set the module of the objects
/// described after them; `py:module` also makes a target `module-NAME`.
#[derive(Debug, Clone, Copy)]
struct Module {
    current: bool,
}

impl Directive for Module {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().arguments(1, 0).any_options(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let name = strip(cx.arguments().first().map_or("", String::as_str)).to_owned();
        let module = (name != "None").then(|| name.clone());
        cx.with_data(|o: &mut Objects| o.module = module);
        let noindex = ["no-index", "noindex"]
            .iter()
            .any(|o| cx.option(o).is_some());
        if self.current || noindex {
            return Ok(Vec::new());
        }
        let Some(target) = cx.new_element(NodeKind::Target) else {
            return Ok(Vec::new());
        };
        let id = format!("module-{name}");
        cx.set_attr(target, "ids", AttrValue::List(vec![id.clone()]));
        cx.set_attr(target, "ismod", AttrValue::Bool(true));
        cx.note_explicit_target(target);
        cx.with_data(|o: &mut Objects| o.ids.insert(("py", name), id));
        Ok(vec![target])
    }
}

/// `c:namespace`, `c:namespace-push` and `c:namespace-pop`: the
/// namespace of the C objects described after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Namespace {
    /// `CNamespaceObject`: the namespace (`NULL`, `0` or `nullptr` for the
    /// global scope), forgetting those pushed.
    Set,
    /// `CNamespacePushObject`: a namespace within the current one.
    Push,
    /// `CNamespacePopObject`: back to the namespace before the last push.
    Pop,
}

impl Directive for Namespace {
    fn spec(&self) -> DirectiveSpec {
        let arguments = usize::from(*self != Namespace::Pop);
        DirectiveSpec::new()
            .arguments(arguments, 0)
            .final_argument_whitespace(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let name = strip(cx.arguments().first().map_or("", String::as_str)).to_owned();
        let global = matches!(name.as_str(), "NULL" | "0" | "nullptr");
        let empty = cx.with_data(|o: &mut Objects| {
            match self {
                Namespace::Set if global => o.c_namespaces.clear(),
                Namespace::Set => o.c_namespaces = vec![name],
                Namespace::Push if global => return false,
                Namespace::Push => {
                    let full = o
                        .c_namespace
                        .as_ref()
                        .map_or_else(|| name.clone(), |parent| format!("{parent}.{name}"));
                    o.c_namespaces.push(full);
                }
                Namespace::Pop => {
                    if o.c_namespaces.pop().is_none() {
                        return true;
                    }
                }
            }
            o.c_namespace = o.c_namespaces.last().cloned();
            false
        });
        if empty {
            let message = "C namespace pop on empty stack. Defaulting to global scope.";
            cx.diagnostic(Level::Warning, message);
            cx.with_data(|o: &mut Objects| o.c_namespace = None);
        }
        Ok(Vec::new())
    }
}

/// `CExprRole`: a C expression (`c-expr`) or type (`c-texpr`) in a
/// `desc_inline`, as text.
struct CExpr(&'static str);

impl Role for CExpr {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let Some(node) = cx.new_element(NodeKind::DescInline) else {
            return Ok(Vec::new());
        };
        for class in [self.0, "sig", "sig-inline", "c"] {
            cx.add_class(node, class);
        }
        cx.set_attr(node, "domain", AttrValue::Str("c".to_owned()));
        let text = cx.text().to_owned();
        cx.append_text(node, &text);
        Ok(vec![node])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_names() {
        assert_eq!(
            python_name("func(a, b=1) -> int", None).as_deref(),
            Some("func")
        );
        assert_eq!(
            python_name("pkg.Cls[T](x)", None).as_deref(),
            Some("pkg.Cls")
        );
        assert_eq!(
            python_name("run()", Some("Thing")).as_deref(),
            Some("Thing.run")
        );
        assert_eq!(
            python_name("Thing.run()", Some("Thing")).as_deref(),
            Some("Thing.run")
        );
        assert_eq!(python_name("x: int", None), None);
        assert_eq!(python_name("CONSTANT", None).as_deref(), Some("CONSTANT"));
    }

    #[test]
    fn c_names() {
        assert_eq!(c_name("int c_func(int a)").as_deref(), Some("c_func"));
        assert_eq!(c_name("FOO(x)").as_deref(), Some("FOO"));
        assert_eq!(c_name("struct s *ptr").as_deref(), Some("ptr"));
        assert_eq!(c_name("int s.m").as_deref(), Some("s.m"));
        assert_eq!(c_name("()"), None);
    }
}
