// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Renaming labels: an explicit target's name (`.. _name:`) where it is
//! defined, in the hyperlink references to it (`name_`, `` `name`_ ``,
//! `` `text <name_>`_ ``) and indirect targets (`.. _other: name_`) of
//! that document, and in the cross-references to it (`` :ref:`name` ``,
//! `` :numref:`text <name>` ``) of every document.
//!
//! The occurrences are found in the source of the tree's nodes and
//! compared by their normalised names, so a section's title, which names
//! the section too, is not renamed with a label before it.

use crate::analysis::{Analysis, normalize_name};
use rstx::NodeKind;

/// How a name occurs in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// In a target's definition, `.. _name:`.
    Definition,
    /// In a definition between backquotes, `` .. _`name`: ``.
    QuotedDefinition,
    /// A simple hyperlink reference, `name_`.
    Reference,
    /// A hyperlink reference between backquotes or angle brackets.
    QuotedReference,
    /// A cross-reference's target, `` :ref:`name` ``.
    Xref,
}

/// A name in the source: its byte range, as written, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Occurrence {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) name: String,
    pub(crate) form: Form,
}

/// Whether `name` is a simple reference name (docutils' `simplename`):
/// runs of letters and digits joined by single `-`, `.`, `_`, `+` or `:`.
fn is_simplename(name: &str) -> bool {
    let mut previous_separator = true;
    for c in name.chars() {
        if c.is_alphanumeric() {
            previous_separator = false;
        } else if matches!(c, '-' | '.' | '_' | '+' | ':') && !previous_separator {
            previous_separator = true;
        } else {
            return false;
        }
    }
    !previous_separator
}

/// The end of a definition's name in `rest` (after `.. _`): the first
/// colon followed by whitespace or the end of the line, not escaped.
fn definition_name_end(rest: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' => return None,
            ':' if rest
                .get(i + 1..)
                .is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace)) =>
            {
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

/// The name of a hyperlink reference written as `source` (at `start`):
/// `name_`, `` `name`_ `` or `` `text <name_>`_ ``; anonymous references
/// and references to URIs have none.
fn reference_name(source: &str, start: usize) -> Option<Occurrence> {
    if source.ends_with("__") || source.starts_with('|') {
        return None;
    }
    let body = source.strip_suffix('_')?;
    let occurrence = |from: usize, name: &str, form| Occurrence {
        start: start + from,
        end: start + from + name.len(),
        name: name.to_owned(),
        form,
    };
    let Some(inner) = body.strip_prefix('`').and_then(|b| b.strip_suffix('`')) else {
        return (!body.contains(char::is_whitespace)).then(|| occurrence(0, body, Form::Reference));
    };
    match inner
        .strip_suffix("_>")
        .and_then(|i| i.rfind('<').map(|lt| (i, lt)))
    {
        Some((alias, lt)) => {
            let name = alias.get(lt + 1..)?;
            Some(occurrence(1 + lt + 1, name, Form::QuotedReference))
        }
        None if inner.ends_with('>') => None,
        None => Some(occurrence(1, inner, Form::QuotedReference)),
    }
}

/// The label of a cross-reference written as `source` (at `start`):
/// `` :ref:`name` `` or `` :ref:`text <name>` `` (also `numref`, and with
/// the `std:` domain).
fn xref_label(source: &str, start: usize) -> Option<Occurrence> {
    let rest = source.strip_prefix(':')?;
    let rest = rest.strip_prefix("std:").unwrap_or(rest);
    let (role, rest) = rest.split_once(":`")?;
    if !matches!(role, "ref" | "numref") {
        return None;
    }
    let inner = rest.strip_suffix('`')?;
    let offset = source.len() - rest.len();
    let (from, name) = match inner
        .strip_suffix('>')
        .and_then(|i| i.rfind('<').map(|lt| (i, lt)))
    {
        Some((text, lt)) => (offset + lt + 1, text.get(lt + 1..)?),
        None => (offset, inner),
    };
    Some(Occurrence {
        start: start + from,
        end: start + from + name.len(),
        name: name.to_owned(),
        form: Form::Xref,
    })
}

/// The occurrences of labels in the document, in the order of their nodes.
pub(crate) fn occurrences(analysis: &Analysis) -> Vec<Occurrence> {
    let doc = &analysis.doc;
    let text = analysis.text.as_str();
    let mut out: Vec<Occurrence> = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        let children: Vec<_> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
        let Some(node) = doc.get(id) else {
            continue;
        };
        let span = node.span();
        let Some(source) = text.get(span.start..span.end) else {
            continue;
        };
        let found = match node.kind() {
            NodeKind::Target => target(source, span.start),
            NodeKind::Reference => reference_name(source, span.start),
            _ => None,
        };
        let found = found.or_else(|| xref_label(source, span.start));
        if let Some(found) = found
            && !out.iter().any(|o| o.start == found.start)
        {
            out.push(found);
        }
    }
    out
}

