// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Manual pages in roff with the `man` macros, as docutils' `manpage`
//! writer (`rst2man`) writes them.
//!
//! The output is docutils' byte for byte, except for the generator comment
//! (which names rstx). Where docutils' writer fails on a node it does not
//! know (`header`, `meta`, Sphinx's nodes and others), rstx goes on: it
//! leaves out the header, `meta` and `pending` elements, writes the
//! content of the others, and reports what docutils reports as warnings.
//!
//! The title of the document is the page's name, its subtitle the short
//! description; the bibliographic fields `Manual section`, `Manual group`,
//! `Version` and `Date` fill the header (`.TH`).

use rstx_core::__private::{is_py_word, roman_numeral};
use rstx_core::{AttrValue, Diagnostic, Document, Level, Node, NodeId, NodeKind};

use crate::classes::astext;

/// The options of the man page writer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ManOptions {
    /// Write references with the macros `UR` and `MT` instead of as text
    /// (docutils' `--macro-references`; default `false`).
    pub macro_references: bool,
}

/// A manual page and the problems found writing it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ManPage {
    /// The page in roff.
    pub text: String,
    /// What the man page cannot show, as docutils reports it.
    pub diagnostics: Vec<Diagnostic>,
}

/// Writes `doc` as a manual page.
pub fn to_string(doc: &Document, opts: &ManOptions) -> String {
    convert(doc, opts).text
}

/// Writes `doc` as a manual page, with the problems found.
pub fn convert(doc: &Document, opts: &ManOptions) -> ManPage {
    let mut translator = Translator::new(doc, opts);
    // docutils' `walkabout` with an explicit stack: `true` marks the end
    // of a node, after its children.
    let mut stack = vec![(doc.root(), false)];
    while let Some((id, leaving)) = stack.pop() {
        if leaving {
            translator.depart(id);
            continue;
        }
        match translator.visit(id) {
            Flow::Continue => {
                stack.push((id, true));
                let children: Vec<NodeId> = doc.children(id).collect();
                stack.extend(children.into_iter().rev().map(|c| (c, false)));
            }
            Flow::SkipNode => {}
        }
    }
    let text = translator.page();
    ManPage {
        text,
        diagnostics: translator.diagnostics,
    }
}

const FIELD_LIST_INDENT: f64 = 7.0;
const DEFINITION_LIST_INDENT: f64 = 7.0;
const OPTION_LIST_INDENT: f64 = 7.0;
const BLOCKQUOTE_INDENT: f64 = 3.5;
const LITERAL_BLOCK_INDENT: f64 = 3.5;

/// Two macros, so that roff computes the margins of indented blocks.
const MACRO_DEF: &str = r#".
.nr rst2man-indent-level 0
.
.de1 rstReportMargin
\\$1 \\n[an-margin]
level \\n[rst2man-indent-level]
level margin: \\n[rst2man-indent\\n[rst2man-indent-level]]
-
\\n[rst2man-indent0]
\\n[rst2man-indent1]
\\n[rst2man-indent2]
..
.de1 INDENT
.\" .rstReportMargin pre:
. RS \\$1
. nr rst2man-indent\\n[rst2man-indent-level] \\n[an-margin]
. nr rst2man-indent-level +1
.\" .rstReportMargin post:
..
.de UNINDENT
. RE
.\" indent \\n[an-margin]
.\" old: \\n[rst2man-indent\\n[rst2man-indent-level]]
.nr rst2man-indent-level -1
.\" new: \\n[rst2man-indent\\n[rst2man-indent-level]]
.in \\n[rst2man-indent\\n[rst2man-indent-level]]u
..
"#;

/// What happens after a node is visited (docutils' `SkipNode`).
enum Flow {
    Continue,
    SkipNode,
}

/// An entry of docutils' heterogeneous `context` stack.
enum Ctx {
    Str(String),
    Int(usize),
}

/// The numbering of a list (docutils' `EnumChar`).
struct EnumChar {
    style: String,
    count: i64,
    width: i64,
}

impl EnumChar {
    fn new(style: &str, start: Option<i64>, items: usize) -> Self {
        let mut count = start.map_or(0, |s| s - 1);
        let width = match style {
            // The width depends on the number of items and the start.
            "arabic" => {
                let digits = items.to_string().len() + count.to_string().len() + 1;
                i64::try_from(digits).unwrap_or(i64::MAX)
            }
            "loweralpha" => {
                count += i64::from(b'a') - 1;
                3
            }
            "upperalpha" => {
                count += i64::from(b'A') - 1;
                3
            }
            s if s.ends_with("roman") => 5,
            _ => 2,
        };
        EnumChar {
            style: style.to_owned(),
            count,
            width,
        }
    }

