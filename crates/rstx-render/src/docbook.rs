// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! DocBook 5: an `article`, valid against DocBook's schema.
//!
//! The title, subtitle, bibliographic fields and abstract go into the
//! article's `info`, sections become `section`s, footnotes `footnote`s at
//! their first reference (`footnoteref` at the others), citations a
//! `bibliolist`, tables CALS tables, and the ids of elements `xml:id`s that
//! internal references link to. Math is written as `MathML`, converted
//! from LaTeX as the HTML writer converts it. Admonitions DocBook has no
//! element for keep their kind as a `role` of the closest one (`danger`
//! is a `warning`, `hint` a `tip`). What DocBook cannot show (raw content in
//! other formats, the header and footer of pages) is left out and
//! reported.
//!
//! ```
//! let doc = rstx_core::parse("Hello, *world*!\n", &rstx_core::ParseOptions::default())?;
//! let docbook = rstx_render::docbook::to_string(&doc, &rstx_render::docbook::DocBookOptions::default());
//! assert!(docbook.contains("<para>Hello, <emphasis>world</emphasis>!</para>"));
//! # Ok::<(), rstx_core::InputError>(())
//! ```

use std::fmt::Write as _;

use rstx_core::hash::{HashMap, HashSet};
use rstx_core::{AttrValue, Diagnostic, Document, Level, Node, NodeId, NodeKind};

use crate::classes::{astext, is_text_element};
use crate::nodeset::NodeSet;

/// The options of the DocBook writer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct DocBookOptions {}

/// A DocBook document and what it cannot show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DocBook {
    /// The document.
    pub text: String,
    /// Warnings about what the document leaves out.
    pub diagnostics: Vec<Diagnostic>,
}

/// Writes `doc` as DocBook, with the writer's warnings.
pub fn convert(doc: &Document, opts: &DocBookOptions) -> DocBook {
    let _ = opts;
    Writer::new(doc).run()
}

/// Writes `doc` as DocBook.
pub fn to_string(doc: &Document, opts: &DocBookOptions) -> String {
    convert(doc, opts).text
}

/// The output of a node.
enum Out {
    /// Inline content.
    Inline(String),
    /// Block elements, one per line or more.
    Blocks(Vec<String>),
    /// Nothing.
    None,
}

struct Frame {
    id: NodeId,
    children: Vec<NodeId>,
    next: usize,
    outs: Vec<(NodeId, Out)>,
}

struct Writer<'a> {
    doc: &'a Document,
    diagnostics: Vec<Diagnostic>,
    /// The bodies of the footnotes that are referred to, by their first id.
    footnotes: HashMap<String, String>,
    /// The first id of the footnotes that are referred to, by each id.
    footnote_ids: HashMap<String, String>,
    footnotes_written: HashSet<String>,
    /// Nodes whose ids are written.
    labelled: NodeSet,
    /// Whether the bodies of footnotes are being written, whose references
    /// refer to footnotes written elsewhere.
    preparing: bool,
}

impl<'a> Writer<'a> {
    fn new(doc: &'a Document) -> Self {
        Writer {
            doc,
            diagnostics: Vec::new(),
            footnotes: HashMap::default(),
            footnote_ids: HashMap::default(),
            footnotes_written: HashSet::default(),
            labelled: NodeSet::new(doc),
            preparing: false,
        }
    }

    fn run(mut self) -> DocBook {
        let root = self.doc.root();
        self.prepare(root);
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        let language = self.doc.language_code().replace('_', "-");
        let id = self.id_attr(root);
        let _ = writeln!(
            out,
            "<article xmlns=\"http://docbook.org/ns/docbook\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"5.0\" xml:lang=\"{}\"{id}>",
            attr(&language)
        );
        let children: Vec<NodeId> = self.doc.children(root).collect();
        let mut info = Vec::new();
        let mut body = Vec::new();
        for child in children {
            let kind = self.kind(child);
            let out = self.render(child);
            match kind {
                Some(NodeKind::Title) => {
                    let id_attr = self.id_attr(child);
                    // The document's ids after the first (the article's).
                    let anchors = self.anchors(root);
                    info.push(format!(
                        "<title{id_attr}>{anchors}{}</title>",
                        inline_of(out)
                    ));
                }
                Some(NodeKind::Subtitle) => {
                    let id_attr = self.id_attr(child);
                    let anchors = self.anchors(child);
                    info.push(format!(
                        "<subtitle{id_attr}>{anchors}{}</subtitle>",
                        inline_of(out)
                    ));
                }
                Some(NodeKind::Docinfo) => info.extend(blocks_of(out)),
                Some(NodeKind::Topic)
                    if self.has_class(child, "abstract")
                        && body.iter().all(|b: &String| {
                            b.starts_with("<dedication") || b.starts_with("<!--")
                        }) =>
                {
                    info.extend(blocks_of(out));
                }
                _ => body.extend(blocks_of(out)),
            }
        }
        if !info.iter().any(|i| i.starts_with("<title>")) {
            // An article has a title.
            let title = match self.node(root).and_then(|n| n.attr("title")) {
                Some(AttrValue::Str(t)) => format!("<title>{}</title>", text(t)),
                _ => "<title/>".to_owned(),
            };
            info.insert(0, title);
        }
        let keywords = self.keywords(root);
        if !keywords.is_empty() {
            info.push(format!("<keywordset>{keywords}</keywordset>"));
        }
        if !info.is_empty() {
            out.push_str("<info>\n");
            out.push_str(&info.join("\n"));
            out.push_str("\n</info>\n");
        }
        let mut body = after_sections(body);
        if body.iter().all(|b| b.starts_with("<!--")) {
            // An article needs content.
            body.push("<para/>".to_owned());
        }
        out.push_str(&body.join("\n"));
        out.push_str("\n</article>\n");
        DocBook {
            text: out,
            diagnostics: self.diagnostics,
        }
    }

