// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Typst markup: a document that compiles with Typst's built-in functions
//! alone.
//!
//! The document starts with a short preamble that defines the functions
//! the body calls for elements Typst has no counterpart of (`rst-title`,
//! `rst-admonition`, `rst-topic`, `rst-sidebar`, `rst-rubric`,
//! `rst-citation`, `rst-system-message`), so that a template can redefine
//! them; with [`TypstOptions::preamble`] off, the body is written alone,
//! for a template that defines them. Sections become headings, footnotes
//! Typst's footnotes, tables of contents Typst's outlines, and the ids of
//! elements labels, which internal references link to. Code is written as
//! strings of `raw`, so that no indentation changes it. Math is written
//! as Typst math, converted from LaTeX as the HTML writer converts it to
//! `MathML`. What Typst cannot show (raw content in other formats) is
//! left out and reported.
//!
//! ```
//! let doc = rstx_core::parse("Hello, *world*!\n", &rstx_core::ParseOptions::default())?;
//! let typst = rstx_render::typst::to_string(&doc, &rstx_render::typst::TypstOptions::default());
//! assert!(typst.ends_with("Hello, #emph[world]!\n"));
//! # Ok::<(), rstx_core::InputError>(())
//! ```

use std::fmt::Write as _;

use rstx_core::hash::{HashMap, HashSet};
use rstx_core::{AttrValue, Diagnostic, Document, Level, Node, NodeId, NodeKind};

use crate::classes::{astext, is_text_element};
use crate::nodeset::NodeSet;

/// The options of the Typst writer.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TypstOptions {
    /// Start with the preamble that defines the `rst-*` functions the body
    /// calls, and turns off Typst's smart quotes (default true).
    pub preamble: bool,
}

impl Default for TypstOptions {
    fn default() -> Self {
        TypstOptions { preamble: true }
    }
}

/// A Typst document and what it cannot show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Typst {
    /// The document.
    pub text: String,
    /// Warnings about what the document leaves out.
    pub diagnostics: Vec<Diagnostic>,
}

/// Writes `doc` as Typst markup, with the writer's warnings.
pub fn convert(doc: &Document, opts: &TypstOptions) -> Typst {
    Writer::new(doc, opts).run()
}

/// Writes `doc` as Typst markup.
pub fn to_string(doc: &Document, opts: &TypstOptions) -> String {
    convert(doc, opts).text
}

/// The functions of the preamble.
const PREAMBLE: &str = r#"// The functions this document calls; a template may define its own.
#let rst-title(body) = align(center, block(below: 1.2em, text(size: 1.7em, weight: "bold", body)))
#let rst-subtitle(body) = align(center, block(below: 1.2em, text(size: 1.3em, body)))
#let rst-admonition(kind: "admonition", title: none, body) = block(
  width: 100%, inset: 8pt, radius: 3pt, stroke: 0.5pt + luma(150), fill: luma(245),
  { if title != none { strong(title); parbreak() }; body },
)
#let rst-topic(title: none, body) = block(width: 100%, inset: (y: 4pt), {
  if title != none { strong(title); parbreak() }; body
})
#let rst-sidebar(title: none, subtitle: none, body) = align(right, block(
  width: 40%, inset: 8pt, stroke: 0.5pt + luma(150), fill: luma(250), align(left, {
    if title != none { strong(title); parbreak() }
    if subtitle != none { emph(subtitle); parbreak() }
    body
  }),
))
#let rst-rubric(body) = block(above: 1.2em, below: 0.8em, text(weight: "bold", body))
#let rst-citation(label: none, body) = grid(columns: (auto, 1fr), column-gutter: 1em, [\[#label\]], body)
#let rst-system-message(kind: "", title: none, body) = block(
  width: 100%, inset: 8pt, stroke: 1pt + red, { strong(title); parbreak(); body },
)
#set smartquote(enabled: false)
"#;

/// The output of a node.
enum Out {
    /// Inline markup.
    Inline(String),
    /// Blocks of markup, separated by blank lines.
    Blocks(Vec<String>),
    /// Nothing.
    None,
}

/// A node being written, with the outputs of its children so far.
struct Frame {
    id: NodeId,
    children: Vec<NodeId>,
    next: usize,
    outs: Vec<(NodeId, Out)>,
}

struct Writer<'a> {
    doc: &'a Document,
    opts: &'a TypstOptions,
    diagnostics: Vec<Diagnostic>,
    /// The bodies of the footnotes that are referred to, by their first
    /// id.
    footnotes: HashMap<String, String>,
    /// The first id of the footnotes that are referred to, by each of
    /// their ids.
    footnote_ids: HashMap<String, String>,
    /// The other ids of the footnotes that are referred to, by their first.
    footnote_aliases: HashMap<String, Vec<String>>,
    /// The footnotes whose first reference has been written.
    footnotes_written: HashSet<String>,
    /// The section depth of each section.
    depth: HashMap<NodeId, usize>,
    /// The ids written as labels of headings, footnotes and figures.
    labelled: NodeSet,
    /// Decorations: the header and the footer.
    page: Vec<String>,
    /// Whether the bodies of footnotes are being written, whose references
    /// refer to footnotes written elsewhere.
    preparing: bool,
}

impl<'a> Writer<'a> {
    fn new(doc: &'a Document, opts: &'a TypstOptions) -> Self {
        Writer {
            doc,
            opts,
            diagnostics: Vec::new(),
            footnotes: HashMap::default(),
            footnote_ids: HashMap::default(),
            footnote_aliases: HashMap::default(),
            footnotes_written: HashSet::default(),
            depth: HashMap::default(),
            labelled: NodeSet::new(doc),
            page: Vec::new(),
            preparing: false,
        }
    }

    fn run(mut self) -> Typst {
        let root = self.doc.root();
        self.prepare(root);
        let out = self.render(root);
        let mut text = String::new();
        if self.opts.preamble {
            text.push_str(PREAMBLE);
        }
        text.push_str(&self.document_settings(root));
        for line in std::mem::take(&mut self.page) {
            text.push_str(&line);
            text.push('\n');
        }
        let blocks = match out {
            Out::Blocks(blocks) => blocks,
            Out::Inline(s) => vec![s],
            Out::None => Vec::new(),
        };
        if !text.is_empty() && !blocks.is_empty() {
            text.push('\n');
        }
        text.push_str(&blocks.join("\n\n"));
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        Typst {
            text,
            diagnostics: self.diagnostics,
        }
    }

