// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Miscellaneous directives (docutils' `directives/misc.py`).

use super::{Call, Conv, DirectiveError, OptValue, Run, Spec};
use crate::block::explicit::After;
use crate::block::{Machine, Parser};
use crate::diagnostics::Level;
use crate::inline::{CustomRole, Role, RoleOptions};
use crate::tree::{AttrValue, NodeId, NodeKind};

pub(super) const REPLACE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

impl<'s> Parser<'s, '_> {
    /// The `replace` directive: the content, one paragraph, becomes the
    /// substitution's text.
    pub(super) fn replace(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        if call.substitution.is_none() {
            return Err(DirectiveError::error(format!(
                "Invalid context: the \"{}\" directive can only be used within a substitution \
                 definition.",
                call.name
            )));
        }
        call.assert_has_content()?;
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        Ok(Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Replace {
                element,
                name: call.name.clone(),
                lineno: call.lineno,
            },
        })
    }

    /// The rest of `Replace.run` after the nested parse into `element`:
    /// the paragraph's children, after the system messages.
    pub(in crate::block) fn finish_replace(
        &mut self,
        m: &Machine<'s>,
        element: NodeId,
        name: &str,
        lineno: isize,
    ) -> Vec<NodeId> {
        let mut paragraph = None;
        let mut messages = Vec::new();
        for elem in self.doc.take_children(element) {
            match self.doc.get(elem).map(crate::tree::Node::kind) {
                Some(NodeKind::Paragraph) if paragraph.is_none() => paragraph = Some(elem),
                Some(NodeKind::SystemMessage) => {
                    self.doc
                        .set_attr(elem, "backrefs", AttrValue::List(Vec::new()));
                    messages.push(elem);
                }
                _ => {
                    let msg = format!(
                        "Error in \"{name}\" directive: may contain a single paragraph only."
                    );
                    return self
                        .report(m, Level::Error, &msg, Some(lineno))
                        .into_iter()
                        .collect();
                }
            }
        }
        if let Some(paragraph) = paragraph {
            messages.extend(self.doc.take_children(paragraph));
        }
        messages
    }
}

pub(super) const ROLE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

pub(super) const DEFAULT_ROLE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: false,
    options: &[],
    content: false,
};

/// The options of roles (docutils sets `class` on every role function):
/// most roles, and `raw` and `code` with their own option.
const ROLE_GENERIC: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[super::CLASS],
    content: false,
};
const ROLE_RAW: Spec = Spec {
    options: &[("format", super::Conv::Unchanged), super::CLASS],
    ..ROLE_GENERIC
};
const ROLE_CODE: Spec = Spec {
    options: &[("language", super::Conv::Unchanged), super::CLASS],
    ..ROLE_GENERIC
};

/// The `role` directive's argument pattern,
/// `(simplename)\s*(\(\s*(simplename)\s*\)\s*)?$`: the new role's name and
/// the base role's name.
fn role_arguments(args: &str) -> Option<(&str, Option<&str>)> {
    use crate::lines::py_isspace;
    let name = args.get(..crate::names::simplename(args))?;
    if name.is_empty() {
        return None;
    }
    let rest = args.get(name.len()..)?.trim_start_matches(py_isspace);
    if rest.is_empty() {
        return Some((name, None));
    }
    let inner = rest.strip_prefix('(')?.trim_start_matches(py_isspace);
    let base = inner.get(..crate::names::simplename(inner))?;
    if base.is_empty() {
        return None;
    }
    let after = inner.get(base.len()..)?.trim_start_matches(py_isspace);
    let after = after.strip_prefix(')')?;
    after
        .trim_start_matches(py_isspace)
        .is_empty()
        .then_some((name, Some(base)))
}

