// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The object directives of Sphinx's C++ domain (`domains/cpp`):
//! `cpp:class`, `cpp:function` and the like, with the nesting of members
//! in classes and enumerations and the namespaces of `cpp:namespace`.
//!
//! Unlike Sphinx, rstx does not parse C++ signatures: a signature is kept
//! as text in its `desc_signature`, from which only the object's name is
//! taken. The id is the one Sphinx's newest scheme gives the name
//! (`_CPPv4`, then the length and text of each part of the qualified name);
//! for a function, Sphinx's id also encodes the parameter types, which
//! only an empty parameter list does here. Cross-references find objects
//! by their qualified name, or by the end of it if only one object has
//! that end.

use std::fmt::Write as _;

use rstx_core::__private::strip;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionKind,
};
use rstx_core::{AttrValue, Level, NodeId};

use crate::domains::Objects;
use crate::index::entry_repr;
use crate::objects::{AfterContent, Describe, FLAGS, Flags, Object};

/// The object directives: name, the object type of index entries, and
/// whether members are described in its content.
const DIRECTIVES: &[(&str, &str, bool)] = &[
    ("class", "class", true),
    ("struct", "struct", true),
    ("union", "union", true),
    ("function", "function", false),
    ("member", "member", false),
    ("var", "member", false),
    ("type", "type", false),
    ("concept", "concept", false),
    ("enum", "enum", true),
    ("enum-struct", "enum", true),
    ("enum-class", "enum", true),
    ("enumerator", "enumerator", false),
];

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    for &(objtype, display, scope) in DIRECTIVES {
        let directive = Object(Cpp {
            objtype,
            display,
            scope,
        });
        extensions.add_directive(&format!("cpp:{objtype}"), directive);
    }
    for (name, change) in [
        ("cpp:namespace", Namespace::Set),
        ("cpp:namespace-push", Namespace::Push),
        ("cpp:namespace-pop", Namespace::Pop),
    ] {
        extensions.add_directive(name, change);
    }
}

/// The C++ context: the namespaces and the classes being described.
#[derive(Default)]
struct Context {
    /// The namespaces pushed (`cpp:namespace-stack`), by full name.
    namespaces: Vec<String>,
    /// The current namespace, by full name; empty for the global one.
    namespace: String,
    /// The classes and enumerations whose members are being described,
    /// by full name.
    scopes: Vec<String>,
    /// The signature handled last and the qualified name it declares.
    signature: (String, Option<String>),
}

impl Context {
    /// The scope of the objects described now.
    fn scope(&self) -> &str {
        self.scopes.last().map_or(&self.namespace, String::as_str)
    }
}

/// An object directive of the domain (`CPPObject`).
#[derive(Debug, Clone, Copy)]
struct Cpp {
    objtype: &'static str,
    /// The object type of index entries (`display_object_type`).
    display: &'static str,
    /// Whether members are described in the content.
    scope: bool,
}

impl Describe for Cpp {
    fn names(&self) -> (&'static str, &'static str) {
        ("cpp", self.objtype)
    }

    fn spec(&self, spec: DirectiveSpec) -> DirectiveSpec {
        FLAGS
            .iter()
            .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag))
            .option("tparam-line-spec", OptionKind::Flag)
            .option("single-line-parameter-list", OptionKind::Flag)
    }

    fn handle_signature(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        signature: &str,
    ) -> Option<String> {
        cx.append_text(node, signature);
        let name = cpp_name(signature, self.objtype);
        cx.with_data(|c: &mut Context| {
            let name = name.map(|name| qualify(c.scope(), &name));
            c.signature = (signature.to_owned(), name.clone());
            name
        })
    }

    fn toc(&self, cx: &mut DirectiveContext<'_>, _node: NodeId) -> (Vec<String>, String) {
        let (namespace, fullname) =
            cx.with_data(|c: &mut Context| (c.namespace.clone(), c.signature.1.clone()));
        let Some(fullname) = fullname else {
            return (Vec::new(), String::new());
        };
        let parts: Vec<String> = fullname.split("::").map(str::to_owned).collect();
        // The entry shows the name within the namespace.
        let shown = fullname
            .strip_prefix(&format!("{namespace}::"))
            .filter(|_| !namespace.is_empty())
            .unwrap_or(&fullname);
        let parens = if self.objtype == "function" { "()" } else { "" };
        (parts, format!("{shown}{parens}"))
    }

    fn add_target_and_index(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        name: &str,
        flags: Flags,
        entries: &mut Vec<String>,
    ) {
        let signature = cx.with_data(|c: &mut Context| c.signature.0.clone());
        let mut id = mangle(name);
        if self.objtype == "function" && takes_no_parameters(&signature) {
            id.push('v');
        }
        if cx.document().element_with_id(&id).is_some() {
            // Sphinx names the other document and line.
            let message = format!(
                "Duplicate C++ declaration, also defined in this document.\nDeclaration is \
                 '.. cpp:{}:: {signature}'.",
                self.objtype
            );
            cx.diagnostic(Level::Warning, &message);
            return;
        }
        cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
        cx.note_explicit_target(node);
        cx.with_data(|o: &mut Objects| o.note("cpp", name, &id, false));
        if !flags.no_index_entry {
            let text = format!("{name} (C++ {})", self.display);
            entries.push(entry_repr(&("single".to_owned(), text, id, "", None)));
        }
    }

    fn before_content(
        &self,
        cx: &mut DirectiveContext<'_>,
        names: &[String],
    ) -> Option<AfterContent> {
        let name = names.last().filter(|_| self.scope)?.clone();
        cx.with_data(|c: &mut Context| c.scopes.push(name));
        Some(Box::new(|fx| {
            fx.with_data(|c: &mut Context| c.scopes.pop());
        }))
    }
}