    /// Section depths, and the bodies of footnotes that are referred to.
    fn prepare(&mut self, root: NodeId) {
        let mut stack = vec![(root, 0, false)];
        let mut referred = HashSet::default();
        let mut footnotes = Vec::new();
        while let Some((id, depth, in_footnote)) = stack.pop() {
            let kind = self.kind(id);
            let depth = if kind == Some(NodeKind::Section) {
                self.depth.insert(id, depth + 1);
                depth + 1
            } else {
                depth
            };
            match kind {
                // References in footnotes do not write footnotes.
                Some(NodeKind::FootnoteReference) if !in_footnote => {
                    if let Some(refid) = self.str_attr(id, "refid") {
                        referred.insert(refid.to_owned());
                    }
                }
                Some(NodeKind::Footnote) => footnotes.push(id),
                _ => {}
            }
            let in_footnote = in_footnote || kind == Some(NodeKind::Footnote);
            stack.extend(self.doc.children(id).map(|c| (c, depth, in_footnote)));
        }
        let footnotes: Vec<NodeId> = footnotes
            .into_iter()
            .filter(|&f| {
                self.list_attr(f, "ids")
                    .iter()
                    .any(|i| referred.contains(i))
            })
            .collect();
        for &footnote in &footnotes {
            let ids = self.list_attr(footnote, "ids");
            if let Some(first) = ids.first() {
                for other in ids {
                    self.footnote_ids.insert(other.clone(), first.clone());
                }
            }
        }
        self.preparing = true;
        for footnote in footnotes {
            let ids = self.list_attr(footnote, "ids");
            let Some(id) = ids.first().cloned() else {
                continue;
            };
            self.footnote_aliases
                .insert(id.clone(), ids.iter().skip(1).cloned().collect());
            // Its ids are labels of the footnote where it is written.
            self.labelled.insert(footnote);
            let children: Vec<NodeId> = self
                .doc
                .children(footnote)
                .filter(|&c| self.kind(c) != Some(NodeKind::Label))
                .collect();
            let mut blocks = Vec::new();
            for child in children {
                let out = self.render(child);
                blocks.extend(blocks_of(out));
            }
            self.footnotes.insert(id, blocks.join("\n\n"));
        }
        self.preparing = false;
    }

    /// `#set document(...)` and the header and footer.
    fn document_settings(&mut self, root: NodeId) -> String {
        let mut settings = Vec::new();
        if let Some(AttrValue::Str(title)) = self.node(root).and_then(|n| n.attr("title")) {
            settings.push(format!("title: {}", string(title)));
        }
        let mut authors = Vec::new();
        let mut keywords = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            match self.kind(id) {
                Some(NodeKind::Author) => authors.push(self.astext(id)),
                Some(NodeKind::Meta) => {
                    if self.str_attr(id, "name") == Some("keywords")
                        && let Some(content) = self.str_attr(id, "content")
                    {
                        keywords.extend(
                            content
                                .split(',')
                                .map(str::trim)
                                .filter(|k| !k.is_empty())
                                .map(str::to_owned),
                        );
                    }
                }
                _ => {}
            }
            let children: Vec<NodeId> = self.doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        if !authors.is_empty() {
            let list: Vec<String> = authors.iter().map(|a| string(a)).collect();
            settings.push(format!("author: ({},)", list.join(", ")));
        }
        if !keywords.is_empty() {
            let list: Vec<String> = keywords.iter().map(|k| string(k)).collect();
            settings.push(format!("keywords: ({},)", list.join(", ")));
        }
        if settings.is_empty() {
            String::new()
        } else {
            format!("#set document({})\n", settings.join(", "))
        }
    }

    /// Writes `start` and its descendants: a post-order walk with an
    /// explicit stack.
    fn render(&mut self, start: NodeId) -> Out {
        let mut stack = vec![self.frame(start)];
        let mut result = Out::None;
        while let Some(frame) = stack.last_mut() {
            if let Some(&child) = frame.children.get(frame.next) {
                frame.next += 1;
                if self.is_leaf(child) {
                    let out = self.finish(child, Vec::new());
                    if let Some(frame) = stack.last_mut() {
                        frame.outs.push((child, out));
                    }
                } else {
                    let frame = self.frame(child);
                    stack.push(frame);
                }
                continue;
            }
            let Some(frame) = stack.pop() else { break };
            let out = self.finish(frame.id, frame.outs);
            match stack.last_mut() {
                Some(parent) => parent.outs.push((frame.id, out)),
                None => result = out,
            }
        }
        result
    }

    /// Nodes written from their text or attributes alone.
    fn is_leaf(&self, id: NodeId) -> bool {
        use NodeKind as K;
        matches!(
            self.kind(id),
            Some(
                K::Text
                    | K::Literal
                    | K::LiteralBlock
                    | K::DoctestBlock
                    | K::MathBlock
                    | K::Math
                    | K::Raw
                    | K::Comment
                    | K::SubstitutionDefinition
                    | K::Image
                    | K::FootnoteReference
                    | K::Footnote
                    | K::Pending
                    | K::Meta
                    | K::Decoration
                    | K::Table
            )
        )
    }

    fn frame(&self, id: NodeId) -> Frame {
        Frame {
            id,
            children: self.doc.children(id).collect(),
            next: 0,
            outs: Vec::new(),
        }
    }

    // ---- tree access ----