impl<'s> Parser<'s, '_> {
    /// Looks up role `name` like docutils' `roles.role()` for a directive:
    /// the role, and the info message about the lookup, if any.
    fn lookup_role(
        &mut self,
        m: &Machine<'s>,
        name: &str,
        lineno: isize,
        messages: &mut Vec<NodeId>,
    ) -> Option<Role> {
        let (role, info) = self.inline.roles.lookup(name);
        if let Some(info) = info {
            messages.extend(self.report(m, Level::Info, &info, Some(lineno)));
        }
        role
    }

    /// An error about the directive `call`, with its source.
    fn directive_error(&mut self, m: &Machine<'s>, call: &Call, msg: &str) -> Option<NodeId> {
        let id = self.report(m, Level::Error, msg, Some(call.lineno))?;
        if let Some(literal) =
            self.text_element(NodeKind::LiteralBlock, &call.block_text, call.span)
        {
            self.doc.append_child(id, literal);
        }
        Some(id)
    }

    /// The `role` directive: defines a custom interpreted text role.
    pub(super) fn role_directive(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        let first = self.lines(call.content).first().map(|l| l.text.to_string());
        let Some(args) = first.filter(|_| call.content_offset <= call.lineno) else {
            return Err(DirectiveError::error(format!(
                "\"{}\" directive requires arguments on the first line.",
                call.name
            )));
        };
        let Some((new_name, base_name)) = role_arguments(&args) else {
            return Err(DirectiveError::error(format!(
                "\"{}\" directive arguments not valid role names: \"{args}\".",
                call.name
            )));
        };
        let mut messages = Vec::new();
        let base = match base_name {
            Some(base_name) => {
                let Some(role) = self.lookup_role(m, base_name, call.lineno, &mut messages) else {
                    let msg = format!("Unknown interpreted text role \"{base_name}\".");
                    messages.extend(self.directive_error(m, call, &msg));
                    return Ok(Run::Done(messages));
                };
                role
            }
            // docutils' `generic_custom_role`
            None => Role::Generic(NodeKind::Inline),
        };
        let (resolved, inherited) = base.resolve();
        let resolved = resolved.clone();
        let inherited = inherited.cloned().unwrap_or_default();
        let spec = match resolved {
            Role::Raw => &ROLE_RAW,
            Role::Code => &ROLE_CODE,
            _ => &ROLE_GENERIC,
        };
        let rest = call.content.slice(1, call.content.len());
        let parsed = self.parse_directive_block(m, rest, call.content_offset, spec, Vec::new());
        let options = match parsed {
            Ok((_, options, _, _)) => options,
            Err(detail) => {
                let msg = format!("Error in \"{}\" directive:\n{detail}.", call.name);
                messages.extend(self.directive_error(m, call, &msg));
                return Ok(Run::Done(messages));
            }
        };
        let option = |name: &str| options.iter().find_map(|(n, v)| (*n == name).then_some(v));
        let classes = match option("class") {
            Some(OptValue::List(classes)) => classes.clone(),
            _ => match Conv::Class.convert(Some(new_name)) {
                Ok(OptValue::List(classes)) => classes,
                Err(detail) => {
                    let msg = format!(
                        "Invalid argument for \"{}\" directive:\n{detail}.",
                        call.name
                    );
                    messages.extend(self.directive_error(m, call, &msg));
                    return Ok(Run::Done(messages));
                }
                Ok(_) => Vec::new(),
            },
        };
        let text = |name: &str| match option(name) {
            Some(OptValue::Str(s)) => Some(s.clone()),
            _ => None,
        };
        // A role based on a custom role runs it with the options merged.
        let options = RoleOptions {
            classes: Some(classes),
            format: text("format").or(inherited.format),
            language: text("language").or(inherited.language),
        };
        let role = Role::Custom(Box::new(CustomRole {
            base: resolved,
            options,
        }));
        self.inline.roles.register(new_name, role);
        Ok(Run::Done(messages))
    }

    /// The `default-role` directive: sets (or resets) the role of
    /// interpreted text without an explicit role.
    pub(super) fn default_role_directive(&mut self, m: &Machine<'s>, call: &Call) -> Run {
        let Some(name) = call.arguments.first() else {
            self.inline.roles.set_default(None);
            return Run::Done(Vec::new());
        };
        let mut messages = Vec::new();
        if let Some(role) = self.lookup_role(m, name, call.lineno, &mut messages) {
            self.inline.roles.set_default(Some(role));
        } else {
            let msg = format!("Unknown interpreted text role \"{name}\".");
            messages.extend(self.directive_error(m, call, &msg));
        }
        Run::Done(messages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_argument_pattern() {
        assert_eq!(role_arguments("custom"), Some(("custom", None)));
        assert_eq!(role_arguments("tex( code )  "), Some(("tex", Some("code"))));
        assert_eq!(role_arguments("a (b)"), Some(("a", Some("b"))));
        assert_eq!(role_arguments("a b"), None);
        assert_eq!(role_arguments("a(b"), None);
        assert_eq!(role_arguments("(b)"), None);
    }
}