    /// The label of the next item.
    fn next_label(&mut self) -> String {
        if self.style == "bullet" {
            return "\\(bu".to_owned();
        }
        self.count += 1;
        let n = self.count;
        match self.style.as_str() {
            "loweralpha" | "upperalpha" => {
                let c = u32::try_from(n).ok().and_then(char::from_u32);
                c.map_or_else(|| format!("{n}."), |c| format!("{c}."))
            }
            s if s.ends_with("roman") => {
                match u32::try_from(n).ok().and_then(roman_numeral) {
                    Some(r) if s.starts_with("upper") => format!("{r}."),
                    Some(r) => format!("{}.", r.to_lowercase()),
                    // docutils fails beyond Roman numerals.
                    None => format!("{n}."),
                }
            }
            _ => format!("{n}."),
        }
    }
}

/// A table being written (docutils' `Table`).
#[derive(Default)]
struct Table {
    /// Rows of cells of lines.
    rows: Vec<Vec<Vec<String>>>,
    coldefs: usize,
}

impl Table {
    fn append_cell(&mut self, mut lines: Vec<String>) {
        if lines.first().is_some_and(|l| l == ".sp\n") {
            lines.remove(0);
        }
        let Some(row) = self.rows.last_mut() else {
            return;
        };
        row.push(lines);
        self.coldefs = self.coldefs.max(row.len());
    }

    fn into_lines(self) -> Vec<String> {
        let mut text = vec![
            ".TS\n".to_owned(),
            "box center;\n".to_owned(),
            format!("{}.\n", vec!["l"; self.coldefs].join("|")),
        ];
        for row in self.rows {
            text.push("T{\n".to_owned());
            let len = row.len();
            for (i, mut cell) in row.into_iter().enumerate() {
                // Without blank and `.sp` lines around it.
                while cell.first().is_some_and(|l| l == "\n" || l == ".sp\n") {
                    cell.remove(0);
                }
                while cell.last().is_some_and(|l| l == "\n" || l == ".sp\n") {
                    cell.pop();
                }
                text.extend(cell);
                if let Some(last) = text.last_mut()
                    && !last.ends_with('\n')
                {
                    last.push('\n');
                }
                text.push(if i + 1 < len { "T}\tT{\n" } else { "T}\n" }.to_owned());
            }
            text.push("_\n".to_owned());
        }
        text.pop();
        text.push(".TE\n".to_owned());
        text
    }
}