/// The name a target written as `source` (at `start`) defines.
fn target(source: &str, start: usize) -> Option<Occurrence> {
    let rest = source.strip_prefix("..")?;
    let at = 2 + rest.len() - rest.trim_start().len();
    let rest = source.get(at..)?.strip_prefix('_')?;
    let from = at + 1;
    let (name, form, from) = if let Some(quoted) = rest.strip_prefix('`') {
        let close = quoted.find('`')?;
        (quoted.get(..close)?, Form::QuotedDefinition, from + 1)
    } else {
        let end = definition_name_end(rest)?;
        (rest.get(..end)?, Form::Definition, from)
    };
    if name.is_empty() || name == "_" {
        return None;
    }
    Some(Occurrence {
        start: start + from,
        end: start + from + name.len(),
        name: name.to_owned(),
        form,
    })
}

/// The indirect targets' references (`.. _name: other_`) in the
/// document: they refer to `other` by name.
pub(crate) fn indirect(analysis: &Analysis) -> Vec<Occurrence> {
    let doc = &analysis.doc;
    let text = analysis.text.as_str();
    let mut out = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        stack.extend(doc.children(id));
        let Some(node) = doc.get(id).filter(|n| n.kind() == NodeKind::Target) else {
            continue;
        };
        let span = node.span();
        let Some(source) = text.get(span.start..span.end) else {
            continue;
        };
        let Some(defined) = target(source, span.start) else {
            continue;
        };
        // After the definition's colon and whitespace.
        let close =
            defined.end - span.start + usize::from(defined.form == Form::QuotedDefinition) + 1;
        let Some(rest) = source.get(close..) else {
            continue;
        };
        let value = rest.trim();
        let from = close + rest.len() - rest.trim_start().len();
        if let Some(found) = reference_name(value, span.start + from) {
            out.push(found);
        }
    }
    out
}

/// The label at byte offset `offset`, as an occurrence.
pub(crate) fn label_at(analysis: &Analysis, offset: usize) -> Option<Occurrence> {
    occurrences(analysis)
        .into_iter()
        .chain(indirect(analysis))
        .filter(|o| o.start <= offset && offset <= o.end)
        .min_by_key(|o| o.end - o.start)
}

/// Why a new name cannot be used, if it cannot.
pub(crate) fn check_name(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        return Err("the name is empty");
    }
    if name.contains(['`', '<', '>', '\n', '\r']) {
        return Err("the name contains a backquote, an angle bracket or a line break");
    }
    if name.starts_with('_') || name.starts_with(char::is_whitespace) {
        return Err("the name starts with an underscore or whitespace");
    }
    if name.ends_with(char::is_whitespace) || name.ends_with('\\') {
        return Err("the name ends with whitespace or a backslash");
    }
    Ok(())
}

