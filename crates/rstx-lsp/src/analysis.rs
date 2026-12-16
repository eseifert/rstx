// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The language features over a parsed document: diagnostics, the outline,
//! folding ranges, and definitions and hovers of references.

use lsp_types::{
    Diagnostic, DiagnosticSeverity, DocumentSymbol, FoldingRange, FoldingRangeKind, Range,
    SymbolKind,
};
use rstx::{AttrValue, Document, Level, Node, NodeId, NodeKind};

use rstx::hash::HashMap;

use crate::index::LineIndex;

/// A parsed document with its text and line index.
pub(crate) struct Analysis {
    pub(crate) text: String,
    pub(crate) doc: Document,
    pub(crate) index: LineIndex,
}

/// The lowest level of the diagnostics that are reported, and how.
fn severity(level: Level) -> Option<DiagnosticSeverity> {
    Some(match level {
        Level::Severe | Level::Error => DiagnosticSeverity::ERROR,
        Level::Warning => DiagnosticSeverity::WARNING,
        Level::Info => DiagnosticSeverity::HINT,
        _ => return None,
    })
}

fn kind(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(Node::kind)
}

fn names(doc: &Document, id: NodeId) -> &[String] {
    match doc.get(id).and_then(|n| n.attr("names")) {
        Some(AttrValue::List(names)) => names,
        _ => &[],
    }
}

fn str_attr<'a>(doc: &'a Document, id: NodeId, name: &str) -> Option<&'a str> {
    match doc.get(id)?.attr(name)? {
        AttrValue::Str(s) => Some(s),
        _ => None,
    }
}

/// The text of a node and its descendants.
pub(crate) fn astext(doc: &Document, id: NodeId) -> String {
    let Some(node) = doc.get(id) else {
        return String::new();
    };
    if let Some(text) = node.text() {
        return text.to_owned();
    }
    doc.children(id).map(|c| astext(doc, c)).collect()
}

/// docutils' `fully_normalize_name`: lowercase, whitespace collapsed.
pub(crate) fn normalize_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The nodes of the document in pre-order (with an explicit stack).
fn nodes(doc: &Document) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        out.push(id);
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

/// The end of node `id`'s source in [`Analysis::extent_ends`].
fn extent(ends: &[usize], id: NodeId) -> usize {
    ends.get(id.as_u32() as usize).copied().unwrap_or(0)
}

/// The kinds of reference nodes.
const REFERENCES: &[NodeKind] = &[
    NodeKind::Reference,
    NodeKind::FootnoteReference,
    NodeKind::CitationReference,
];

/// The kinds of nodes references lead to.
const DEFINITIONS: &[NodeKind] = &[
    NodeKind::Target,
    NodeKind::Section,
    NodeKind::Footnote,
    NodeKind::Citation,
    NodeKind::SubstitutionDefinition,
];

/// What a reference under the cursor refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reference {
    /// A hyperlink reference (`name_` or `` `phrase`_ ``), by name.
    Name(String),
    /// A footnote or citation reference (`[label]_`), by label.
    Label(String),
    /// A substitution reference (`|name|`), by name.
    Substitution(String),
}

/// Whether `c` may be part of a simple reference name (`word_`).
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '.' | '_' | '+' | ':')
}