/// docutils' manpage `Translator`.
struct Translator<'a> {
    doc: &'a Document,
    macro_references: bool,
    head: Vec<String>,
    body: Vec<String>,
    section_level: usize,
    context: Vec<Ctx>,
    list_chars: Vec<EnumChar>,
    /// The bibliographic fields, in `docinfo` order, with repeats.
    docinfo_keys: Vec<String>,
    docinfo: rstx_core::hash::HashMap<String, String>,
    authors: Vec<String>,
    /// The field names of other bibliographic fields, by normalised name.
    docinfo_names: rstx_core::hash::HashMap<String, String>,
    in_docinfo: bool,
    field_name: String,
    tables: Vec<Table>,
    has_a_table: bool,
    header_written: bool,
    line_block: usize,
    indents: Vec<f64>,
    /// The first visible child of each parent `first_child` looked at.
    first_visible: rstx_core::hash::HashMap<NodeId, Option<NodeId>>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Translator<'a> {
    fn new(doc: &'a Document, opts: &ManOptions) -> Self {
        Translator {
            doc,
            macro_references: opts.macro_references,
            head: Vec::new(),
            body: Vec::new(),
            section_level: 0,
            context: Vec::new(),
            list_chars: Vec::new(),
            docinfo_keys: Vec::new(),
            docinfo: rstx_core::hash::HashMap::default(),
            authors: Vec::new(),
            docinfo_names: rstx_core::hash::HashMap::default(),
            in_docinfo: false,
            field_name: String::new(),
            tables: Vec::new(),
            has_a_table: false,
            header_written: false,
            line_block: 0,
            indents: vec![0.0],
            first_visible: rstx_core::hash::HashMap::default(),
            diagnostics: Vec::new(),
        }
    }

    // ---- tree access ----

    fn node(&self, id: NodeId) -> Option<&'a Node> {
        self.doc.get(id)
    }

    fn kind(&self, id: Option<NodeId>) -> Option<NodeKind> {
        id.and_then(|id| self.doc.get(id)).map(Node::kind)
    }

    fn parent_kind(&self, id: NodeId) -> Option<NodeKind> {
        self.kind(self.node(id).and_then(Node::parent))
    }

    fn astext(&self, id: NodeId) -> String {
        astext(self.doc, id)
    }

    /// `str()` of an attribute's value, if the node has it.
    fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        Some(match self.node(id)?.attr(name)? {
            AttrValue::Str(s) => s.clone(),
            AttrValue::Int(n) => n.to_string(),
            AttrValue::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            AttrValue::List(items) => format!("{items:?}"),
            _ => "None".to_owned(),
        })
    }

    fn warn(&mut self, id: NodeId, level: Level, message: &str) {
        let span = self.node(id).map(Node::span).unwrap_or_default();
        let mut diagnostic = Diagnostic::new(level, message, span);
        diagnostic.line = Some(self.doc.line_col(span.start).0);
        self.diagnostics.push(diagnostic);
    }

    fn label(&self, key: &str) -> String {
        self.doc.label(key).unwrap_or(key).to_owned()
    }

    fn docinfo_value(&self, name: &str) -> &str {
        self.docinfo.get(name).map_or("", String::as_str)
    }

    fn set_docinfo(&mut self, name: &str, value: &str) {
        self.docinfo.insert(name.to_owned(), roff_text(value));
    }

    // ---- output ----

    fn push(&mut self, piece: impl Into<String>) {
        self.body.push(piece.into());
    }

    /// Ends the last line of the body.
    fn ensure_eol(&mut self) {
        if self
            .body
            .last()
            .and_then(|p| p.chars().last())
            .is_some_and(|c| c != '\n')
        {
            self.push("\n");
        }
    }

    /// Ends the last line of the body with `\c`, without a space.
    fn ensure_c_eol(&mut self) {
        if self
            .body
            .last()
            .and_then(|p| p.chars().last())
            .is_some_and(|c| c != '\n')
        {
            self.push("\\c\n");
        }
    }

    fn indent(&mut self, by: f64) {
        let step = self.indents.last().copied().unwrap_or(0.0);
        self.indents.push(by);
        self.push(format!(".INDENT {step:.1}\n"));
    }

    fn dedent(&mut self) {
        self.indents.pop();
        self.push(".UNINDENT\n");
    }

    fn header(&self) -> String {
        let value = |name| self.docinfo_value(name);
        // The arguments of a request end at the line's end (a quote in
        // them ends only the argument, as in docutils' page).
        let argument = |name| one_line(value(name));
        let mut th = format!(
            ".TH \"{}\" \"{}\" \"{}\" \"{}\"",
            argument("title"),
            argument("manual_section"),
            argument("date"),
            argument("version")
        );
        if !value("manual_group").is_empty() {
            th = format!("{th} \"{}\"", argument("manual_group"));
        }
        th.push('\n');
        th + &format!(
            ".SH Name\n{} \\- {}\n",
            one_line(value("title")),
            one_line(value("subtitle"))
        )
    }

    fn append_header(&mut self) {
        if self.header_written {
            return;
        }
        self.head.push(MACRO_DEF.to_owned());
        let header = self.header();
        self.head.push(header);
        self.header_written = true;
    }

    /// The page: the head and the body, without superfluous vertical
    /// space.
    fn page(&mut self) -> String {
        if !self.header_written {
            // Viewers need a `.TH`.
            self.append_header();
        }
        filter_body(&mut self.body);
        let mut out = String::new();
        for piece in self.head.iter().chain(&self.body) {
            out.push_str(piece);
        }
        out
    }

    // ---- visitor ----

    #[allow(clippy::too_many_lines)]
    fn visit(&mut self, id: NodeId) -> Flow {
        use NodeKind as K;
        let Some(node) = self.node(id) else {
            return Flow::SkipNode;
        };
        let kind = node.kind();
        match kind {
            K::Text => {
                let text = node.text().unwrap_or_default();
                let mut text = escape_text(text);
                // A dot at the start of a line would start a request.
                if text.starts_with('.') {
                    text.insert_str(0, "\\&");
                }
                // docutils escapes the dots after line ends only in
                // paragraphs and literal blocks, so that the lines of other
                // text (a rubric, a term) can be requests such as `.so FILE`.
                text = text.replace("\n.", "\n\\&.");
                self.push(text);
            }
            K::Document => {
                let start = format!(
                    "Man page generated from reStructuredText\nby the rstx {} manpage writer.",
                    env!("CARGO_PKG_VERSION")
                );
                self.head.push(format!("{}\n", comment(&start).trim_end()));
            }
            K::Address
            | K::Author
            | K::Contact
            | K::Copyright
            | K::Date
            | K::Organization
            | K::Revision
            | K::Status
            | K::Version => return self.docinfo_item(id, kind.name()),

            K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Hint
            | K::Important
            | K::Note
            | K::Tip
            | K::Warning => {
                self.push(".sp\n");
                let label = self.label(kind.name());
                self.push(format!("\\fB{label}:\\fP\n"));
                self.visit_block_quote();
            }
            K::Admonition | K::BlockQuote => self.visit_block_quote(),
            K::BulletList | K::EnumeratedList => self.list_start(id),
            K::Citation => {
                let text = self.astext(id);
                let num = text.split_whitespace().next().unwrap_or_default();
                self.push(format!(".IP [{num}] 5\n"));
            }
            K::CitationReference => {
                let text = self.astext(id);
                self.push(format!("[{text}]"));
                return Flow::SkipNode;
            }
            K::Classifier => self.push("("),
            K::Comment => {
                let text = self.astext(id);
                self.push(comment(&text));
                return Flow::SkipNode;
            }
            K::DefinitionList => self.indent(DEFINITION_LIST_INDENT),
            K::DefinitionListItem => self.push(".TP"),
            K::Docinfo => self.in_docinfo = true,
            K::DoctestBlock => {
                self.push(".sp\n.EX\n");
            }
            K::Emphasis | K::TitleReference => self.push("\\fI"),
            K::Entry => {
                if node.attr("morerows").is_some() {
                    self.warn(id, Level::Warning, "\"table row spanning\" not supported");
                }
                if node.attr("morecols").is_some() {
                    self.warn(id, Level::Warning, "\"table cell spanning\" not supported");
                }
                self.context.push(Ctx::Int(self.body.len()));
            }
            K::FieldBody if self.in_docinfo => {
                let name = self.field_name.to_lowercase().replace(' ', "_");
                let field_name = self.field_name.clone();
                self.docinfo_names.insert(name.clone(), field_name);
                return self.docinfo_item(id, &name);
            }
            K::FieldList => self.indent(FIELD_LIST_INDENT),
            K::FieldName if self.in_docinfo => {
                self.field_name = self.astext(id);
                return Flow::SkipNode;
            }
            K::FieldName => self.push(".TP\n.B "),
            K::Figure => {
                self.indent(2.5);
                self.indent(0.0);
            }
            K::Footer => {
                self.warn(id, Level::Warning, "\"footer\" not supported");
                return Flow::SkipNode;
            }
            K::Header => {
                // docutils' writer fails here.
                self.warn(id, Level::Warning, "\"header\" not supported");
                return Flow::SkipNode;
            }
            K::Footnote => {
                let text = self.astext(id);
                let num = text.split_whitespace().next().unwrap_or_default();
                self.push(format!(".IP [{}] 5\n", deunicode(num)));
            }
            K::FootnoteReference => {
                let text = self.astext(id);
                self.push(format!("[{}]", deunicode(&text)));
                return Flow::SkipNode;
            }
            K::Subscript => self.push("\\s-2\\d"),
            K::Superscript => self.push("\\s-2\\u"),
            K::Attribution => self.push("\\(em "),
            K::Image => {
                let msg = "\"image\" not supported by \"manpage\" writer.";
                if let Some(alt) = self.attr(id, "alt") {
                    self.warn(id, Level::Info, msg);
                    self.push(format!(".sp\n    {alt}\n"));
                } else if let Some(uri) = self.attr(id, "uri") {
                    self.push(format!(".sp\n    image: {uri}\n"));
                    let msg = format!(
                        "{msg}\nPlease provide an \"alt\" attribute with textual replacement."
                    );
                    self.warn(id, Level::Warning, &msg);
                }
                return Flow::SkipNode;
            }
            K::Label => {
                // Footnotes and citations write their labels themselves.
                if matches!(self.parent_kind(id), Some(K::Footnote | K::Citation)) {
                    return Flow::SkipNode;
                }
                self.warn(id, Level::Warning, "\"unsupported \"label\"");
                self.push("[");
            }
            K::LineBlock => {
                self.line_block += 1;
                self.push(if self.line_block == 1 {
                    ".nf\n"
                } else {
                    ".in +2\n"
                });
            }
            K::ListItem => {
                let Some(chars) = self.list_chars.last_mut() else {
                    return Flow::Continue;
                };
                let label = chars.next_label();
                let width = chars.width;
                self.push(format!(".IP {label} {width}\n"));
            }
            K::LiteralBlock => self.visit_literal_block(),
            K::Math => {
                self.warn(id, Level::Warning, "\"math\" role not supported");
                self.push("\\fB");
            }
            K::MathBlock => {
                self.warn(id, Level::Warning, "\"math\" directive not supported");
                self.visit_literal_block();
            }
            // docutils' writer fails on `meta` and `pending`.
            K::Meta | K::Pending | K::SubstitutionDefinition => return Flow::SkipNode,
            K::OptionList => self.indent(OPTION_LIST_INDENT),
            K::OptionListItem => self.push(".TP\n"),
            K::OptionGroup => {
                self.context.push(Ctx::Str(".B ".to_owned()));
                self.context.push(Ctx::Int(self.body.len()));
                self.context.push(Ctx::Int(0));
            }
            K::Option => {
                let bold_italic = self.option_macro() == ".BI";
                if self.option_count() > 0 {
                    self.push(if bold_italic {
                        "\\fR,\\fB "
                    } else {
                        "\\fP,\\fB "
                    });
                }
                if bold_italic {
                    self.push("\\");
                }
                self.push(" ");
            }
            K::OptionArgument => {
                let len = self.context.len();
                if let Some(slot) = len.checked_sub(3).and_then(|i| self.context.get_mut(i)) {
                    *slot = Ctx::Str(".BI".to_owned());
                }
                let delimiter = self.attr(id, "delimiter").unwrap_or_else(|| " ".to_owned());
                if delimiter != " " {
                    self.push(format!("\\fB{delimiter} "));
                } else if self.body.last().is_some_and(|p| p.ends_with('=')) {
                    // Only a change of font, without a space.
                    self.push(" ");
                } else {
                    self.push(" \\ ");
                }
            }
            K::Paragraph => {
                self.ensure_eol();
                if !self.first_child(id) {
                    self.push(".sp\n");
                }
            }
            K::Problematic => self.push("\n.nf\n"),
            K::Raw => {
                let format = self.attr(id, "format").unwrap_or_default();
                if format.split_whitespace().any(|f| f == "manpage") {
                    let text = self.astext(id);
                    self.push(format!("{text}\n"));
                }
                return Flow::SkipNode;
            }
            K::Reference if self.macro_references => return self.visit_reference_with_macro(id),
            K::Reference => {
                if let Some(refuri) = self.attr(id, "refuri") {
                    let text = self.astext(id);
                    if refuri == text || refuri == format!("mailto:{text}") {
                        self.push(format!("\\%<{}>", insert_uri_breakpoints(&text)));
                        return Flow::SkipNode;
                    }
                }
            }
            K::Row => {
                if let Some(table) = self.tables.last_mut() {
                    table.rows.push(Vec::new());
                }
            }
            K::Section => self.section_level += 1,
            K::Literal | K::Strong => self.push("\\fB"),
            K::SubstitutionReference => {
                self.warn(
                    id,
                    Level::Warning,
                    "\"substitution_reference\" not supported",
                );
            }
            K::Subtitle => match self.parent_kind(id) {
                Some(K::Document) => return self.docinfo_item(id, "subtitle"),
                Some(K::Sidebar | K::Section) => self.push("\\fB"),
                _ => {}
            },
            K::SystemMessage => {
                let line = self
                    .attr(id, "line")
                    .map_or(String::new(), |l| format!(", line {l}"));
                self.push(format!(
                    ".IP \"System Message: {}/{} ({}:{line})\"\n",
                    self.attr(id, "type").unwrap_or_default(),
                    self.attr(id, "level").unwrap_or_default(),
                    self.attr(id, "source").unwrap_or_default()
                ));
            }
            K::Table => {
                self.tables.push(Table::default());
                if !self.has_a_table {
                    self.has_a_table = true;
                    // The hint that the preprocessor tbl is needed.
                    self.head.insert(0, "'\\\" t\n".to_owned());
                }
            }
            K::Term => self.push("\n.B "),
            K::Title => match self.parent_kind(id) {
                Some(K::Topic | K::Sidebar) => self.push(".SS "),
                Some(K::Admonition) => self.push(".IP \""),
                _ if self.section_level == 0 => {
                    let text = self.astext(id);
                    self.set_docinfo("title", &text);
                    return Flow::SkipNode;
                }
                _ if self.section_level == 1 => {
                    // An argument, which a dot does not make a request.
                    let text = self.astext(id).replace('\\', "\\e");
                    self.push(format!(".SH {}\n", one_line(&deunicode(&text))));
                    return Flow::SkipNode;
                }
                _ => self.push(".SS "),
            },
            K::Transition => self.push("\n.sp\n.ce\n----\n"),
            // Nodes whose content is written as it is (authors, captions,
            // compounds, containers, definitions, fields, inline elements,
            // sidebars, targets, topics, the parts of tables, ...), and
            // those docutils' writer does not know.
            _ => {}
        }
        Flow::Continue
    }

    #[allow(clippy::too_many_lines)]
    fn depart(&mut self, id: NodeId) {
        use NodeKind as K;
        let Some(kind) = self.kind(Some(id)) else {
            return;
        };
        match kind {
            K::Admonition
            | K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Hint
            | K::Important
            | K::Note
            | K::Tip
            | K::Warning
            | K::BlockQuote
            | K::Figure => {
                self.dedent();
                self.dedent();
            }
            K::BulletList | K::EnumeratedList => {
                self.dedent();
                self.list_chars.pop();
            }
            K::Classifier => {
                self.push(")");
                // The term ends after its last classifier.
                self.depart_term(id);
            }
            K::DefinitionList | K::FieldList | K::OptionList => self.dedent(),
            K::DefinitionListItem | K::OptionListItem => self.push(""),
            K::Docinfo => {
                self.in_docinfo = false;
                // Nothing is written before this.
                self.append_header();
            }
            K::DoctestBlock => {
                self.push("\n.EE\n");
            }
            K::Document => self.depart_document(),
            K::Emphasis | K::Literal | K::Strong | K::TitleReference | K::Math => {
                self.push("\\fP");
            }
            K::Entry => {
                let start = match self.context.pop() {
                    Some(Ctx::Int(start)) => start.min(self.body.len()),
                    _ => self.body.len(),
                };
                let cell = self.body.split_off(start);
                if let Some(table) = self.tables.last_mut() {
                    table.append_cell(cell);
                }
            }
            K::Subscript => self.push("\\u\\s0"),
            K::Superscript => self.push("\\d\\s0"),
            K::Label => self.push("]\n"),
            K::LineBlock => {
                self.line_block = self.line_block.saturating_sub(1);
                if self.line_block == 0 {
                    self.push(".fi\n");
                    self.push(".sp\n");
                } else {
                    self.push(".in -2\n");
                }
            }
            K::Attribution | K::FieldName | K::Line | K::Rubric => self.push("\n"),
            K::LiteralBlock | K::MathBlock => {
                self.push("\n.EE\n");
                self.dedent();
                self.dedent();
            }
            K::OptionGroup => {
                self.context.pop();
                let start = match self.context.pop() {
                    Some(Ctx::Int(start)) => start.min(self.body.len()),
                    _ => self.body.len(),
                };
                let text: String = self.body.split_off(start).concat();
                let macro_name = match self.context.pop() {
                    Some(Ctx::Str(m)) => m,
                    _ => String::new(),
                };
                self.push(format!("{macro_name}{text}\n"));
            }
            K::Option => {
                if let Some(Ctx::Int(count)) = self.context.last_mut() {
                    *count += 1;
                }
            }
            K::Paragraph => {
                self.push("\n");
            }
            K::Problematic => self.push("\n.fi\n"),
            K::Reference if self.macro_references => {
                if let Some(Ctx::Str(end)) = self.context.pop()
                    && !end.is_empty()
                {
                    self.ensure_eol();
                    self.push(end);
                }
            }
            K::Reference => {
                if let Some(refuri) = self.attr(id, "refuri") {
                    self.push(format!(" \\%<{}>", insert_uri_breakpoints(&refuri)));
                }
            }
            K::Section => self.section_level = self.section_level.saturating_sub(1),
            K::Subtitle => self.push("\\fP\n.PP\n"),
            K::Table => {
                self.ensure_eol();
                if let Some(table) = self.tables.pop() {
                    self.body.extend(table.into_lines());
                }
            }
            K::Term => self.depart_term(id),
            K::Title => {
                if self.parent_kind(id) == Some(K::Admonition) {
                    self.push("\"");
                }
                self.push("\n");
            }
            K::Transition => self.push("\n.ce 0\n.sp\n"),
            _ => {}
        }
    }

    /// A bibliographic field, written in the header or at the end.
    fn docinfo_item(&mut self, id: NodeId, name: &str) -> Flow {
        let text = self.astext(id);
        if name == "author" {
            self.authors.push(roff_text(&text));
        } else {
            self.set_docinfo(name, &text);
        }
        self.docinfo_keys.push(name.to_owned());
        Flow::SkipNode
    }

    fn visit_block_quote(&mut self) {
        // docutils indents twice, as an indentation uses the last one.
        self.indent(BLOCKQUOTE_INDENT);
        self.indent(0.0);
    }

    fn visit_literal_block(&mut self) {
        self.indent(LITERAL_BLOCK_INDENT);
        self.indent(0.0);
        self.push(".sp\n.EX\n");
    }

    fn list_start(&mut self, id: NodeId) {
        let style = self
            .attr(id, "enumtype")
            .unwrap_or_else(|| "bullet".to_owned());
        let start = match self.node(id).and_then(|n| n.attr("start")) {
            Some(AttrValue::Int(n)) => Some(*n),
            _ => None,
        };
        let items = self.doc.children(id).count();
        self.list_chars.push(EnumChar::new(&style, start, items));
        // Nested lists are indented by the width of the enclosing one.
        let len = self.list_chars.len();
        let by = self
            .list_chars
            .get(len.saturating_sub(2))
            .map_or(0, |c| c.width);
        #[allow(clippy::cast_precision_loss)]
        self.indent(by as f64);
    }

    /// The macro of the option group being written.
    fn option_macro(&self) -> &str {
        let len = self.context.len();
        match len.checked_sub(3).and_then(|i| self.context.get(i)) {
            Some(Ctx::Str(m)) => m,
            _ => "",
        }
    }

    /// The number of options of the group written so far.
    fn option_count(&self) -> usize {
        match self.context.last() {
            Some(Ctx::Int(n)) => *n,
            _ => 0,
        }
    }

    /// docutils' `first_child`: whether `id` is the first child of its
    /// parent that is visible, after a label.
    fn first_child(&mut self, id: NodeId) -> bool {
        let Some(parent) = self.node(id).and_then(Node::parent) else {
            return false;
        };
        // Looked up once per parent: many paragraphs after many comments
        // would take quadratic time.
        if let Some(&first) = self.first_visible.get(&parent) {
            return first == Some(id);
        }
        let first = self.first_visible_child(parent);
        self.first_visible.insert(parent, first);
        first == Some(id)
    }

    /// The first child of `parent` that is visible, after a label.
    fn first_visible_child(&self, parent: NodeId) -> Option<NodeId> {
        let mut children = self.doc.children(parent).peekable();
        if children
            .peek()
            .is_some_and(|&c| self.kind(Some(c)) == Some(NodeKind::Label))
        {
            children.next();
        }
        children.find(|&child| {
            !matches!(
                self.kind(Some(child)),
                Some(
                    NodeKind::Comment
                        | NodeKind::SubstitutionDefinition
                        | NodeKind::Target
                        | NodeKind::Pending
                )
            )
        })
    }

    fn depart_term(&mut self, id: NodeId) {
        let next = self.node(id).and_then(Node::next_sibling);
        match self.kind(next) {
            // Classifiers are written in the term.
            Some(NodeKind::Classifier) => self.push(" "),
            // A further tag.
            Some(NodeKind::Term) => self.push("\n.TQ"),
            _ => self.push("\n"),
        }
    }

    fn visit_reference_with_macro(&mut self, id: NodeId) -> Flow {
        let Some(refuri) = self.attr(id, "refuri") else {
            self.context.push(Ctx::Str(String::new()));
            return Flow::Continue;
        };
        // `\c` keeps a space out of the line before the macro.
        self.ensure_c_eol();
        let uri = if let Some(address) = refuri.strip_prefix("mailto:") {
            self.push(".MT ");
            self.context.push(Ctx::Str(".ME\n".to_owned()));
            address.to_owned()
        } else {
            self.push(".UR ");
            self.context.push(Ctx::Str(".UE\n".to_owned()));
            refuri.clone()
        };
        self.push(format!("\\%{}\n", insert_uri_breakpoints(&uri)));
        let text = self.astext(id);
        if refuri == text || refuri == format!("mailto:{text}") {
            if let Some(Ctx::Str(end)) = self.context.pop() {
                self.push(end);
            }
            return Flow::SkipNode;
        }
        Flow::Continue
    }

    fn depart_document(&mut self) {
        if !self.authors.is_empty() {
            let authors = self.authors.join(", ");
            self.push(format!(".SH Author\n{authors}\n"));
        }
        let skip = [
            "author",
            "copyright",
            "date",
            "manual_group",
            "manual_section",
            "subtitle",
            "title",
            "version",
        ];
        for name in self.docinfo_keys.clone() {
            let value = self.docinfo_value(&name).to_owned();
            if name == "address" {
                let label = self.label(&name);
                self.push(format!(
                    "\n{label}:\n.INDENT 0.0\n.INDENT 3.5\n.nf\n{value}\n.fi\n.UNINDENT\n.UNINDENT\n"
                ));
            } else if !skip.contains(&name.as_str()) {
                // A field's name from the document starts the line.
                let label = match self.docinfo_names.get(&name) {
                    Some(label) => roff_text(label),
                    None => self.label(&name),
                };
                self.push(format!("\n{label}: {value}\n"));
            }
        }
        let copyright = self.docinfo_value("copyright").to_owned();
        if !copyright.is_empty() {
            self.push(format!(".SH Copyright\n{copyright}\n"));
        }
        self.push(comment_begin("End of generated man page."));
    }
}