    fn node(&self, id: NodeId) -> Option<&'a Node> {
        self.doc.get(id)
    }

    fn kind(&self, id: NodeId) -> Option<NodeKind> {
        self.node(id).map(Node::kind)
    }

    fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::parent)
    }

    fn str_attr(&self, id: NodeId, name: &str) -> Option<&'a str> {
        match self.node(id)?.attr(name)? {
            AttrValue::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn int_attr(&self, id: NodeId, name: &str) -> Option<i64> {
        match self.node(id)?.attr(name)? {
            AttrValue::Int(n) => Some(*n),
            AttrValue::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    fn list_attr(&self, id: NodeId, name: &str) -> &'a [String] {
        match self.node(id).and_then(|n| n.attr(name)) {
            Some(AttrValue::List(list)) => list,
            _ => &[],
        }
    }

    fn has_class(&self, id: NodeId, class: &str) -> bool {
        self.list_attr(id, "classes").iter().any(|c| c == class)
    }

    fn astext(&self, id: NodeId) -> String {
        astext(self.doc, id)
    }

    fn lose(&mut self, id: NodeId, message: &str) {
        let span = self.node(id).map(Node::span).unwrap_or_default();
        let mut diagnostic = Diagnostic::new(Level::Warning, message, span);
        diagnostic.line = Some(self.doc.line_col(span.start).0);
        self.diagnostics.push(diagnostic);
    }

    /// Markers for the ids of `id` that no label of the element carries
    /// (each written once).
    fn markers(&mut self, id: NodeId) -> String {
        if !self.labelled.insert(id) {
            return String::new();
        }
        self.list_attr(id, "ids")
            .iter()
            .map(|i| format!("#metadata(none) {}", label(i)))
            .collect::<Vec<_>>()
            .join(" ")
    }

    // ---- writing ----

    /// The output of `id`, with markers for the ids it does not label.
    fn finish(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let out = self.write(id, outs);
        let markers = self.markers(id);
        if markers.is_empty() {
            return out;
        }
        match out {
            Out::Inline(text) => Out::Inline(format!("{markers}{text}")),
            Out::Blocks(mut blocks) => {
                blocks.insert(0, markers);
                Out::Blocks(blocks)
            }
            Out::None => Out::Inline(markers),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn write(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        use NodeKind as K;
        let Some(kind) = self.kind(id) else {
            return Out::None;
        };
        match kind {
            K::Text => {
                let text = self.node(id).and_then(Node::text).unwrap_or_default();
                Out::Inline(escape(text))
            }
            K::Document | K::Section | K::Compound | K::Container | K::Topic
                if kind != K::Topic || !self.is_contents(id) =>
            {
                self.container(id, kind, outs)
            }
            K::Topic => self.contents(id),
            K::Title => self.title(id, outs),
            K::Subtitle => {
                let text = inline(outs);
                match self.parent(id).and_then(|p| self.kind(p)) {
                    Some(K::Document) => Out::Blocks(vec![format!("#rst-subtitle[{text}]")]),
                    Some(K::Section) => Out::Blocks(vec![format!("#emph[{text}]")]),
                    // Sidebars write their subtitle.
                    _ => Out::Inline(text),
                }
            }
            K::Paragraph => {
                let text = inline(outs);
                let markers = self.markers(id);
                let text = if markers.is_empty() {
                    line_start(&text)
                } else {
                    format!("{markers} {text}")
                };
                Out::Blocks(vec![text])
            }
            K::Emphasis | K::TitleReference => Out::Inline(format!("#emph[{}]", inline(outs))),
            K::Strong => Out::Inline(format!("#strong[{}]", inline(outs))),
            K::Subscript => Out::Inline(format!("#sub[{}]", inline(outs))),
            K::Superscript => Out::Inline(format!("#super[{}]", inline(outs))),
            K::Literal => Out::Inline(raw_inline(&self.astext(id))),
            K::Reference => self.reference(id, outs),
            K::Target => {
                let text = inline(outs);
                let markers = self.markers(id);
                Out::Inline(if markers.is_empty() {
                    text
                } else {
                    format!("{text}{markers}")
                })
            }
            K::Inline
            | K::Abbreviation
            | K::Acronym
            | K::Generated
            | K::Label
            | K::Classifier
            | K::OptionString
            | K::OptionArgument => {
                let text = inline(outs);
                let markers = if kind == K::Inline {
                    self.markers(id)
                } else {
                    String::new()
                };
                Out::Inline(format!("{markers}{text}"))
            }
            K::Problematic => Out::Inline(format!("#text(fill: red)[{}]", inline(outs))),
            K::FootnoteReference => self.footnote_reference(id),
            K::CitationReference => {
                let text = escape(&self.astext(id));
                match self.str_attr(id, "refid") {
                    Some(refid) => Out::Inline(format!("#link({})[\\[{text}\\]]", label(refid))),
                    None => Out::Inline(format!("\\[{text}\\]")),
                }
            }
            K::Image => self.image(id),
            K::Figure => self.figure(id, outs),
            K::Caption | K::Legend | K::Attribution | K::Rubric | K::Line => {
                let text = inline(outs);
                match kind {
                    K::Rubric => Out::Blocks(vec![format!("#rst-rubric[{text}]")]),
                    _ => Out::Inline(text),
                }
            }
            K::LiteralBlock | K::DoctestBlock => self.literal_block(id, kind),
            K::Math => Out::Inline(self.math(id, false)),
            K::MathBlock => Out::Blocks(vec![self.math(id, true)]),
            K::BulletList => Self::bullet_list(outs),
            K::EnumeratedList => self.enumerated_list(id, outs),
            K::ListItem
            | K::Definition
            | K::FieldBody
            | K::Description
            | K::Entry
            | K::Admonition
            | K::Note
            | K::Tip
            | K::Hint
            | K::Important
            | K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Warning
            | K::Sidebar
            | K::BlockQuote
            | K::SystemMessage
            | K::Citation => self.block_element(id, kind, outs),
            K::DefinitionList | K::FieldList | K::OptionList | K::Docinfo => {
                Out::Blocks(vec![blocks_of_all(outs).join("\n")])
            }
            K::DefinitionListItem => Self::definition_item(outs),
            K::Term => Out::Inline(inline(outs)),
            K::Field | K::OptionListItem => Self::field(outs),
            K::FieldName | K::OptionGroup => {
                let parts: Vec<String> = outs.into_iter().map(|(_, o)| inline_of(o)).collect();
                Out::Inline(parts.join(if kind == K::OptionGroup { ", " } else { "" }))
            }
            K::Option => Out::Inline(format!("#raw({})", string(&self.astext(id)))),
            K::Author
            | K::Authors
            | K::Organization
            | K::Address
            | K::Contact
            | K::Version
            | K::Revision
            | K::Status
            | K::Date
            | K::Copyright => self.docinfo_field(id, kind, outs),
            K::LineBlock => self.line_block(id, outs),
            K::Transition => Out::Blocks(vec!["#line(length: 100%)".to_owned()]),
            K::Table => self.table(id, outs),
            K::Raw => self.raw(id),
            K::Comment => {
                let lines: Vec<String> = self
                    .astext(id)
                    .split(is_newline)
                    .map(|l| format!("// {l}").trim_end().to_owned())
                    .collect();
                Out::Blocks(vec![lines.join("\n")])
            }
            K::Footnote => self.footnote(id),
            K::Decoration => {
                self.decoration(id);
                Out::None
            }
            K::SubstitutionDefinition
            | K::Pending
            | K::Meta
            | K::Tgroup
            | K::Thead
            | K::Tbody
            | K::Row
            | K::Colspec => Out::None,
            _ => {
                // Unknown elements (such as Sphinx's) write their content.
                let blocks: Vec<&Out> = outs.iter().map(|(_, o)| o).collect();
                if blocks.iter().any(|o| matches!(o, Out::Blocks(_))) {
                    Out::Blocks(blocks_of_all(outs))
                } else {
                    Out::Inline(inline(outs))
                }
            }
        }
    }

    fn container(&mut self, id: NodeId, kind: NodeKind, outs: Vec<(NodeId, Out)>) -> Out {
        let mut blocks = Vec::new();
        let markers = if kind == NodeKind::Document {
            String::new()
        } else {
            self.markers(id)
        };
        if !markers.is_empty() {
            blocks.push(markers);
        }
        if kind == NodeKind::Topic {
            let (title, body) = split_title(self, outs);
            let title = title.map_or_else(String::new, |t| format!("title: [{t}]"));
            blocks.push(format!("#rst-topic({title})[\n{}\n]", body.join("\n\n")));
            return Out::Blocks(blocks);
        }
        blocks.extend(blocks_of_all(outs));
        Out::Blocks(blocks)
    }

    fn is_contents(&self, id: NodeId) -> bool {
        self.has_class(id, "contents") && !self.has_class(id, "local")
    }

    /// A table of contents: Typst's outline, as deep as the list.
    fn contents(&mut self, id: NodeId) -> Out {
        let title = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Title))
            .map(|t| escape(&self.astext(t)));
        let mut depth = 0;
        let mut stack = vec![(id, 0)];
        while let Some((node, level)) = stack.pop() {
            let level = if self.kind(node) == Some(NodeKind::BulletList) {
                level + 1
            } else {
                level
            };
            depth = depth.max(level);
            stack.extend(self.doc.children(node).map(|c| (c, level)));
        }
        let mut args = vec![format!(
            "title: {}",
            title.map_or_else(|| "none".to_owned(), |t| format!("[{t}]"))
        )];
        if depth > 0 {
            args.push(format!("depth: {depth}"));
        }
        let mut blocks = Vec::new();
        let markers = self.markers(id);
        if !markers.is_empty() {
            blocks.push(markers);
        }
        blocks.push(format!("#outline({})", args.join(", ")));
        Out::Blocks(blocks)
    }

    fn title(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let text = inline(outs);
        let Some(parent) = self.parent(id) else {
            return Out::Inline(text);
        };
        match self.kind(parent) {
            Some(NodeKind::Section) => {
                let depth = self.depth.get(&parent).copied().unwrap_or(1);
                let ids = self.list_attr(parent, "ids");
                let mut heading = format!("{} {}", "=".repeat(depth), text.trim());
                if let Some(first) = ids.first() {
                    let _ = write!(heading, " {}", label(first));
                }
                self.labelled.insert(parent);
                let mut blocks = vec![heading];
                let rest: Vec<String> = ids
                    .iter()
                    .skip(1)
                    .map(|i| format!("#metadata(none) {}", label(i)))
                    .collect();
                if !rest.is_empty() {
                    blocks.push(rest.join(" "));
                }
                Out::Blocks(blocks)
            }
            Some(NodeKind::Document) => Out::Blocks(vec![format!("#rst-title[{text}]")]),
            _ => Out::Inline(text),
        }
    }

    fn reference(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let text = inline(outs);
        if let Some(uri) = self.str_attr(id, "refuri") {
            return Out::Inline(format!("#link({})[{text}]", string(uri)));
        }
        if let Some(refid) = self.str_attr(id, "refid") {
            return Out::Inline(format!("#link({})[{text}]", label(refid)));
        }
        Out::Inline(text)
    }

    fn footnote_reference(&mut self, id: NodeId) -> Out {
        // Its ids are for back-links, which Typst's footnotes do not have.
        self.labelled.insert(id);
        let Some(refid) = self
            .str_attr(id, "refid")
            .and_then(|r| self.footnote_ids.get(r))
            .cloned()
        else {
            return Out::Inline(format!("#super[{}]", escape(&self.astext(id))));
        };
        if self.preparing || self.footnotes_written.contains(&refid) {
            return Out::Inline(format!("#footnote({})", label(&refid)));
        }
        let Some(body) = self.footnotes.get(&refid) else {
            return Out::Inline(format!("#super[{}]", escape(&self.astext(id))));
        };
        let mut out = format!("#footnote[{body}] {}", label(&refid));
        for other in self.footnote_aliases.get(&refid).into_iter().flatten() {
            let _ = write!(out, "#metadata(none) {}", label(other));
        }
        self.footnotes_written.insert(refid);
        Out::Inline(out)
    }

    /// A footnote no reference writes: its label and body in place.
    fn footnote(&mut self, id: NodeId) -> Out {
        let ids = self.list_attr(id, "ids");
        if ids.iter().any(|i| self.footnote_ids.contains_key(i)) {
            return Out::None;
        }
        let label_text = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Label))
            .map(|l| escape(&self.astext(l)))
            .unwrap_or_default();
        let children: Vec<NodeId> = self
            .doc
            .children(id)
            .filter(|&c| self.kind(c) != Some(NodeKind::Label))
            .collect();
        let mut blocks = Vec::new();
        for child in children {
            let out = self.render(child);
            blocks.extend(blocks_of(out));
        }
        let markers = self.markers(id);
        Out::Blocks(vec![format!(
            "{markers}#rst-citation(label: [{label_text}])[\n{}\n]",
            blocks.join("\n\n")
        )])
    }

    fn image(&mut self, id: NodeId) -> Out {
        let uri = self.str_attr(id, "uri").unwrap_or_default();
        if is_remote(uri) {
            self.lose(
                id,
                "Typst cannot load remote images; it links to the image instead.",
            );
            let text = self.str_attr(id, "alt").map_or_else(|| escape(uri), escape);
            return Out::Inline(format!("#link({})[{text}]", string(uri)));
        }
        // A path relative to the document, as Typst wants it.
        let path = crate::odt::percent_decode(uri.strip_prefix("file:").unwrap_or(uri));
        let mut args = vec![string(&path)];
        let scale = self.int_attr(id, "scale");
        for dimension in ["width", "height"] {
            if let Some(value) = self.str_attr(id, dimension).and_then(|v| length(v, scale)) {
                args.push(format!("{dimension}: {value}"));
            }
        }
        if let Some(alt) = self.str_attr(id, "alt") {
            args.push(format!("alt: {}", string(alt)));
        }
        let image = format!("image({})", args.join(", "));
        let markers = self.markers(id);
        let in_figure = self.parent(id).and_then(|p| self.kind(p)) == Some(NodeKind::Figure);
        let inline = self
            .parent(id)
            .and_then(|p| self.kind(p))
            .is_some_and(is_text_element);
        if in_figure {
            return Out::Inline(image);
        }
        let mut image = format!("{markers}#box({image})");
        if let Some(target) = self
            .parent(id)
            .filter(|&p| self.kind(p) == Some(NodeKind::Reference))
        {
            // References write their link around it.
            let _ = target;
            return Out::Inline(image);
        }
        if inline {
            return Out::Inline(image);
        }
        if let Some(align) = self
            .str_attr(id, "align")
            .filter(|a| matches!(*a, "left" | "center" | "right"))
        {
            image = format!("#align({align}, {})", image.trim_start_matches('#'));
        }
        Out::Blocks(vec![image])
    }

    fn figure(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let mut image = None;
        let mut caption = None;
        let mut legend = Vec::new();
        for (child, out) in outs {
            match self.kind(child) {
                Some(NodeKind::Image | NodeKind::Reference) => image = Some(inline_of(out)),
                Some(NodeKind::Caption) => caption = Some(inline_of(out)),
                _ => legend.extend(blocks_of(out)),
            }
        }
        let body = image.map_or_else(
            || "[]".to_owned(),
            |i| {
                if i.starts_with('#') {
                    format!("[{i}]")
                } else {
                    i
                }
            },
        );
        let mut args = vec![body];
        if let Some(caption) = caption {
            args.push(format!("caption: [{caption}]"));
        }
        let ids = self.list_attr(id, "ids");
        let mut figure = format!("#figure({})", args.join(", "));
        if let Some(first) = ids.first() {
            let _ = write!(figure, " {}", label(first));
        }
        self.labelled.insert(id);
        let mut blocks = vec![figure];
        blocks.extend(legend);
        Out::Blocks(blocks)
    }

    fn literal_block(&mut self, id: NodeId, kind: NodeKind) -> Out {
        let text = self.astext(id);
        let language = if kind == NodeKind::DoctestBlock {
            Some("pycon".to_owned())
        } else {
            let classes = self.list_attr(id, "classes");
            classes
                .iter()
                .position(|c| c == "code")
                .and_then(|i| classes.get(i + 1))
                .cloned()
        };
        let markers = self.markers(id);
        let has_markup = self
            .doc
            .children(id)
            .any(|c| self.kind(c) != Some(NodeKind::Text));
        let parsed = kind == NodeKind::LiteralBlock && has_markup && !self.has_class(id, "code");
        if parsed {
            // A parsed literal: its markup in monospace, its lines kept.
            let out = self.render_children_inline(id);
            let lines: Vec<String> = out.split('\n').map(keep_spaces).collect();
            return Out::Blocks(vec![format!(
                "{markers}#block(text(font: \"DejaVu Sans Mono\", size: 0.9em)[{}])",
                lines.join(" \\\n")
            )]);
        }
        let mut args = vec!["block: true".to_owned()];
        if let Some(language) = language {
            args.push(format!("lang: {}", string(&language)));
        }
        args.push(string(&text));
        Out::Blocks(vec![format!("{markers}#raw({})", args.join(", "))])
    }

    /// The inline markup of the children of `id`, with their line breaks.
    fn render_children_inline(&mut self, id: NodeId) -> String {
        let children: Vec<NodeId> = self.doc.children(id).collect();
        let mut out = String::new();
        for child in children {
            if self.kind(child) == Some(NodeKind::Text) {
                let text = self.node(child).and_then(Node::text).unwrap_or_default();
                let lines: Vec<String> = text.split('\n').map(escape).collect();
                out.push_str(&lines.join("\n"));
            } else {
                let o = self.render(child);
                out.push_str(&inline_of(o));
            }
        }
        out
    }

    fn math(&mut self, id: NodeId, block: bool) -> String {
        let tex = self.astext(id);
        let markers = self.markers(id);
        match crate::html::tex2typst(&tex, block) {
            Ok(math) if block => format!("{markers}$ {math} $"),
            Ok(math) => format!("{markers}${math}$"),
            Err(e) => {
                let message = format!("Math cannot be converted to Typst: {}", e.0);
                self.lose(id, &message);
                format!(
                    "{markers}#raw({}block: {block}, lang: \"latex\")",
                    string(&tex) + ", "
                )
            }
        }
    }

    fn bullet_list(outs: Vec<(NodeId, Out)>) -> Out {
        let items: Vec<String> = outs
            .into_iter()
            .map(|(_, out)| list_item("- ", &blocks_of(out)))
            .collect();
        Out::Blocks(vec![items.join("\n")])
    }

    fn enumerated_list(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let enumtype = self.str_attr(id, "enumtype").unwrap_or("arabic");
        let prefix = self.str_attr(id, "prefix").unwrap_or("");
        let suffix = self.str_attr(id, "suffix").unwrap_or(".");
        let start = self.int_attr(id, "start").unwrap_or(1);
        let counter = match enumtype {
            "loweralpha" => "a",
            "upperalpha" => "A",
            "lowerroman" => "i",
            "upperroman" => "I",
            _ => "1",
        };
        if counter == "1" && prefix.is_empty() && suffix == "." && start == 1 {
            let items: Vec<String> = outs
                .into_iter()
                .map(|(_, out)| list_item("+ ", &blocks_of(out)))
                .collect();
            return Out::Blocks(vec![items.join("\n")]);
        }
        let numbering = format!("{prefix}{counter}{suffix}");
        let mut args = vec![format!("numbering: {}", string(&numbering))];
        if start != 1 {
            args.push(format!("start: {start}"));
        }
        for (_, out) in outs {
            args.push(format!("[\n{}\n]", blocks_of(out).join("\n\n")));
        }
        Out::Blocks(vec![format!("#enum({})", args.join(", "))])
    }

    #[allow(clippy::too_many_lines)]
    fn block_element(&mut self, id: NodeId, kind: NodeKind, outs: Vec<(NodeId, Out)>) -> Out {
        use NodeKind as K;
        let markers = self.markers(id);
        let wrap = |blocks: Vec<String>| {
            if markers.is_empty() {
                blocks
            } else {
                let mut all = vec![markers.clone()];
                all.extend(blocks);
                all
            }
        };
        match kind {
            K::ListItem | K::Definition | K::FieldBody | K::Description | K::Entry => {
                Out::Blocks(wrap(blocks_of_all(outs)))
            }
            K::BlockQuote => {
                let mut attribution = None;
                let mut body = Vec::new();
                for (child, out) in outs {
                    if self.kind(child) == Some(K::Attribution) {
                        attribution = Some(inline_of(out));
                    } else {
                        body.extend(blocks_of(out));
                    }
                }
                let args = attribution.map_or_else(
                    || "block: true".to_owned(),
                    |a| format!("block: true, attribution: [{a}]"),
                );
                Out::Blocks(wrap(vec![format!(
                    "#quote({args})[\n{}\n]",
                    body.join("\n\n")
                )]))
            }
            K::Sidebar => {
                let mut title = None;
                let mut subtitle = None;
                let mut body = Vec::new();
                for (child, out) in outs {
                    match self.kind(child) {
                        Some(K::Title) => title = Some(inline_of(out)),
                        Some(K::Subtitle) => subtitle = Some(inline_of(out)),
                        _ => body.extend(blocks_of(out)),
                    }
                }
                let mut args = Vec::new();
                if let Some(t) = title {
                    args.push(format!("title: [{t}]"));
                }
                if let Some(s) = subtitle {
                    args.push(format!("subtitle: [{s}]"));
                }
                Out::Blocks(wrap(vec![format!(
                    "#rst-sidebar({})[\n{}\n]",
                    args.join(", "),
                    body.join("\n\n")
                )]))
            }
            K::SystemMessage => {
                let level = self.int_attr(id, "level").unwrap_or(0);
                let kind_name = self.str_attr(id, "type").unwrap_or("");
                let mut title = format!("System Message: {kind_name}/{level}");
                if let Some(source) = self.str_attr(id, "source") {
                    let _ = write!(title, " ({}", escape(source));
                    if let Some(line) = self.int_attr(id, "line") {
                        let _ = write!(title, ", line {line}");
                    }
                    title.push(')');
                }
                let body = blocks_of_all(outs);
                Out::Blocks(wrap(vec![format!(
                    "#rst-system-message(kind: {}, title: [{title}])[\n{}\n]",
                    string(kind_name),
                    body.join("\n\n")
                )]))
            }
            K::Citation => {
                let mut label_text = String::new();
                let mut body = Vec::new();
                for (child, out) in outs {
                    if self.kind(child) == Some(K::Label) {
                        label_text = inline_of(out);
                    } else {
                        body.extend(blocks_of(out));
                    }
                }
                Out::Blocks(wrap(vec![format!(
                    "#rst-citation(label: [{label_text}])[\n{}\n]",
                    body.join("\n\n")
                )]))
            }
            _ => {
                // Admonitions.
                let mut title = None;
                let mut body = Vec::new();
                for (child, out) in outs {
                    if self.kind(child) == Some(K::Title) {
                        title = Some(inline_of(out));
                    } else {
                        body.extend(blocks_of(out));
                    }
                }
                let name = kind.name();
                let title = title
                    .unwrap_or_else(|| escape(&py_title(self.doc.label(name).unwrap_or(name))));
                Out::Blocks(wrap(vec![format!(
                    "#rst-admonition(kind: {}, title: [{title}])[\n{}\n]",
                    string(name),
                    body.join("\n\n")
                )]))
            }
        }
    }

    fn definition_item(outs: Vec<(NodeId, Out)>) -> Out {
        let mut terms = Vec::new();
        let mut classifiers = Vec::new();
        let mut body = Vec::new();
        for (_, out) in outs {
            match out {
                Out::Inline(s) if body.is_empty() && classifiers.is_empty() && terms.is_empty() => {
                    terms.push(s);
                }
                Out::Inline(s) if body.is_empty() => classifiers.push(s),
                other => body.extend(blocks_of(other)),
            }
        }
        let mut term = terms.join(" ");
        for classifier in classifiers {
            let _ = write!(term, " #emph[: {classifier}]");
        }
        Out::Blocks(vec![term_item(&term, &body)])
    }

    fn field(outs: Vec<(NodeId, Out)>) -> Out {
        let mut name = String::new();
        let mut body = Vec::new();
        for (i, (_, out)) in outs.into_iter().enumerate() {
            if i == 0 {
                name = inline_of(out);
            } else {
                body.extend(blocks_of(out));
            }
        }
        Out::Blocks(vec![term_item(&name, &body)])
    }

    fn docinfo_field(&mut self, id: NodeId, kind: NodeKind, outs: Vec<(NodeId, Out)>) -> Out {
        if kind == NodeKind::Author
            && self.parent(id).and_then(|p| self.kind(p)) == Some(NodeKind::Authors)
        {
            return Out::Inline(inline(outs));
        }
        let label_key = kind.name();
        let name = escape(&py_title(self.doc.label(label_key).unwrap_or(label_key)));
        let body = if kind == NodeKind::Authors {
            let names: Vec<String> = outs.into_iter().map(|(_, o)| inline_of(o)).collect();
            vec![names.join(", ")]
        } else if outs.iter().all(|(_, o)| matches!(o, Out::Inline(_))) {
            vec![inline(outs)]
        } else {
            blocks_of_all(outs)
        };
        Out::Blocks(vec![term_item(&name, &body)])
    }

    fn line_block(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let nested = self.parent(id).and_then(|p| self.kind(p)) == Some(NodeKind::LineBlock);
        let mut lines = Vec::new();
        for (child, out) in outs {
            if self.kind(child) == Some(NodeKind::LineBlock) {
                lines.extend(blocks_of(out));
            } else {
                let text = inline_of(out);
                lines.push(if text.is_empty() {
                    "#v(1em)".to_owned()
                } else {
                    text
                });
            }
        }
        let body = lines.join(" \\\n");
        let block = if nested {
            format!("#pad(left: 1.5em)[{body}]")
        } else {
            let markers = self.markers(id);
            format!("{markers}#block[{body}]")
        };
        if nested {
            Out::Inline(block)
        } else {
            Out::Blocks(vec![block])
        }
    }

    fn table(&mut self, id: NodeId, _outs: Vec<(NodeId, Out)>) -> Out {
        let title = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Title));
        let title = title.map(|t| {
            let out = self.render(t);
            inline_of(out)
        });
        let Some(tgroup) = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Tgroup))
        else {
            return Out::None;
        };
        let auto = self.has_class(id, "colwidths-auto");
        let mut columns = Vec::new();
        let mut header = Vec::new();
        let mut cells = Vec::new();
        let parts: Vec<NodeId> = self.doc.children(tgroup).collect();
        for part in parts {
            match self.kind(part) {
                Some(NodeKind::Colspec) => {
                    let width = match self.node(part).and_then(|n| n.attr("colwidth")) {
                        Some(AttrValue::Int(n)) if !auto => format!("{n}fr"),
                        _ => "auto".to_owned(),
                    };
                    columns.push(width);
                }
                Some(kind @ (NodeKind::Thead | NodeKind::Tbody)) => {
                    let rows: Vec<NodeId> = self.doc.children(part).collect();
                    for row in rows {
                        let entries: Vec<NodeId> = self.doc.children(row).collect();
                        for entry in entries {
                            let cell = self.cell(entry);
                            if kind == NodeKind::Thead {
                                header.push(cell);
                            } else {
                                cells.push(cell);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let mut args = vec![format!("columns: ({},)", columns.join(", "))];
        if !header.is_empty() {
            args.push(format!("table.header({})", header.join(", ")));
        }
        args.extend(cells);
        let table = format!("table(\n  {},\n)", args.join(",\n  "));
        let ids = self.list_attr(id, "ids");
        let mut out = match title {
            Some(caption) => format!("#figure({table}, caption: [{caption}], kind: table)"),
            None if !ids.is_empty() => format!("#figure({table}, kind: table, supplement: none)"),
            None => format!("#{table}"),
        };
        if let Some(first) = ids.first() {
            let _ = write!(out, " {}", label(first));
            self.labelled.insert(id);
        }
        Out::Blocks(vec![out])
    }

    fn cell(&mut self, entry: NodeId) -> String {
        let out = self.render(entry);
        let body = blocks_of(out).join("\n\n");
        let mut spans = Vec::new();
        if let Some(n) = self.int_attr(entry, "morecols").filter(|&n| n > 0) {
            spans.push(format!("colspan: {}", n + 1));
        }
        if let Some(n) = self.int_attr(entry, "morerows").filter(|&n| n > 0) {
            spans.push(format!("rowspan: {}", n + 1));
        }
        if spans.is_empty() {
            format!("[{body}]")
        } else {
            format!("table.cell({})[{body}]", spans.join(", "))
        }
    }

    fn raw(&mut self, id: NodeId) -> Out {
        let formats = self.str_attr(id, "format").unwrap_or_default();
        if formats.split_whitespace().any(|f| f == "typst") {
            let text = self.astext(id);
            let inline = self
                .parent(id)
                .and_then(|p| self.kind(p))
                .is_some_and(is_text_element);
            return if inline {
                Out::Inline(text)
            } else {
                Out::Blocks(vec![text])
            };
        }
        let message = format!("Raw content in the format {formats:?} is left out.");
        self.lose(id, &message);
        Out::None
    }

    /// The header and footer of the pages.
    fn decoration(&mut self, id: NodeId) {
        let children: Vec<NodeId> = self.doc.children(id).collect();
        for child in children {
            let which = match self.kind(child) {
                Some(NodeKind::Header) => "header",
                Some(NodeKind::Footer) => "footer",
                _ => continue,
            };
            let grandchildren: Vec<NodeId> = self.doc.children(child).collect();
            let mut blocks = Vec::new();
            for g in grandchildren {
                let out = self.render(g);
                blocks.extend(blocks_of(out));
            }
            self.page
                .push(format!("#set page({which}: [{}])", blocks.join("\n\n")));
        }
    }
}

/// The title and the other blocks of a topic.
fn split_title(w: &Writer<'_>, outs: Vec<(NodeId, Out)>) -> (Option<String>, Vec<String>) {
    let mut title = None;
    let mut body = Vec::new();
    for (child, out) in outs {
        if w.kind(child) == Some(NodeKind::Title) {
            title = Some(inline_of(out));
        } else {
            body.extend(blocks_of(out));
        }
    }
    (title, body)
}

fn inline_of(out: Out) -> String {
    match out {
        Out::Inline(s) => s,
        Out::Blocks(blocks) => blocks.join(" "),
        Out::None => String::new(),
    }
}

fn blocks_of(out: Out) -> Vec<String> {
    match out {
        Out::Inline(s) if s.trim().is_empty() => Vec::new(),
        Out::Inline(s) => vec![line_start(&s)],
        Out::Blocks(blocks) => blocks,
        Out::None => Vec::new(),
    }
}

/// The blocks of `outs`, runs of inline outputs joined into paragraphs.
fn blocks_of_all(outs: Vec<(NodeId, Out)>) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut run = String::new();
    for (_, out) in outs {
        match out {
            Out::Inline(s) => push_inline(&mut run, &s),
            other => {
                if !run.trim().is_empty() {
                    blocks.push(line_start(&std::mem::take(&mut run)));
                }
                run.clear();
                blocks.extend(blocks_of(other));
            }
        }
    }
    if !run.trim().is_empty() {
        blocks.push(line_start(&run));
    }
    blocks
}

fn inline(outs: Vec<(NodeId, Out)>) -> String {
    let mut text = String::new();
    for (_, out) in outs {
        push_inline(&mut text, &inline_of(out));
    }
    text
}

/// Appends `piece` to `text`, so that it does not continue a call that
/// `text` ends with (with arguments or a field).
fn push_inline(text: &mut String, piece: &str) {
    if text.ends_with([']', ')']) {
        let mut chars = piece.chars();
        let continues = match chars.next() {
            Some('(' | '[') => true,
            Some('.') => chars
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_'),
            _ => false,
        };
        if continues {
            text.push('\\');
        }
    }
    text.push_str(piece);
}

/// A list item: its marker, its first block after the marker, the others
/// indented under it.
fn list_item(marker: &str, blocks: &[String]) -> String {
    let mut out = String::from(marker.trim_end());
    let indent = " ".repeat(marker.len());
    for (i, block) in blocks.iter().enumerate() {
        if i == 0 && (!block.starts_with('#') || !block.contains('\n')) {
            out.push(' ');
            out.push_str(&indent_rest(block, &indent));
        } else {
            out.push('\n');
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&indent_all(block, &indent));
        }
    }
    out
}

/// A term list item: `/ term: description`.
fn term_item(term: &str, blocks: &[String]) -> String {
    let term = term.trim();
    // A colon in the term would end it.
    let mut out = if term.contains(':') {
        format!("/ #[{term}]:")
    } else {
        format!("/ {term}:")
    };
    let indent = "  ";
    for (i, block) in blocks.iter().enumerate() {
        if i == 0 && !block.contains('\n') {
            out.push(' ');
            out.push_str(block);
        } else {
            out.push('\n');
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&indent_all(block, indent));
        }
    }
    out
}

fn indent_rest(block: &str, indent: &str) -> String {
    let mut lines = block.split('\n');
    let mut out = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        out.push('\n');
        if !line.is_empty() {
            out.push_str(indent);
        }
        out.push_str(line);
    }
    out
}

