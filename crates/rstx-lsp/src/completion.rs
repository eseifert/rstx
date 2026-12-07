// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Completion: directive names after `..`, the options of the directive
//! above, role names after `:`, labels, documents and glossary terms in
//! cross-references (`` :ref:`...` ``), and substitution names after `|`.
//!
//! What the cursor completes is found in the text before it on its line
//! (and, for options, the lines above), so that it works in text the
//! parser cannot make sense of yet.

use std::collections::BTreeMap;

use lsp_types::{CompletionItem, CompletionItemKind, CompletionTextEdit, TextEdit};
use rstx::catalog::DirectiveInfo;
use rstx::{AttrValue, NodeKind};

use crate::analysis::Analysis;
use crate::workspace::Workspace;

/// The directives and roles documents can use with the server's settings.
pub(crate) struct Catalog {
    pub(crate) directives: Vec<DirectiveInfo>,
    pub(crate) roles: Vec<String>,
}

impl Catalog {
    /// The catalog for documents parsed with `opts`, without the
    /// directives only tests and rstx itself use.
    pub(crate) fn new(opts: &rstx::ParseOptions) -> Self {
        let host = rstx::Host::default();
        let directives = rstx::catalog::directives(opts, &host)
            .into_iter()
            .filter(|d| !d.name.starts_with("restructuredtext-") && !d.name.starts_with("rstx-"))
            .collect();
        Catalog {
            directives,
            roles: rstx::catalog::roles(opts, &host),
        }
    }
}

/// What the text before the cursor asks to complete; `start` is where the
/// completed word begins.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Context {
    /// A directive name after `..` (or `.. |name|`); `colons`: whether
    /// `::` already follows the cursor.
    Directive { start: usize, colons: bool },
    /// An option of `directive`, which already has the options `given`.
    Option {
        start: usize,
        directive: String,
        given: Vec<String>,
    },
    /// A role name after `:`.
    Role { start: usize },
    /// The target of a cross-reference with the role `role` (lowercase).
    Target { start: usize, role: String },
    /// A substitution name after `|`.
    Substitution { start: usize },
}

/// Whether `c` may be part of a directive, option or role name.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '+')
}

/// The name characters at the end of `text`.
fn trailing_name(text: &str) -> &str {
    let len: usize = text
        .chars()
        .rev()
        .take_while(|&c| is_name_char(c))
        .map(char::len_utf8)
        .sum();
    text.get(text.len() - len..).unwrap_or_default()
}

/// The most lines above the cursor searched for a directive's start.
const MAX_OPTION_LINES: usize = 200;

/// The width of a line's indentation.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The directive name of a directive's first line (`.. name::` or
/// `.. |sub| name::`), lowercase.
fn directive_name(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("..")?;
    let rest = rest.strip_prefix(' ')?.trim_start();
    let rest = match rest.strip_prefix('|') {
        Some(sub) => sub.split_once('|')?.1.trim_start(),
        None => rest,
    };
    let (name, _) = rest.split_once("::")?;
    let name = name.trim_end();
    (!name.is_empty() && name.chars().all(is_name_char)).then(|| name.to_lowercase())
}