    /// The bodies of the footnotes that are referred to.
    fn prepare(&mut self, root: NodeId) {
        let mut stack = vec![(root, false)];
        let mut referred = HashSet::default();
        let mut footnotes = Vec::new();
        while let Some((id, in_footnote)) = stack.pop() {
            let kind = self.kind(id);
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
            stack.extend(self.doc.children(id).map(|c| (c, in_footnote)));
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
                for id in ids {
                    self.footnote_ids.insert(id.clone(), first.clone());
                }
            }
        }
        self.preparing = true;
        for footnote in footnotes {
            let ids = self.list_attr(footnote, "ids");
            let Some(first) = ids.first().cloned() else {
                continue;
            };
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
            // A footnote's other ids are anchors in it.
            let anchors = anchor_list(ids.iter().skip(1));
            if !anchors.is_empty() {
                blocks.insert(0, format!("<para>{anchors}</para>"));
            }
            self.footnotes.insert(first, blocks.join("\n"));
        }
        self.preparing = false;
    }

    fn keywords(&self, root: NodeId) -> String {
        let mut out = String::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if self.kind(id) == Some(NodeKind::Meta)
                && self.str_attr(id, "name") == Some("keywords")
                && let Some(content) = self.str_attr(id, "content")
            {
                for keyword in content.split(',').map(str::trim).filter(|k| !k.is_empty()) {
                    let _ = write!(out, "<keyword>{}</keyword>", text(keyword));
                }
            }
            let children: Vec<NodeId> = self.doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        out
    }

    fn render(&mut self, start: NodeId) -> Out {
        let mut stack = vec![self.frame(start)];
        let mut result = Out::None;
        while let Some(frame) = stack.last_mut() {
            if let Some(&child) = frame.children.get(frame.next) {
                frame.next += 1;
                if self.is_leaf(child) {
                    let out = self.write(child, Vec::new());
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
            let out = self.write(frame.id, frame.outs);
            match stack.last_mut() {
                Some(parent) => parent.outs.push((frame.id, out)),
                None => result = out,
            }
        }
        result
    }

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

    fn parent_kind(&self, id: NodeId) -> Option<NodeKind> {
        self.node(id)
            .and_then(Node::parent)
            .and_then(|p| self.kind(p))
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

    /// ` xml:id="..."` for the first id of `id` (once), and anchors for
    /// the others.
    fn id_attr(&mut self, id: NodeId) -> String {
        if !self.labelled.insert(id) {
            return String::new();
        }
        self.list_attr(id, "ids")
            .first()
            .map_or_else(String::new, |i| format!(" xml:id=\"{}\"", attr(i)))
    }

    /// Anchors for the ids of `id` after its first.
    fn anchors(&self, id: NodeId) -> String {
        anchor_list(self.list_attr(id, "ids").iter().skip(1))
    }

    /// Anchors for all ids of `id`, unless they are written.
    fn all_anchors(&mut self, id: NodeId) -> String {
        if !self.labelled.insert(id) {
            return String::new();
        }
        anchor_list(self.list_attr(id, "ids").iter())
    }

    /// A block element `tag` with the ids of `id`, its title and its blocks.
    fn element(
        &mut self,
        tag: &str,
        attrs: &str,
        id: NodeId,
        title: Option<String>,
        blocks: Vec<String>,
    ) -> String {
        let id_attr = self.id_attr(id);
        let anchors = self.anchors(id);
        // Elements whose content cannot start with a paragraph have the
        // anchors before them.
        let outside = matches!(
            tag,
            "informaltable"
                | "table"
                | "informalfigure"
                | "figure"
                | "itemizedlist"
                | "orderedlist"
                | "variablelist"
        );
        let mut out = String::new();
        if title.is_none() && outside && !anchors.is_empty() {
            let _ = writeln!(out, "<para>{anchors}</para>");
        }
        let _ = write!(out, "<{tag}{attrs}{id_attr}>");
        if let Some(title) = title {
            let _ = write!(out, "\n<title>{title}{anchors}</title>");
        } else if !anchors.is_empty() && !outside {
            let _ = write!(out, "\n<para>{anchors}</para>");
        }
        let blocks = with_content(blocks);
        for block in blocks {
            out.push('\n');
            out.push_str(&block);
        }
        let _ = write!(out, "\n</{tag}>");
        out
    }

    // ---- writing ----

    #[allow(clippy::too_many_lines)]
    fn write(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        use NodeKind as K;
        let Some(kind) = self.kind(id) else {
            return Out::None;
        };
        match kind {
            K::Text => Out::Inline(text(self.node(id).and_then(Node::text).unwrap_or_default())),
            K::Section => {
                let (title, blocks) = self.split_title(outs);
                let blocks = after_sections(blocks);
                let title = title.unwrap_or_default();
                Out::Blocks(vec![self.element("section", "", id, Some(title), blocks)])
            }
            K::Topic => {
                let (title, blocks) = self.split_title(outs);
                if self.has_class(id, "abstract") {
                    return Out::Blocks(vec![self.element("abstract", "", id, title, blocks)]);
                }
                if self.has_class(id, "dedication") {
                    return Out::Blocks(vec![self.element("dedication", "", id, title, blocks)]);
                }
                let role = self.list_attr(id, "classes").first().map_or_else(
                    || " role=\"topic\"".to_owned(),
                    |c| format!(" role=\"{}\"", attr(c)),
                );
                Out::Blocks(vec![self.element("sidebar", &role, id, title, blocks)])
            }
            K::Sidebar => {
                let mut title = None;
                let mut subtitle = None;
                let mut blocks = Vec::new();
                for (child, out) in outs {
                    match self.kind(child) {
                        Some(K::Title) => title = Some(inline_of(out)),
                        Some(K::Subtitle) => subtitle = Some(inline_of(out)),
                        _ => blocks.extend(blocks_of(out)),
                    }
                }
                if let Some(subtitle) = subtitle {
                    blocks.insert(0, format!("<para><emphasis>{subtitle}</emphasis></para>"));
                }
                Out::Blocks(vec![self.element("sidebar", "", id, title, blocks)])
            }
            K::Title
            | K::Subtitle
            | K::Term
            | K::Caption
            | K::Attribution
            | K::Label
            | K::Classifier
            | K::FieldName
            | K::Option
            | K::Line => Out::Inline(inline(outs)),
            K::Rubric => Out::Blocks(vec![format!(
                "<bridgehead{}>{}</bridgehead>",
                self.id_attr(id),
                inline(outs)
            )]),
            K::Paragraph => {
                let id_attr = self.id_attr(id);
                let anchors = self.anchors(id);
                Out::Blocks(vec![format!(
                    "<para{id_attr}>{anchors}{}</para>",
                    inline(outs)
                )])
            }
            K::Emphasis => self.phrase("emphasis", "", id, outs),
            K::Strong => self.phrase("emphasis", " role=\"strong\"", id, outs),
            K::TitleReference => self.phrase("citetitle", "", id, outs),
            K::Subscript => self.phrase("subscript", "", id, outs),
            K::Superscript => self.phrase("superscript", "", id, outs),
            K::Abbreviation => self.phrase("abbrev", "", id, outs),
            K::Acronym => self.phrase("acronym", "", id, outs),
            K::Inline => {
                let classes = self.list_attr(id, "classes").join(" ");
                let role = if classes.is_empty() {
                    String::new()
                } else {
                    format!(" role=\"{}\"", attr(&classes))
                };
                self.phrase("phrase", &role, id, outs)
            }
            K::Problematic => self.phrase("phrase", " role=\"problematic\"", id, outs),
            K::Generated => self.phrase("phrase", " role=\"generated\"", id, outs),
            K::Literal => {
                let id_attr = self.id_attr(id);
                Out::Inline(format!(
                    "<literal{id_attr}>{}</literal>",
                    text(&self.astext(id))
                ))
            }
            K::Reference => {
                let content = inline(outs);
                let anchors = self.all_anchors(id);
                if let Some(uri) = self.str_attr(id, "refuri") {
                    Out::Inline(format!(
                        "{anchors}<link xlink:href=\"{}\">{content}</link>",
                        attr(&uri_ref(uri))
                    ))
                } else if let Some(refid) = self.str_attr(id, "refid") {
                    Out::Inline(format!(
                        "{anchors}<link linkend=\"{}\">{content}</link>",
                        attr(refid)
                    ))
                } else {
                    Out::Inline(format!("{anchors}{content}"))
                }
            }
            K::Target => {
                let content = inline(outs);
                let anchors = self.all_anchors(id);
                Out::Inline(format!("{anchors}{content}"))
            }
            K::FootnoteReference => self.footnote_reference(id),
            K::CitationReference => {
                let label = text(&self.astext(id));
                match self.str_attr(id, "refid") {
                    Some(refid) => Out::Inline(format!(
                        "<citation><link linkend=\"{}\">{label}</link></citation>",
                        attr(refid)
                    )),
                    None => Out::Inline(format!("<citation>{label}</citation>")),
                }
            }
            K::Footnote => self.footnote(id),
            K::Citation => {
                let mut label = String::new();
                let mut body = Vec::new();
                for (child, out) in outs {
                    if self.kind(child) == Some(K::Label) {
                        label = inline_of(out);
                    } else {
                        body.push(strip_para(&blocks_of(out).join(" ")));
                    }
                }
                let id_attr = self.id_attr(id);
                Out::Blocks(vec![format!(
                    "<bibliolist>\n<bibliomixed{id_attr}><abbrev>{label}</abbrev> {}</bibliomixed>\n</bibliolist>",
                    body.join(" ")
                )])
            }
            K::Image => self.image(id),
            K::Figure => self.figure(id, outs),
            K::Legend => Out::Blocks(blocks_of_all(outs)),
            K::LiteralBlock | K::DoctestBlock => self.literal_block(id, kind),
            K::Math => Out::Inline(self.math(id, false)),
            K::MathBlock => Out::Blocks(vec![self.math(id, true)]),
            K::BulletList => {
                let items = list_items(outs);
                Out::Blocks(vec![self.element("itemizedlist", "", id, None, items)])
            }
            K::EnumeratedList => {
                let numeration = match self.str_attr(id, "enumtype").unwrap_or("arabic") {
                    "loweralpha" => "loweralpha",
                    "upperalpha" => "upperalpha",
                    "lowerroman" => "lowerroman",
                    "upperroman" => "upperroman",
                    _ => "arabic",
                };
                let mut attrs = format!(" numeration=\"{numeration}\"");
                if let Some(start) = self.int_attr(id, "start").filter(|&s| s != 1) {
                    let _ = write!(attrs, " startingnumber=\"{start}\"");
                }
                let items = list_items(outs);
                Out::Blocks(vec![self.element("orderedlist", &attrs, id, None, items)])
            }
            K::ListItem
            | K::Definition
            | K::FieldBody
            | K::Description
            | K::Entry
            | K::Compound
            | K::Container
            | K::Document => {
                let mut blocks = blocks_of_all(outs);
                let anchors = self.all_anchors(id);
                if !anchors.is_empty() {
                    blocks.insert(0, format!("<para>{anchors}</para>"));
                }
                Out::Blocks(blocks)
            }
            K::DefinitionList | K::FieldList | K::OptionList => {
                let role = match kind {
                    K::FieldList => " role=\"field-list\"",
                    K::OptionList => " role=\"option-list\"",
                    _ => "",
                };
                let entries = blocks_of_all(outs);
                Out::Blocks(vec![self.element("variablelist", role, id, None, entries)])
            }
            K::DefinitionListItem => {
                let mut terms = Vec::new();
                let mut body = Vec::new();
                for (child, out) in outs {
                    match self.kind(child) {
                        Some(K::Term) => terms.push(inline_of(out)),
                        Some(K::Classifier) => {
                            if let Some(term) = terms.last_mut() {
                                let _ = write!(
                                    term,
                                    " : <phrase role=\"classifier\">{}</phrase>",
                                    inline_of(out)
                                );
                            }
                        }
                        _ => body.extend(blocks_of(out)),
                    }
                }
                Out::Blocks(vec![self.varlistentry(id, &terms, body)])
            }
            K::Field if self.parent_kind(id) == Some(K::Docinfo) => {
                // A bibliographic field DocBook has no element for.
                let mut parts = outs.into_iter().map(|(_, o)| inline_of(o));
                let name = parts.next().unwrap_or_default();
                let body: Vec<String> = parts.collect();
                Out::Blocks(vec![format!(
                    "<bibliomisc role=\"{}\">{}</bibliomisc>",
                    attr(&strip_tags(&name)),
                    body.join(" ")
                )])
            }
            K::Field | K::OptionListItem => {
                let mut term = String::new();
                let mut body = Vec::new();
                for (i, (_, out)) in outs.into_iter().enumerate() {
                    if i == 0 {
                        term = inline_of(out);
                    } else {
                        body.extend(blocks_of(out));
                    }
                }
                Out::Blocks(vec![self.varlistentry(id, &[term], body)])
            }
            K::OptionGroup => {
                let parts: Vec<String> = outs.into_iter().map(|(_, o)| inline_of(o)).collect();
                Out::Inline(parts.join(", "))
            }
            K::OptionString => Out::Inline(format!("<option>{}</option>", inline(outs))),
            K::OptionArgument => {
                let delimiter = self.str_attr(id, "delimiter").unwrap_or(" ");
                Out::Inline(format!(
                    "{}<replaceable>{}</replaceable>",
                    text(delimiter),
                    inline(outs)
                ))
            }
            K::Docinfo => {
                let blocks = blocks_of_all(outs);
                self.labelled.insert(id);
                Out::Blocks(blocks)
            }
            K::Author => {
                let name = inline(outs);
                if self.parent_kind(id) == Some(K::Authors) {
                    Out::Inline(format!("<author><personname>{name}</personname></author>"))
                } else {
                    Out::Blocks(vec![format!(
                        "<author><personname>{name}</personname></author>"
                    )])
                }
            }
            K::Authors => {
                let authors: Vec<String> = outs.into_iter().map(|(_, o)| inline_of(o)).collect();
                Out::Blocks(vec![format!(
                    "<authorgroup>{}</authorgroup>",
                    authors.join("")
                )])
            }
            K::Organization => Out::Blocks(vec![format!("<orgname>{}</orgname>", inline(outs))]),
            K::Address => Out::Blocks(vec![format!(
                "<address>{}</address>",
                text(&self.astext(id))
            )]),
            K::Contact => Out::Blocks(vec![format!(
                "<bibliomisc role=\"contact\">{}</bibliomisc>",
                inline(outs)
            )]),
            K::Version => Out::Blocks(vec![format!("<releaseinfo>{}</releaseinfo>", plain(&outs))]),
            K::Revision => Out::Blocks(vec![format!(
                "<releaseinfo role=\"revision\">{}</releaseinfo>",
                plain(&outs)
            )]),
            K::Status => Out::Blocks(vec![format!(
                "<releaseinfo role=\"status\">{}</releaseinfo>",
                plain(&outs)
            )]),
            K::Date => Out::Blocks(vec![format!("<date>{}</date>", plain(&outs))]),
            K::Copyright => Out::Blocks(vec![format!(
                "<legalnotice><para>{}</para></legalnotice>",
                inline(outs)
            )]),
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
                let tag = if self.has_class(id, "epigraph") {
                    "epigraph"
                } else {
                    "blockquote"
                };
                if let Some(attribution) = attribution {
                    body.insert(0, format!("<attribution>{attribution}</attribution>"));
                }
                Out::Blocks(vec![self.element(tag, "", id, None, body)])
            }
            K::LineBlock => {
                let lines = self.line_block_lines(id, outs, 0);
                let id_attr = self.id_attr(id);
                if self.parent_kind(id) == Some(K::LineBlock) {
                    Out::Inline(lines.join("\n"))
                } else {
                    Out::Blocks(vec![format!(
                        "<literallayout{id_attr}>{}</literallayout>",
                        lines.join("\n")
                    )])
                }
            }
            K::Note
            | K::Tip
            | K::Hint
            | K::Important
            | K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Warning
            | K::Admonition => {
                let (title, blocks) = self.split_title(outs);
                let (tag, role) = match kind {
                    K::Note => ("note", None),
                    K::Tip => ("tip", None),
                    K::Hint => ("tip", Some("hint")),
                    K::Important => ("important", None),
                    K::Attention => ("important", Some("attention")),
                    K::Caution => ("caution", None),
                    K::Warning => ("warning", None),
                    K::Danger => ("warning", Some("danger")),
                    K::Error => ("warning", Some("error")),
                    _ => ("note", Some("admonition")),
                };
                let role = role.map_or_else(String::new, |r| format!(" role=\"{r}\""));
                Out::Blocks(vec![self.element(tag, &role, id, title, blocks)])
            }
            K::SystemMessage => {
                let level = self.int_attr(id, "level").unwrap_or(0);
                let kind_name = self.str_attr(id, "type").unwrap_or("");
                let mut title = format!("System Message: {}/{level}", text(kind_name));
                if let Some(source) = self.str_attr(id, "source") {
                    let _ = write!(title, " ({}", text(source));
                    if let Some(line) = self.int_attr(id, "line") {
                        let _ = write!(title, ", line {line}");
                    }
                    title.push(')');
                }
                let blocks = blocks_of_all(outs);
                Out::Blocks(vec![self.element(
                    "warning",
                    " role=\"system-message\"",
                    id,
                    Some(title),
                    blocks,
                )])
            }
            K::Transition => Out::Blocks(vec![format!(
                "<bridgehead role=\"transition\"{}/>",
                self.id_attr(id)
            )]),
            K::Table => self.table(id),
            K::Raw => self.raw(id),
            // Characters XML does not allow are left out first, as dashes
            // around them would meet.
            K::Comment => Out::Blocks(vec![format!(
                "<!-- {} -->",
                comment_text(&xml_chars(&self.astext(id)))
            )]),
            K::Decoration => {
                if self.doc.children(id).next().is_some() {
                    self.lose(
                        id,
                        "DocBook has no headers and footers of pages; they are left out.",
                    );
                }
                self.labelled.insert(id);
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
                if outs.iter().any(|(_, o)| matches!(o, Out::Blocks(_))) {
                    Out::Blocks(blocks_of_all(outs))
                } else {
                    Out::Inline(inline(outs))
                }
            }
        }
    }

    fn phrase(&mut self, tag: &str, attrs: &str, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let id_attr = self.id_attr(id);
        let anchors = self.anchors(id);
        Out::Inline(format!(
            "<{tag}{attrs}{id_attr}>{anchors}{}</{tag}>",
            inline(outs)
        ))
    }

    fn split_title(&self, outs: Vec<(NodeId, Out)>) -> (Option<String>, Vec<String>) {
        let mut title = None;
        let mut blocks = Vec::new();
        for (child, out) in outs {
            if self.kind(child) == Some(NodeKind::Title) && title.is_none() {
                title = Some(inline_of(out));
            } else {
                blocks.extend(blocks_of(out));
            }
        }
        (title, blocks)
    }

    fn varlistentry(&mut self, id: NodeId, terms: &[String], body: Vec<String>) -> String {
        let id_attr = self.id_attr(id);
        let mut out = format!("<varlistentry{id_attr}>");
        for term in terms {
            let _ = write!(out, "\n<term>{term}</term>");
        }
        let body = with_content(body);
        let _ = write!(
            out,
            "\n<listitem>\n{}\n</listitem>\n</varlistentry>",
            body.join("\n")
        );
        out
    }

    fn line_block_lines(
        &mut self,
        id: NodeId,
        outs: Vec<(NodeId, Out)>,
        _depth: usize,
    ) -> Vec<String> {
        let nested = self.parent_kind(id) == Some(NodeKind::LineBlock);
        let mut lines = Vec::new();
        for (child, out) in outs {
            let content = inline_of(out);
            if self.kind(child) == Some(NodeKind::LineBlock) {
                lines.push(content);
            } else if nested {
                lines.push(format!("    {content}"));
            } else {
                lines.push(content);
            }
        }
        if nested {
            lines = lines
                .join("\n")
                .split('\n')
                .map(|l| {
                    if l.starts_with("    ") {
                        l.to_owned()
                    } else {
                        format!("    {l}")
                    }
                })
                .collect();
        }
        lines
    }

    fn footnote_reference(&mut self, id: NodeId) -> Out {
        self.labelled.insert(id);
        let Some(first) = self
            .str_attr(id, "refid")
            .and_then(|r| self.footnote_ids.get(r))
            .cloned()
        else {
            return Out::Inline(format!(
                "<superscript>{}</superscript>",
                text(&self.astext(id))
            ));
        };
        if self.preparing || self.footnotes_written.contains(&first) {
            return Out::Inline(format!("<footnoteref linkend=\"{}\"/>", attr(&first)));
        }
        let body = self.footnotes.get(&first).cloned().unwrap_or_default();
        self.footnotes_written.insert(first.clone());
        let body = if body.is_empty() {
            "<para/>".to_owned()
        } else {
            body
        };
        Out::Inline(format!(
            "<footnote xml:id=\"{}\">{body}</footnote>",
            attr(&first)
        ))
    }

    /// A footnote no reference writes: a paragraph with its label.
    fn footnote(&mut self, id: NodeId) -> Out {
        if self.labelled.contains(id) {
            return Out::None;
        }
        let label = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Label))
            .map(|l| text(&self.astext(l)))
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
        let id_attr = self.id_attr(id);
        Out::Blocks(vec![format!(
            "<bibliolist role=\"footnote\">\n<bibliomixed{id_attr}><abbrev>{label}</abbrev> {}</bibliomixed>\n</bibliolist>",
            blocks
                .iter()
                .map(|b| strip_para(b))
                .collect::<Vec<_>>()
                .join(" ")
        )])
    }

    fn image(&mut self, id: NodeId) -> Out {
        let uri = self.str_attr(id, "uri").unwrap_or_default();
        let mut attrs = format!(" fileref=\"{}\"", attr(&uri_ref(uri)));
        for (name, docbook) in [("width", "width"), ("height", "depth")] {
            if let Some(value) = self.str_attr(id, name) {
                let _ = write!(attrs, " {docbook}=\"{}\"", attr(&length(value)));
            }
        }
        if let Some(scale) = self.int_attr(id, "scale") {
            let _ = write!(attrs, " scale=\"{scale}\"");
        }
        if let Some(align) = self
            .str_attr(id, "align")
            .filter(|a| matches!(*a, "left" | "center" | "right"))
        {
            let _ = write!(attrs, " align=\"{align}\"");
        }
        let alt = self
            .str_attr(id, "alt")
            .map(|a| format!("<textobject><phrase>{}</phrase></textobject>", text(a)))
            .unwrap_or_default();
        let id_attr = self.id_attr(id);
        let anchors = self.anchors(id);
        let inline = self.parent_kind(id).is_some_and(is_text_element)
            || self.parent_kind(id) == Some(NodeKind::Reference);
        let object = format!("<imageobject><imagedata{attrs}/></imageobject>{alt}");
        if inline {
            Out::Inline(format!(
                "{anchors}<inlinemediaobject{id_attr}>{object}</inlinemediaobject>"
            ))
        } else if self.parent_kind(id) == Some(NodeKind::Figure) {
            Out::Inline(format!(
                "<mediaobject{id_attr}>{object}</mediaobject>{anchors}"
            ))
        } else {
            let anchors = if anchors.is_empty() {
                String::new()
            } else {
                format!("<para>{anchors}</para>\n")
            };
            Out::Blocks(vec![format!(
                "{anchors}<mediaobject{id_attr}>{object}</mediaobject>"
            )])
        }
    }

    fn figure(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let mut caption = None;
        let mut media = Vec::new();
        let mut legend = Vec::new();
        for (child, out) in outs {
            match self.kind(child) {
                Some(NodeKind::Caption) => caption = Some(inline_of(out)),
                Some(NodeKind::Image) => media.push(inline_of(out)),
                Some(NodeKind::Reference) => {
                    // A linked image: the link on the image's media.
                    let link = if let Some(uri) = self.str_attr(child, "refuri") {
                        format!(" xlink:href=\"{}\"", attr(&uri_ref(uri)))
                    } else if let Some(refid) = self.str_attr(child, "refid") {
                        format!(" linkend=\"{}\"", attr(refid))
                    } else {
                        String::new()
                    };
                    let content = inline_of(out);
                    let inner = content
                        .find("<inlinemediaobject")
                        .and_then(|start| {
                            let end = content.rfind("</inlinemediaobject>")?
                                + "</inlinemediaobject>".len();
                            content.get(start..end)
                        })
                        .unwrap_or_default()
                        .replace("inlinemediaobject", "mediaobject");
                    media.push(inner.replacen("<mediaobject", &format!("<mediaobject{link}"), 1));
                }
                _ => legend.extend(blocks_of(out)),
            }
        }
        let mut blocks = media;
        blocks.extend(legend);
        let tag = if caption.is_some() {
            "figure"
        } else {
            "informalfigure"
        };
        Out::Blocks(vec![self.element(tag, "", id, caption, blocks)])
    }

    fn literal_block(&mut self, id: NodeId, kind: NodeKind) -> Out {
        let id_attr = self.id_attr(id);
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
        let parsed = kind == NodeKind::LiteralBlock
            && !self.has_class(id, "code")
            && self
                .doc
                .children(id)
                .any(|c| self.kind(c) != Some(NodeKind::Text));
        if parsed {
            let children: Vec<NodeId> = self.doc.children(id).collect();
            let mut content = String::new();
            for child in children {
                let out = self.render(child);
                content.push_str(&inline_of(out));
            }
            return Out::Blocks(vec![format!(
                "<literallayout class=\"monospaced\"{id_attr}>{content}</literallayout>"
            )]);
        }
        let language = language.map_or_else(String::new, |l| format!(" language=\"{}\"", attr(&l)));
        Out::Blocks(vec![format!(
            "<programlisting{language}{id_attr}>{}</programlisting>",
            text(&self.astext(id))
        )])
    }

    fn math(&mut self, id: NodeId, block: bool) -> String {
        let tex = self.astext(id);
        let id_attr = self.id_attr(id);
        let (tag, inner) = if block {
            ("informalequation", "")
        } else {
            ("inlineequation", "")
        };
        let _ = inner;
        match crate::html::tex2mathml(&tex, block) {
            Ok(mathml) => format!(
                "<{tag}{id_attr}>{}</{tag}>",
                mathml.replace("&ApplyFunction;", "\u{2061}")
            ),
            Err(e) => {
                let message = format!("Math cannot be converted to MathML: {}", e.0);
                self.lose(id, &message);
                format!(
                    "<{tag}{id_attr}><alt role=\"tex\">{0}</alt><mathphrase>{0}</mathphrase></{tag}>",
                    text(&tex)
                )
            }
        }
    }

    fn table(&mut self, id: NodeId) -> Out {
        let title = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Title))
            .map(|t| {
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
        let columns = self.int_attr(tgroup, "cols").unwrap_or(0);
        let mut body = format!("<tgroup cols=\"{columns}\">");
        let mut column = 0;
        let parts: Vec<NodeId> = self.doc.children(tgroup).collect();
        for part in parts {
            match self.kind(part) {
                Some(NodeKind::Colspec) => {
                    column += 1;
                    let width = match self.node(part).and_then(|n| n.attr("colwidth")) {
                        Some(AttrValue::Int(n)) => format!(" colwidth=\"{n}*\""),
                        _ => String::new(),
                    };
                    let _ = write!(body, "\n<colspec colname=\"c{column}\"{width}/>");
                }
                Some(kind @ (NodeKind::Thead | NodeKind::Tbody)) => {
                    let tag = if kind == NodeKind::Thead {
                        "thead"
                    } else {
                        "tbody"
                    };
                    let _ = write!(body, "\n<{tag}>");
                    let rows: Vec<NodeId> = self.doc.children(part).collect();
                    for row in rows {
                        body.push_str("\n<row>");
                        let entries: Vec<NodeId> = self.doc.children(row).collect();
                        let mut col = 1;
                        for entry in entries {
                            let morecols = self.int_attr(entry, "morecols").unwrap_or(0).max(0);
                            let mut attrs = String::new();
                            if morecols > 0 {
                                let _ = write!(
                                    attrs,
                                    " namest=\"c{col}\" nameend=\"c{}\"",
                                    col + morecols
                                );
                            }
                            if let Some(n) = self.int_attr(entry, "morerows").filter(|&n| n > 0) {
                                let _ = write!(attrs, " morerows=\"{n}\"");
                            }
                            col += morecols + 1;
                            let out = self.render(entry);
                            let content = match out {
                                Out::Inline(s) => s,
                                other => blocks_of(other).join("\n"),
                            };
                            let id_attr = self.id_attr(entry);
                            let _ = write!(body, "\n<entry{attrs}{id_attr}>{content}</entry>");
                        }
                        body.push_str("\n</row>");
                    }
                    let _ = write!(body, "\n</{tag}>");
                }
                _ => {}
            }
        }
        body.push_str("\n</tgroup>");
        let tag = if title.is_some() {
            "table"
        } else {
            "informaltable"
        };
        Out::Blocks(vec![self.element(tag, "", id, title, vec![body])])
    }

    fn raw(&mut self, id: NodeId) -> Out {
        let formats = self.str_attr(id, "format").unwrap_or_default();
        if formats.split_whitespace().any(|f| f == "docbook") {
            let content = self.astext(id);
            return if self.parent_kind(id).is_some_and(is_text_element) {
                Out::Inline(content)
            } else {
                Out::Blocks(vec![content])
            };
        }
        let message = format!("Raw content in the format {formats:?} is left out.");
        self.lose(id, &message);
        Out::None
    }
}

