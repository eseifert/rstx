// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `toctree` directive (`directives/other.py`) and its resolution
//! for the document it is in (`environment/adapters/toctree.py`).
//!
//! rstx knows no other documents: an entry for one is resolved by the
//! host's [`XrefResolver`](rstx_core::XrefResolver) as a `:doc:`
//! reference, else left out with Sphinx's warning. The entries do not list
//! the sections of the documents, which only the host knows.

use rstx_core::__private::repr;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, Extensions,
    OptionKind, OptionValue, TransformContext,
};
use rstx_core::{AttrValue, Document, Level, NodeId, NodeKind, Span, XrefRequest};

/// Registers the directive and the transform.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("toctree", TocTree);
    extensions.add_transform(ResolveTocTrees);
}

/// An entry of a toctree: its title, if given, and its reference (a
/// document, `self` or a URL).
type Entry = (Option<String>, String);

/// The entries of the document's toctrees, by toctree.
#[derive(Default)]
struct Entries(Vec<(NodeId, Vec<Entry>)>);

/// Sphinx's `TocTree`: a `toctree` with the entries of the content, in a
/// `toctree-wrapper` compound.
struct TocTree;

impl Directive for TocTree {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .option("maxdepth", OptionKind::Int)
            .option("name", OptionKind::Unchanged)
            .option("class", OptionKind::Class)
            .option("caption", OptionKind::UnchangedRequired)
            .option("glob", OptionKind::Flag)
            .option("hidden", OptionKind::Flag)
            .option("includehidden", OptionKind::Flag)
            .option("numbered", OptionKind::Unchanged)
            .option("titlesonly", OptionKind::Flag)
            .option("reversed", OptionKind::Flag)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let flag = |cx: &DirectiveContext<'_>, name| cx.option(name).is_some();
        let (glob, reversed) = (flag(cx, "glob"), flag(cx, "reversed"));
        let mut entries: Vec<Entry> = Vec::new();
        for (index, line) in cx.content().to_vec().into_iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let explicit = explicit_title(&line);
            let url = is_url(&line);
            if glob && explicit.is_none() && !url && line.contains(['*', '?', '[']) {
                // rstx knows no documents for the pattern to match.
                let message = format!(
                    "toctree glob pattern {} didn't match any documents",
                    repr(&line)
                );
                cx.content_diagnostic(Level::Warning, &message, index);
                continue;
            }
            let (title, reference) = match explicit {
                Some((title, reference)) => (Some(title.to_owned()), reference.to_owned()),
                None => (None, line.clone()),
            };
            // Suffixes are removed for backward compatibility.
            let reference = if url || reference == "self" {
                reference
            } else {
                reference
                    .strip_suffix(".rst")
                    .map_or(reference.clone(), str::to_owned)
            };
            entries.push((title, reference));
        }
        if reversed {
            entries.reverse();
        }
        let (Some(wrapper), Some(toctree)) = (
            cx.new_element(NodeKind::Compound),
            cx.new_element(NodeKind::Toctree),
        ) else {
            return Ok(Vec::new());
        };
        cx.add_class(wrapper, "toctree-wrapper");
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(wrapper, &class);
            }
        }
        let shown: Vec<String> = entries
            .iter()
            .map(|(title, reference)| {
                let title = title.as_deref().map_or_else(|| "None".to_owned(), repr);
                format!("({title}, {})", repr(reference))
            })
            .collect();
        cx.set_attr(toctree, "entries", AttrValue::List(shown));
        let maxdepth = match cx.option("maxdepth") {
            Some(OptionValue::Int(n)) => *n,
            _ => -1,
        };
        cx.set_attr(toctree, "maxdepth", AttrValue::Int(maxdepth));
        if let Some(OptionValue::Str(caption)) = cx.option("caption") {
            let caption = caption.clone();
            cx.set_attr(toctree, "caption", AttrValue::Str(caption));
        }
        for name in ["glob", "hidden", "includehidden", "titlesonly"] {
            let value = flag(cx, name);
            cx.set_attr(toctree, name, AttrValue::Bool(value));
        }
        cx.append_child(wrapper, toctree);
        cx.add_name(wrapper);
        cx.with_data(|all: &mut Entries| all.0.push((toctree, entries)));
        Ok(vec![wrapper])
    }
}

/// `explicit_title_re`: the title and target of `title <target>`.
fn explicit_title(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_suffix('>')?;
    let open = rest.char_indices().skip(1).find(|&(_, c)| c == '<')?.0;
    let title = rest.get(..open)?.trim_end();
    let title = if title.is_empty() {
        rest.get(..open)?
    } else {
        title
    };
    Some((title, rest.get(open + 1..)?))
}

/// `url_re`: `scheme://...`.
fn is_url(text: &str) -> bool {
    text.find("://").is_some_and(|i| i > 0)
}

/// Resolves the toctrees as Sphinx does for the page of the document.
struct ResolveTocTrees;

impl DocumentTransform for ResolveTocTrees {
    /// With the resolution of cross-references, as Sphinx writes a page.
    fn priority(&self) -> u32 {
        905
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let all = cx.with_data(|all: &mut Entries| std::mem::take(&mut all.0));
        let title = document_title(cx.document());
        for (toctree, entries) in all {
            resolve(cx, toctree, &entries, title.as_deref());
        }
    }
}

