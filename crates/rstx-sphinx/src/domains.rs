// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The object directives of Sphinx's C domain (`domains/c`): `c:function`
//! and the like, and the objects that the domains' directives describe
//! (the Python domain is in `py_domain`).
//!
//! Unlike Sphinx, rstx does not parse C signatures: a signature is kept as
//! text in a `desc_signature`, from which only the object's name is taken,
//! for its id and for cross-references to it. For the same reason, the C
//! expressions of `:c:expr:` and `:c:texpr:` are kept as text, as Sphinx
//! keeps those it cannot parse.

use std::collections::{HashMap, HashSet};

use rstx_core::__private::{sphinx_make_id, strip};
use rstx_core::Level;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, Role, RoleContext,
    RoleError,
};
use rstx_core::{AttrValue, NodeId, NodeKind};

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

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    for &objtype in C {
        let directive = Object {
            domain: "c",
            objtype,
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
    for domain in ["c", "cpp"] {
        for kind in ["expr", "texpr"] {
            let class: &'static str = match (domain, kind) {
                ("c", "expr") => "c-expr",
                ("c", _) => "c-texpr",
                (_, "expr") => "cpp-expr",
                _ => "cpp-texpr",
            };
            extensions.add_role(&format!("{domain}:{kind}"), CExpr(domain, class));
        }
    }
}

/// The objects the document describes, and the C context.
#[derive(Default)]
pub(crate) struct Objects {
    /// The ids of the objects, by domain and full name.
    pub(crate) ids: HashMap<(&'static str, String), String>,
    /// The names that are aliases (Python's `canonical` option).
    aliased: HashSet<(&'static str, String)>,
    /// The C namespaces pushed (`c_namespace_stack`), by full name.
    c_namespaces: Vec<String>,
    /// The C namespace of the objects described (`c_parent_symbol`), by
    /// full name; `None` for the global scope.
    c_namespace: Option<String>,
}

impl Objects {
    /// Notes the object `name` of `domain` with `id` (`note_object`):
    /// whether it was described before. An alias does not replace an
    /// object, and an object replaces an alias.
    pub(crate) fn note(&mut self, domain: &str, name: &str, id: &str, aliased: bool) -> bool {
        let Some(domain) = domain_name(domain) else {
            return false;
        };
        let key = (domain, name.to_owned());
        if self.ids.contains_key(&key) {
            let other_aliased = self.aliased.contains(&key);
            match (other_aliased, aliased) {
                (true, false) => {}
                (false, true) => return false,
                _ => {
                    self.ids.insert(key, id.to_owned());
                    return true;
                }
            }
        }
        if aliased {
            self.aliased.insert(key.clone());
        } else {
            self.aliased.remove(&key);
        }
        self.ids.insert(key, id.to_owned());
        false
    }

    /// The id of the object `target` of `domain`: its full name, else a
    /// name that ends with `.target` (C++: `::target`), if only one does.
    pub(crate) fn find(&self, domain: &str, target: &str) -> Option<(String, String)> {
        let target = if domain == "cpp" {
            target.trim_start_matches("::")
        } else {
            target
        };
        if let Some(id) = self.ids.get(&(domain_name(domain)?, target.to_owned())) {
            return Some((target.to_owned(), id.clone()));
        }
        let separator = if domain == "cpp" { "::" } else { "." };
        let suffix = format!("{separator}{target}");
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
        "cpp" => Some("cpp"),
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
        for signature in argument.split('\n') {
            let signature = strip(signature);
            let Some(node) = cx.append_element(desc, NodeKind::DescSignature) else {
                break;
            };
            for class in ["sig", "sig-object", self.domain] {
                cx.add_class(node, class);
            }
            cx.append_text(node, signature);
            let Some(name) = c_name(signature) else {
                continue;
            };
            let fullname = cx
                .with_data(|o: &mut Objects| o.c_namespace.clone())
                .map_or_else(|| name.clone(), |ns| format!("{ns}.{name}"));
            cx.set_attr(node, "fullname", AttrValue::Str(name));
            if noindex {
                continue;
            }
            let id = format!("c.{}", sphinx_make_id(&fullname));
            if id.is_empty() || cx.document().element_with_id(&id).is_some() {
                continue;
            }
            cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
            cx.note_explicit_target(node);
            cx.with_data(|o: &mut Objects| o.note(self.domain, &fullname, &id, false));
        }
        let Some(content) = cx.append_element(desc, NodeKind::DescContent) else {
            return Ok(vec![desc]);
        };
        cx.parse_content(content);
        Ok(vec![desc])
    }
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

/// `CExprRole` (and the C++ domain's): an expression (`c-expr`,
/// `cpp-expr`) or type (`c-texpr`, `cpp-texpr`) of the domain in a
/// `desc_inline`, as text.
struct CExpr(&'static str, &'static str);

impl Role for CExpr {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let Some(node) = cx.new_element(NodeKind::DescInline) else {
            return Ok(Vec::new());
        };
        for class in [self.1, "sig", "sig-inline", self.0] {
            cx.add_class(node, class);
        }
        cx.set_attr(node, "domain", AttrValue::Str(self.0.to_owned()));
        let text = cx.text().to_owned();
        cx.append_text(node, &text);
        Ok(vec![node])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_names() {
        assert_eq!(c_name("int c_func(int a)").as_deref(), Some("c_func"));
        assert_eq!(c_name("FOO(x)").as_deref(), Some("FOO"));
        assert_eq!(c_name("struct s *ptr").as_deref(), Some("ptr"));
        assert_eq!(c_name("int s.m").as_deref(), Some("s.m"));
        assert_eq!(c_name("()"), None);
    }
}