/// `blocks` with the blocks after a section in sections of their own, as
/// DocBook has no blocks after sections; comments stay where they are.
fn after_sections(blocks: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut trailing: Vec<String> = Vec::new();
    let mut seen_section = false;
    let flush = |out: &mut Vec<String>, trailing: &mut Vec<String>| {
        if trailing.iter().any(|b| !b.starts_with("<!--")) {
            out.push(format!(
                "<section role=\"continued\">\n<title/>\n{}\n</section>",
                trailing.join("\n")
            ));
        } else {
            out.append(trailing);
        }
        trailing.clear();
    };
    for block in blocks {
        if block.starts_with("<section") {
            flush(&mut out, &mut trailing);
            seen_section = true;
            out.push(block);
        } else if seen_section {
            trailing.push(block);
        } else {
            out.push(block);
        }
    }
    flush(&mut out, &mut trailing);
    out
}

/// Anchors for `ids`.
fn anchor_list<'s>(ids: impl Iterator<Item = &'s String>) -> String {
    let mut out = String::new();
    for id in ids {
        let _ = write!(out, "<anchor xml:id=\"{}\"/>", attr(id));
    }
    out
}

/// `blocks` with an empty paragraph if they have nothing but comments.
fn with_content(mut blocks: Vec<String>) -> Vec<String> {
    if blocks.iter().all(|b| b.starts_with("<!--")) {
        blocks.push("<para/>".to_owned());
    }
    blocks
}