/// The title of the document (Sphinx's `env.titles`).
fn document_title(doc: &Document) -> Option<String> {
    let root = doc.root();
    let mut candidates = doc.children(root);
    let first = doc.children(root).next()?;
    let title = match doc.get(first)?.kind() {
        NodeKind::Title => first,
        _ => candidates
            .find(|&c| doc.get(c).is_some_and(|n| n.kind() == NodeKind::Section))
            .and_then(|section| doc.children(section).next())?,
    };
    Some(astext(doc, title))
}

/// The text of `id` and its descendants.
fn astext(doc: &Document, id: NodeId) -> String {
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

/// What an entry links to: the URI, whether it is the document itself,
/// and the text.
struct Link {
    uri: String,
    internal: bool,
    current: bool,
    text: String,
}

/// Resolves one toctree (`_resolve_toctree`): replaces it with a
/// `compact_paragraph` of its caption and a bullet list of its entries,
/// or removes it if it is hidden or none is left.
fn resolve(cx: &mut TransformContext<'_>, toctree: NodeId, entries: &[Entry], title: Option<&str>) {
    let doc = cx.document();
    let Some(node) = doc.get(toctree) else {
        return;
    };
    let span = node.span();
    let hidden = matches!(node.attr("hidden"), Some(AttrValue::Bool(true)));
    let caption = match node.attr("caption") {
        Some(AttrValue::Str(caption)) => Some(caption.clone()),
        _ => None,
    };
    let mut links = Vec::new();
    if !hidden {
        for (entry_title, reference) in entries {
            if let Some(link) = link(cx, toctree, entry_title.as_deref(), reference, title) {
                links.push(link);
            }
        }
    }
    if links.is_empty() {
        cx.remove(toctree);
        return;
    }
    let Some(root) = build(cx, &links, caption.as_deref(), span) else {
        return;
    };
    cx.replace(toctree, &[root]);
}

/// The link of an entry, or `None` (with Sphinx's warning) for a document
/// the host does not know.
fn link(
    cx: &mut TransformContext<'_>,
    toctree: NodeId,
    title: Option<&str>,
    reference: &str,
    document_title: Option<&str>,
) -> Option<Link> {
    if is_url(reference) {
        return Some(Link {
            uri: reference.to_owned(),
            internal: false,
            current: false,
            text: title.unwrap_or(reference).to_owned(),
        });
    }
    if reference == "self" {
        return Some(Link {
            uri: String::new(),
            internal: true,
            current: true,
            text: title.or(document_title).unwrap_or_default().to_owned(),
        });
    }
    let mut request = XrefRequest::new("std", "doc", reference);
    request.title = title;
    if let Some(found) = cx.resolve_xref(&request) {
        let text = title
            .map(str::to_owned)
            .or(found.title)
            .unwrap_or_else(|| reference.to_owned());
        return Some(Link {
            uri: found.uri,
            internal: true,
            current: false,
            text,
        });
    }
    let message = format!(
        "toctree contains reference to nonexisting document {}",
        repr(reference)
    );
    cx.diagnostic(Level::Warning, &message, toctree);
    None
}

/// The resolved toctree, with Sphinx's classes (`_toctree_add_classes`).
fn build(
    cx: &mut TransformContext<'_>,
    links: &[Link],
    caption: Option<&str>,
    span: Span,
) -> Option<NodeId> {
    let root = cx.new_element(NodeKind::CompactParagraph, span)?;
    cx.set_attr(root, "toctree", AttrValue::Bool(true));
    if let Some(caption) = caption {
        let title = cx.new_element(NodeKind::Title, span)?;
        let text = cx.new_text(caption, span)?;
        cx.append_child(title, text);
        cx.append_child(root, title);
    }
    let list = cx.new_element(NodeKind::BulletList, span)?;
    cx.append_child(root, list);
    // The classes of the branches to the current document: Sphinx adds
    // `current` once for each.
    let mut branch: Vec<String> = Vec::new();
    for link in links {
        let item = cx.new_element(NodeKind::ListItem, span)?;
        let paragraph = cx.new_element(NodeKind::CompactParagraph, span)?;
        let reference = cx.new_element(NodeKind::Reference, span)?;
        let text = cx.new_text(&link.text, span)?;
        cx.append_child(reference, text);
        cx.set_attr(reference, "anchorname", AttrValue::Str(String::new()));
        cx.set_attr(reference, "internal", AttrValue::Bool(link.internal));
        cx.set_attr(reference, "refuri", AttrValue::Str(link.uri.clone()));
        let mut classes = vec!["toctree-l1".to_owned()];
        if link.current {
            classes.push("current".to_owned());
            branch.push("current".to_owned());
            cx.add_class(reference, "current");
            for node in [reference, paragraph, item] {
                cx.set_attr(node, "iscurrent", AttrValue::Bool(true));
            }
        }
        cx.set_attr(item, "classes", AttrValue::List(classes.clone()));
        cx.set_attr(paragraph, "classes", AttrValue::List(classes));
        cx.append_child(paragraph, reference);
        cx.append_child(item, paragraph);
        cx.append_child(list, item);
    }
    if !branch.is_empty() {
        for node in [list, root] {
            cx.set_attr(node, "classes", AttrValue::List(branch.clone()));
            cx.set_attr(node, "iscurrent", AttrValue::Bool(true));
        }
    }
    Some(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries() {
        assert_eq!(explicit_title("Usage <usage>"), Some(("Usage", "usage")));
        assert_eq!(explicit_title("<x>"), None);
        assert!(is_url("https://example.org"));
        assert!(!is_url("intro"));
    }
}
