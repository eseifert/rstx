// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's reStructuredText domain (`domains/rst.py`): `rst:directive`,
//! `rst:directive:option` and `rst:role`, which `:rst:dir:` and
//! `:rst:role:` refer to.

use std::collections::HashMap;

use rstx_core::__private::strip;
use rstx_core::extension::{DirectiveContext, DirectiveSpec, Extensions, OptionKind, OptionValue};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

use crate::ids::make_id;
use crate::index::entry_repr;
use crate::objects::{AfterContent, Describe, Flags, Object, append_name};

/// Registers the directives.
pub(crate) fn register(extensions: &mut Extensions) {
    for (objtype, kind) in [
        ("directive", Kind::Directive),
        ("directive:option", Kind::Option),
        ("role", Kind::Role),
    ] {
        extensions.add_directive(&format!("rst:{objtype}"), Object(Rst { objtype, kind }));
    }
}

/// The objects the document describes and the directives being described.
#[derive(Default)]
pub(crate) struct RstObjects {
    /// The ids of the objects, by type and name (`objects`).
    pub(crate) objects: HashMap<(&'static str, String), String>,
    /// The directives whose content is being parsed
    /// (`ref_context['rst:directives']`).
    directives: Vec<String>,
}

/// What a directive of the domain describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `ReSTDirective`.
    Directive,
    /// `ReSTDirectiveOption`.
    Option,
    /// `ReSTRole`.
    Role,
}

/// A directive of the domain (`ReSTMarkup`).
#[derive(Debug, Clone, Copy)]
struct Rst {
    objtype: &'static str,
    kind: Kind,
}

impl Describe for Rst {
    fn names(&self) -> (&'static str, &'static str) {
        ("rst", self.objtype)
    }

    fn spec(&self, spec: DirectiveSpec) -> DirectiveSpec {
        let spec = crate::objects::FLAGS
            .iter()
            .fold(spec, |spec, flag| spec.option(flag, OptionKind::Flag));
        if self.kind == Kind::Option {
            spec.option("type", OptionKind::Unchanged)
        } else {
            spec
        }
    }

    fn handle_signature(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        signature: &str,
    ) -> Option<String> {
        let (name, display) = match self.kind {
            Kind::Directive => {
                let (name, args) = parse_directive(signature);
                append_name(cx, node, NodeKind::DescName, &format!(".. {name}::"));
                if !args.is_empty() {
                    append_name(cx, node, NodeKind::DescAddname, &args);
                }
                (name, None)
            }
            Kind::Option => {
                let (name, argument) = split_option(strip(signature));
                append_name(cx, node, NodeKind::DescName, &format!(":{name}:"));
                if let Some(argument) = argument.filter(|a| !a.is_empty()) {
                    append_name(cx, node, NodeKind::DescAnnotation, &format!(" {argument}"));
                }
                if let Some(OptionValue::Str(kind)) = cx.option("type")
                    && !kind.is_empty()
                {
                    let text = format!(" ({kind})");
                    append_name(cx, node, NodeKind::DescAnnotation, &text);
                }
                (name.to_owned(), None)
            }
            Kind::Role => (signature.to_owned(), Some(format!(":{signature}:"))),
        };
        if let Some(display) = display {
            append_name(cx, node, NodeKind::DescName, &display);
        }
        cx.set_attr(node, "fullname", AttrValue::Str(strip(&name).to_owned()));
        Some(name)
    }

    fn toc(&self, cx: &mut DirectiveContext<'_>, node: NodeId) -> (Vec<String>, String) {
        let Some(AttrValue::Str(fullname)) =
            cx.document().get(node).and_then(|n| n.attr("fullname"))
        else {
            return (Vec::new(), String::new());
        };
        let fullname = fullname.clone();
        let mut parts: Vec<String> = cx.with_data(|rst: &mut RstObjects| {
            rst.directives
                .iter()
                .flat_map(|d| d.split(':').map(str::to_owned))
                .collect()
        });
        parts.extend(fullname.split(':').map(str::to_owned));
        let name = match self.kind {
            Kind::Option => format!(":{}:", parts.last().map_or("", String::as_str)),
            // `toc_object_entries_show_parents` is `domain` by default.
            Kind::Role => format!(":{}:", parts.join(":")),
            Kind::Directive => format!(".. {}::", parts.join(":")),
        };
        (parts, name)
    }

    fn add_target_and_index(
        &self,
        cx: &mut DirectiveContext<'_>,
        node: NodeId,
        name: &str,
        flags: Flags,
        entries: &mut Vec<String>,
    ) {
        if self.kind == Kind::Option {
            option_target(cx, node, name, entries);
            return;
        }
        let id = make_id(cx, self.objtype, name);
        cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
        cx.note_explicit_target(node);
        note_object(cx, self.objtype, name, &id);
        if !flags.no_index_entry {
            let text = match self.kind {
                Kind::Directive => format!("{name} (directive)"),
                _ => format!("{name} (role)"),
            };
            entries.push(entry_repr(&("single".to_owned(), text, id, "", None)));
        }
    }