/// List items from the outputs of `list_item`s.
fn list_items(outs: Vec<(NodeId, Out)>) -> Vec<String> {
    outs.into_iter()
        .map(|(_, out)| {
            let blocks = blocks_of(out);
            let blocks = with_content(blocks);
            format!("<listitem>\n{}\n</listitem>", blocks.join("\n"))
        })
        .collect()
}

/// `uri` with the characters a URI cannot have percent-encoded (brackets
/// too, unless they enclose an IP address as host).
fn uri_ref(uri: &str) -> String {
    let host_brackets = uri.find("://[").and_then(|start| {
        let open = start + 3;
        let close = uri.get(open..)?.find(']')? + open;
        let host_end = uri.get(open..)?.find('/').map_or(uri.len(), |i| i + open);
        (close < host_end).then_some((open, close))
    });
    let mut out = String::with_capacity(uri.len());
    for (i, c) in uri.char_indices() {
        let allowed = c.is_ascii_alphanumeric()
            || "-._~:/?#@!$&'()*+,;=%".contains(c)
            || (matches!(c, '[' | ']') && host_brackets.is_some_and(|(o, e)| i == o || i == e));
        if allowed || !c.is_ascii() {
            out.push(c);
        } else {
            let mut buf = [0; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    // An authority whose last colon is not followed by a port cannot
    // have colons.
    if let Some(start) = out.find("://").map(|i| i + 3)
        && host_brackets.is_none()
    {
        let end = out
            .get(start..)
            .and_then(|r| r.find(['/', '?', '#']))
            .map_or(out.len(), |i| i + start);
        let authority = out.get(start..end).unwrap_or_default();
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let port_ok = host
            .rsplit_once(':')
            .is_none_or(|(h, p)| !h.contains(':') && p.chars().all(|c| c.is_ascii_digit()));
        if !port_ok {
            let encoded = authority.replace(':', "%3A");
            out.replace_range(start..end, &encoded);
        }
    }
    out
}

/// The text of `outs` without markup, for elements that take text only.
fn plain(outs: &[(NodeId, Out)]) -> String {
    let markup: String = outs
        .iter()
        .map(|(_, o)| match o {
            Out::Inline(s) => s.clone(),
            Out::Blocks(b) => b.join(" "),
            Out::None => String::new(),
        })
        .collect();
    text(&strip_tags(&markup))
}

/// `markup` without its tags.
fn strip_tags(markup: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in markup.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The content of a paragraph, for inline-only elements.
fn strip_para(block: &str) -> String {
    block
        .strip_prefix("<para>")
        .and_then(|b| b.strip_suffix("</para>"))
        .map_or_else(|| block.to_owned(), str::to_owned)
}

fn inline_of(out: Out) -> String {
    match out {
        Out::Inline(s) => s,
        Out::Blocks(blocks) => blocks
            .iter()
            .map(|b| strip_para(b))
            .collect::<Vec<_>>()
            .join(" "),
        Out::None => String::new(),
    }
}

fn blocks_of(out: Out) -> Vec<String> {
    match out {
        Out::Inline(s) if s.trim().is_empty() => Vec::new(),
        Out::Inline(s) => vec![format!("<para>{s}</para>")],
        Out::Blocks(blocks) => blocks,
        Out::None => Vec::new(),
    }
}

/// The blocks of `outs`, runs of inline outputs as paragraphs.
fn blocks_of_all(outs: Vec<(NodeId, Out)>) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut run = String::new();
    for (_, out) in outs {
        match out {
            Out::Inline(s) => run.push_str(&s),
            other => {
                if !run.trim().is_empty() {
                    blocks.push(format!("<para>{}</para>", std::mem::take(&mut run)));
                }
                run.clear();
                blocks.extend(blocks_of(other));
            }
        }
    }
    if !run.trim().is_empty() {
        blocks.push(format!("<para>{run}</para>"));
    }
    blocks
}

fn inline(outs: Vec<(NodeId, Out)>) -> String {
    outs.into_iter().map(|(_, o)| inline_of(o)).collect()
}

/// `s` without the characters XML does not allow.
fn xml_chars(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            matches!(c, '\t' | '\n' | '\r')
                || ('\u{20}'..='\u{d7ff}').contains(&c)
                || ('\u{e000}'..='\u{fffd}').contains(&c)
                || c >= '\u{10000}'
        })
        .collect()
}

/// `s` as XML text.
fn text(s: &str) -> String {
    escape(s, false)
}

/// `text` as the text of an XML comment, which may neither contain `--`
/// nor end with `-`: the dashes of a run are spaced (`---` would hold `--`
/// again after a single replacement, and end the comment with `--->`).
fn comment_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '-' && out.ends_with('-') {
            out.push(' ');
        }
        out.push(c);
    }
    let kept = out.trim_end_matches('-').len();
    out.truncate(kept);
    out
}

