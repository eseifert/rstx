// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: Dave Kuhlman and the Docutils contributors
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND LicenseRef-Docutils-Public-Domain

//! docutils' `ODFTranslator`, visit by visit, building `content.xml` as an
//! element tree as docutils does.
//!
//! docutils' translator removes the generated section numbers of
//! references in a table of contents from the tree; this one skips them.
//! Where docutils' translator fails with a Python exception (a legend of a
//! figure without an image, a definition list nested too deeply), this one
//! writes what it can.

use rstx_core::hash::{HashMap, HashSet};
use rstx_core::{
    AttrValue, Diagnostic, Document, FileRequest, FileResolver, Level, Node, NodeId, NodeKind,
};

use super::OdtOptions;
use super::etree::{El, Tree};
use super::template::{STYLES_XML, TABLE_STYLES};
use crate::classes::{astext, is_text_element};

/// The namespace declarations of `content.xml`'s root
/// (`CONTENT_NAMESPACE_ATTRIB`), which raw ODT content is parsed with.
pub(super) const CONTENT_NAMESPACES: &[(&str, &str)] = &[
    (
        "xmlns:chart",
        "urn:oasis:names:tc:opendocument:xmlns:chart:1.0",
    ),
    ("xmlns:dc", "http://purl.org/dc/elements/1.1/"),
    ("xmlns:dom", "http://www.w3.org/2001/xml-events"),
    (
        "xmlns:dr3d",
        "urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0",
    ),
    (
        "xmlns:draw",
        "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0",
    ),
    (
        "xmlns:fo",
        "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
    ),
    (
        "xmlns:form",
        "urn:oasis:names:tc:opendocument:xmlns:form:1.0",
    ),
    ("xmlns:math", "http://www.w3.org/1998/Math/MathML"),
    (
        "xmlns:meta",
        "urn:oasis:names:tc:opendocument:xmlns:meta:1.0",
    ),
    (
        "xmlns:number",
        "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0",
    ),
    (
        "xmlns:office",
        "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
    ),
    (
        "xmlns:presentation",
        "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0",
    ),
    ("xmlns:ooo", "http://openoffice.org/2004/office"),
    ("xmlns:oooc", "http://openoffice.org/2004/calc"),
    ("xmlns:ooow", "http://openoffice.org/2004/writer"),
    (
        "xmlns:script",
        "urn:oasis:names:tc:opendocument:xmlns:script:1.0",
    ),
    (
        "xmlns:style",
        "urn:oasis:names:tc:opendocument:xmlns:style:1.0",
    ),
    (
        "xmlns:svg",
        "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0",
    ),
    (
        "xmlns:table",
        "urn:oasis:names:tc:opendocument:xmlns:table:1.0",
    ),
    (
        "xmlns:text",
        "urn:oasis:names:tc:opendocument:xmlns:text:1.0",
    ),
    ("xmlns:xforms", "http://www.w3.org/2002/xforms"),
    ("xmlns:xlink", "http://www.w3.org/1999/xlink"),
    ("xmlns:xsd", "http://www.w3.org/2001/XMLSchema"),
    ("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"),
];

// The names of the elements literal blocks are made of, which docutils
// parses from markup, so that they are in the text namespace.
const TEXT_P: &str = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}p";
const TEXT_STYLE_NAME: &str = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}style-name";
const TEXT_LINE_BREAK: &str = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}line-break";
const TEXT_S: &str = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}s";
const TEXT_C: &str = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}c";

const TABLE_STYLE_PREFIX: &str = "rststyle-table-";
const TABLE_NAME_DEFAULT: &str = "rststyle-table-0";
/// `BUILTIN_DEFAULT_TABLE_STYLE`.
const BUILTIN_BORDER: &str = "0.0007in solid #000000";

const FOOTNOTE_CHARS: &[&str] = &["*", "**", "***", "++", "+++", "##", "###", "@@", "@@@"];

/// What the walk does after a visit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continue,
    SkipChildren,
}

/// docutils' `ListLevel`.
struct ListLevel {
    level: usize,
}

/// A table style: border and background colour (`TableStyle`).
#[derive(Clone)]
struct TableStyle {
    border: Option<String>,
    background: Option<String>,
}

/// A visit of a node, for the walk's stack.
enum Step {
    Visit(NodeId),
    Depart(NodeId, Option<NodeKind>),
}

pub(super) struct Translator<'a> {
    doc: &'a Document,
    opts: &'a OdtOptions,
    files: Option<&'a dyn FileResolver>,
    pub(super) tree: Tree,
    pub(super) root: El,
    automatic_styles: El,
    body_text: El,
    current: El,
    /// The parsed stylesheet (`dom_stylesheet`), in its own tree.
    pub(super) styles: Tree,
    styles_root: Option<El>,
    styles_parsed: bool,
    paragraph_style_stack: Vec<String>,
    list_style_stack: Vec<String>,
    section_level: usize,
    section_count: usize,
    table_count: usize,
    column_count: u32,
    optiontablestyles_generated: bool,
    pub(super) title: Option<String>,
    found_doc_title: bool,
    image_count: usize,
    image_style_count: usize,
    image_names: usize,
    image_dict: HashMap<String, String>,
    /// The images to store: their path in the package and their data.
    pub(super) embedded: Vec<(String, Vec<u8>)>,
    pub(super) header_content: Vec<El>,
    pub(super) footer_content: Vec<El>,
    in_header: bool,
    in_footer: bool,
    blockstyle: String,
    in_table_of_contents: bool,
    toc_index_body: Option<El>,
    save_current: Option<El>,
    list_level: usize,
    def_list_level: usize,
    footnote_ref_dict: HashMap<String, El>,
    footnote_list: Vec<(NodeId, El)>,
    footnote_chars_idx: usize,
    footnote_level: usize,
    save_footnote_current: Vec<El>,
    pending_ids: Vec<String>,
    in_paragraph: bool,
    bumped_list_level_stack: Vec<ListLevel>,
    /// `meta_dict`, in insertion order.
    pub(super) meta: Vec<(String, String)>,
    line_block_level: usize,
    line_indent_level: usize,
    citation_id: Option<String>,
    pub(super) style_index: usize,
    table_styles: Vec<(String, TableStyle)>,
    current_table_style: Option<El>,
    table_width: f64,
    inline_style_count_stack: Vec<usize>,
    /// Children docutils' translator removes from the tree.
    skip: HashSet<NodeId>,
    pub(super) diagnostics: Vec<Diagnostic>,
}

impl<'a> Translator<'a> {
    pub(super) fn new(
        doc: &'a Document,
        opts: &'a OdtOptions,
        files: Option<&'a dyn FileResolver>,
    ) -> Self {
        let mut tree = Tree::default();
        let root = tree.element("office:document-content", CONTENT_NAMESPACES);
        tree.sub(root, "office:scripts", &[]);
        tree.sub(root, "office:font-face-decls", &[]);
        let automatic_styles = tree.sub(root, "office:automatic-styles", &[]);
        let body = tree.sub(root, "office:body", &[]);
        let body_text = tree.sub(body, "office:text", &[]);
        let mut t = Translator {
            doc,
            opts,
            files,
            tree,
            root,
            automatic_styles,
            body_text,
            current: body_text,
            styles: Tree::default(),
            styles_root: None,
            styles_parsed: false,
            paragraph_style_stack: Vec::new(),
            list_style_stack: Vec::new(),
            section_level: 0,
            section_count: 0,
            table_count: 0,
            column_count: u32::from(b'A') - 1,
            optiontablestyles_generated: false,
            title: None,
            found_doc_title: false,
            image_count: 0,
            image_style_count: 0,
            image_names: 0,
            image_dict: HashMap::default(),
            embedded: Vec::new(),
            header_content: Vec::new(),
            footer_content: Vec::new(),
            in_header: false,
            in_footer: false,
            blockstyle: String::new(),
            in_table_of_contents: false,
            toc_index_body: None,
            save_current: None,
            list_level: 0,
            def_list_level: 0,
            footnote_ref_dict: HashMap::default(),
            footnote_list: Vec::new(),
            footnote_chars_idx: 0,
            footnote_level: 0,
            save_footnote_current: Vec::new(),
            pending_ids: Vec::new(),
            in_paragraph: false,
            bumped_list_level_stack: Vec::new(),
            meta: Vec::new(),
            line_block_level: 0,
            line_indent_level: 0,
            citation_id: None,
            style_index: 0,
            table_styles: Vec::new(),
            current_table_style: None,
            table_width: 0.0,
            inline_style_count_stack: Vec::new(),
            skip: HashSet::default(),
            diagnostics: Vec::new(),
        };
        t.paragraph_style_stack.push(t.rststyle("textbody"));
        t.retrieve_styles();
        t
    }

    /// The root of the parsed stylesheet (docutils' `dom_stylesheet`),
    /// which is parsed when it is first needed.
    pub(super) fn stylesheet(&mut self) -> Option<El> {
        if !self.styles_parsed {
            self.styles_parsed = true;
            let source = self.opts.stylesheet.as_deref().unwrap_or(STYLES_XML);
            match self.styles.parse(source) {
                Ok(root) => self.styles_root = Some(root),
                Err(e) => self.warn(None, &format!("Cannot parse the stylesheet: {e}")),
            }
        }
        self.styles_root
    }