fn indent_all(block: &str, indent: &str) -> String {
    block
        .split('\n')
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("{indent}{l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The bytes that start a character `escape` may replace: ASCII markup
/// and line breaks, and the first bytes of U+0085, U+2028 and U+2029.
const MARKUP_BYTES: [bool; 256] = byte_set(b"\\*_`$#[]~@<-./:\n\r\x0b\x0c\xc2\xe2", false);

/// The bytes that start a character `string` may replace: quotes,
/// backslashes, control characters (U+0080 to U+009F start with `0xC2`)
/// and U+2028 and U+2029.
const STRING_BYTES: [bool; 256] = byte_set(b"\"\\\x7f\xc2\xe2", true);

/// A table of `bytes`, and of the ASCII control bytes if `controls`.
// Bytes and the loop's indexes are below 256; const functions cannot use
// `get_mut`.
#[allow(clippy::indexing_slicing)]
const fn byte_set(bytes: &[u8], controls: bool) -> [bool; 256] {
    let mut table = [false; 256];
    let mut i = 0;
    while i < bytes.len() {
        table[bytes[i] as usize] = true;
        i += 1;
    }
    if controls {
        let mut c = 0;
        while c < 0x20 {
            table[c] = true;
            c += 1;
        }
    }
    table
}

/// `text` escaped for Typst markup, its line breaks as spaces.
pub(crate) fn escape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + 8);
    let mut start = 0;
    for (i, &byte) in bytes.iter().enumerate() {
        if !MARKUP_BYTES.get(usize::from(byte)).copied().unwrap_or(true) || i < start {
            continue;
        }
        let Some(c) = text.get(i..).and_then(|t| t.chars().next()) else {
            continue;
        };
        let next = bytes.get(i + 1).copied();
        let next2 = bytes.get(i + 2).copied();
        let replacement = match c {
            '\\' => "\\\\",
            '*' => "\\*",
            '_' => "\\_",
            '`' => "\\`",
            '$' => "\\$",
            '#' => "\\#",
            '[' => "\\[",
            ']' => "\\]",
            '~' => "\\~",
            '@' => "\\@",
            '<' => "\\<",
            // The shorthands `--`, `---` and `-?`.
            '-' if matches!(next, Some(b'-' | b'?')) => "\\-",
            // The ellipsis `...`.
            '.' if next == Some(b'.') && next2 == Some(b'.') => "\\.",
            // Comments.
            '/' if matches!(next, Some(b'/' | b'*')) => "\\/",
            // Automatic links (`https://`).
            ':' if next == Some(b'/') && next2 == Some(b'/') => "\\:",
            // Line breaks, which Typst sees in all of these.
            c if is_newline(c) => " ",
            _ => continue,
        };
        out.push_str(text.get(start..i).unwrap_or_default());
        out.push_str(replacement);
        start = i + c.len_utf8();
    }
    out.push_str(text.get(start..).unwrap_or_default());
    out
}