/// `s` as an XML attribute value.
fn attr(s: &str) -> String {
    escape(s, true)
}

/// `s` escaped as XML text or, for an `attribute`, an attribute value,
/// without the characters XML does not allow; runs of bytes that need
/// nothing are copied at once.
fn escape(s: &str, attribute: bool) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + 8);
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let replacement = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' if attribute => "&quot;",
            b'\n' if attribute => "&#10;",
            b'\t' if attribute => "&#9;",
            b'\r' if attribute => "&#13;",
            b'\t' | b'\n' | b'\r' => continue,
            // Other control characters, which XML does not allow.
            0..0x20 => "",
            // U+FFFE and U+FFFF (EF BF BE, EF BF BF), which it does not
            // allow either.
            0xEF if bytes.get(i + 1) == Some(&0xBF)
                && matches!(bytes.get(i + 2), Some(0xBE | 0xBF)) =>
            {
                out.push_str(s.get(start..i).unwrap_or_default());
                start = i + 3;
                continue;
            }
            _ => continue,
        };
        out.push_str(s.get(start..i).unwrap_or_default());
        out.push_str(replacement);
        start = i + 1;
    }
    out.push_str(s.get(start..).unwrap_or_default());
    out
}

/// A docutils length as DocBook takes it (no unit: pixels).
fn length(value: &str) -> String {
    let value = value.trim();
    if value.ends_with(|c: char| c.is_ascii_digit() || c == '.') {
        format!("{value}px")
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstx_core::{ParseOptions, parse};

    fn docbook(src: &str) -> String {
        let doc = parse(src, &ParseOptions::default()).unwrap();
        to_string(&doc, &DocBookOptions::default())
    }

    #[test]
    fn writes_an_article() {
        let text = docbook(
            "Title\n=====\n\n:Author: Me\n\nSome *emphasis* and ``code`` [#]_.\n\nSection\n-------\n\n- one\n\n.. [#] A note.\n",
        );
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<article xmlns=\"http://docbook.org/ns/docbook\""), "{text}");
        assert!(text.contains("<info>\n<title>Title</title>\n<author><personname>Me</personname></author>\n</info>"), "{text}");
        assert!(text.contains("<para>Some <emphasis>emphasis</emphasis> and <literal>code</literal> <footnote xml:id=\"footnote-1\"><para>A note.</para></footnote>.</para>"), "{text}");
        assert!(text.contains("<section xml:id=\"section\">\n<title>Section</title>\n<itemizedlist>\n<listitem>\n<para>one</para>\n</listitem>\n</itemizedlist>\n</section>"), "{text}");
    }

    #[test]
    fn comments_cannot_end_early() {
        assert_eq!(comment_text("a --- b --> c -"), "a - - - b - -> c ");
        assert!(!comment_text("----->").contains("--"));
        assert_eq!(comment_text(&xml_chars("a-\u{1}-b")), "a- -b");
    }

    #[test]
    fn escapes() {
        assert_eq!(text("a<b & \u{1}c>"), "a&lt;b &amp; c&gt;");
        assert_eq!(attr("\"x\"\n"), "&quot;x&quot;&#10;");
    }
}