/// `name` in `scope`.
fn qualify(scope: &str, name: &str) -> String {
    if scope.is_empty() || name.starts_with("::") {
        name.trim_start_matches("::").to_owned()
    } else {
        format!("{scope}::{name}")
    }
}

/// Sphinx's newest id of the object with the qualified name `name`.
fn mangle(name: &str) -> String {
    let parts: Vec<&str> = name.split("::").filter(|p| !p.is_empty()).collect();
    let mut encoded = String::new();
    for part in &parts {
        let _ = write!(encoded, "{}{part}", part.len());
    }
    if parts.len() > 1 {
        format!("_CPPv4N{encoded}E")
    } else {
        format!("_CPPv4{encoded}")
    }
}

/// Whether the parameter list of the function `signature` is empty.
fn takes_no_parameters(signature: &str) -> bool {
    signature
        .find('(')
        .and_then(|open| signature.get(open + 1..))
        .is_some_and(|rest| {
            let inner = rest.split(')').next().unwrap_or(rest);
            matches!(strip(inner), "" | "void")
        })
        && !signature.contains("operator")
        && !signature
            .rsplit(')')
            .next()
            .is_some_and(|tail| tail.contains("const"))
}

/// The keywords that may follow a name in a signature.
const TRAILING: &[&str] = &[
    "final",
    "override",
    "const",
    "noexcept",
    "volatile",
    "mutable",
    "constexpr",
];

/// The name of the object of `objtype` that `signature` declares, with
/// the qualification written there: for a function the name before its
/// parameters (also an operator's), for a type alias the name before `=`,
/// else the last name before a value, base classes or the underlying type.
fn cpp_name(signature: &str, objtype: &str) -> Option<String> {
    let mut text = strip(signature);
    // Template parameter lists.
    while let Some(rest) = text.strip_prefix("template") {
        let rest = strip(rest);
        let end = closing_angle(rest)?;
        text = strip(rest.get(end + 1..)?);
    }
    if objtype == "type"
        && let Some(rest) = text.strip_prefix("using ")
    {
        text = rest.split('=').next().unwrap_or(rest);
    }
    if objtype == "function" {
        if let Some(at) = text.find("operator") {
            let after = text.get(at + 8..)?;
            // `operator()` has parentheses before its parameters.
            let len = if strip(after).starts_with("()") {
                after.find("()")? + 2
            } else {
                after.find('(')?
            };
            let name = format!("operator{}", strip(after.get(..len)?));
            let before = text.get(..at)?;
            let prefix = qualifier_before(before);
            return Some(format!("{prefix}{name}"));
        }
        text = text.split('(').next().unwrap_or(text);
    } else {
        text = cut_at_depth0(text, &["=", "[", "{"]);
        // Base classes and an enumeration's type follow a single colon.
        if let Some(at) = single_colon(text) {
            text = text.get(..at).unwrap_or(text);
        }
    }
    let mut words: Vec<&str> = text.split_whitespace().collect();
    while words.last().is_some_and(|w| TRAILING.contains(w)) {
        words.pop();
    }
    let last = words.last()?;
    let name = strip_template_args(last.trim_start_matches(['*', '&']));
    let valid = name.trim_start_matches("::").split("::").all(|part| {
        let part = part.trim_start_matches('~');
        part.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '@')
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '@')
    });
    valid.then_some(name)
}

/// The position of the `>` that closes the `<` at the start of `text`.
fn closing_angle(text: &str) -> Option<usize> {
    if !text.starts_with('<') {
        return None;
    }
    let mut depth = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `text` up to the first of `stops` outside angle brackets and
/// parentheses.
fn cut_at_depth0<'a>(text: &'a str, stops: &[&str]) -> &'a str {
    let mut depth = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            _ if depth == 0
                && stops
                    .iter()
                    .any(|s| text.get(i..).is_some_and(|t| t.starts_with(s))) =>
            {
                return text.get(..i).unwrap_or(text);
            }
            _ => {}
        }
    }
    text
}