/// The characters Typst ends lines (and comments) at.
pub(crate) fn is_newline(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0b}' | '\u{0c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// `text` with the markup Typst would see at the start of a line (a
/// heading, a list, a term) escaped, and calls that the text after them
/// could continue.
fn line_start(text: &str) -> String {
    let trimmed = text.trim_start();
    let start = &text[..text.len() - trimmed.len()];
    let needs_escape = match trimmed.chars().next() {
        Some('=' | '+' | '-' | '/') => true,
        Some(c) if c.is_ascii_digit() => {
            let digits = trimmed.trim_start_matches(|c: char| c.is_ascii_digit());
            digits.starts_with('.')
        }
        _ => false,
    };
    if !needs_escape {
        return text.to_owned();
    }
    if let Some(digits_end) = trimmed.find('.')
        && trimmed.starts_with(|c: char| c.is_ascii_digit())
    {
        return format!(
            "{start}{}\\{}",
            &trimmed[..digits_end],
            &trimmed[digits_end..]
        );
    }
    format!("{start}\\{trimmed}")
}

/// Text of a parsed literal block with its runs of spaces kept.
fn keep_spaces(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut previous_space = true;
    for c in line.chars() {
        if c == ' ' && previous_space {
            out.push('~');
        } else {
            out.push(c);
        }
        previous_space = c == ' ' || c == '~';
    }
    out
}

/// `text` as a Typst string literal.
pub(crate) fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut start = 0;
    for (i, &byte) in text.as_bytes().iter().enumerate() {
        if !STRING_BYTES.get(usize::from(byte)).copied().unwrap_or(true) || i < start {
            continue;
        }
        let Some(c) = text.get(i..).and_then(|t| t.chars().next()) else {
            continue;
        };
        let replacement = match c {
            '"' => "\\\"",
            '\\' => "\\\\",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            c if c.is_control() || is_newline(c) => {
                out.push_str(text.get(start..i).unwrap_or_default());
                let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
                start = i + c.len_utf8();
                continue;
            }
            _ => continue,
        };
        out.push_str(text.get(start..i).unwrap_or_default());
        out.push_str(replacement);
        start = i + c.len_utf8();
    }
    out.push_str(text.get(start..).unwrap_or_default());
    out.push('"');
    out
}

