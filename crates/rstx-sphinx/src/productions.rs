// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `productionlist` directive (`domains/std`): grammar
//! productions, whose names `:token:` and the tokens in other productions
//! refer to.

use std::collections::HashMap;

use rstx_core::__private::{is_py_word, sphinx_make_id, strip};
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

/// Registers the directive.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("productionlist", ProductionList);
}

/// The productions the document defines, for `:token:`.
#[derive(Default)]
pub(crate) struct Tokens {
    /// The ids of the productions, by name (`GROUP:NAME` in a group).
    pub(crate) ids: HashMap<String, String>,
    /// The next number of an id made from it, by prefix (Sphinx's
    /// `new_serialno`).
    serials: HashMap<String, u32>,
}

/// Sphinx's `ProductionList`: a `productionlist` with a `production` for
/// each line `NAME: TOKENS` of the argument, after an optional line that
/// names the group of the productions.
struct ProductionList;

impl Directive for ProductionList {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let argument = cx.arguments().first().cloned().unwrap_or_default();
        // Escaped line ends continue a line.
        let joined = argument.replace("\\\n", "");
        let mut lines: Vec<&str> = joined.lines().collect();
        let group = match lines.first() {
            Some(first) if !first.contains(':') => {
                let group = strip(first).to_owned();
                lines.remove(0);
                group
            }
            _ => String::new(),
        };
        let productions: Vec<(&str, &str)> = lines
            .iter()
            .map_while(|line| line.split_once(':'))
            .map(|(name, tokens)| (strip(name), strip(tokens)))
            .collect();
        let width = productions
            .iter()
            .map(|(name, _)| name.chars().count())
            .max()
            .unwrap_or_default();
        let Some(list) = cx.new_element(NodeKind::Productionlist) else {
            return Ok(Vec::new());
        };
        for (name, tokens) in productions {
            let Some(production) = cx.append_element(list, NodeKind::Production) else {
                break;
            };
            cx.set_attr(production, "tokenname", AttrValue::Str(name.to_owned()));
            // A `FixedTextElement`.
            cx.set_attr(
                production,
                "xml:space",
                AttrValue::Str("preserve".to_owned()),
            );
            let separator = if name.is_empty() {
                " ".repeat(width + 5)
            } else {
                name_target(cx, production, name, &group);
                // `' ::= '.rjust(max_len - len(name) + 5)`
                let pad = width.saturating_sub(name.chars().count());
                format!("{} ::= ", " ".repeat(pad))
            };
            cx.append_text(production, &separator);
            token_xrefs(cx, production, tokens, &group);
            cx.append_text(production, "\n");
        }
        Ok(vec![list])
    }
}

/// `make_name_target`: the name of a production as a target, noted for
/// `:token:`.
fn name_target(cx: &mut DirectiveContext<'_>, production: NodeId, name: &str, group: &str) {
    let Some(node) = cx.append_element(production, NodeKind::LiteralStrong) else {
        return;
    };
    cx.append_text(node, name);
    // Sphinx's `make_id(env, document, prefix, name)`.
    let prefix = format!("grammar-token-{group}");
    let mut id = Some(sphinx_make_id(&format!("{prefix}-{name}"))).filter(|id| *id != prefix);
    while id
        .as_deref()
        .is_none_or(|id| cx.document().element_with_id(id).is_some())
    {
        let serial = cx.with_data(|tokens: &mut Tokens| {
            let serial = tokens.serials.entry(prefix.clone()).or_default();
            *serial += 1;
            *serial - 1
        });
        id = Some(format!("{prefix}-{serial}"));
    }
    let id = id.unwrap_or_default();
    cx.set_attr(node, "ids", AttrValue::List(vec![id.clone()]));
    cx.set_id(node);
    let full = if group.is_empty() {
        name.to_owned()
    } else {
        format!("{group}:{name}")
    };
    let duplicate = cx.with_data(|tokens: &mut Tokens| tokens.ids.insert(full.clone(), id));
    if duplicate.is_some() {
        // Sphinx names the other document; here it is this one.
        let message =
            format!("duplicate token description of {full}, other instance in this document");
        cx.diagnostic(Level::Warning, &message);
    }
}