/// The edits that rename the label `old` (normalised) to `new` in the
/// document: byte ranges and their new text. Hyperlink references and
/// indirect targets are renamed only where the label is defined.
pub(crate) fn edits(analysis: &Analysis, old: &str, new: &str) -> Vec<(usize, usize, String)> {
    let all = occurrences(analysis);
    let matching = |o: &Occurrence| normalize_name(&o.name) == old;
    let defined = all
        .iter()
        .any(|o| matches!(o.form, Form::Definition | Form::QuotedDefinition) && matching(o));
    let mut out: Vec<(usize, usize, String)> = all
        .iter()
        .chain(indirect(analysis).iter().filter(|_| defined))
        .filter(|o| matching(o))
        .filter(|o| defined || o.form == Form::Xref)
        .map(|o| {
            let text = match o.form {
                Form::Definition if new.contains(':') => format!("`{new}`"),
                Form::Reference if !is_simplename(new) => format!("`{new}`"),
                _ => new.to_owned(),
            };
            (o.start, o.end, text)
        })
        .collect();
    out.sort_by_key(|&(start, ..)| start);
    out.dedup_by_key(|(start, ..)| *start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{Encoding, LineIndex};

    fn analysis(text: &str) -> Analysis {
        let mut opts = rstx::ParseOptions::default();
        opts.dialect = rstx::Dialect::SphinxSubset;
        opts.doctitle_xform = false;
        let doc = rstx::parse(text, &opts).unwrap();
        let index = LineIndex::new(text, Encoding::Utf8);
        Analysis {
            text: text.to_owned(),
            doc,
            index,
        }
    }

    /// `text` with the edits applied.
    fn apply(text: &str, edits: &[(usize, usize, String)]) -> String {
        let mut out = text.to_owned();
        for (start, end, new) in edits.iter().rev() {
            out.replace_range(*start..*end, new);
        }
        out
    }

    const TEXT: &str = "\
.. _My Label:

Title
=====

See my-label? No: `my label`_, `text <My Label_>`_, :ref:`my label`,
:numref:`Fig <my label>` and `Title`_.

.. _alias: `my label`_

.. code::

   my label_
";

    #[test]
    fn renames_definitions_and_references() {
        let a = analysis(TEXT);
        let edits = edits(&a, "my label", "intro");
        assert_eq!(
            apply(TEXT, &edits),
            TEXT.replace(".. _My Label:", ".. _intro:")
                .replace("`my label`_,", "`intro`_,")
                .replace("<My Label_>", "<intro_>")
                .replace(":ref:`my label`", ":ref:`intro`")
                .replace("<my label>", "<intro>")
                .replace("_alias: `my label`_", "_alias: `intro`_")
        );
    }

    #[test]
    fn quotes_names_where_needed() {
        let text = ".. _a:\n\nSee a_ and :ref:`a`.\n";
        let a = analysis(text);
        assert_eq!(
            apply(text, &edits(&a, "a", "b c")),
            ".. _b c:\n\nSee `b c`_ and :ref:`b c`.\n"
        );
        assert_eq!(
            apply(text, &edits(&a, "a", "x:y")),
            ".. _`x:y`:\n\nSee x:y_ and :ref:`x:y`.\n"
        );
        let text = ".. _`a: b`:\n\nSee `a: b`_.\n";
        let a = analysis(text);
        assert_eq!(
            apply(text, &edits(&a, "a: b", "c")),
            ".. _`c`:\n\nSee `c`_.\n"
        );
    }

    #[test]
    fn references_elsewhere_follow_only_xrefs() {
        // Without the definition, only cross-references are renamed.
        let text = "See :ref:`a`, a_ and `a`_.\n";
        let a = analysis(text);
        assert_eq!(
            apply(text, &edits(&a, "a", "b")),
            "See :ref:`b`, a_ and `a`_.\n"
        );
    }

    #[test]
    fn finds_the_label_at_the_cursor() {
        let a = analysis(TEXT);
        let at = |needle: &str| label_at(&a, TEXT.find(needle).unwrap() + 1).map(|o| o.name);
        assert_eq!(at("My Label:").as_deref(), Some("My Label"));
        assert_eq!(at("my label`_,").as_deref(), Some("my label"));
        assert_eq!(at("ref:`my").as_deref(), None);
        assert_eq!(at("y label`,").as_deref(), Some("my label"));
        assert_eq!(at("alias").as_deref(), Some("alias"));
        assert_eq!(at("See my").as_deref(), None);
    }

    #[test]
    fn checks_names() {
        assert!(check_name("intro").is_ok());
        assert!(check_name("a b").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("a`b").is_err());
        assert!(check_name("_a").is_err());
        assert!(is_simplename("a-b.c"));
        assert!(!is_simplename("a--b"));
        assert!(!is_simplename("a b"));
    }
}