/// What the cursor at byte `offset` of `text` completes.
pub(crate) fn context(text: &str, offset: usize) -> Option<Context> {
    let before = text.get(..offset)?;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let prefix = text.get(line_start..offset)?;
    let line_end = text
        .get(offset..)?
        .find('\n')
        .map_or(text.len(), |i| offset + i);
    let suffix = text.get(offset..line_end)?;
    // The name being typed: the name characters before the cursor.
    let word_len = trailing_name(prefix).len();
    let word_start = offset - word_len;
    let head = prefix.get(..prefix.len() - word_len)?;

    // `.. name`, `.. |sub| name`
    if let Some(rest) = head.trim_start().strip_prefix("..")
        && rest.starts_with(' ')
    {
        let rest = rest.trim_start();
        let after_sub = rest
            .strip_prefix('|')
            .and_then(|sub| sub.split_once('|'))
            .map(|(_, after)| after);
        let directive = match after_sub {
            Some(after) => after.starts_with(' ') && after.trim().is_empty(),
            None => rest.is_empty(),
        };
        let word = text.get(word_start..offset)?;
        if directive && !word.starts_with(['_', '[', '|']) && !word.contains(':') {
            return Some(Context::Directive {
                start: word_start,
                colons: suffix.contains("::"),
            });
        }
        return None;
    }

    // `:option` in the option block of a directive.
    if head.trim().is_empty()
        && let Some(name) = text.get(word_start..offset)?.strip_prefix(':')
        && !name.contains(':')
        && !head.is_empty()
        && let Some((directive, given)) = directive_above(text, line_start, head.len())
    {
        return Some(Context::Option {
            start: word_start + 1,
            directive,
            given,
        });
    }

    // Nothing in inline literals.
    if prefix.matches("``").count() % 2 == 1 {
        return None;
    }

    // `:role:`target`` (possibly `title <target>`, `~target`, `!target`).
    if let Some(tick) = prefix.rfind('`') {
        let inner = prefix.get(tick + 1..)?;
        if let Some(role_part) = prefix.get(..tick)?.strip_suffix(':')
            && let Some(role) = trailing_name(role_part).strip_prefix(':')
            && !role.is_empty()
        {
            let target = match inner.rfind('<') {
                Some(lt) => lt + 1,
                None => inner.len() - inner.trim_start_matches(['~', '!']).len(),
            };
            return Some(Context::Target {
                start: line_start + tick + 1 + target,
                role: role.to_lowercase(),
            });
        }
        // Between other backquotes, nothing.
        if prefix.replace("``", "").matches('`').count() % 2 == 1 {
            return None;
        }
    }

    // `:role`
    if let Some(name) = text.get(word_start..offset)?.strip_prefix(':')
        && !name.starts_with(':')
        && head
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || "'\"([{<-/‘“’«¡¿".contains(c))
    {
        return Some(Context::Role {
            start: word_start + 1,
        });
    }

    // `|name`
    if let Some(bar) = prefix.rfind('|') {
        let inner = prefix.get(bar + 1..)?;
        let open = prefix
            .get(..bar)?
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace() || "'\"([{<-/".contains(c));
        let definition = prefix.trim_start().starts_with("..");
        if open && !definition && !inner.starts_with(char::is_whitespace) {
            return Some(Context::Substitution {
                start: line_start + bar + 1,
            });
        }
    }
    None
}

/// The directive whose options the line at `line_start`, indented by
/// `width`, is among, and the options given before it.
fn directive_above(text: &str, line_start: usize, width: usize) -> Option<(String, Vec<String>)> {
    let mut given = Vec::new();
    let above = text.get(..line_start)?.strip_suffix('\n')?;
    for line in above.rsplit('\n').take(MAX_OPTION_LINES) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() {
            return None;
        }
        if indent(line) < width {
            return directive_name(line).map(|name| (name, given));
        }
        if let Some(option) = line.trim_start().strip_prefix(':')
            && let Some((name, _)) = option.split_once(':')
        {
            given.push(name.to_lowercase());
        }
    }
    None
}

/// An item that replaces `start..offset` with `new_text`.
fn item(
    analysis: &Analysis,
    (start, offset): (usize, usize),
    label: &str,
    new_text: String,
    kind: CompletionItemKind,
    detail: Option<String>,
) -> CompletionItem {
    let range = analysis.index.range(&analysis.text, start, offset);
    CompletionItem {
        label: label.to_owned(),
        kind: Some(kind),
        detail,
        text_edit: Some(CompletionTextEdit::Edit(TextEdit { range, new_text })),
        ..CompletionItem::default()
    }
}

/// A short description of what a directive takes.
fn describe(directive: &DirectiveInfo) -> String {
    let arguments = match (directive.required_arguments, directive.optional_arguments) {
        (0, 0) => "no arguments".to_owned(),
        (r, 0) => format!("{r} argument{}", if r == 1 { "" } else { "s" }),
        (r, o) => format!("{r}–{} arguments", r + o),
    };
    let content = if directive.content {
        "content"
    } else {
        "no content"
    };
    format!("directive: {arguments}, {content}")
}

