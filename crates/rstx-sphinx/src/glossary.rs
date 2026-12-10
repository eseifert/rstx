// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `glossary` directive (`domains/std`) and its `GlossarySorter`
//! transform (`transforms/__init__.py`): a definition list whose terms are
//! targets of `:term:`.

use rstx_core::hash::HashMap;
use std::ops::Range;

use rstx_core::__private::{ascii_fold, repr, sphinx_make_id};
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, Extensions,
    OptionKind, TransformContext,
};
use rstx_core::{AttrValue, Document, Level, NodeId, NodeKind};

/// Registers the directive and the transform.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("glossary", Glossary);
    extensions.add_transform(GlossarySorter);
}

/// The terms of the document's glossaries, for `:term:`.
#[derive(Default)]
pub(crate) struct Terms {
    /// The ids of the terms, by their text (the last of a text).
    pub(crate) exact: HashMap<String, String>,
    /// The ids of the terms, by their lowercased text.
    pub(crate) lower: HashMap<String, String>,
    /// The next number of an id made from it (Sphinx's `new_serialno`).
    serial: u32,
}

/// One entry of a glossary: its terms (content lines) and the lines of
/// its definition with their indentation.
struct Entry {
    terms: Vec<usize>,
    definition: Option<(Range<usize>, usize)>,
}

/// Sphinx's `Glossary`.
struct Glossary;

impl Directive for Glossary {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .option("sorted", OptionKind::Flag)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let lines = cx.content().to_vec();
        let mut messages = Vec::new();
        let entries = collect_entries(cx, &lines, &mut messages);
        let Some(glossary) = cx.new_element(NodeKind::Glossary) else {
            return Ok(messages);
        };
        let sorted = cx.option("sorted").is_some();
        cx.set_attr(glossary, "sorted", AttrValue::Bool(sorted));
        let Some(list) = cx.append_element(glossary, NodeKind::DefinitionList) else {
            return Ok(messages);
        };
        cx.add_class(list, "glossary");
        for entry in entries {
            let Some(item) = cx.append_element(list, NodeKind::DefinitionListItem) else {
                break;
            };
            let mut term_messages = Vec::new();
            for index in entry.terms {
                let line = lines.get(index).map_or("", String::as_str);
                let (text, classifier) = split_term_classifiers(line);
                let Some(term) = cx.append_element(item, NodeKind::Term) else {
                    break;
                };
                term_messages.extend(cx.parse_inline(term, text));
                make_glossary_term(cx, term, classifier, index);
            }
            for message in term_messages {
                cx.append_child(item, message);
            }
            let Some(definition) = cx.append_element(item, NodeKind::Definition) else {
                break;
            };
            if let Some((range, indent)) = entry.definition {
                cx.parse_lines(definition, range, indent);
            }
        }
        messages.push(glossary);
        Ok(messages)
    }
}

/// The entries of the glossary's content, with Sphinx's warnings about
/// its format.
fn collect_entries(
    cx: &mut DirectiveContext<'_>,
    lines: &[String],
    messages: &mut Vec<NodeId>,
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut in_definition = true;
    let mut in_comment = false;
    let mut was_empty = true;
    let mut indent = 0;
    let mut warn = |cx: &mut DirectiveContext<'_>, message: &str, index: usize| {
        messages.extend(cx.content_system_message(Level::Warning, message, index));
    };
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            was_empty = true;
            continue;
        }
        if !line.starts_with(char::is_whitespace) {
            // A term, or a comment.
            if line.starts_with(".. ") {
                in_comment = true;
                continue;
            }
            in_comment = false;
            if in_definition {
                if !was_empty {
                    warn(cx, "glossary term must be preceded by empty line", index);
                }
                entries.push(Entry {
                    terms: vec![index],
                    definition: None,
                });
                in_definition = false;
            } else {
                if was_empty {
                    warn(
                        cx,
                        "glossary terms must not be separated by empty lines",
                        index,
                    );
                }
                match entries.last_mut() {
                    Some(entry) => entry.terms.push(index),
                    None => warn(
                        cx,
                        "glossary seems to be misformatted, check indentation",
                        index,
                    ),
                }
            }
        } else if !in_comment {
            if !in_definition {
                // The first line of a definition sets its indentation.
                in_definition = true;
                indent = line.chars().take_while(|c| c.is_whitespace()).count();
            }
            match entries.last_mut() {
                Some(entry) => {
                    let start = entry.definition.as_ref().map_or(index, |(r, _)| r.start);
                    entry.definition = Some((start..index + 1, indent));
                }
                None => warn(
                    cx,
                    "glossary seems to be misformatted, check indentation",
                    index,
                ),
            }
        }
        was_empty = false;
    }
    entries
}