    /// `retrieve_styles`: the table styles of the default stylesheet.
    fn retrieve_styles(&mut self) {
        if self.opts.stylesheet.is_none() {
            self.table_styles = TABLE_STYLES
                .iter()
                .map(|&(name, border, background)| {
                    (
                        name.to_owned(),
                        TableStyle {
                            border: border.map(str::to_owned),
                            background: background.map(str::to_owned),
                        },
                    )
                })
                .collect();
        }
    }

    pub(super) fn run(&mut self) {
        let mut stack = vec![Step::Visit(self.doc.root())];
        while let Some(step) = stack.pop() {
            match step {
                Step::Depart(id, kind) => self.depart(id, kind),
                Step::Visit(id) => {
                    let kind = self.doc.get(id).map(Node::kind);
                    let flow = self.dispatch_visit(id);
                    stack.push(Step::Depart(id, kind));
                    if flow == Flow::Continue {
                        let children: Vec<NodeId> = self
                            .doc
                            .children(id)
                            .filter(|c| !self.skip.contains(c))
                            .collect();
                        stack.extend(children.into_iter().rev().map(Step::Visit));
                    }
                }
            }
        }
        self.add_doc_title();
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

    fn classes(&self, id: NodeId) -> &'a [String] {
        self.list_attr(id, "classes")
    }

    fn has_class(&self, id: NodeId, class: &str) -> bool {
        self.classes(id).iter().any(|c| c == class)
    }

    fn astext(&self, id: NodeId) -> String {
        astext(self.doc, id)
    }

    fn label(&self, key: &str) -> String {
        self.doc.label(key).unwrap_or(key).to_owned()
    }

    fn warn(&mut self, id: Option<NodeId>, message: &str) {
        let span = id
            .and_then(|id| self.node(id))
            .map(Node::span)
            .unwrap_or_default();
        let mut diagnostic = Diagnostic::new(Level::Warning, message, span);
        if id.is_some() {
            diagnostic.line = Some(self.doc.line_col(span.start).0);
        }
        self.diagnostics.push(diagnostic);
    }