    /// `ReSTDirective.before_content` and `after_content`: the options
    /// described in the content belong to the directive.
    fn before_content(
        &self,
        cx: &mut DirectiveContext<'_>,
        names: &[String],
    ) -> Option<AfterContent> {
        if self.kind != Kind::Directive {
            return None;
        }
        if let Some(name) = names.first() {
            let name = name.clone();
            cx.with_data(|rst: &mut RstObjects| rst.directives.push(name));
        }
        Some(Box::new(|fx| {
            fx.with_data(|rst: &mut RstObjects| rst.directives.pop());
        }))
    }
}

/// `parse_directive`: the name and the arguments (after a space) of a
/// signature such as `.. name:: args`, or the signature as the name.
fn parse_directive(signature: &str) -> (String, String) {
    let signature = strip(signature);
    // `dir_sig_re`: `\.\. (.+?)::(.*)$`.
    let parsed = signature.strip_prefix(".. ").and_then(|rest| {
        rest.char_indices()
            .skip(1)
            .find(|&(i, _)| rest.get(i..).is_some_and(|r| r.starts_with("::")))
            .map(|(i, _)| rest.split_at(i))
    });
    let Some((name, args)) = parsed else {
        return (signature.to_owned(), String::new());
    };
    let args = strip(args.get(2..).unwrap_or_default());
    let args = if args.is_empty() {
        String::new()
    } else {
        format!(" {args}")
    };
    (strip(name).to_owned(), args)
}

/// `re.split(r'\s*:\s+', signature, maxsplit=1)`: the name of an option
/// and its argument, if any.
fn split_option(signature: &str) -> (&str, Option<&str>) {
    let colon = signature.char_indices().find(|&(i, c)| {
        c == ':'
            && signature
                .get(i + 1..)
                .and_then(|rest| rest.chars().next())
                .is_some_and(char::is_whitespace)
    });
    let Some((colon, _)) = colon else {
        return (signature, None);
    };
    let name = signature
        .get(..colon)
        .unwrap_or_default()
        .trim_end_matches(char::is_whitespace);
    let argument = signature
        .get(colon + 1..)
        .unwrap_or_default()
        .trim_start_matches(char::is_whitespace);
    (name, Some(argument))
}

/// `ReSTDirectiveOption.add_target_and_index`: the option's id, made from
/// the directive it belongs to, and its index entry.
fn option_target(
    cx: &mut DirectiveContext<'_>,
    node: NodeId,
    name: &str,
    entries: &mut Vec<String>,
) {
    let directive = cx.with_data(|rst: &mut RstObjects| rst.directives.last().cloned());
    let (prefix, objname) = match &directive {
        Some(directive) => (
            format!("directive:option-{directive}"),
            format!("{directive}:{name}"),
        ),
        None => ("directive:option".to_owned(), name.to_owned()),
    };
    let id = make_id(cx, &prefix, name);
    cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
    cx.note_explicit_target(node);
    note_object(cx, "directive:option", &objname, &id);
    let key = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect::<String>());
    let (kind, text) = match &directive {
        Some(directive) => (
            "pair",
            format!("{directive} (directive); :{name}: (directive option)"),
        ),
        None => ("single", format!(":{name}: (directive option)")),
    };
    entries.push(entry_repr(&(kind.to_owned(), text, id, "", key)));
}

/// `ReSTDomain.note_object`, with Sphinx's warning about a duplicate,
/// which keeps the first object's id (`note_object` stores the id it
/// reported).
fn note_object(cx: &mut DirectiveContext<'_>, objtype: &'static str, name: &str, id: &str) {
    let duplicate = cx.with_data(|rst: &mut RstObjects| {
        let key = (objtype, name.to_owned());
        let duplicate = rst.objects.contains_key(&key);
        rst.objects.entry(key).or_insert_with(|| id.to_owned());
        duplicate
    });
    if duplicate {
        // Sphinx names the other document; here it is this one.
        let message =
            format!("duplicate description of {objtype} {name}, other instance in this document");
        cx.diagnostic(Level::Warning, &message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directive_signatures() {
        assert_eq!(parse_directive("foo"), ("foo".into(), String::new()));
        assert_eq!(
            parse_directive(".. foo:: bar  baz "),
            ("foo".into(), " bar  baz".into())
        );
        assert_eq!(parse_directive(".. foo::"), ("foo".into(), String::new()));
        assert_eq!(parse_directive(".. a:b:: x"), ("a:b".into(), " x".into()));
        assert_eq!(parse_directive(".. ::x"), (".. ::x".into(), String::new()));
    }

    #[test]
    fn option_signatures() {
        assert_eq!(split_option("name"), ("name", None));
        assert_eq!(split_option("name: arg: more"), ("name", Some("arg: more")));
        assert_eq!(split_option("a:b : c"), ("a:b", Some("c")));
    }
}