/// Inline code: backticks where they can hold it, a `raw` call otherwise.
fn raw_inline(text: &str) -> String {
    let text = text.replace('\n', " ");
    if text.is_empty() || text.contains('`') {
        format!("#raw({})", string(&text))
    } else {
        format!("`{text}`")
    }
}

/// Whether `uri` has a scheme other than `file`.
fn is_remote(uri: &str) -> bool {
    uri.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && scheme != "file"
    })
}

/// A label for the id `id`.
fn label(id: &str) -> String {
    let clean: String = id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':') {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("<{clean}>")
}

/// A Typst length for the docutils length `value`, scaled by `scale` percent.
fn length(value: &str, scale: Option<i64>) -> Option<String> {
    let value = value.trim();
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: f64 = number.parse().ok()?;
    #[allow(clippy::cast_precision_loss)]
    let number = number * scale.map_or(1.0, |s| s as f64 / 100.0);
    let (number, unit) = match unit.trim() {
        "" | "px" => (number * 0.75, "pt"),
        "pc" => (number * 12.0, "pt"),
        "ex" => (number * 0.5, "em"),
        unit @ ("pt" | "mm" | "cm" | "in" | "em" | "%") => (number, unit),
        _ => return None,
    };
    let number = format!("{number:.3}");
    let number = number.trim_end_matches('0').trim_end_matches('.');
    Some(format!("{number}{unit}"))
}