/// The lines of `text` as roff comments.
fn comment_begin(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for line in text.split('\n') {
        out.push_str(".\\\" ");
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The lines of `text` as roff comments, and an empty request.
fn comment(text: &str) -> String {
    comment_begin(text) + ".\n"
}

/// The text of a text node as docutils' writer escapes it: backslashes,
/// then its `encode_special_chars`, then `deunicode`, in one pass (no
/// replacement holds a character a later one replaces).
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut start = 0;
    for (i, &byte) in text.as_bytes().iter().enumerate() {
        // The first bytes of the characters replaced (´ and the no-break
        // space start with 0xC2, † with 0xE2).
        if !matches!(byte, b'\\' | b'-' | b'\'' | b'`' | b'"' | 0xC2 | 0xE2) {
            continue;
        }
        let Some(c) = text.get(i..).and_then(|t| t.chars().next()) else {
            continue;
        };
        let replacement = match c {
            '\\' => "\\e",
            '-' => "\\-",
            '\'' => "\\(aq",
            '\u{b4}' => "\\'",
            '`' => "\\(ga",
            '"' => "\\(dq",
            '\u{a0}' => "\\ ",
            '\u{2020}' => "\\(dg",
            _ => continue,
        };
        out.push_str(text.get(start..i).unwrap_or_default());
        out.push_str(replacement);
        start = i + c.len_utf8();
    }
    out.push_str(text.get(start..).unwrap_or_default());
    out
}

/// Text that docutils writes as it is (titles, bibliographic fields) with
/// what roff would read as markup escaped: backslashes, which start
/// escapes (`\\V[NAME]` writes an environment variable), and dots and
/// apostrophes at the start of a line, which start requests (`.so FILE`
/// reads a file). docutils' writer leaves them, so that a document can make
/// roff read files into the page.
fn roff_text(text: &str) -> String {
    let text = text.replace('\\', "\\e");
    let mut out = String::with_capacity(text.len() + 4);
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if line.starts_with(['.', '\'']) {
            out.push_str("\\&");
        }
        out.push_str(line);
    }
    out
}