/// The reference that covers byte column `column` of `line`, if any.
pub(crate) fn reference_at(line: &str, column: usize) -> Option<(Reference, usize, usize)> {
    let mut found = Vec::new();
    let bytes = line.as_bytes();
    // `` `phrase`_ `` and `` `phrase`__ ``, possibly with an embedded
    // `<alias_>` or URI.
    let ticks: Vec<usize> = line.match_indices('`').map(|(i, _)| i).collect();
    for pair in ticks.chunks(2) {
        if let [open, close] = *pair
            && bytes.get(close + 1) == Some(&b'_')
        {
            let inner = line.get(open + 1..close).unwrap_or_default();
            let end = close
                + if bytes.get(close + 2) == Some(&b'_') {
                    3
                } else {
                    2
                };
            let name = match (inner.rfind('<'), inner.ends_with('>')) {
                (Some(lt), true) => {
                    let target = inner.get(lt + 1..inner.len() - 1).unwrap_or_default();
                    match target.strip_suffix('_') {
                        Some(alias) => alias.to_owned(),
                        None => continue,
                    }
                }
                _ => inner.to_owned(),
            };
            found.push((Reference::Name(name), open, end));
        }
    }
    // `[label]_`.
    for (open, _) in line.match_indices('[') {
        if let Some(close) = line.get(open..).and_then(|r| r.find("]_")) {
            let label = line.get(open + 1..open + close).unwrap_or_default();
            if !label.is_empty() && !label.contains(char::is_whitespace) {
                found.push((Reference::Label(label.to_owned()), open, open + close + 2));
            }
        }
    }
    // `|name|`, possibly followed by `_` or `__`.
    let bars: Vec<usize> = line.match_indices('|').map(|(i, _)| i).collect();
    for pair in bars.chunks(2) {
        if let [open, close] = *pair {
            let name = line.get(open + 1..close).unwrap_or_default();
            if !name.trim().is_empty() && !name.starts_with(' ') {
                found.push((Reference::Substitution(name.to_owned()), open, close + 1));
            }
        }
    }
    // `word_`.
    let mut start = None;
    for (i, c) in line
        .char_indices()
        .chain(std::iter::once((line.len(), ' ')))
    {
        if is_name_char(c) {
            start.get_or_insert(i);
            continue;
        }
        if let Some(s) = start.take() {
            let word = line.get(s..i).unwrap_or_default();
            let prev = line.get(..s).and_then(|p| p.chars().next_back());
            if let Some(name) = word.strip_suffix('_')
                && !name.is_empty()
                && !name.ends_with('_')
                && !matches!(prev, Some('`' | '|' | ']' | '<'))
            {
                found.push((Reference::Name(name.to_owned()), s, i));
            }
        }
    }
    found
        .into_iter()
        .filter(|&(_, s, e)| s <= column && column <= e)
        .min_by_key(|&(_, s, e)| e - s)
}

/// What reference nodes lead to, found in constant time: the same as
/// [`Analysis::target_of`], which looks through all nodes and so took
/// time quadratic in their number when called for each reference.
struct Targets<'a> {
    /// The first node with each id.
    ids: HashMap<&'a str, NodeId>,
    /// The first explicit target with each normalised name.
    explicit: HashMap<String, NodeId>,
    /// The first section, footnote or citation with each normalised name.
    implicit: HashMap<String, NodeId>,
}

impl<'a> Targets<'a> {
    fn new(doc: &'a Document) -> Self {
        let mut targets = Targets {
            ids: HashMap::default(),
            explicit: HashMap::default(),
            implicit: HashMap::default(),
        };
        for id in nodes(doc) {
            if let Some(AttrValue::List(ids)) = doc.get(id).and_then(|n| n.attr("ids")) {
                for name in ids {
                    targets.ids.entry(name).or_insert(id);
                }
            }
            let map = match kind(doc, id) {
                Some(NodeKind::Target) => &mut targets.explicit,
                Some(NodeKind::Section | NodeKind::Footnote | NodeKind::Citation) => {
                    &mut targets.implicit
                }
                _ => continue,
            };
            for name in names(doc, id) {
                map.entry(normalize_name(name)).or_insert(id);
            }
        }
        targets
    }

    /// The node `reference` leads to.
    fn target_of(&self, doc: &Document, reference: NodeId) -> Option<NodeId> {
        if let Some(refid) = str_attr(doc, reference, "refid") {
            return self.ids.get(refid).copied();
        }
        let name =
            str_attr(doc, reference, "name").or_else(|| str_attr(doc, reference, "refname"))?;
        let wanted = normalize_name(name);
        self.explicit
            .get(&wanted)
            .or_else(|| self.implicit.get(&wanted))
            .copied()
    }
}