    /// `rststyle`: the style for `name`, as the configured styles map it.
    fn rststyle(&self, name: &str) -> String {
        self.opts
            .styles
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| format!("rststyle-{name}"), |(_, s)| s.clone())
    }

    // ---- building ----

    fn append_child(&mut self, tag: &'static str, attrs: &[(&'static str, &str)]) -> El {
        self.tree.sub(self.current, tag, attrs)
    }

    fn append_p(&mut self, style: &str, text: Option<String>) -> El {
        let style = self.rststyle(style);
        let el = self.append_child("text:p", &[("text:style-name", &style)]);
        self.append_pending_ids(el);
        if text.is_some() {
            self.tree.set_text(el, text);
        }
        el
    }

    fn append_pending_ids(&mut self, el: El) {
        if self.opts.create_links {
            for id in std::mem::take(&mut self.pending_ids) {
                self.tree
                    .sub(el, "text:reference-mark", &[("text:name", &id)]);
            }
        }
        self.pending_ids.clear();
    }

    fn set_to_parent(&mut self) {
        if let Some(parent) = self.tree.parent(self.current) {
            self.current = parent;
        }
    }

    /// `strong` text in a new body paragraph.
    fn strong_label(&mut self, label: &str) -> El {
        let el = self.append_p("textbody", None);
        let strong = self.rststyle("strong");
        let span = self
            .tree
            .sub(el, "text:span", &[("text:style-name", &strong)]);
        self.tree.set_text(span, Some(label.to_owned()));
        span
    }

    fn generate_labeled_block(&mut self, label: &str) -> El {
        let label = format!("{}:", self.label(label));
        self.strong_label(&label);
        self.append_p("blockindent", None)
    }

    fn generate_labeled_line(&mut self, id: NodeId, label: &str) {
        let label = format!("{}:", self.label(label));
        let span = self.strong_label(&label);
        let text = self.astext(id);
        self.tree.set_tail(span, Some(text));
    }

    /// Adds text to the current element, after its last child.
    fn add_text(&mut self, text: &str) {
        match self.tree.last_child(self.current) {
            Some(last) => self.tree.push_tail(last, text),
            None => self.tree.push_text(self.current, text),
        }
    }

    // ---- the walk ----

    fn dispatch_visit(&mut self, id: NodeId) -> Flow {
        let Some(kind) = self.kind(id) else {
            return Flow::SkipChildren;
        };
        if kind != NodeKind::Text {
            let ids = self.list_attr(id, "ids");
            self.pending_ids.extend(ids.iter().cloned());
        }
        self.visit(id, kind)
    }

    #[allow(clippy::too_many_lines)]
    fn visit(&mut self, id: NodeId, kind: NodeKind) -> Flow {
        use NodeKind as K;
        match kind {
            K::Text => {
                if self.parent_kind(id) != Some(K::LiteralBlock) {
                    let text = self.node(id).and_then(Node::text).unwrap_or_default();
                    self.add_text(text);
                }
            }
            K::Address => self.labeled_block("address"),
            K::Author => {
                self.current = if self.parent_kind(id) == Some(K::Authors) {
                    self.append_p("blockindent", None)
                } else {
                    self.generate_labeled_block("author")
                };
            }
            K::Authors => {
                let label = format!("{}:", self.label("authors"));
                self.strong_label(&label);
            }
            K::Contact => self.labeled_block("contact"),
            K::Copyright => self.labeled_block("copyright"),
            K::Date => self.generate_labeled_line(id, "date"),
            K::Organization => self.labeled_block("organization"),
            K::Status => self.labeled_block("status"),
            K::Revision => self.generate_labeled_line(id, "revision"),
            K::Version => self.generate_labeled_line(id, "version"),
            K::Attribution => {
                let text = self.astext(id);
                self.append_p("attribution", Some(text));
            }
            K::BlockQuote => {
                let style = if self.has_class(id, "epigraph") {
                    "epigraph"
                } else if self.has_class(id, "highlights") {
                    "highlights"
                } else {
                    "blockquote"
                };
                let style = self.rststyle(style);
                self.paragraph_style_stack.push(style.clone());
                self.blockstyle = style;
                self.line_indent_level += 1;
            }
            K::BulletList => self.visit_bullet_list(id),
            K::Caption | K::FootnoteReference | K::SubstitutionDefinition => {
                if kind == K::FootnoteReference {
                    self.visit_footnote_reference(id);
                }
                return Flow::SkipChildren;
            }
            K::Comment => {
                let el = self.append_p("textbody", None);
                let annotation = self.tree.sub(el, "office:annotation", &[]);
                let creator = self.tree.sub(annotation, "dc:creator", &[]);
                if !self.opts.creator.is_empty() {
                    self.tree.set_text(creator, Some(self.opts.creator.clone()));
                }
                let p = self.tree.sub(annotation, "text:p", &[]);
                let text = self.astext(id);
                self.tree.set_text(p, Some(text));
            }
            K::Container => {
                if let Some(style) = self.classes(id).first() {
                    let style = self.rststyle(style);
                    self.paragraph_style_stack.push(style);
                }
            }
            K::DefinitionList => self.def_list_level += 1,
            K::Term => {
                let style = format!("deflist-term-{}", self.def_list_level);
                let text = self.astext(id);
                self.current = self.append_p(&style, Some(text));
                return Flow::SkipChildren;
            }
            K::Definition => {
                let style = self.rststyle(&format!("deflist-def-{}", self.def_list_level));
                self.paragraph_style_stack.push(style);
                self.bumped_list_level_stack.push(ListLevel { level: 1 });
            }
            K::Classifier => {
                if let Some(last) = self.tree.last_child(self.current) {
                    let emphasis = self.rststyle("emphasis");
                    let span = self
                        .tree
                        .sub(last, "text:span", &[("text:style-name", &emphasis)]);
                    let text = format!(" ({})", self.astext(id));
                    self.tree.set_text(span, Some(text));
                }
            }
            K::Docinfo | K::Section => {
                self.section_level += 1;
                self.section_count += 1;
                if self.opts.create_sections {
                    let name = format!("Section{}", self.section_count);
                    let style = format!("Sect{}", self.section_level);
                    self.current = self.append_child(
                        "text:section",
                        &[("text:name", &name), ("text:style-name", &style)],
                    );
                }
            }
            K::Emphasis | K::Strong | K::Literal => {
                let style = match kind {
                    K::Emphasis => "emphasis",
                    K::Strong => "strong",
                    _ => "inlineliteral",
                };
                self.span(style);
            }
            K::Math => {
                self.warn(Some(id), "\"math\" role not supported");
                self.span("inlineliteral");
            }
            K::EnumeratedList => self.visit_enumerated_list(id),
            K::ListItem => self.visit_list_item(),
            K::Header => self.in_header = true,
            K::Footer => self.in_footer = true,
            K::FieldName => {
                let text = self.astext(id);
                self.strong_label(&text);
            }
            K::FieldBody => {
                let style = self.rststyle("blockindent");
                self.paragraph_style_stack.push(style);
            }
            K::Footnote => {
                self.footnote_level += 1;
                self.save_footnote_current.push(self.current);
                let body = self.tree.element("text:note-body", &[]);
                self.current = body;
                self.footnote_list.push((id, body));
                let style = self.rststyle("footnote");
                self.paragraph_style_stack.push(style);
            }
            K::Citation => {
                self.citation_id = self.list_attr(id, "ids").first().cloned();
                let style = self.rststyle("blockindent");
                self.paragraph_style_stack.push(style);
                self.bumped_list_level_stack.push(ListLevel { level: 1 });
            }
            K::CitationReference => {
                if self.opts.create_links {
                    let refid = self.str_attr(id, "refid").unwrap_or_default();
                    let el = self.append_child(
                        "text:reference-ref",
                        &[("text:ref-name", refid), ("text:reference-format", "text")],
                    );
                    self.tree.set_text(el, Some("[".to_owned()));
                    self.current = el;
                } else {
                    self.tree.push_text(self.current, "[");
                }
            }
            K::Label => {
                if self.parent_kind(id) == Some(K::Footnote) {
                    return Flow::SkipChildren;
                }
                if let Some(citation_id) = self.citation_id.clone() {
                    let el = self.append_p("textbody", None);
                    self.current = el;
                    if self.opts.create_links {
                        let span = self.tree.sub(el, "text:span", &[]);
                        self.tree.set_text(span, Some("[".to_owned()));
                        self.append_child(
                            "text:reference-mark-start",
                            &[("text:name", &citation_id)],
                        );
                    } else {
                        self.tree.set_text(el, Some("[".to_owned()));
                    }
                }
            }
            K::Image => self.visit_image(id),
            K::Legend => {
                if self.parent_kind(id) == Some(K::Figure) {
                    let text_box = self
                        .tree
                        .last_child(self.current)
                        .and_then(|p| self.tree.children(p).first().copied())
                        .and_then(|frame| self.tree.children(frame).first().copied());
                    let Some(el) = text_box else {
                        // docutils fails here.
                        self.skip.insert(id);
                        return Flow::SkipChildren;
                    };
                    self.current = el;
                    let style = self.rststyle("legend");
                    self.paragraph_style_stack.push(style);
                }
            }
            K::LineBlock => {
                self.line_indent_level += 1;
                self.line_block_level += 1;
            }
            K::Line => {
                let style = self.rststyle(&format!("lineblock{}", self.line_indent_level));
                self.current = self.append_child("text:p", &[("text:style-name", &style)]);
            }
            K::Inline => {
                let classes = self.classes(id);
                let mut el = self.current;
                if classes.is_empty() {
                    el = self.tree.sub(el, "text:span", &[]);
                } else {
                    for class in classes {
                        let style = self.rststyle(class);
                        el = self
                            .tree
                            .sub(el, "text:span", &[("text:style-name", &style)]);
                    }
                }
                self.current = el;
                self.inline_style_count_stack.push(classes.len().max(1));
            }
            K::LiteralBlock | K::DoctestBlock => self.visit_literal_block(id),
            K::MathBlock => {
                self.warn(Some(id), "\"math\" directive not supported");
                self.visit_literal_block(id);
            }
            K::Meta => {
                if let (Some(name), Some(content)) =
                    (self.str_attr(id, "name"), self.str_attr(id, "content"))
                {
                    match self.meta.iter_mut().find(|(n, _)| n == name) {
                        Some((_, value)) => content.clone_into(value),
                        None => self.meta.push((name.to_owned(), content.to_owned())),
                    }
                }
            }
            K::OptionList => self.visit_option_list(),
            K::OptionListItem | K::Row => {
                if kind == K::Row {
                    self.column_count = u32::from(b'A') - 1;
                }
                self.current = self.append_child("table:table-row", &[]);
            }
            K::OptionGroup => {
                let style = format!("Table{}.A2", self.table_count);
                self.current = self.append_child(
                    "table:table-cell",
                    &[
                        ("table:style-name", &style),
                        ("office:value-type", "string"),
                    ],
                );
            }
            K::Option => {
                let text = self.astext(id);
                let el = self.append_child("text:p", &[("text:style-name", "Table_20_Contents")]);
                self.tree.set_text(el, Some(text));
            }
            K::Description => {
                let style = format!("Table{}.B2", self.table_count);
                let el = self.append_child(
                    "table:table-cell",
                    &[
                        ("table:style-name", &style),
                        ("office:value-type", "string"),
                    ],
                );
                let p = self
                    .tree
                    .sub(el, "text:p", &[("text:style-name", "Table_20_Contents")]);
                let text = self.astext(id);
                self.tree.set_text(p, Some(text));
                return Flow::SkipChildren;
            }
            K::Paragraph => {
                self.in_paragraph = true;
                let el = if self.in_header {
                    self.append_p("header", None)
                } else if self.in_footer {
                    self.append_p("footer", None)
                } else {
                    let style = self
                        .paragraph_style_stack
                        .last()
                        .cloned()
                        .unwrap_or_default();
                    let el = self.append_child("text:p", &[("text:style-name", &style)]);
                    self.append_pending_ids(el);
                    el
                };
                self.current = el;
            }
            K::Raw => {
                self.visit_raw(id);
                return Flow::SkipChildren;
            }
            K::Reference => self.visit_reference(id),
            K::Rubric => {
                let style = self
                    .classes(id)
                    .first()
                    .filter(|c| !c.is_empty())
                    .cloned()
                    .unwrap_or_else(|| self.rststyle("rubric"));
                let el = self.append_child("text:h", &[("text:style-name", &style)]);
                let text = self.astext(id).replace('\n', " ");
                self.tree.set_text(el, Some(text));
            }
            K::Table => self.visit_table(id),
            K::Tgroup => self.column_count = u32::from(b'A') - 1,
            K::Colspec => self.visit_colspec(id),
            K::Thead => {
                self.current = self.append_child("table:table-header-rows", &[]);
                self.paragraph_style_stack
                    .push("Table_20_Heading".to_owned());
            }
            K::Entry => self.visit_entry(id),
            K::Title => self.visit_title(id, "title"),
            K::Subtitle => self.visit_title(id, "subtitle"),
            K::TitleReference => {
                let style = self.rststyle("quotation");
                let el = self.append_child("text:span", &[("text:style-name", &style)]);
                let text = self.astext(id).replace('\n', " ");
                self.tree.set_text(el, Some(text));
                return Flow::SkipChildren;
            }
            K::Topic => self.visit_topic(id),
            K::Transition => {
                self.append_p("horizontalline", None);
            }
            K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Hint
            | K::Important
            | K::Note
            | K::Tip
            | K::Warning => self.generate_admonition(kind.name(), None),
            K::Admonition => {
                let title = self
                    .doc
                    .children(id)
                    .filter(|&c| self.kind(c) == Some(K::Title))
                    .last()
                    .map(|c| self.astext(c))
                    .or_else(|| self.classes(id).first().cloned());
                self.generate_admonition("generic", title);
            }
            K::Subscript | K::Superscript => {
                let style = if kind == K::Subscript {
                    "rststyle-subscript"
                } else {
                    "rststyle-superscript"
                };
                self.current = self.append_child("text:span", &[("text:style-name", style)]);
            }
            K::Compound
            | K::Decoration
            | K::DefinitionListItem
            | K::Document
            | K::Field
            | K::FieldList
            | K::Figure
            | K::Generated
            | K::OptionString
            | K::OptionArgument
            | K::Problematic
            | K::SystemMessage
            | K::Tbody
            | K::Target
            | K::Abbreviation
            | K::Acronym
            | K::Sidebar => {}
            _ => {
                let message = format!("missing visit_{}", kind.name());
                self.warn(Some(id), &message);
            }
        }
        Flow::Continue
    }

    #[allow(clippy::too_many_lines, clippy::match_same_arms)]
    fn depart(&mut self, id: NodeId, kind: Option<NodeKind>) {
        use NodeKind as K;
        let Some(kind) = kind else {
            return;
        };
        match kind {
            K::Address
            | K::Author
            | K::Contact
            | K::Copyright
            | K::Organization
            | K::Status
            | K::Term
            | K::Emphasis
            | K::Strong
            | K::Literal
            | K::Math
            | K::Line
            | K::OptionGroup
            | K::OptionListItem
            | K::Row
            | K::Entry
            | K::Subscript
            | K::Superscript => self.set_to_parent(),
            K::BlockQuote => {
                self.paragraph_style_stack.pop();
                self.blockstyle.clear();
                self.line_indent_level = self.line_indent_level.saturating_sub(1);
            }
            K::BulletList => {
                if !(self.in_table_of_contents && self.opts.generate_oowriter_toc) {
                    self.set_to_parent();
                    self.list_style_stack.pop();
                }
                self.list_level = self.list_level.saturating_sub(1);
            }
            K::Container => {
                if !self.classes(id).is_empty() {
                    self.paragraph_style_stack.pop();
                }
            }
            K::DefinitionList => self.def_list_level = self.def_list_level.saturating_sub(1),
            K::Definition | K::Citation => {
                self.paragraph_style_stack.pop();
                self.bumped_list_level_stack.pop();
                if kind == K::Citation {
                    self.citation_id = None;
                }
            }
            K::Document => self.process_footnotes(),
            K::Docinfo | K::Section => {
                self.section_level = self.section_level.saturating_sub(1);
                if self.opts.create_sections {
                    self.set_to_parent();
                }
            }
            K::EnumeratedList | K::OptionList => {
                self.set_to_parent();
                if kind == K::EnumeratedList {
                    self.list_style_stack.pop();
                }
            }
            K::ListItem => self.depart_list_item(),
            K::Header => self.in_header = false,
            K::Footer => self.in_footer = false,
            K::FieldBody => {
                self.paragraph_style_stack.pop();
            }
            K::Footnote => {
                self.paragraph_style_stack.pop();
                if let Some(el) = self.save_footnote_current.pop() {
                    self.current = el;
                }
                self.footnote_level = self.footnote_level.saturating_sub(1);
            }
            K::CitationReference => {
                self.tree.push_text(self.current, "]");
                if self.opts.create_links {
                    self.set_to_parent();
                }
            }
            K::Label => {
                if self.parent_kind(id) != Some(K::Footnote)
                    && let Some(citation_id) = self.citation_id.clone()
                {
                    if self.opts.create_links {
                        self.append_child(
                            "text:reference-mark-end",
                            &[("text:name", &citation_id)],
                        );
                        let span = self.append_child("text:span", &[]);
                        self.tree.set_text(span, Some("]".to_owned()));
                    } else {
                        self.tree.push_text(self.current, "]");
                    }
                    self.set_to_parent();
                }
            }
            K::Legend => {
                if self.parent_kind(id) == Some(K::Figure) && !self.skip.contains(&id) {
                    self.paragraph_style_stack.pop();
                    self.set_to_parent();
                    self.set_to_parent();
                    self.set_to_parent();
                }
            }
            K::LineBlock => {
                self.line_indent_level = self.line_indent_level.saturating_sub(1);
                self.line_block_level = self.line_block_level.saturating_sub(1);
            }
            K::Inline => {
                let count = self.inline_style_count_stack.pop().unwrap_or(0);
                for _ in 0..count {
                    self.set_to_parent();
                }
            }
            K::Paragraph => {
                self.in_paragraph = false;
                self.set_to_parent();
                if (self.in_header || self.in_footer)
                    && let Some(last) = self.tree.last_child(self.current)
                {
                    self.tree.remove(self.current, last);
                    if self.in_header {
                        self.header_content.push(last);
                    } else {
                        self.footer_content.push(last);
                    }
                }
            }
            K::Reference => {
                if self.opts.create_links && self.str_attr(id, "refuri").is_some() {
                    self.set_to_parent();
                }
            }
            K::Table => {
                let width = format!("{:.4}in", self.table_width);
                if let Some(properties) = self
                    .current_table_style
                    .and_then(|s| self.tree.children(s).first().copied())
                {
                    self.tree.set(properties, "style:width", &width);
                }
                self.set_to_parent();
            }
            K::Thead => {
                self.set_to_parent();
                self.paragraph_style_stack.pop();
            }
            K::Title | K::Subtitle => {
                if matches!(self.parent_kind(id), Some(K::Section | K::Document)) {
                    self.set_to_parent();
                }
            }
            K::Topic => {
                if self.has_class(id, "contents") {
                    if self.opts.generate_oowriter_toc {
                        if let Some(body) = self.toc_index_body {
                            self.update_toc_page_numbers(body);
                        }
                        if let Some(el) = self.save_current {
                            self.current = el;
                        }
                    } else {
                        self.append_p("horizontalline", None);
                    }
                    self.in_table_of_contents = false;
                }
            }
            K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Hint
            | K::Important
            | K::Note
            | K::Tip
            | K::Warning
            | K::Admonition => {
                self.paragraph_style_stack.pop();
            }
            K::Text
            | K::Authors
            | K::Date
            | K::Revision
            | K::Version
            | K::Attribution
            | K::Caption
            | K::Comment
            | K::Compound
            | K::Decoration
            | K::DefinitionListItem
            | K::Classifier
            | K::Field
            | K::FieldList
            | K::FieldName
            | K::Figure
            | K::FootnoteReference
            | K::Generated
            | K::Image
            | K::LiteralBlock
            | K::DoctestBlock
            | K::MathBlock
            | K::Meta
            | K::Option
            | K::OptionString
            | K::OptionArgument
            | K::Description
            | K::Problematic
            | K::Raw
            | K::Rubric
            | K::SubstitutionDefinition
            | K::SystemMessage
            | K::Tgroup
            | K::Colspec
            | K::Tbody
            | K::Target
            | K::TitleReference
            | K::Transition
            | K::Abbreviation
            | K::Acronym
            | K::Sidebar => {}
            _ => {
                let message = format!("missing depart_{}", kind.name());
                self.warn(Some(id), &message);
            }
        }
    }

    fn labeled_block(&mut self, label: &str) {
        self.current = self.generate_labeled_block(label);
    }

    fn span(&mut self, style: &str) {
        let style = self.rststyle(style);
        self.current = self
            .tree
            .sub(self.current, "text:span", &[("text:style-name", &style)]);
    }

    fn visit_bullet_list(&mut self, id: NodeId) {
        self.list_level += 1;
        if self.in_table_of_contents {
            if self.opts.generate_oowriter_toc {
                return;
            }
            let (list, item) = if self.has_class(id, "auto-toc") {
                ("tocenumlist", "enumitem")
            } else {
                ("tocbulletlist", "bulletitem")
            };
            let list = self.rststyle(list);
            let el = self.append_child("text:list", &[("text:style-name", &list)]);
            let item = self.rststyle(item);
            self.list_style_stack.push(item);
            self.current = el;
            return;
        }
        let (list, item) = self.list_styles("bulletlist", "bulletitem", "bullet");
        let el = self.append_child("text:list", &[("text:style-name", &list)]);
        self.list_style_stack.push(item);
        self.current = el;
    }

    /// The list and item styles of a list in the current block style.
    fn list_styles(&self, list: &str, item: &str, kind: &str) -> (String, String) {
        for block in ["blockquote", "highlights", "epigraph"] {
            if self.blockstyle == self.rststyle(block) {
                return (
                    self.rststyle(&format!("{block}-{kind}list")),
                    self.rststyle(&format!("{block}-{kind}item")),
                );
            }
        }
        (self.rststyle(list), self.rststyle(item))
    }

    fn visit_enumerated_list(&mut self, id: NodeId) {
        let enumtype = self.str_attr(id, "enumtype").unwrap_or("arabic");
        let (list, item) = self.list_styles(&format!("enumlist-{enumtype}"), "enumitem", "enum");
        let el = self.append_child("text:list", &[("text:style-name", &list)]);
        self.list_style_stack.push(item);
        self.current = el;
    }

    fn visit_list_item(&mut self) {
        if self.in_table_of_contents {
            if self.opts.generate_oowriter_toc {
                let style = self.rststyle(&format!("contents-{}", self.list_level));
                self.paragraph_style_stack.push(style);
            } else {
                self.current = self.append_child("text:list-item", &[]);
            }
            return;
        }
        let item = self.append_child("text:list-item", &[]);
        let mut el = item;
        if !self.bumped_list_level_stack.is_empty() {
            let levels: Vec<usize> = self
                .bumped_list_level_stack
                .iter()
                .map(|l| l.level)
                .collect();
            for level in levels {
                for _ in 0..level {
                    let list = self.tree.sub(el, "text:list", &[]);
                    el = self.tree.sub(list, "text:list-item", &[]);
                }
            }
        }
        let style = self.list_style_stack.last().cloned().unwrap_or_default();
        self.paragraph_style_stack.push(style);
        self.current = el;
    }

    fn depart_list_item(&mut self) {
        if self.in_table_of_contents {
            if self.opts.generate_oowriter_toc {
                self.paragraph_style_stack.pop();
            } else {
                self.set_to_parent();
            }
            return;
        }
        let levels: usize = self.bumped_list_level_stack.iter().map(|l| l.level).sum();
        for _ in 0..levels {
            self.set_to_parent();
            self.set_to_parent();
        }
        self.paragraph_style_stack.pop();
        self.set_to_parent();
    }

    fn visit_footnote_reference(&mut self, id: NodeId) {
        if self.footnote_level > 0 {
            return;
        }
        let own_id = self
            .list_attr(id, "ids")
            .first()
            .cloned()
            .unwrap_or_default();
        let note_id = self.str_attr(id, "refid").unwrap_or_default();
        let note_class = if self.opts.endnotes_end_doc {
            "endnote"
        } else {
            "footnote"
        };
        let el = self.append_child(
            "text:note",
            &[("text:id", note_id), ("text:note-class", note_class)],
        );
        let auto = match self.node(id).and_then(|n| n.attr("auto")) {
            Some(AttrValue::Str(s)) => s.clone(),
            Some(AttrValue::Int(n)) => n.to_string(),
            _ => "1".to_owned(),
        };
        let citation = match auto.as_str() {
            "1" => Some(self.astext(id)),
            "*" => {
                if self.footnote_chars_idx >= FOOTNOTE_CHARS.len() {
                    self.footnote_chars_idx = 0;
                }
                let c = FOOTNOTE_CHARS
                    .get(self.footnote_chars_idx)
                    .copied()
                    .unwrap_or("*");
                self.footnote_chars_idx += 1;
                Some(c.to_owned())
            }
            _ => None,
        };
        if let Some(citation) = citation {
            let c = self
                .tree
                .sub(el, "text:note-citation", &[("text:label", &citation)]);
            self.tree.set_text(c, Some(citation));
        }
        self.footnote_ref_dict.insert(own_id, el);
    }

    /// `process_footnotes`: each footnote's body goes into its first
    /// reference, and the other references refer to that.
    fn process_footnotes(&mut self) {
        for (node, body) in std::mem::take(&mut self.footnote_list) {
            let mut first = true;
            for backref in self.list_attr(node, "backrefs") {
                let Some(&el) = self.footnote_ref_dict.get(backref) else {
                    continue;
                };
                if first {
                    first = false;
                    let copy = self.tree.deep_copy(body);
                    self.tree.append(el, copy);
                } else if let Some(&child) = self.tree.children(el).first() {
                    let label = self.tree.text(child).map(str::to_owned);
                    let id = self
                        .tree
                        .attr(el, "text:id")
                        .unwrap_or("footnote-error")
                        .to_owned();
                    self.tree.set_tag(el, "text:note-ref");
                    let note_class = if self.opts.endnotes_end_doc {
                        "endnote"
                    } else {
                        "footnote"
                    };
                    self.tree.clear_attrs(el);
                    self.tree.set(el, "text:note-class", note_class);
                    self.tree.set(el, "text:ref-name", &id);
                    self.tree.set(el, "text:reference-format", "page");
                    self.tree.set_text(el, label);
                }
            }
        }
    }

    // ---- images ----

    #[allow(clippy::too_many_lines)]
    fn visit_image(&mut self, id: NodeId) {
        let uri = self.str_attr(id, "uri").unwrap_or_default().to_owned();
        let (scheme, path) = split_uri(&uri);
        let local = matches!(scheme, "" | "file");
        let mut source = if local {
            percent_decode(path)
        } else {
            uri.clone()
        };
        if local && !source.starts_with('/') {
            // Relative to the document's source, as directives' paths are.
            let name = rstx_core::__private::source_name(self.doc);
            if let Some((dir, _)) = name.rsplit_once('/')
                && !dir.is_empty()
            {
                source = format!("{dir}/{source}");
            }
        }
        let destination = if let Some(destination) = self.image_dict.get(&source) {
            destination.clone()
        } else {
            if !local {
                let message = format!(
                    "Cannot open image URL \"{source}\". rstx does not access the network."
                );
                self.warn(Some(id), &message);
                return;
            }
            let Some(data) = self.read_file(&source) else {
                let message = format!("Cannot find image file \"{source}\".");
                self.warn(Some(id), &message);
                return;
            };
            self.image_count += 1;
            // The file name in the archive, without characters that an
            // extracting program could read as a path (docutils keeps
            // them).
            let filename: String = source
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let filename = if filename.starts_with('.') {
                format!("_{filename}")
            } else {
                filename
            };
            let destination = format!("Pictures/1{:08x}{filename}", self.image_count);
            self.embedded.push((destination.clone(), data));
            self.image_dict.insert(source.clone(), destination.clone());
            destination
        };
        let el = if self.in_paragraph {
            self.current
        } else {
            let style = self.rststyle("textbody");
            self.append_child("text:p", &[("text:style-name", &style)])
        };
        if self.parent_kind(id) == Some(NodeKind::Figure) {
            let (caption_p, caption) = self.generate_figure(id, &source, el);
            let frame = self.generate_image(id, &source, &destination, caption_p, false);
            if caption.is_some() {
                self.tree.set_tail(frame, caption);
            }
        } else {
            self.generate_image(id, &source, &destination, el, true);
        }
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        let files = self.files?;
        let mut request = FileRequest::new(path, "image");
        request.max_bytes = rstx_core::Limits::default().max_input_bytes;
        files.read(&request).ok()
    }

    /// `get_image_width_height`: the size `attr` in centimetres (or a
    /// fraction for percentages of the width), if given.
    fn image_measure(&mut self, id: NodeId, attr: &str) -> Option<(f64, bool)> {
        let size = self.str_attr(id, attr)?.trim().to_owned();
        let result = if let Some(percent) = size.strip_suffix('%') {
            if attr == "height" {
                Err("percentage not allowed for height".to_owned())
            } else {
                py_float(percent.trim_end_matches([' ', '%']))
                    .map(|v| (v / 100.0, true))
                    .ok_or_else(|| {
                        format!("could not convert string to float: {}", py_repr(percent))
                    })
            }
        } else {
            convert_to_cm(&size).map(|v| (v, false))
        };
        match result {
            Ok(measure) => Some(measure),
            Err(e) => {
                let message = format!("Invalid {attr} for image: \"{size}\".  Error: \"{e}\".");
                self.warn(Some(id), &message);
                Some((0.5, false))
            }
        }
    }

    /// `get_image_scaled_width_height`.
    fn image_size(&mut self, id: NodeId, source: &str) -> (String, String) {
        let scale = match self.int_attr(id, "scale") {
            Some(scale) if scale < 1 => {
                let message = format!("scale out of range ({scale}), using 1.");
                self.warn(Some(id), &message);
                0.01
            }
            #[allow(clippy::cast_precision_loss)]
            Some(scale) => scale as f64 * 0.01,
            None => 1.0,
        };
        let width = self.image_measure(id, "width");
        let height = self.image_measure(id, "height").map(|(h, _)| h);
        let mut image_size = None;
        if width.is_none() || height.is_none() {
            let size = self
                .read_file(source)
                .and_then(|data| crate::html::imagesize::size(&data));
            let Some((w, h)) = size else {
                self.warn(
                    Some(id),
                    "image size not fully specified and PIL not installed",
                );
                return ("0.5cm".to_owned(), "0.5cm".to_owned());
            };
            image_size = Some((f64::from(w), f64::from(h)));
        }
        let (image_w, image_h) = image_size.unwrap_or((0.0, 0.0));
        let percent = width.is_some_and(|(_, percent)| percent);
        let mut width = width.map_or(image_w * 0.026, |(w, _)| w);
        let mut height = match height {
            Some(h) => h,
            None if !percent => image_h * 0.026,
            None => 0.0,
        };
        if percent {
            let factor = width;
            let line_width = self.page_width();
            width = factor * line_width;
            if self.str_attr(id, "height").is_none() {
                let image_width = image_w * 0.026;
                let image_height = image_h * 0.026;
                let factor = factor * line_width / image_width;
                height = factor * image_height;
            }
        }
        (
            format!("{:.2}cm", width * scale),
            format!("{:.2}cm", height * scale),
        )
    }

    /// `get_page_width`: the width between the margins of the
    /// stylesheet's page layout, in centimetres.
    fn page_width(&mut self) -> f64 {
        let mut width = None;
        let Some(root) = self.stylesheet() else {
            return 15.24;
        };
        let style = "{urn:oasis:names:tc:opendocument:xmlns:style:1.0}";
        let fo = "{urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0}";
        let mut invalid = false;
        for layout in self.styles.descendants(root) {
            if self.styles.tag(layout) != format!("{style}page-layout") {
                continue;
            }
            for &properties in self.styles.children(layout) {
                if self.styles.tag(properties) != format!("{style}page-layout-properties") {
                    continue;
                }
                let get = |name: &str| self.styles.attr(properties, &format!("{fo}{name}"));
                let (Some(page), Some(left), Some(right)) =
                    (get("page-width"), get("margin-left"), get("margin-right"))
                else {
                    continue;
                };
                match (
                    convert_to_cm(page),
                    convert_to_cm(left),
                    convert_to_cm(right),
                ) {
                    (Ok(page), Ok(left), Ok(right)) => width = Some(page - left - right),
                    _ => invalid = true,
                }
            }
        }
        if invalid {
            self.warn(
                None,
                "Stylesheet file contains invalid page width or margin size.",
            );
        }
        width.unwrap_or(15.24)
    }

    /// `generate_figure`: the frame of a figure in `el`, and the paragraph
    /// of its caption with the caption's text.
    fn generate_figure(&mut self, id: NodeId, source: &str, el: El) -> (El, Option<String>) {
        let (width, _) = self.image_size(id, source);
        let figure = self.node(id).and_then(Node::parent);
        let caption = figure.and_then(|f| {
            self.doc
                .children(f)
                .filter(|&c| self.kind(c) == Some(NodeKind::Caption))
                .last()
                .map(|c| self.astext(c))
        });
        self.image_style_count += 1;
        if caption.is_some() {
            let style = self.tree.sub(
                self.automatic_styles,
                "style:style",
                &[
                    ("style:class", "extra"),
                    ("style:family", "paragraph"),
                    ("style:name", "Caption"),
                    ("style:parent-style-name", "Standard"),
                ],
            );
            self.tree.sub(
                style,
                "style:paragraph-properties",
                &[
                    ("fo:margin-bottom", "0.0835in"),
                    ("fo:margin-top", "0.0835in"),
                    ("text:line-number", "0"),
                    ("text:number-lines", "false"),
                ],
            );
            self.tree.sub(
                style,
                "style:text-properties",
                &[
                    ("fo:font-size", "12pt"),
                    ("fo:font-style", "italic"),
                    ("style:font-name", "Times"),
                    ("style:font-name-complex", "Lucidasans1"),
                    ("style:font-size-asian", "12pt"),
                    ("style:font-size-complex", "12pt"),
                    ("style:font-style-asian", "italic"),
                    ("style:font-style-complex", "italic"),
                ],
            );
        }
        let style_name = format!("rstframestyle{}", self.image_style_count);
        let draw_name = format!("graphics{}", self.image_names);
        self.image_names += 1;
        let parent_style = self.rststyle("figureframe");
        let style = self.tree.sub(
            self.automatic_styles,
            "style:style",
            &[
                ("style:name", &style_name),
                ("style:family", "graphic"),
                ("style:parent-style-name", &parent_style),
            ],
        );
        let wrap = figure.is_some_and(|f| self.has_class(f, "wrap"));
        let wrap = if wrap { "dynamic" } else { "none" };
        self.tree
            .sub(style, "style:graphic-properties", &[("style:wrap", wrap)]);
        let frame = self.tree.sub(
            el,
            "draw:frame",
            &[
                ("draw:style-name", &style_name),
                ("draw:name", &draw_name),
                ("text:anchor-type", "paragraph"),
                ("draw:z-index", "0"),
                ("svg:width", &width),
            ],
        );
        let text_box = self.tree.sub(frame, "draw:text-box", &[]);
        let caption_style = self.rststyle("caption");
        let p = self
            .tree
            .sub(text_box, "text:p", &[("text:style-name", &caption_style)]);
        (p, caption)
    }

    /// `generate_image`: the frame of image `id` in `el`.
    #[allow(clippy::too_many_lines)]
    fn generate_image(
        &mut self,
        id: NodeId,
        source: &str,
        destination: &str,
        el: El,
        default_frame: bool,
    ) -> El {
        let (width, height) = self.image_size(id, source);
        self.image_style_count += 1;
        let style_name = format!("rstframestyle{}", self.image_style_count);
        let parent_style = self.rststyle("image");
        let style = self.tree.sub(
            self.automatic_styles,
            "style:style",
            &[
                ("style:name", &style_name),
                ("style:family", "graphic"),
                ("style:parent-style-name", &parent_style),
            ],
        );
        let (mut halign, mut valign) = (None, None);
        if let Some(align) = self.str_attr(id, "align") {
            for value in align.split_whitespace() {
                match value {
                    "left" | "center" | "right" => halign = Some(value),
                    "top" | "middle" | "bottom" => valign = Some(value),
                    _ => {}
                }
            }
        }
        let mut attrs: Vec<(&str, &str)> = if default_frame {
            vec![
                ("style:vertical-pos", "top"),
                ("style:vertical-rel", "paragraph"),
                ("style:horizontal-rel", "paragraph"),
                ("style:mirror", "none"),
                ("fo:clip", "rect(0cm 0cm 0cm 0cm)"),
                ("draw:luminance", "0%"),
                ("draw:contrast", "0%"),
                ("draw:red", "0%"),
                ("draw:green", "0%"),
                ("draw:blue", "0%"),
                ("draw:gamma", "100%"),
                ("draw:color-inversion", "false"),
                ("draw:image-opacity", "100%"),
                ("draw:color-mode", "standard"),
            ]
        } else {
            Vec::new()
        };
        let set =
            |attrs: &mut Vec<(&str, &str)>, key: &'static str, value: &'static str| match attrs
                .iter_mut()
                .find(|(k, _)| *k == key)
            {
                Some((_, v)) => *v = value,
                None => attrs.push((key, value)),
            };
        if let Some(h) = halign {
            let h: &'static str = match h {
                "left" => "left",
                "center" => "center",
                _ => "right",
            };
            set(&mut attrs, "style:horizontal-pos", h);
        }
        if let Some(v) = valign {
            let v: &'static str = match v {
                "top" => "top",
                "middle" => "middle",
                _ => "bottom",
            };
            set(&mut attrs, "style:vertical-pos", v);
        }
        let wrap = self.has_class(id, "wrap") && !self.is_in_table(id);
        set(
            &mut attrs,
            "style:wrap",
            if wrap { "dynamic" } else { "none" },
        );
        self.tree.sub(style, "style:graphic-properties", &attrs);
        let draw_name = format!("graphics{}", self.image_names);
        self.image_names += 1;
        let anchor = if self.parent_kind(id).is_some_and(is_text_element) {
            "as-char"
        } else {
            "paragraph"
        };
        let frame = self.tree.sub(
            el,
            "draw:frame",
            &[
                ("draw:style-name", &style_name),
                ("draw:name", &draw_name),
                ("draw:z-index", "1"),
                ("text:anchor-type", anchor),
                ("svg:width", &width),
                ("svg:height", &height),
            ],
        );
        self.tree.sub(
            frame,
            "draw:image",
            &[
                ("xlink:href", destination),
                ("xlink:type", "simple"),
                ("xlink:show", "embed"),
                ("xlink:actuate", "onLoad"),
            ],
        );
        frame
    }

    fn is_in_table(&self, id: NodeId) -> bool {
        let mut node = self.node(id).and_then(Node::parent);
        while let Some(n) = node {
            if self.kind(n) == Some(NodeKind::Entry) {
                return true;
            }
            node = self.node(n).and_then(Node::parent);
        }
        false
    }

    // ---- blocks ----

    /// `visit_literal_block`: the text as one paragraph, with its spaces
    /// as `text:s` and its line breaks as `text:line-break` (elements
    /// docutils parses from markup, so they are in the text namespace).
    fn visit_literal_block(&mut self, id: NodeId) {
        let style = if self.paragraph_style_stack.len() > 1 {
            self.rststyle("codeblock-indented")
        } else {
            self.rststyle("codeblock")
        };
        let source = self.astext(id);
        let mut lines: Vec<&str> = source.split('\n').collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        let p = self.tree.sub(self.current, TEXT_P, &[]);
        self.tree.set(p, TEXT_STYLE_NAME, &style);
        let mut first = true;
        for line in lines {
            if !first {
                self.tree.sub(p, TEXT_LINE_BREAK, &[]);
            }
            first = false;
            self.fill_line(p, line);
        }
    }

    /// `fill_line`: `line` added to `p`, its leading spaces and other runs
    /// of spaces (after the first) as `text:s`.
    fn fill_line(&mut self, p: El, line: &str) {
        let add = |tree: &mut Tree, text: &str| match tree.last_child(p) {
            Some(last) => tree.push_tail(last, text),
            None => tree.push_text(p, text),
        };
        let leading = line.len() - line.trim_start_matches(' ').len();
        if leading > 0 {
            self.tree.sub(p, TEXT_S, &[(TEXT_C, &leading.to_string())]);
        }
        let mut rest = line.get(leading..).unwrap_or_default();
        while let Some(start) = rest.find("  ") {
            let run = rest.get(start..).unwrap_or_default();
            let spaces = run.len() - run.trim_start_matches(' ').len();
            add(&mut self.tree, rest.get(..=start).unwrap_or_default());
            self.tree
                .sub(p, TEXT_S, &[(TEXT_C, &(spaces - 1).to_string())]);
            rest = rest.get(start + spaces..).unwrap_or_default();
        }
        if !rest.is_empty() {
            add(&mut self.tree, rest);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn visit_option_list(&mut self) {
        let table = "tableoption";
        if !self.optiontablestyles_generated {
            self.optiontablestyles_generated = true;
            let styles = self.automatic_styles;
            let name = self.rststyle(table);
            let el = self.tree.sub(
                styles,
                "style:style",
                &[("style:name", &name), ("style:family", "table")],
            );
            self.tree.sub(
                el,
                "style:table-properties",
                &[
                    ("style:width", "17.59cm"),
                    ("table:align", "left"),
                    ("style:shadow", "none"),
                ],
            );
            for (column, width) in [("A", "4.999cm"), ("B", "12.587cm")] {
                let name = self.rststyle(&format!("{table}.{column}"));
                let el = self.tree.sub(
                    styles,
                    "style:style",
                    &[("style:name", &name), ("style:family", "table-column")],
                );
                self.tree.sub(
                    el,
                    "style:table-column-properties",
                    &[("style:column-width", width)],
                );
            }
            let cells: [(&str, &[(&str, &str)]); 4] = [
                (
                    "A1",
                    &[
                        ("fo:background-color", "transparent"),
                        ("fo:padding", "0.097cm"),
                        ("fo:border-left", "0.035cm solid #000000"),
                        ("fo:border-right", "none"),
                        ("fo:border-top", "0.035cm solid #000000"),
                        ("fo:border-bottom", "0.035cm solid #000000"),
                    ],
                ),
                (
                    "B1",
                    &[
                        ("fo:padding", "0.097cm"),
                        ("fo:border", "0.035cm solid #000000"),
                    ],
                ),
                (
                    "A2",
                    &[
                        ("fo:padding", "0.097cm"),
                        ("fo:border-left", "0.035cm solid #000000"),
                        ("fo:border-right", "none"),
                        ("fo:border-top", "none"),
                        ("fo:border-bottom", "0.035cm solid #000000"),
                    ],
                ),
                (
                    "B2",
                    &[
                        ("fo:padding", "0.097cm"),
                        ("fo:border-left", "0.035cm solid #000000"),
                        ("fo:border-right", "0.035cm solid #000000"),
                        ("fo:border-top", "none"),
                        ("fo:border-bottom", "0.035cm solid #000000"),
                    ],
                ),
            ];
            for (cell, properties) in cells {
                let name = self.rststyle(&format!("{table}.{cell}"));
                let el = self.tree.sub(
                    styles,
                    "style:style",
                    &[("style:name", &name), ("style:family", "table-cell")],
                );
                let props = self.tree.sub(el, "style:table-cell-properties", properties);
                if cell == "A1" {
                    self.tree.sub(props, "style:background-image", &[]);
                }
            }
        }
        let name = self.rststyle(table);
        let el = self.append_child(
            "table:table",
            &[("table:name", &name), ("table:style-name", &name)],
        );
        for column in ["A", "B"] {
            let style = self.rststyle(&format!("{table}.{column}"));
            self.tree
                .sub(el, "table:table-column", &[("table:style-name", &style)]);
        }
        let header = self.tree.sub(el, "table:table-header-rows", &[]);
        let row = self.tree.sub(header, "table:table-row", &[]);
        for (cell, text) in [("A1", "Option"), ("B1", "Description")] {
            let style = self.rststyle(&format!("{table}.{cell}"));
            let c = self.tree.sub(
                row,
                "table:table-cell",
                &[
                    ("table:style-name", &style),
                    ("office:value-type", "string"),
                ],
            );
            let p = self
                .tree
                .sub(c, "text:p", &[("text:style-name", "Table_20_Heading")]);
            self.tree.set_text(p, Some(text.to_owned()));
        }
        self.current = el;
    }

    fn visit_raw(&mut self, id: NodeId) {
        let formats = self.str_attr(id, "format").unwrap_or_default();
        if !formats.split_whitespace().any(|f| f == "odt") {
            return;
        }
        let declarations: Vec<String> = CONTENT_NAMESPACES
            .iter()
            .map(|(k, v)| format!("{k}=\"{v}\""))
            .collect();
        let xml = format!(
            "<stuff {}>{}</stuff>",
            declarations.join(" "),
            self.astext(id)
        );
        match self.tree.parse(&xml) {
            Ok(stuff) => {
                if let Some(&first) = self.tree.children(stuff).first()
                    && !self.in_header
                    && !self.in_footer
                {
                    self.tree.append(self.current, first);
                }
            }
            Err(e) => {
                let message = format!("Raw ODT content is not well-formed XML: {e}");
                self.warn(Some(id), &message);
            }
        }
    }

    fn visit_reference(&mut self, id: NodeId) {
        if self.opts.create_links {
            if let Some(href) = self.str_attr(id, "refuri") {
                let href = if self.opts.cloak_email_addresses && href.starts_with("mailto:") {
                    cloak_mailto(href)
                } else {
                    href.to_owned()
                };
                self.current =
                    self.append_child("text:a", &[("xlink:href", &href), ("xlink:type", "simple")]);
            } else if let Some(refid) = self.str_attr(id, "refid") {
                self.append_child(
                    "text:reference-ref",
                    &[("text:ref-name", refid), ("text:reference-format", "text")],
                );
            } else {
                self.warn(
                    Some(id),
                    "References must have \"refuri\" or \"refid\" attribute.",
                );
            }
        }
        if self.in_table_of_contents
            && let Some(first) = self.doc.children(id).next()
            && self.kind(first) == Some(NodeKind::Generated)
        {
            self.skip.insert(first);
        }
    }

    // ---- tables ----

    fn table_style(&mut self, id: NodeId) -> TableStyle {
        let find = |styles: &[(String, TableStyle)], name: &str| {
            styles
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, s)| s.clone())
        };
        let builtin = TableStyle {
            border: Some(BUILTIN_BORDER.to_owned()),
            background: None,
        };
        let name = self
            .classes(id)
            .iter()
            .find(|c| c.starts_with(TABLE_STYLE_PREFIX))
            .cloned();
        if let Some(name) = name {
            if let Some(style) = find(&self.table_styles, &name) {
                return style;
            }
            let message = format!("Can't find table style \"{name}\".  Using default.");
            self.warn(Some(id), &message);
            if let Some(style) = find(&self.table_styles, TABLE_NAME_DEFAULT) {
                return style;
            }
            let message = format!(
                "Can't find default table style \"{TABLE_NAME_DEFAULT}\".  Using built-in default."
            );
            self.warn(Some(id), &message);
            return builtin;
        }
        if let Some(style) = find(&self.table_styles, TABLE_NAME_DEFAULT) {
            return style;
        }
        // docutils forgot the `f` of this message's f-string.
        self.warn(
            Some(id),
            "Can't find default table style \"{table_name}\".  Using built-in default.",
        );
        builtin
    }

    fn visit_table(&mut self, id: NodeId) {
        self.table_count += 1;
        let style = self.table_style(id);
        let name = self.rststyle(&format!("{TABLE_STYLE_PREFIX}{}", self.table_count));
        let el = self.tree.sub(
            self.automatic_styles,
            "style:style",
            &[("style:name", &name), ("style:family", "table")],
        );
        match &style.background {
            None => {
                self.tree.sub(
                    el,
                    "style:table-properties",
                    &[
                        ("table:align", "left"),
                        ("fo:margin-top", "0in"),
                        ("fo:margin-bottom", "0.10in"),
                    ],
                );
            }
            Some(background) => {
                self.tree.sub(
                    el,
                    "style:table-properties",
                    &[
                        ("table:align", "margins"),
                        ("fo:margin-top", "0in"),
                        ("fo:margin-bottom", "0.10in"),
                        ("fo:background-color", background),
                    ],
                );
            }
        }
        let cell = self.rststyle(&format!("{TABLE_STYLE_PREFIX}{}.A1", self.table_count));
        let cell_style = self.tree.sub(
            self.automatic_styles,
            "style:style",
            &[("style:name", &cell), ("style:family", "table-cell")],
        );
        let line = match self.opts.table_border_thickness {
            Some(thickness) => format!("0.{thickness:03}cm solid #000000"),
            None => style.border.clone().unwrap_or_default(),
        };
        let properties = [
            ("fo:padding", "0.049cm"),
            ("fo:border-left", line.as_str()),
            ("fo:border-right", line.as_str()),
            ("fo:border-top", line.as_str()),
            ("fo:border-bottom", line.as_str()),
        ];
        // docutils leaves out a border of `None` (a table style without
        // one); ElementTree then fails, so all of them have one here.
        self.tree
            .sub(cell_style, "style:table-cell-properties", &properties);
        let title = self
            .doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Title))
            .map(|c| self.astext(c));
        if let Some(title) = title {
            self.append_p("table-title", Some(title));
        }
        self.current = self.append_child(
            "table:table",
            &[("table:name", &name), ("table:style-name", &name)],
        );
        self.current_table_style = Some(el);
        self.table_width = 0.0;
    }

    fn visit_colspec(&mut self, id: NodeId) {
        self.column_count += 1;
        let column = char::from_u32(self.column_count).unwrap_or('A');
        let name = self.rststyle(&format!(
            "{TABLE_STYLE_PREFIX}{}.{column}",
            self.table_count
        ));
        let colwidth = match self.node(id).and_then(|n| n.attr("colwidth")) {
            #[allow(clippy::cast_precision_loss)]
            Some(AttrValue::Int(n)) => *n as f64,
            Some(AttrValue::Str(s)) => s.trim_end_matches('*').trim().parse().unwrap_or(1.0),
            _ => 1.0,
        } / 12.0;
        let el = self.tree.sub(
            self.automatic_styles,
            "style:style",
            &[("style:name", &name), ("style:family", "table-column")],
        );
        let width = format!("{colwidth:.4}in");
        self.tree.sub(
            el,
            "style:table-column-properties",
            &[("style:column-width", &width)],
        );
        self.append_child("table:table-column", &[("table:style-name", &name)]);
        self.table_width += colwidth;
    }

    fn visit_entry(&mut self, id: NodeId) {
        self.column_count += 1;
        let cell = self.rststyle(&format!("{TABLE_STYLE_PREFIX}{}.A1", self.table_count));
        let mut attrs = vec![
            ("table:style-name", cell),
            ("office:value-type", "string".to_owned()),
        ];
        let morecols = self.int_attr(id, "morecols").unwrap_or(0);
        if morecols > 0 {
            attrs.push(("table:number-columns-spanned", (morecols + 1).to_string()));
            self.column_count += u32::try_from(morecols).unwrap_or(0);
        }
        let morerows = self.int_attr(id, "morerows").unwrap_or(0);
        if morerows > 0 {
            attrs.push(("table:number-rows-spanned", (morerows + 1).to_string()));
        }
        let attrs: Vec<(&str, &str)> = attrs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.current = self.append_child("table:table-cell", &attrs);
    }

    // ---- titles and topics ----

    fn visit_title(&mut self, id: NodeId, title_type: &str) {
        match self.parent_kind(id) {
            Some(NodeKind::Section) => {
                let mut level = self.section_level;
                if level > 7 {
                    let message = format!(
                        "Heading/section levels greater than 7 not supported.    Reducing to heading level 7 for heading: \"{}\"",
                        self.astext(id)
                    );
                    self.warn(Some(id), &message);
                    level = 7;
                }
                let style = self.rststyle(&format!("heading{level}"));
                let el = self.append_child(
                    "text:h",
                    &[
                        ("text:outline-level", &level.to_string()),
                        ("text:style-name", &style),
                    ],
                );
                self.append_pending_ids(el);
                self.current = el;
            }
            Some(NodeKind::Document) => {
                let style = self.rststyle(title_type);
                let el = self.append_child("text:p", &[("text:style-name", &style)]);
                self.append_pending_ids(el);
                self.title = Some(self.astext(id));
                self.found_doc_title = true;
                self.current = el;
            }
            _ => {}
        }
    }

    /// `find_title_label`: the title of `id`, or the label for `key`.
    fn title_label(&self, id: NodeId, key: &str) -> String {
        self.doc
            .children(id)
            .find(|&c| self.kind(c) == Some(NodeKind::Title))
            .map_or_else(|| self.label(key), |c| self.astext(c))
    }

    fn visit_topic(&mut self, id: NodeId) {
        let key = if self.has_class(id, "contents") {
            "contents"
        } else if self.has_class(id, "abstract") {
            "abstract"
        } else if self.has_class(id, "dedication") {
            "dedication"
        } else {
            return;
        };
        let label = self.title_label(id, key);
        if key == "contents" && self.opts.generate_oowriter_toc {
            let toc = self.append_child(
                "text:table-of-content",
                &[
                    ("text:name", "Table of Contents1"),
                    ("text:protected", "true"),
                    ("text:style-name", "Sect1"),
                ],
            );
            let source = self.tree.sub(
                toc,
                "text:table-of-content-source",
                &[("text:outline-level", "10")],
            );
            let template = self.tree.sub(
                source,
                "text:index-title-template",
                &[("text:style-name", "Contents_20_Heading")],
            );
            self.tree.set_text(template, Some(label.clone()));
            for level in 1..=10 {
                let style = self.rststyle(&format!("contents-{level}"));
                let entry = self.tree.sub(
                    source,
                    "text:table-of-content-entry-template",
                    &[
                        ("text:outline-level", &level.to_string()),
                        ("text:style-name", &style),
                    ],
                );
                self.tree.sub(entry, "text:index-entry-chapter", &[]);
                self.tree.sub(entry, "text:index-entry-text", &[]);
                self.tree.sub(
                    entry,
                    "text:index-entry-tab-stop",
                    &[("style:leader-char", "."), ("style:type", "right")],
                );
                self.tree.sub(entry, "text:index-entry-page-number", &[]);
            }
            let body = self.tree.sub(toc, "text:index-body", &[]);
            let title = self.tree.sub(body, "text:index-title", &[]);
            let style = self.rststyle("contents-heading");
            let p = self
                .tree
                .sub(title, "text:p", &[("text:style-name", &style)]);
            self.tree.set_text(p, Some(label));
            self.save_current = Some(self.current);
            self.toc_index_body = Some(body);
            self.current = body;
        } else {
            self.append_p("horizontalline", None);
            self.strong_centered(&label);
        }
        if key == "contents" {
            self.in_table_of_contents = true;
        }
    }

    fn strong_centered(&mut self, label: &str) {
        let el = self.append_p("centeredtextbody", None);
        let strong = self.rststyle("strong");
        let span = self
            .tree
            .sub(el, "text:span", &[("text:style-name", &strong)]);
        self.tree.set_text(span, Some(label.to_owned()));
    }

    /// `update_toc_page_numbers`: a tab and a page number for each
    /// paragraph of the table of contents.
    fn update_toc_page_numbers(&mut self, el: El) {
        let mut collection = Vec::new();
        let mut stack = vec![el];
        while let Some(e) = stack.pop() {
            collection.push(e);
            let children: Vec<El> = self
                .tree
                .children(e)
                .iter()
                .copied()
                .filter(|&c| self.tree.tag(c) != "text:index-body")
                .collect();
            stack.extend(children.into_iter().rev());
        }
        for e in collection {
            if self.tree.tag(e) == "text:p" && self.tree.text(e) != Some("Table of Contents") {
                let tab = self.tree.sub(e, "text:tab", &[]);
                self.tree.set_tail(tab, Some("9999".to_owned()));
            }
        }
    }

    fn generate_admonition(&mut self, label: &str, title: Option<String>) {
        let translated = self.doc.label(label).unwrap_or(label);
        let header = self.rststyle(&format!("admon-{label}-hdr"));
        let el = self.append_child("text:p", &[("text:style-name", &header)]);
        let text = match title.filter(|t| !t.is_empty()) {
            Some(title) => title,
            None => format!("{}!", py_capitalize(translated)),
        };
        self.tree.set_text(el, Some(text));
        let body = self.rststyle(&format!("admon-{label}-body"));
        self.paragraph_style_stack.push(body);
    }

    /// `add_doc_title`: the title of the settings if the document has
    /// none, and the default page style on the first paragraph.
    fn add_doc_title(&mut self) {
        if let Some(title) = self.opts.title.clone().filter(|t| !t.is_empty()) {
            self.title = Some(title.clone());
            if !self.found_doc_title {
                let style = self.rststyle("title");
                let el = self.tree.element("text:p", &[("text:style-name", &style)]);
                self.tree.set_text(el, Some(title));
                self.tree.insert(self.body_text, 0, el);
            }
        }
        let first = self
            .tree
            .descendants(self.body_text)
            .into_iter()
            .find(|&e| matches!(self.tree.tag(e), "text:p" | "text:h"));
        if let Some(el) = first {
            let current = self.tree.attr(el, "text:style-name").map(str::to_owned);
            let style = self.tree.sub(
                self.automatic_styles,
                "style:style",
                &[
                    ("style:name", "P1003"),
                    ("style:master-page-name", "rststyle-pagedefault"),
                    ("style:family", "paragraph"),
                ],
            );
            if let Some(current) = current.filter(|c| !c.is_empty()) {
                self.tree.set(style, "style:parent-style-name", &current);
            }
            self.tree.set(el, "text:style-name", "P1003");
        }
    }
}