/// The completions at `offset` in `analysis`.
pub(crate) fn complete(
    analysis: &Analysis,
    offset: usize,
    catalog: &Catalog,
    workspace: Option<&Workspace>,
    docname: Option<&str>,
) -> Vec<CompletionItem> {
    let Some(context) = context(&analysis.text, offset) else {
        return Vec::new();
    };
    match context {
        Context::Directive { start, colons } => catalog
            .directives
            .iter()
            .map(|d| {
                let text = if colons {
                    d.name.clone()
                } else {
                    format!("{}:: ", d.name)
                };
                let detail = Some(describe(d));
                let kind = CompletionItemKind::KEYWORD;
                item(analysis, (start, offset), &d.name, text, kind, detail)
            })
            .collect(),
        Context::Option {
            start,
            directive,
            given,
        } => {
            let Some(info) = catalog.directives.iter().find(|d| d.name == directive) else {
                return Vec::new();
            };
            info.options
                .iter()
                .filter(|o| !given.contains(o))
                .map(|o| {
                    let kind = CompletionItemKind::PROPERTY;
                    let detail = Some(format!("option of {directive}"));
                    item(analysis, (start, offset), o, format!("{o}: "), kind, detail)
                })
                .collect()
        }
        Context::Role { start } => catalog
            .roles
            .iter()
            .map(|r| {
                let kind = CompletionItemKind::FUNCTION;
                item(analysis, (start, offset), r, format!("{r}:`"), kind, None)
            })
            .collect(),
        Context::Target { start, role } => {
            let role = role.strip_prefix("std:").unwrap_or(&role);
            let targets = match role {
                "ref" | "numref" => labels(analysis, workspace),
                "doc" => documents(workspace, docname),
                "term" => terms(analysis),
                _ => return Vec::new(),
            };
            let kind = match role {
                "doc" => CompletionItemKind::FILE,
                _ => CompletionItemKind::REFERENCE,
            };
            targets
                .into_iter()
                .map(|(name, title)| {
                    item(analysis, (start, offset), &name, name.clone(), kind, title)
                })
                .collect()
        }
        Context::Substitution { start } => {
            let names = defined(analysis, NodeKind::SubstitutionDefinition);
            names
                .into_iter()
                .map(|name| {
                    let kind = CompletionItemKind::VARIABLE;
                    let text = format!("{name}|");
                    item(analysis, (start, offset), &name, text, kind, None)
                })
                .collect()
        }
    }
}

/// The names of the nodes of `kind` in the document.
fn defined(analysis: &Analysis, kind: NodeKind) -> Vec<String> {
    let doc = &analysis.doc;
    let mut out = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if let Some(node) = doc.get(id)
            && node.kind() == kind
            && let Some(AttrValue::List(names)) = node.attr("names")
        {
            out.extend(names.iter().cloned());
        }
        stack.extend(doc.children(id));
    }
    out.sort();
    out.dedup();
    out
}

/// The labels `:ref:` can refer to, and their titles: the document's
/// explicit targets and those of the workspace's documents.
fn labels(analysis: &Analysis, workspace: Option<&Workspace>) -> Vec<(String, Option<String>)> {
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for target in analysis.doc.target_names() {
        if target.explicit {
            found.entry(target.name.to_owned()).or_default();
        }
    }
    for (name, title) in workspace.into_iter().flat_map(Workspace::labels) {
        let entry = found.entry(name.to_owned()).or_default();
        if entry.is_none() {
            *entry = title.map(str::to_owned);
        }
    }
    found.into_iter().collect()
}

/// The documents `:doc:` can refer to from `docname`, and their titles:
/// relative to its directory if they are below it, otherwise from the
/// root (`/name`).
fn documents(
    workspace: Option<&Workspace>,
    docname: Option<&str>,
) -> Vec<(String, Option<String>)> {
    let dir = docname
        .and_then(|d| d.rsplit_once('/'))
        .map(|(dir, _)| format!("{dir}/"));
    let mut found: Vec<(String, Option<String>)> = workspace
        .into_iter()
        .flat_map(Workspace::docnames)
        .filter(|&(name, _)| Some(name) != docname)
        .map(|(name, title)| {
            let relative = match &dir {
                Some(dir) => name.strip_prefix(dir.as_str()).map(str::to_owned),
                None => Some(name.to_owned()),
            };
            (
                relative.unwrap_or_else(|| format!("/{name}")),
                title.map(str::to_owned),
            )
        })
        .collect();
    found.sort();
    found
}