/// Where a reference leads: the defining node.
pub(crate) fn definition(doc: &Document, reference: &Reference) -> Option<NodeId> {
    let all = nodes(doc);
    let named = |wanted: &str, kinds: &[NodeKind]| {
        all.iter().copied().find(|&id| {
            kind(doc, id).is_some_and(|k| kinds.contains(&k))
                && names(doc, id).iter().any(|n| normalize_name(n) == wanted)
        })
    };
    match reference {
        Reference::Name(name) => {
            let wanted = normalize_name(name);
            // An explicit target first, then what has the name implicitly.
            named(&wanted, &[NodeKind::Target]).or_else(|| {
                named(
                    &wanted,
                    &[NodeKind::Section, NodeKind::Footnote, NodeKind::Citation],
                )
            })
        }
        Reference::Label(label) => {
            let wanted = normalize_name(label.trim_start_matches('#'));
            named(&wanted, &[NodeKind::Footnote, NodeKind::Citation])
        }
        Reference::Substitution(name) => {
            let exact = all.iter().copied().find(|&id| {
                kind(doc, id) == Some(NodeKind::SubstitutionDefinition)
                    && names(doc, id).iter().any(|n| n == name.trim())
            });
            exact.or_else(|| named(&normalize_name(name), &[NodeKind::SubstitutionDefinition]))
        }
    }
}

impl Analysis {
    /// The range of a node's span.
    pub(crate) fn node_range(&self, id: NodeId) -> Range {
        let span = self.doc.get(id).map(Node::span).unwrap_or_default();
        self.index.range(&self.text, span.start, span.end)
    }

    /// The end of each node's source, including its descendants (sections
    /// span only their title), by node id. Computed in one pass, children
    /// before their parents: walking the subtree of each node took time
    /// proportional to the nodes times the depth of the tree.
    fn extent_ends(&self) -> Vec<usize> {
        let mut ends = vec![0; self.doc.len()];
        for id in nodes(&self.doc).into_iter().rev() {
            let Some(node) = self.doc.get(id) else {
                continue;
            };
            let end = extent(&ends, id).max(node.span().end);
            if let Some(slot) = ends.get_mut(id.as_u32() as usize) {
                *slot = end;
            }
            if let Some(slot) = node
                .parent()
                .and_then(|parent| ends.get_mut(parent.as_u32() as usize))
            {
                *slot = (*slot).max(end);
            }
        }
        ends
    }

    /// The diagnostics of the document: with `max` above 0, at most that
    /// many, the most severe ones, followed by one that says how many more
    /// there are. A hostile document can have hundreds of thousands, which
    /// made a message of over 100 MB that clients struggle to show.
    pub(crate) fn diagnostics(&self, max: usize) -> Vec<Diagnostic> {
        let all = self.doc.diagnostics();
        let mut reported: Vec<usize> = (0..all.len())
            .filter(|&i| all.get(i).and_then(|d| severity(d.level)).is_some())
            .collect();
        let hidden = reported.len().saturating_sub(max);
        if max > 0 && hidden > 0 {
            // The most severe ones, in source order.
            reported.sort_by_key(|&i| std::cmp::Reverse(all.get(i).map(|d| d.level)));
            reported.truncate(max);
            reported.sort_unstable();
        }
        let mut out: Vec<Diagnostic> = reported
            .into_iter()
            .filter_map(|i| self.diagnostic(all.get(i)?))
            .collect();
        if max > 0 && hidden > 0 {
            out.push(Diagnostic {
                range: Range::default(),
                severity: Some(DiagnosticSeverity::INFORMATION),
                source: Some("rstx".to_owned()),
                message: format!(
                    "{hidden} more problems are not shown (at most {max} are); \
                     `rstx check` reports all of them."
                ),
                ..Diagnostic::default()
            });
        }
        out
    }