/// The scheme and the rest of `uri` (`urlparse`, as far as the writer
/// needs it): the path of local URIs.
fn split_uri(uri: &str) -> (&str, &str) {
    if let Some((scheme, rest)) = uri.split_once(':')
        && !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
    {
        let path = rest.strip_prefix("//").map_or(rest, |r| {
            r.find('/').map_or("", |i| r.get(i..).unwrap_or_default())
        });
        return (scheme, path.split(['?', '#']).next().unwrap_or_default());
    }
    ("", uri.split(['?', '#']).next().unwrap_or_default())
}

/// `urllib.parse.unquote`.
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%'
            && let Some(hex) = s.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `convert_to_cm`.
fn convert_to_cm(size: &str) -> Result<f64, String> {
    let size = size.trim();
    let units: [(&str, f64); 7] = [
        ("px", 0.026),
        ("in", 2.54),
        ("pt", 0.035),
        ("pc", 0.423),
        ("mm", 0.1),
        ("Q", 0.25),
        ("cm", 1.0),
    ];
    for (unit, factor) in units {
        if let Some(value) = size.strip_suffix(unit) {
            return py_float(value)
                .map(|v| v * factor)
                .ok_or_else(|| format!("could not convert string to float: {}", py_repr(value)));
        }
    }
    if size.ends_with(|c: char| c.is_ascii_digit() || c == '.') {
        return py_float(size)
            .map(|v| v * 0.026)
            .ok_or_else(|| format!("could not convert string to float: {}", py_repr(size)));
    }
    Err("unit not supported with ODT".to_owned())
}

/// Python's `float()` of a string.
fn py_float(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || s.contains(|c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E')) {
        return None;
    }
    s.replace('_', "").parse().ok()
}

fn py_repr(s: &str) -> String {
    rstx_core::__private::repr(s)
}

/// Python's `str.capitalize`.
fn py_capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

/// An obfuscated `mailto:` URI (docutils' writer calls a method it lacks
/// here): `@` and `.` as character references.
fn cloak_mailto(uri: &str) -> String {
    uri.replace('@', "%40").replace('.', "%2E")
}