/// Python's `str.title` of a label, as admonitions show their kind.
fn py_title(label: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in label.chars() {
        if c.is_alphabetic() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstx_core::{ParseOptions, parse};

    fn body(src: &str) -> String {
        let doc = parse(src, &ParseOptions::default()).unwrap();
        let opts = TypstOptions { preamble: false };
        to_string(&doc, &opts)
    }

    #[test]
    fn escapes() {
        assert_eq!(
            escape("a*b_c #x $y [z] @r <l> \\"),
            "a\\*b\\_c \\#x \\$y \\[z\\] \\@r \\<l> \\\\"
        );
        assert_eq!(
            escape("a--b -? ... // http://x"),
            "a\\--b \\-? \\... \\// http\\:\\//x"
        );
        assert_eq!(escape("a\u{2028}= b"), "a = b");
        assert_eq!(string("a\u{2028}b"), "\"a\\u{2028}b\"");
        assert_eq!(line_start("- x"), "\\- x");
        assert_eq!(line_start("12. x"), "12\\. x");
        assert_eq!(line_start("12 x"), "12 x");
    }

    #[test]
    fn writes_markup() {
        assert_eq!(
            body(
                "Title\n=====\n\nSome *emphasis*, **strong** and ``code``.\n\nSection\n-------\n\n- one\n- two\n\n  more\n"
            ),
            "#set document(title: \"Title\")\n\n#metadata(none) <title>\n\n#rst-title[Title]\n\nSome #emph[emphasis], #strong[strong] and `code`.\n\n= Section <section>\n\n- one\n- two\n\n  more\n"
        );
    }

    #[test]
    fn writes_footnotes_and_links() {
        let text = body(
            "Text [#]_ and [#]_ again [1]_ and `link <https://x.org>`_.\n\n.. [#] One.\n.. [#] Two.\n",
        );
        assert!(
            text.contains(
                "Text #footnote[One.] <footnote-1> and #footnote[Two.] <footnote-2> again #footnote(<footnote-1>)"
            ),
            "{text}"
        );
        assert!(
            text.contains("#link(\"https://x.org\")[link]#metadata(none) <link>."),
            "{text}"
        );
    }

    #[test]
    fn writes_code_and_tables() {
        let text = body(
            ".. code:: python\n\n   if x:\n       pass\n\n===== =====\nA     B\n===== =====\n1     2\n===== =====\n",
        );
        assert!(
            text.contains("#raw(block: true, lang: \"python\", \"if x:\\n    pass\")"),
            "{text}"
        );
        assert!(
            text.contains(
                "#table(\n  columns: (5fr, 5fr,),\n  table.header([A], [B]),\n  [1],\n  [2],\n)"
            ),
            "{text}"
        );
    }

    #[test]
    fn lists_keep_their_numbering() {
        let text = body("3. three\n4. four\n");
        assert_eq!(
            text,
            "#enum(numbering: \"1.\", start: 3, [\nthree\n], [\nfour\n])\n"
        );
        let text = body("a) one\nb) two\n");
        assert!(text.starts_with("#enum(numbering: \"a)\""), "{text}");
    }

    #[test]
    fn lengths() {
        assert_eq!(length("100px", None).as_deref(), Some("75pt"));
        assert_eq!(length("50%", Some(50)).as_deref(), Some("25%"));
        assert_eq!(length("2em", None).as_deref(), Some("2em"));
        assert_eq!(length("1furlong", None), None);
    }
}