/// The position of a colon that is not part of `::`, outside angle
/// brackets.
fn single_colon(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => depth += 1,
            b'>' => depth = depth.saturating_sub(1),
            b':' if depth == 0
                && bytes.get(i + 1) != Some(&b':')
                && (i == 0 || bytes.get(i - 1) != Some(&b':')) =>
            {
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

/// The qualification (`A::B::`) right before an operator's name.
fn qualifier_before(text: &str) -> String {
    let word = text.split_whitespace().last().unwrap_or_default();
    if word.ends_with("::") {
        word.trim_start_matches(['*', '&']).to_owned()
    } else {
        String::new()
    }
}

/// `name` without its template arguments.
fn strip_template_args(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in name.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// `cpp:namespace`, `cpp:namespace-push` and `cpp:namespace-pop`: the
/// namespace of the objects described after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Namespace {
    /// `CPPNamespaceObject`: the namespace (`NULL`, `0` or `nullptr` for
    /// the global scope), forgetting those pushed.
    Set,
    /// `CPPNamespacePushObject`: a namespace within the current one.
    Push,
    /// `CPPNamespacePopObject`: back to the namespace before the last
    /// push.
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
        let name = strip(cx.arguments().first().map_or("", String::as_str));
        let name = name.trim_start_matches("::").to_owned();
        let global = matches!(name.as_str(), "NULL" | "0" | "nullptr");
        let empty = cx.with_data(|c: &mut Context| {
            match self {
                Namespace::Set if global => c.namespaces.clear(),
                Namespace::Set => c.namespaces = vec![name],
                Namespace::Push if global => return false,
                Namespace::Push => {
                    let full = qualify(&c.namespace, &name);
                    c.namespaces.push(full);
                }
                Namespace::Pop => {
                    if c.namespaces.pop().is_none() {
                        return true;
                    }
                }
            }
            c.namespace = c.namespaces.last().cloned().unwrap_or_default();
            false
        });
        if empty {
            let message = "C++ namespace pop on empty stack. Defaulting to global scope.";
            cx.diagnostic(Level::Warning, message);
            cx.with_data(|c: &mut Context| c.namespace.clear());
        }
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpp_names() {
        let name = |s: &str, t: &str| cpp_name(s, t);
        assert_eq!(name("Foo", "class").as_deref(), Some("Foo"));
        assert_eq!(
            name("ns::Foo final : public Bar<int>", "class").as_deref(),
            Some("ns::Foo")
        );
        assert_eq!(
            name("template<typename T, int N> Array", "class").as_deref(),
            Some("Array")
        );
        assert_eq!(
            name("void run(int a) const", "function").as_deref(),
            Some("run")
        );
        assert_eq!(
            name("Foo::~Foo()", "function").as_deref(),
            Some("Foo::~Foo")
        );
        assert_eq!(
            name("bool A::operator==(const A &other) const", "function").as_deref(),
            Some("A::operator==")
        );
        assert_eq!(
            name("void operator()(int)", "function").as_deref(),
            Some("operator()")
        );
        assert_eq!(
            name("static constexpr int max = 3", "member").as_deref(),
            Some("max")
        );
        assert_eq!(name("int values[4]", "var").as_deref(), Some("values"));
        assert_eq!(name("const char *name", "member").as_deref(), Some("name"));
        assert_eq!(
            name("using List = std::vector<int>", "type").as_deref(),
            Some("List")
        );
        assert_eq!(
            name("std::vector<int> List", "type").as_deref(),
            Some("List")
        );
        assert_eq!(
            name("Color : unsigned char", "enum-class").as_deref(),
            Some("Color")
        );
        assert_eq!(name("Red = 1", "enumerator").as_deref(), Some("Red"));
        assert_eq!(
            name("template<typename T> Hashable", "concept").as_deref(),
            Some("Hashable")
        );
        assert_eq!(name("()", "function"), None);
    }

    #[test]
    fn mangles_names_as_sphinx() {
        assert_eq!(mangle("Foo"), "_CPPv43Foo");
        assert_eq!(mangle("ns::Foo"), "_CPPv4N2ns3FooE");
        assert_eq!(mangle("ns::Color::Red"), "_CPPv4N2ns5Color3RedE");
        assert!(takes_no_parameters("int f()"));
        assert!(takes_no_parameters("int f(void)"));
        assert!(!takes_no_parameters("int f(int)"));
        assert!(!takes_no_parameters("int f() const"));
    }
}