/// `text` on one line, as the argument of a request.
fn one_line(text: &str) -> String {
    text.replace('\n', " ")
}

/// docutils' `deunicode`: characters with roff escapes.
fn deunicode(text: &str) -> String {
    text.replace('\u{a0}', "\\ ").replace('\u{2020}', "\\(dg")
}

/// docutils' `insert_URI_breakpoints`: non-printing break points (`\:`)
/// after runs of `/@?&#` and before runs of dots, where at least three
/// characters follow.
fn insert_uri_breakpoints(s: &str) -> String {
    const BREAK: &str = "\\:";
    let chars: Vec<char> = s.chars().collect();
    // Whether three characters other than a newline start at `i`
    // (`(?=.{3,})`).
    let three = |chars: &[char], i: usize| {
        chars
            .get(i..i + 3)
            .is_some_and(|c| c.iter().all(|&c| c != '\n'))
    };
    // `([/@?&#]+)(?=.{3,})`: the longest run before which the lookahead
    // holds, tried from each start.
    let special = |c: char| matches!(c, '/' | '@' | '?' | '&' | '#');
    let mut first = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let run = chars
            .get(i..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&c| special(c))
            .count();
        if let Some(len) = (1..=run).rev().find(|&len| three(&chars, i + len)) {
            first.extend(chars.get(i..i + len).unwrap_or_default());
            first.extend(BREAK.chars());
            i += len;
        } else {
            first.extend(chars.get(i).copied());
            i += 1;
        }
    }
    // `([^\.]+)(?=\.+)(?=.{3,})`: a run of other characters followed by a
    // dot, with three characters from the dot on.
    let mut out = String::with_capacity(first.len() + 8);
    let mut i = 0;
    while i < first.len() {
        let run = first
            .get(i..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&c| c != '.')
            .count();
        out.extend(first.get(i..i + run).unwrap_or_default());
        let end = i + run;
        if run > 0 && first.get(end) == Some(&'.') && three(&first, end) {
            out.push_str(BREAK);
        }
        if let Some(&c) = first.get(end) {
            out.push(c);
        }
        i = end + 1;
    }
    out
}