/// `token_xrefs`: the text of a production's tokens, each `` `token` `` a
/// cross-reference to the production of that name.
fn token_xrefs(cx: &mut DirectiveContext<'_>, production: NodeId, text: &str, group: &str) {
    let mut pos = 0;
    let mut at = 0;
    while let Some(offset) = text.get(at..).and_then(|rest| rest.find('`')) {
        let start = at + offset;
        let Some(end) = token_end(text, start + 1) else {
            at = start + 1;
            continue;
        };
        if start > pos {
            cx.append_text(production, text.get(pos..start).unwrap_or_default());
        }
        let token = text.get(start + 1..end).unwrap_or_default();
        let (title, target) = match token.split_once(':') {
            Some((_, after)) if token.starts_with('~') => (
                after.to_owned(),
                token.get(1..).unwrap_or_default().to_owned(),
            ),
            Some(_) if token.starts_with(':') => {
                let title = token.get(1..).unwrap_or_default().to_owned();
                (title.clone(), title)
            }
            Some(_) => (token.to_owned(), token.to_owned()),
            None if group.is_empty() => (token.to_owned(), token.to_owned()),
            None => (token.to_owned(), format!("{group}:{token}")),
        };
        if let Some(xref) = cx.append_element(production, NodeKind::PendingXref) {
            cx.set_attr(xref, "refdomain", AttrValue::Str("std".to_owned()));
            cx.set_attr(xref, "reftype", AttrValue::Str("token".to_owned()));
            cx.set_attr(xref, "reftarget", AttrValue::Str(target));
            if let Some(literal) = cx.append_element(xref, NodeKind::Literal) {
                cx.add_class(literal, "xref");
                cx.append_text(literal, &title);
            }
        }
        pos = end + 1;
        at = pos;
    }
    if let Some(rest) = text.get(pos..).filter(|rest| !rest.is_empty()) {
        cx.append_text(production, rest);
    }
}

/// The end (the closing backquote) of `token_re`'s match
/// `` `((~?[\w-]*:)?\w+)` `` whose content starts at `start`.
fn token_end(text: &str, start: usize) -> Option<usize> {
    let rest = text.get(start..)?;
    let words = |s: &str| s.find(|c: char| !is_py_word(c)).unwrap_or(s.len());
    let closed = |at: usize| (text.get(at..)?.starts_with('`')).then_some(at);
    // With the group: `~?[\w-]*:`, then `\w+`.
    let after_tilde = usize::from(rest.starts_with('~'));
    let group = rest
        .get(after_tilde..)?
        .find(|c: char| !(is_py_word(c) || c == '-'))
        .map(|i| after_tilde + i);
    if let Some(colon) = group.filter(|&i| rest.get(i..).is_some_and(|r| r.starts_with(':'))) {
        let name = rest.get(colon + 1..)?;
        let n = words(name);
        if n > 0
            && let Some(end) = closed(start + colon + 1 + n)
        {
            return Some(end);
        }
    }
    // Without it: `\w+`.
    let n = words(rest);
    if n > 0 {
        return closed(start + n);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens() {
        assert_eq!(token_end("`abc`", 1), Some(4));
        assert_eq!(token_end("`g:abc`", 1), Some(6));
        assert_eq!(token_end("`~g-x:abc`", 1), Some(9));
        assert_eq!(token_end("`:abc`", 1), Some(5));
        assert_eq!(token_end("`a b`", 1), None);
        assert_eq!(token_end("`abc", 1), None);
        assert_eq!(token_end("``", 1), None);
        assert_eq!(token_end("`g:`", 1), None);
    }
}