    /// A diagnostic for the client, if its level is reported.
    fn diagnostic(&self, d: &rstx::Diagnostic) -> Option<Diagnostic> {
        let severity = severity(d.level)?;
        let mut range = self.index.range(&self.text, d.span.start, d.span.end);
        if d.span.start == d.span.end
            && d.span.start == 0
            && let Some(line) = d.line.and_then(|l| l.checked_sub(1))
            && d.source.is_none()
        {
            let (start, end) = self.index.line_range(&self.text, line);
            range = self.index.range(&self.text, start, end);
        }
        let message = match &d.source {
            Some(file) => match d.line {
                Some(line) => format!("{file}, line {line}: {}", d.message),
                None => format!("{file}: {}", d.message),
            },
            None => d.message.clone(),
        };
        Some(Diagnostic {
            range,
            severity: Some(severity),
            source: Some("rstx".to_owned()),
            message,
            ..Diagnostic::default()
        })
    }

    /// The outline: the document title and the sections, nested.
    pub(crate) fn symbols(&self) -> Vec<DocumentSymbol> {
        let root = self.doc.root();
        let ends = self.extent_ends();
        let sections = self.section_symbols(root, &ends);
        let title = self
            .doc
            .children(root)
            .find(|&c| kind(&self.doc, c) == Some(NodeKind::Title));
        match title {
            Some(title) => {
                let selection = self.node_range(title);
                let end = extent(&ends, root);
                let start = self.doc.get(title).map_or(0, |n| n.span().start);
                vec![symbol(
                    astext(&self.doc, title),
                    self.index.range(&self.text, start, end),
                    selection,
                    sections,
                )]
            }
            None => sections,
        }
    }

    fn section_symbols(&self, parent: NodeId, ends: &[usize]) -> Vec<DocumentSymbol> {
        let mut out = Vec::new();
        for section in self.doc.children(parent) {
            if kind(&self.doc, section) != Some(NodeKind::Section) {
                continue;
            }
            let Some(title) = self
                .doc
                .children(section)
                .find(|&c| kind(&self.doc, c) == Some(NodeKind::Title))
            else {
                continue;
            };
            let start = self.doc.get(section).map_or(0, |n| n.span().start);
            let range = self.index.range(&self.text, start, extent(ends, section));
            out.push(symbol(
                astext(&self.doc, title).replace('\n', " "),
                range,
                self.node_range(title),
                self.section_symbols(section, ends),
            ));
        }
        out
    }

    /// Folding ranges of sections and multi-line blocks.
    pub(crate) fn folding_ranges(&self) -> Vec<FoldingRange> {
        use NodeKind as K;
        let mut out = Vec::new();
        let ends = self.extent_ends();
        for id in nodes(&self.doc) {
            let Some(k) = kind(&self.doc, id) else {
                continue;
            };
            let foldable = matches!(
                k,
                K::Section
                    | K::LiteralBlock
                    | K::DoctestBlock
                    | K::MathBlock
                    | K::Comment
                    | K::Table
                    | K::BulletList
                    | K::EnumeratedList
                    | K::DefinitionList
                    | K::FieldList
                    | K::OptionList
                    | K::BlockQuote
                    | K::LineBlock
                    | K::Topic
                    | K::Sidebar
                    | K::Footnote
                    | K::Citation
                    | K::Container
                    | K::Figure
                    | K::Admonition
                    | K::Attention
                    | K::Caution
                    | K::Danger
                    | K::Error
                    | K::Hint
                    | K::Important
                    | K::Note
                    | K::Tip
                    | K::Warning
            );
            if !foldable {
                continue;
            }
            let Some(node) = self.doc.get(id) else {
                continue;
            };
            let start = self.index.line(node.span().start);
            let end_offset = extent(&ends, id);
            let end = self
                .index
                .line(end_offset.saturating_sub(1).max(node.span().start));
            if end > start {
                out.push(FoldingRange {
                    start_line: u32::try_from(start).unwrap_or(u32::MAX),
                    end_line: u32::try_from(end).unwrap_or(u32::MAX),
                    kind: (k == K::Comment).then_some(FoldingRangeKind::Comment),
                    ..FoldingRange::default()
                });
            }
        }
        out
    }

    /// The reference at byte offset `offset`, with its byte range.
    pub(crate) fn reference_at(&self, offset: usize) -> Option<(Reference, usize, usize)> {
        let line = self.index.line(offset);
        let (start, end) = self.index.line_range(&self.text, line);
        let text = self.text.get(start..end)?;
        let (reference, s, e) = reference_at(text, offset.saturating_sub(start))?;
        Some((reference, start + s, start + e))
    }