/// docutils' filter of the body in `astext`: `.sp` is left out after
/// macros that already make space, and references written with macros
/// end their line.
fn filter_body(body: &mut [String]) {
    let n = body.len();
    // Python's index `i` (negative ones count from the end).
    let at = |i: isize| -> Option<usize> {
        let i = if i < 0 { i + n.cast_signed() } else { i };
        usize::try_from(i).ok().filter(|&i| i < n)
    };
    let get = |body: &[String], i: isize| -> String {
        at(i).and_then(|i| body.get(i)).cloned().unwrap_or_default()
    };
    // `\.\w` at the start.
    let roff_command = |s: &str| {
        let mut chars = s.chars();
        chars.next() == Some('.') && chars.next().is_some_and(is_py_word)
    };
    for i in (1..n.cast_signed()).rev() {
        let current = get(body, i);
        if current == ".sp\n" {
            let previous = get(body, i - 1);
            let blank = previous.starts_with(".BI ")
                || previous.starts_with(".IP ")
                || (previous.starts_with(".B ") && get(body, i - 2).starts_with(".TP\n"))
                || (previous == "\n"
                    && !roff_command(&get(body, i - 2))
                    && (get(body, i - 3).starts_with(".TP\n.B ")
                        || get(body, i - 3).starts_with("\n.B ")));
            if blank && let Some(piece) = at(i).and_then(|i| body.get_mut(i)) {
                ".\n".clone_into(piece);
            }
        } else if current.starts_with(".UE\n") || current.starts_with(".ME\n") {
            let Some(next) = at(i + 1).and_then(|j| body.get(j)).cloned() else {
                continue;
            };
            if next.starts_with(['\n', '\r']) {
                // A line end after the macro is disabled.
                if let Some(piece) = at(i + 1).and_then(|j| body.get_mut(j)) {
                    *piece = format!(".{next}");
                }
            } else if let Some(piece) = at(i).and_then(|j| body.get_mut(j)) {
                // The text goes on without a space.
                *piece = format!("{} \\c\n", current.get(..3).unwrap_or_default());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_breakpoints() {
        // docutils' `URI_tests`.
        let cases = [
            ("///abc.de", r"///\:abc\:.de"),
            ("/abc.de/", r"/\:abc\:.de/"),
            ("http://abc.de", r"http://\:abc\:.de"),
            ("http://abc.de/fg", r"http://\:abc\:.de/fg"),
            ("http://abc.de/fg?q=abc", r"http://\:abc\:.de/\:fg?\:q=abc"),
            (
                "http://abc.de/fg/?q=abc",
                r"http://\:abc\:.de/\:fg/?\:q=abc",
            ),
            (
                "http://abc.de/fg/?q=abc&me#",
                r"http://\:abc\:.de/\:fg/?\:q=abc&\:me#",
            ),
            ("me@home.here", r"me@\:home\:.here"),
            ("me..dot@home.here..", r"me\:..dot@\:home\:.here.."),
            // The longest run of `/@?&#` before which three characters
            // follow.
            ("x//ab", r"x/\:/ab"),
        ];
        for (uri, expected) in cases {
            assert_eq!(insert_uri_breakpoints(uri), expected, "{uri}");
        }
    }
}