/// `split_term_classifiers`: the term and its first classifier, which
/// `' +: +'` separates.
fn split_term_classifiers(line: &str) -> (&str, Option<&str>) {
    let mut search = 0;
    while let Some(at) = line.get(search..).and_then(|rest| rest.find(':')) {
        let colon = search + at;
        let before = line.get(..colon).unwrap_or_default();
        let after = line.get(colon + 1..).unwrap_or_default();
        let term = before.trim_end_matches(' ');
        if term.len() < before.len() && after.starts_with(' ') {
            let rest = after.trim_start_matches(' ');
            let classifier = match find_separator(rest) {
                Some((end, _)) => rest.get(..end).unwrap_or_default(),
                None => rest,
            };
            return (term, Some(classifier));
        }
        search = colon + 1;
    }
    (line, None)
}

/// The start and end of the next `' +: +'` in `text`.
fn find_separator(text: &str) -> Option<(usize, usize)> {
    let mut search = 0;
    while let Some(at) = text.get(search..).and_then(|rest| rest.find(':')) {
        let colon = search + at;
        let before = text.get(..colon).unwrap_or_default();
        let after = text.get(colon + 1..).unwrap_or_default();
        let start = before.trim_end_matches(' ').len();
        if start < colon && after.starts_with(' ') {
            let end = colon + 1 + (after.len() - after.trim_start_matches(' ').len());
            return Some((start, end));
        }
        search = colon + 1;
    }
    None
}

/// `make_glossary_term`: gives the term an id and an index entry, and
/// notes it for `:term:`.
fn make_glossary_term(
    cx: &mut DirectiveContext<'_>,
    term: NodeId,
    classifier: Option<&str>,
    line: usize,
) {
    let text = astext(cx.document(), term);
    // Sphinx's `make_id(env, document, 'term', text)`.
    let mut id = Some(sphinx_make_id(&format!("term-{text}"))).filter(|id| id != "term");
    while id
        .as_deref()
        .is_none_or(|id| cx.document().element_with_id(id).is_some())
    {
        let serial = cx.with_data(|terms: &mut Terms| {
            let serial = terms.serial;
            terms.serial += 1;
            serial
        });
        id = Some(format!("term-{serial}"));
    }
    let id = id.unwrap_or_default();
    cx.set_attr(term, "ids", AttrValue::List(vec![id.clone()]));
    cx.set_id(term);
    let duplicate = cx.with_data(|terms: &mut Terms| {
        let duplicate = terms.exact.insert(text.clone(), id.clone()).is_some();
        terms.lower.insert(text.to_lowercase(), id.clone());
        duplicate
    });
    if duplicate {
        // Sphinx names the other document; here it is this one.
        let message =
            format!("duplicate term description of {text}, other instance in this document");
        cx.content_diagnostic(Level::Warning, &message, line);
    }
    let Some(index) = cx.append_element(term, NodeKind::Index) else {
        return;
    };
    let key = classifier.map_or_else(|| "None".to_owned(), repr);
    let entry = format!("['single', {}, {}, 'main', {key}]", repr(&text), repr(&id));
    cx.set_attr(index, "entries", AttrValue::List(vec![entry]));
}

/// The text of `id` and its descendants.
pub(crate) fn astext(doc: &Document, id: NodeId) -> String {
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

/// Sphinx's `GlossarySorter`: sorts the entries of sorted glossaries by
/// their first term, lowercased.
struct GlossarySorter;

impl DocumentTransform for GlossarySorter {
    fn priority(&self) -> u32 {
        500
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut lists = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get(id) else {
                continue;
            };
            if node.kind() == NodeKind::Glossary
                && matches!(node.attr("sorted"), Some(AttrValue::Bool(true)))
                && let Some(list) = doc.children(id).next()
            {
                lists.push(list);
            }
            stack.extend(doc.children(id));
        }
        for list in lists {
            let doc = cx.document();
            let mut items: Vec<(String, NodeId)> = doc
                .children(list)
                .map(|item| {
                    let first = doc.children(item).next().map(|t| astext(doc, t));
                    (sort_key(&first.unwrap_or_default().to_lowercase()), item)
                })
                .collect();
            items.sort_by(|a, b| a.0.cmp(&b.0));
            for (_, item) in &items {
                cx.remove(*item);
            }
            for (_, item) in items {
                cx.append_child(list, item);
            }
        }
    }
}

/// An approximation of Python's `unicodedata.normalize('NFD', text)` for
/// sorting: letters with diacritics become their base letters, followed by
/// a combining mark.
fn sort_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    for c in text.chars() {
        let folded = ascii_fold(c);
        if c.is_ascii() || folded.is_empty() {
            key.push(c);
        } else {
            key.push_str(&folded);
            key.push('\u{300}');
        }
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifiers() {
        assert_eq!(split_term_classifiers("term"), ("term", None));
        assert_eq!(
            split_term_classifiers("term : one : two"),
            ("term", Some("one"))
        );
        assert_eq!(split_term_classifiers("a:b : c"), ("a:b", Some("c")));
        assert_eq!(split_term_classifiers("a :b"), ("a :b", None));
    }

    #[test]
    fn sort_keys() {
        assert!(sort_key("é") < sort_key("f"));
        assert!(sort_key("ea") < sort_key("é"));
    }
}