    /// The innermost node of one of `kinds` whose span contains `offset`.
    fn node_at(&self, offset: usize, kinds: &[NodeKind]) -> Option<NodeId> {
        nodes(&self.doc)
            .into_iter()
            .filter(|&id| kind(&self.doc, id).is_some_and(|k| kinds.contains(&k)))
            .filter_map(|id| {
                let span = self.doc.get(id)?.span();
                (span.start <= offset && offset <= span.end && span.start < span.end)
                    .then_some((span.end - span.start, id))
            })
            .min()
            .map(|(_, id)| id)
    }

    /// The node a reference node leads to: the element with its `refid`,
    /// or the explicit target named like it (external links).
    fn target_of(&self, reference: NodeId) -> Option<NodeId> {
        let doc = &self.doc;
        if let Some(refid) = str_attr(doc, reference, "refid") {
            return nodes(doc).into_iter().find(|&id| {
                match doc.get(id).and_then(|n| n.attr("ids")) {
                    Some(AttrValue::List(ids)) => ids.iter().any(|i| i == refid),
                    _ => false,
                }
            });
        }
        let name =
            str_attr(doc, reference, "name").or_else(|| str_attr(doc, reference, "refname"))?;
        definition(doc, &Reference::Name(name.to_owned()))
    }

    /// The definition of the reference at `offset`: from the tree, or for
    /// what the transforms replaced (substitutions), from the line's text.
    /// Also the byte range of the reference.
    pub(crate) fn definition_at(&self, offset: usize) -> Option<(NodeId, usize, usize)> {
        if let Some(reference) = self.node_at(offset, REFERENCES)
            && let Some(target) = self.target_of(reference)
        {
            let span = self.doc.get(reference)?.span();
            return Some((target, span.start, span.end));
        }
        let (reference, start, end) = self.reference_at(offset)?;
        Some((definition(&self.doc, &reference)?, start, end))
    }

    /// The references to what is at `offset` (a reference, or a target,
    /// section, footnote or citation), and with `declaration` the
    /// definition itself: their spans.
    pub(crate) fn references(&self, offset: usize, declaration: bool) -> Vec<(usize, usize)> {
        let target = self
            .definition_at(offset)
            .map(|(t, ..)| t)
            .or_else(|| self.node_at(offset, DEFINITIONS));
        let Some(target) = target else {
            return Vec::new();
        };
        let targets = Targets::new(&self.doc);
        let mut out: Vec<(usize, usize)> = nodes(&self.doc)
            .into_iter()
            .filter(|&id| kind(&self.doc, id).is_some_and(|k| REFERENCES.contains(&k)))
            .filter(|&id| targets.target_of(&self.doc, id) == Some(target))
            .filter_map(|id| self.doc.get(id).map(|n| (n.span().start, n.span().end)))
            .collect();
        if declaration && let Some(n) = self.doc.get(target) {
            out.insert(0, (n.span().start, n.span().end));
        }
        out
    }

    /// The URI of the reference at `offset`, if it has one.
    pub(crate) fn link_at(&self, offset: usize) -> Option<String> {
        let reference = self.node_at(offset, &[NodeKind::Reference])?;
        str_attr(&self.doc, reference, "refuri").map(str::to_owned)
    }

    /// The external links of the document: spans and URLs.
    pub(crate) fn links(&self) -> Vec<(usize, usize, String)> {
        nodes(&self.doc)
            .into_iter()
            .filter(|&id| kind(&self.doc, id) == Some(NodeKind::Reference))
            .filter_map(|id| {
                let uri = str_attr(&self.doc, id, "refuri")?;
                let span = self.doc.get(id)?.span();
                let absolute = uri.split_once(':').is_some_and(|(scheme, _)| {
                    scheme.len() > 1
                        && scheme
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
                });
                absolute.then(|| (span.start, span.end, uri.to_owned()))
            })
            .collect()
    }