/// The glossary terms of the document.
fn terms(analysis: &Analysis) -> Vec<(String, Option<String>)> {
    let doc = &analysis.doc;
    let mut out = Vec::new();
    let mut stack = vec![(doc.root(), false)];
    while let Some((id, in_glossary)) = stack.pop() {
        let Some(node) = doc.get(id) else {
            continue;
        };
        let in_glossary = in_glossary || node.kind() == NodeKind::Glossary;
        if in_glossary && node.kind() == NodeKind::Term {
            out.push((text_of(doc, id), None));
            continue;
        }
        stack.extend(doc.children(id).map(|c| (c, in_glossary)));
    }
    out.sort();
    out.dedup();
    out
}

/// The text of a node and its descendants (without index entries).
fn text_of(doc: &rstx::Document, id: rstx::NodeId) -> String {
    let mut out = String::new();
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else {
            continue;
        };
        if node.kind() == NodeKind::Index {
            continue;
        }
        if let Some(text) = node.text() {
            out.push_str(text);
        }
        let children: Vec<_> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The context at the `^` in `text` (which is removed).
    fn at(text: &str) -> Option<Context> {
        let offset = text.find('^').unwrap();
        let text = text.replacen('^', "", 1);
        context(&text, offset)
    }

    #[test]
    fn finds_directive_names() {
        assert_eq!(
            at(".. no^"),
            Some(Context::Directive {
                start: 3,
                colons: false
            })
        );
        assert_eq!(
            at("  ..  ^"),
            Some(Context::Directive {
                start: 6,
                colons: false
            })
        );
        assert_eq!(
            at(".. |sub| ima^ge:: x.png"),
            Some(Context::Directive {
                start: 9,
                colons: true
            })
        );
        assert_eq!(at(".. _tar^"), None);
        assert_eq!(at(".. [1^"), None);
        assert_eq!(at(".. a comment^"), None);
        assert_eq!(at(".. note:: x^"), None);
    }

    #[test]
    fn finds_options_of_the_directive_above() {
        let text = "Text\n\n.. image:: a.png\n   :alt: A\n   :wi^\n";
        assert_eq!(
            at(text),
            Some(Context::Option {
                start: text.find(":wi").unwrap() + 1,
                directive: "image".to_owned(),
                given: vec!["alt".to_owned()],
            })
        );
        assert_eq!(
            at(".. |x| image:: a.png\n   :^"),
            Some(Context::Option {
                start: 25,
                directive: "image".to_owned(),
                given: Vec::new(),
            })
        );
        // After a blank line, content.
        assert_eq!(at(".. note::\n\n   :^"), Some(Context::Role { start: 15 }));
    }

    #[test]
    fn finds_roles_and_targets() {
        assert_eq!(at("See :re^"), Some(Context::Role { start: 5 }));
        assert_eq!(at("See (:py:fu^"), Some(Context::Role { start: 6 }));
        assert_eq!(at("a:b^"), None);
        assert_eq!(
            at("See :ref:`in^"),
            Some(Context::Target {
                start: 10,
                role: "ref".to_owned()
            })
        );
        assert_eq!(
            at("See :ref:`the title <in^"),
            Some(Context::Target {
                start: 21,
                role: "ref".to_owned()
            })
        );
        assert_eq!(
            at("See :py:func:`~mod.f^"),
            Some(Context::Target {
                start: 15,
                role: "py:func".to_owned()
            })
        );
        assert_eq!(at("``code :x^"), None);
        assert_eq!(at("`text`_ :x^"), Some(Context::Role { start: 9 }));
    }

    #[test]
    fn finds_substitutions() {
        assert_eq!(at("A |na^"), Some(Context::Substitution { start: 3 }));
        assert_eq!(at("| line^"), None);
        assert_eq!(at(".. |na^"), None);
    }
}