    /// A Markdown description of what `node` is, for hovers.
    pub(crate) fn describe(&self, node: NodeId) -> String {
        let doc = &self.doc;
        match kind(doc, node) {
            Some(NodeKind::Target) => {
                match (str_attr(doc, node, "refuri"), str_attr(doc, node, "refid")) {
                    (Some(uri), _) => format!("Link to <{uri}>"),
                    (None, Some(refid)) => format!("Target of `#{refid}`"),
                    _ => "Target".to_owned(),
                }
            }
            Some(NodeKind::Section) => {
                let title = doc
                    .children(node)
                    .find(|&c| kind(doc, c) == Some(NodeKind::Title))
                    .map(|t| astext(doc, t))
                    .unwrap_or_default();
                format!("Section **{}**", title.replace('\n', " "))
            }
            Some(NodeKind::Footnote | NodeKind::Citation) => {
                let text: Vec<String> = doc
                    .children(node)
                    .filter(|&c| kind(doc, c) != Some(NodeKind::Label))
                    .map(|c| astext(doc, c))
                    .collect();
                text.join("\n\n")
            }
            Some(NodeKind::SubstitutionDefinition) => {
                format!("Substitution: {}", astext(doc, node))
            }
            _ => String::new(),
        }
    }
}

#[allow(deprecated)] // `DocumentSymbol::deprecated` must be set.
fn symbol(
    name: String,
    range: Range,
    selection: Range,
    children: Vec<DocumentSymbol>,
) -> DocumentSymbol {
    DocumentSymbol {
        name: if name.trim().is_empty() {
            "(untitled)".to_owned()
        } else {
            name
        },
        detail: None,
        kind: SymbolKind::STRING,
        tags: None,
        deprecated: None,
        range,
        selection_range: selection,
        children: (!children.is_empty()).then_some(children),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analysis(text: &str) -> Analysis {
        let doc = rstx::parse(text, &rstx::ParseOptions::default()).unwrap();
        let index = LineIndex::new(text, crate::index::Encoding::Utf16);
        Analysis {
            text: text.to_owned(),
            doc,
            index,
        }
    }

    #[test]
    fn features_never_panic_on_random_documents() {
        // Pieces of markup that make references, targets, sections, blocks
        // and problems, joined at random (xorshift, so failures repeat).
        const PIECES: &[&str] = &[
            "\n",
            "\r\n",
            "\r",
            " ",
            "  ",
            "\t",
            "ä",
            "𝄞",
            "text",
            "*",
            "`",
            "_",
            "__",
            "|",
            "[#]_",
            "[1]_",
            "[*]",
            ".. ",
            ".. _a:",
            ".. [1] ",
            ".. |s| replace:: x",
            "::",
            ":ref:",
            ":ref:`",
            ":doc:`a <",
            "``",
            "   :",
            ".. image:: ",
            "- ",
            "1. ",
            "===",
            "---",
            "<http://e.org>`_",
            "a_",
            "`b <c_>`_",
            "\\",
            ".. note::",
            ":f: ",
            "| ",
            "+--+",
            "http://e.org/x",
            "x@y.org",
            "\u{a0}",
        ];
        let catalog = crate::completion::Catalog::new(&rstx::ParseOptions::default());
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };
        for _ in 0..150 {
            let mut text = String::new();
            for _ in 0..next() % 40 {
                text.push_str(PIECES[(next() % PIECES.len() as u64) as usize]);
            }
            for encoding in [crate::index::Encoding::Utf8, crate::index::Encoding::Utf16] {
                let doc = rstx::parse(&text, &rstx::ParseOptions::default()).unwrap();
                let index = LineIndex::new(&text, encoding);
                let a = Analysis {
                    text: text.clone(),
                    doc,
                    index,
                };
                let _ = (a.diagnostics(3), a.symbols(), a.folding_ranges(), a.links());
                let _ = crate::semantic::tokens(&a);
                let _ = crate::rename::edits(&a, "a", "b c");
                let edits =
                    rstx::formatter::edits(&a.doc, &rstx::formatter::FormatOptions::default());
                let _ = rstx::formatter::apply(&text, &edits);
                for offset in 0..=text.len() + 1 {
                    let position = a.index.position(&text, offset);
                    assert!(a.index.offset(&text, position) <= text.len(), "{text:?}");
                    let _ = a.reference_at(offset);
                    if let Some((node, ..)) = a.definition_at(offset) {
                        let _ = a.describe(node);
                    }
                    let _ = a.references(offset, true);
                    let _ = crate::completion::complete(&a, offset, &catalog, None, None);
                    let _ = crate::rename::label_at(&a, offset);
                }
            }
        }
    }

    #[test]
    fn diagnostics_are_capped() {
        // Hints for the duplicate titles, then warnings for the unmatched
        // `*`.
        let a = analysis("x\n=\n\nx\n=\n\nx\n=\n\n*a\n\n*b\n");
        let all = a.diagnostics(0);
        assert!(all.len() > 3, "{all:?}");
        let capped = a.diagnostics(2);
        assert_eq!(capped.len(), 3);
        // The most severe ones first, in source order, then the summary.
        let worst = all.iter().filter_map(|d| d.severity).min().unwrap();
        assert_eq!(capped[0].severity, Some(worst));
        assert!(capped[0].range.start <= capped[1].range.start);
        let hidden = all.len() - 2;
        assert!(
            capped[2]
                .message
                .starts_with(&format!("{hidden} more problems"))
        );
        assert_eq!(a.diagnostics(all.len()), all);
    }

    #[test]
    fn extents_include_descendants() {
        let a = analysis(
            "Title\n=====\n\n- a\n\n  - b\n\n    > c\n\n.. note:: x\n\n   y\n\nSub\n---\n\nz\n",
        );
        let ends = a.extent_ends();
        for id in nodes(&a.doc) {
            // The largest end of the node and its descendants, walked.
            let mut expected = 0;
            let mut stack = vec![id];
            while let Some(n) = stack.pop() {
                expected = expected.max(a.doc.get(n).unwrap().span().end);
                stack.extend(a.doc.children(n));
            }
            assert_eq!(extent(&ends, id), expected, "{id:?}");
        }
    }

    #[test]
    fn targets_agree_with_target_of() {
        let a = analysis(
            "Title\n=====\n\nSee a_, b_, `Title`_, [1]_, [c]_, d_, x_ and __.\n\n\
             .. _a: http://example.org\n.. _b:\n\nPara.\n\n\
             .. [1] One.\n.. [c] Cite.\n.. _d: a_\n__ http://example.org/anon\n\n\
             B\n-\n\n.. _b: http://example.org/dup\n",
        );
        let targets = Targets::new(&a.doc);
        let mut resolved = 0;
        for id in nodes(&a.doc) {
            if kind(&a.doc, id).is_some_and(|k| REFERENCES.contains(&k)) {
                let target = a.target_of(id);
                assert_eq!(targets.target_of(&a.doc, id), target, "{id:?}");
                resolved += usize::from(target.is_some());
            }
        }
        assert!(resolved >= 5, "{resolved}");
    }

    #[test]
    fn finds_references() {
        let at = reference_at;
        let line = "See `the target`_, word_, [#note]_, [1]_ and |sub| or `x <alias_>`_.";
        assert_eq!(
            at(line, 6),
            Some((Reference::Name("the target".into()), 4, 17))
        );
        assert_eq!(at(line, 21), Some((Reference::Name("word".into()), 19, 24)));
        assert_eq!(
            at(line, 28),
            Some((Reference::Label("#note".into()), 26, 34))
        );
        assert_eq!(at(line, 37), Some((Reference::Label("1".into()), 36, 40)));
        assert_eq!(
            at(line, 46),
            Some((Reference::Substitution("sub".into()), 45, 50))
        );
        assert_eq!(
            at(line, 57),
            Some((Reference::Name("alias".into()), 54, 67))
        );
        assert_eq!(at(line, 1), None);
        assert_eq!(at("`x <https://e.org>`_", 3), None);
    }
}
