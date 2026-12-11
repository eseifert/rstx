// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The document as Markdown: GitHub Flavored Markdown (the default), plain
//! `CommonMark`, or `MyST` for Sphinx.
//!
//! Markdown cannot express everything reStructuredText can. What has no
//! Markdown syntax becomes HTML, which Markdown allows (complex tables, for
//! example), or the closest Markdown, and each such loss is reported. The
//! mapping is described in `docs/markdown.md` in rstx's repository.
//!
//! ```
//! use rstx_render::markdown::{MarkdownOptions, to_string};
//!
//! let doc = rstx_core::parse("Title\n=====\n\nSome *text*.\n", &Default::default()).unwrap();
//! assert_eq!(to_string(&doc, &MarkdownOptions::default()), "# Title\n\nSome *text*.\n");
//! ```

use rstx_core::hash::HashSet;
use std::fmt::Write as _;

use rstx_core::{AttrValue, Document, Node, NodeId, NodeKind, Span};

use crate::html;

/// The Markdown dialect to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Flavor {
    /// `CommonMark`, with HTML for tables, footnotes and math.
    CommonMark,
    /// GitHub Flavored Markdown: `CommonMark` with pipe tables, footnotes,
    /// alerts for admonitions and `$` math.
    #[default]
    Gfm,
    /// `MyST` Markdown, as Sphinx reads it with `myst-parser`: GFM tables
    /// and footnotes, directives and roles for what Markdown lacks, and
    /// the `deflist` and `fieldlist` extensions for definition and field
    /// lists.
    Myst,
}

/// Options of the Markdown writer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct MarkdownOptions {
    /// The dialect.
    pub flavor: Flavor,
}

/// Something of the document that Markdown cannot express, and how the
/// writer wrote it instead.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Loss {
    /// The source of the element.
    pub span: Span,
    /// What was lost.
    pub message: String,
}

/// The Markdown of a document and what got lost in the conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Markdown {
    /// The Markdown text.
    pub text: String,
    /// What Markdown could not express.
    pub losses: Vec<Loss>,
}

/// Converts `doc` to Markdown and reports what got lost.
pub fn convert(doc: &Document, opts: &MarkdownOptions) -> Markdown {
    Writer::new(doc, opts).run()
}

/// Converts `doc` to Markdown.
pub fn to_string(doc: &Document, opts: &MarkdownOptions) -> String {
    convert(doc, opts).text
}

/// What a block is, for joining blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Paragraph,
    /// A list: ordered or not.
    List(bool),
    Other,
}

/// A block of Markdown: its lines, without line ends.
#[derive(Debug, Clone)]
struct Block {
    lines: Vec<String>,
    kind: Kind,
}

impl Block {
    fn new(kind: Kind, lines: Vec<String>) -> Self {
        Block { lines, kind }
    }
}

/// The Markdown of a node: inline text, or blocks.
enum Out {
    Inline(String),
    Blocks(Vec<Block>),
}

/// A node being written: its children and the output of those done.
struct Frame {
    id: NodeId,
    children: Vec<NodeId>,
    next: usize,
    outs: Vec<(NodeId, Out)>,
}

/// docutils' `TextElement` classes: elements whose content is inline.
fn is_text_element(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Abbreviation
            | K::Acronym
            | K::Address
            | K::Attribution
            | K::Author
            | K::Caption
            | K::CitationReference
            | K::Classifier
            | K::Comment
            | K::Contact
            | K::Copyright
            | K::Date
            | K::DoctestBlock
            | K::Production
            | K::DescSignature
            | K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescInline
            | K::Emphasis
            | K::LiteralEmphasis
            | K::LiteralStrong
            | K::Manpage
            | K::PendingXref
            | K::DownloadReference
            | K::FieldName
            | K::FootnoteReference
            | K::Generated
            | K::Inline
            | K::Label
            | K::Line
            | K::Literal
            | K::LiteralBlock
            | K::Math
            | K::MathBlock
            | K::OptionArgument
            | K::OptionString
            | K::Organization
            | K::Paragraph
            | K::Problematic
            | K::Raw
            | K::Reference
            | K::Revision
            | K::Rubric
            | K::Status
            | K::Strong
            | K::Subscript
            | K::SubstitutionDefinition
            | K::SubstitutionReference
            | K::Subtitle
            | K::Superscript
            | K::Target
            | K::Term
            | K::Title
            | K::TitleReference
            | K::Version
    )
}

/// The GitHub alert of an admonition, and its label.
fn alert(kind: NodeKind) -> Option<(&'static str, &'static str)> {
    use NodeKind as K;
    Some(match kind {
        K::Note => ("NOTE", "note"),
        K::Tip => ("TIP", "tip"),
        K::Hint => ("TIP", "hint"),
        K::Important => ("IMPORTANT", "important"),
        K::Attention => ("IMPORTANT", "attention"),
        K::Warning => ("WARNING", "warning"),
        K::Caution => ("CAUTION", "caution"),
        K::Danger => ("CAUTION", "danger"),
        K::Error => ("CAUTION", "error"),
        _ => return None,
    })
}

/// Escapes text for inline Markdown: ASCII punctuation that could start
/// markup gets a backslash. In table cells, `|` too.
fn escape(text: &str, flavor: Flavor, table: bool) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut start = 0;
    // Everything escaped is ASCII, so the bytes of other characters are
    // copied in runs.
    for (i, &b) in text.as_bytes().iter().enumerate() {
        let special = match b {
            b'\\' | b'`' | b'*' | b'_' | b'[' | b']' | b'<' | b'>' | b'&' | b'#' => true,
            b'~' | b'$' => flavor != Flavor::CommonMark,
            b'{' | b'%' => flavor == Flavor::Myst,
            b'|' => table,
            _ => false,
        };
        if special {
            out.push_str(text.get(start..i).unwrap_or_default());
            out.push('\\');
            start = i;
        }
    }
    out.push_str(text.get(start..).unwrap_or_default());
    out
}

/// Escapes what would start a block at the beginning of a line of a
/// paragraph: `+`, `-`, `=` and an ordered list marker (`1.` or `1)`).
fn escape_line_start(line: &str) -> String {
    if line.starts_with(['+', '-', '=']) {
        return format!("\\{line}");
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && let Some(punct @ ('.' | ')')) = line.get(digits..).and_then(|r| r.chars().next())
    {
        let (number, rest) = line.split_at(digits);
        let rest = rest.get(1..).unwrap_or_default();
        return format!("{number}\\{punct}{rest}");
    }
    line.to_owned()
}

/// A code span of `text`.
fn code_span(text: &str) -> String {
    let text = text.replace('\n', " ");
    let longest = longest_run(&text, '`');
    let fence = "`".repeat(longest + 1);
    let pad = text.starts_with('`')
        || text.ends_with('`')
        || (text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty());
    if pad {
        format!("{fence} {text} {fence}")
    } else {
        format!("{fence}{text}{fence}")
    }
}

/// The length of the longest run of `c` in `text`.
fn longest_run(text: &str, c: char) -> usize {
    let (mut longest, mut run) = (0, 0);
    for ch in text.chars() {
        run = if ch == c { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// A fenced code block.
fn code_block(text: &str, info: &str) -> Block {
    let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
    let mut lines = vec![format!("{fence}{info}")];
    lines.extend(text.split('\n').map(str::to_owned));
    lines.push(fence);
    Block::new(Kind::Other, lines)
}

/// A `MyST` directive: a code fence with the directive's name in braces,
/// its argument, its options and its content, longer than any backtick
/// fence in the content.
fn directive(
    name: &str,
    argument: &str,
    options: &[(String, String)],
    content: &[String],
) -> Block {
    let longest = content
        .iter()
        .map(|l| longest_run(l, '`'))
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    let head = format!("{fence}{{{name}}} {argument}")
        .trim_end()
        .to_owned();
    let mut lines = vec![head];
    for (option, value) in options {
        lines.push(format!(":{option}: {value}").trim_end().to_owned());
    }
    if !options.is_empty() && !content.is_empty() {
        lines.push(String::new());
    }
    lines.extend(content.iter().cloned());
    lines.push(fence);
    Block::new(Kind::Other, lines)
}

/// A copy of an output.
fn clone_out(out: &Out) -> Out {
    match out {
        Out::Inline(text) => Out::Inline(text.clone()),
        Out::Blocks(blocks) => Out::Blocks(blocks.clone()),
    }
}

/// A link destination: as it is, or in angle brackets if it has spaces or
/// characters that would end it.
fn destination(url: &str) -> String {
    let parens =
        url.chars().filter(|&c| c == '(').count() == url.chars().filter(|&c| c == ')').count();
    if !url.is_empty() && parens && !url.contains([' ', '<', '>', '\n', '\\']) {
        url.to_owned()
    } else {
        let escaped = url
            .replace('\\', "\\\\")
            .replace('<', "\\<")
            .replace('>', "\\>");
        format!("<{}>", escaped.replace('\n', " "))
    }
}

/// Prefixes the lines of `blocks`, joined with blank lines (or not, if
/// `tight`): `first` for the first line, `rest` for the others.
fn prefix(blocks: &[Block], first: &str, rest: &str, tight: bool) -> Vec<String> {
    let mut out = Vec::new();
    joined_lines(blocks, tight, |line| {
        let p = if out.is_empty() { first } else { rest };
        if line.is_empty() {
            out.push(p.trim_end().to_owned());
        } else {
            let mut prefixed = String::with_capacity(p.len() + line.len());
            prefixed.push_str(p);
            prefixed.push_str(line);
            out.push(prefixed);
        }
    });
    if out.is_empty() {
        out.push(first.trim_end().to_owned());
    }
    out
}

/// The lines of `blocks`, separated by blank lines unless `tight`. Two
/// lists of the same type in a row get an HTML comment between them, as
/// Markdown would otherwise join them.
fn join(blocks: &[Block], tight: bool) -> Vec<String> {
    let mut lines = Vec::new();
    joined_lines(blocks, tight, |line| lines.push(line.to_owned()));
    lines
}

/// Calls `f` with each line of `blocks` as [`join`] joins them.
fn joined_lines(blocks: &[Block], tight: bool, mut f: impl FnMut(&str)) {
    let mut previous: Option<Kind> = None;
    for block in blocks {
        if let Some(prev) = previous {
            if matches!(prev, Kind::List(_)) && prev == block.kind {
                f("");
                f("<!-- -->");
                f("");
            } else if !tight {
                f("");
            }
        }
        for line in &block.lines {
            f(line);
        }
        previous = Some(block.kind);
    }
}

/// A paragraph of inline Markdown.
fn paragraph(text: &str) -> Block {
    let lines = text.split('\n').map(escape_line_start).collect();
    Block::new(Kind::Paragraph, lines)
}

/// Whether `inner` can be wrapped in emphasis delimiters: it must not
/// start or end with whitespace.
fn delimitable(inner: &str) -> bool {
    !inner.is_empty()
        && !inner.starts_with(char::is_whitespace)
        && !inner.ends_with(char::is_whitespace)
}

struct Writer<'a> {
    doc: &'a Document,
    opts: &'a MarkdownOptions,
    losses: Vec<Loss>,
    /// Whether the document has a title (sections then start at level 2).
    titled: bool,
    /// The footer, written at the end.
    footer: Vec<Block>,
    /// The ids that references point to (`MyST` labels them).
    referenced: HashSet<String>,
}

impl<'a> Writer<'a> {
    fn new(doc: &'a Document, opts: &'a MarkdownOptions) -> Self {
        let root = doc.root();
        let titled = doc
            .children(root)
            .any(|c| doc.get(c).is_some_and(|n| n.kind() == NodeKind::Title));
        let mut referenced = HashSet::default();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if let Some(AttrValue::Str(refid)) = doc.get(id).and_then(|n| n.attr("refid")) {
                referenced.insert(refid.clone());
            }
            stack.extend(doc.children(id));
        }
        Writer {
            doc,
            opts,
            losses: Vec::new(),
            titled,
            footer: Vec::new(),
            referenced,
        }
    }

    fn run(mut self) -> Markdown {
        let root = self.doc.root();
        let out = self.render(root);
        let mut blocks = Self::blocks(vec![(root, out)]);
        blocks.append(&mut self.footer);
        let mut text = join(&blocks, false).join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        Markdown {
            text,
            losses: self.losses,
        }
    }

    /// Renders `start` and its descendants: a post-order walk with an
    /// explicit stack.
    fn render(&mut self, start: NodeId) -> Out {
        let mut stack: Vec<Frame> = Vec::new();
        let mut result = None;
        if let Some(out) = self.leaf_labelled(start) {
            return out;
        }
        stack.push(self.frame(start));
        while let Some(frame) = stack.last_mut() {
            if let Some(&child) = frame.children.get(frame.next) {
                frame.next += 1;
                if let Some(out) = self.leaf_labelled(child) {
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
                None => result = Some(out),
            }
        }
        result.unwrap_or(Out::Blocks(Vec::new()))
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

    fn kind(&self, id: Option<NodeId>) -> Option<NodeKind> {
        id.and_then(|id| self.doc.get(id)).map(Node::kind)
    }

    fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::parent)
    }

    fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        match self.node(id)?.attr(name)? {
            AttrValue::Str(s) => Some(s.clone()),
            AttrValue::Int(n) => Some(n.to_string()),
            _ => None,
        }
    }

    fn list(&self, id: NodeId, name: &str) -> &'a [String] {
        match self.node(id).and_then(|n| n.attr(name)) {
            Some(AttrValue::List(items)) => items,
            _ => &[],
        }
    }

    fn astext(&self, id: NodeId) -> String {
        let Some(node) = self.node(id) else {
            return String::new();
        };
        if node.kind() == NodeKind::Text {
            return node.text().unwrap_or_default().to_owned();
        }
        let sep = if is_text_element(node.kind()) {
            ""
        } else {
            "\n\n"
        };
        let texts: Vec<String> = self.doc.children(id).map(|c| self.astext(c)).collect();
        texts.join(sep)
    }

    fn gfm(&self) -> bool {
        self.opts.flavor == Flavor::Gfm
    }

    fn myst(&self) -> bool {
        self.opts.flavor == Flavor::Myst
    }

    /// Whether the flavor has pipe tables and footnotes.
    fn extended(&self) -> bool {
        self.opts.flavor != Flavor::CommonMark
    }

    /// The `:class:` and `:name:` options of a `MyST` directive for `id`.
    fn common_options(&self, id: NodeId) -> Vec<(String, String)> {
        let mut options = Vec::new();
        let classes: Vec<&String> = self
            .list(id, "classes")
            .iter()
            .filter(|c| !c.starts_with("admonition-"))
            .collect();
        if !classes.is_empty() {
            let classes: Vec<&str> = classes.iter().map(|c| c.as_str()).collect();
            options.push(("class".to_owned(), classes.join(" ")));
        }
        options
    }

    fn lose(&mut self, id: NodeId, message: impl Into<String>) {
        let span = self.node(id).map(Node::span).unwrap_or_default();
        self.losses.push(Loss {
            span,
            message: message.into(),
        });
    }

    /// The HTML of node `id`, for what Markdown cannot express.
    fn html(&self, id: NodeId) -> String {
        html::node_to_string(self.doc, id, &html::HtmlOptions::default())
    }

    fn html_block(&self, id: NodeId) -> Block {
        let html = self.html(id);
        Block::new(
            Kind::Other,
            html.trim_end().lines().map(str::to_owned).collect(),
        )
    }

    // ---- combining children ----

    /// The inline Markdown of the children.
    fn inline(outs: Vec<(NodeId, Out)>) -> String {
        let mut s = String::new();
        for (_, out) in outs {
            match out {
                Out::Inline(text) => s.push_str(&text),
                Out::Blocks(blocks) => s.push_str(&join(&blocks, false).join("\n")),
            }
        }
        s
    }

    /// The blocks of the children; inline output becomes paragraphs.
    fn blocks(outs: Vec<(NodeId, Out)>) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut pending = String::new();
        for (_, out) in outs {
            match out {
                Out::Inline(text) => pending.push_str(&text),
                Out::Blocks(mut more) => {
                    if !pending.trim().is_empty() {
                        blocks.push(paragraph(pending.trim()));
                    }
                    pending.clear();
                    blocks.append(&mut more);
                }
            }
        }
        if !pending.trim().is_empty() {
            blocks.push(paragraph(pending.trim()));
        }
        blocks
    }

    /// The heading level of a section title.
    fn section_level(&self, title: NodeId) -> usize {
        let mut level = usize::from(self.titled);
        let mut cur = self.parent(title);
        while let Some(id) = cur {
            if self.kind(Some(id)) == Some(NodeKind::Section) {
                level += 1;
            }
            cur = self.parent(id);
        }
        level
    }

    // ---- nodes rendered without their children ----

    /// [`Self::leaf`], with `MyST` labels.
    fn leaf_labelled(&mut self, id: NodeId) -> Option<Out> {
        let out = self.leaf(id)?;
        Some(if self.myst() {
            self.labelled_blocks(id, out)
        } else {
            out
        })
    }

    /// The output of nodes that are written as a whole.
    #[allow(clippy::too_many_lines)]
    fn leaf(&mut self, id: NodeId) -> Option<Out> {
        use NodeKind as K;
        let kind = self.kind(Some(id))?;
        let parent_kind = self.kind(self.parent(id));
        let in_table = self.in_table(id);
        Some(match kind {
            K::Text => {
                let text = self.node(id).and_then(Node::text).unwrap_or_default();
                Out::Inline(escape(text, self.opts.flavor, in_table))
            }
            // Sphinx shows C and C++ expressions as code.
            K::Literal | K::DescInline => Out::Inline(code_span(&self.astext(id))),
            // A role the Sphinx subset does not know, as it was.
            K::Inline if self.myst() && self.attr(id, "role").is_some() => {
                let role = self.attr(id, "role").unwrap_or_default();
                Out::Inline(format!("{{{role}}}{}", code_span(&self.astext(id))))
            }
            // The label of a version directive, which `MyST` writes as the
            // directive.
            K::Inline
                if self.myst()
                    && self
                        .list(id, "classes")
                        .iter()
                        .any(|c| c == "versionmodified")
                    && self.kind(self.parent(id).and_then(|p| self.parent(p)))
                        == Some(K::VersionModified) =>
            {
                Out::Inline(String::new())
            }
            K::LiteralBlock => {
                let has_markup = self
                    .doc
                    .children(id)
                    .any(|c| self.kind(Some(c)) != Some(K::Text));
                if has_markup {
                    self.lose(id, "inline markup in a literal block");
                }
                let classes = self.list(id, "classes");
                // Sphinx's code blocks have a language; `default` is
                // Sphinx's own default, which no Markdown renderer knows.
                let language = self.attr(id, "language").filter(|l| l != "default");
                let info = if let Some(language) = language {
                    language
                } else if classes.iter().any(|c| c == "code") {
                    classes
                        .iter()
                        .find(|c| *c != "code")
                        .cloned()
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                Out::Blocks(vec![code_block(&self.astext(id), &info)])
            }
            K::DoctestBlock => Out::Blocks(vec![code_block(&self.astext(id), "pycon")]),
            K::Productionlist => {
                let mut text = String::new();
                let mut links = false;
                for production in self.doc.children(id) {
                    text.push_str(&self.astext(production));
                    links |= self
                        .doc
                        .children(production)
                        .any(|c| self.kind(Some(c)) == Some(K::Reference));
                }
                if links {
                    self.lose(id, "links in a production list");
                }
                Out::Blocks(vec![code_block(text.trim_end_matches('\n'), "")])
            }
            K::MathBlock if self.myst() => {
                let mut options = self.common_options(id);
                if let Some(name) = self.list(id, "names").first() {
                    options.push(("label".to_owned(), name.clone()));
                }
                Out::Blocks(vec![directive(
                    "math",
                    "",
                    &options,
                    &self
                        .astext(id)
                        .split('\n')
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                )])
            }
            K::Math if self.myst() => {
                Out::Inline(format!("{{math}}{}", code_span(&self.astext(id))))
            }
            K::MathBlock => {
                let code = self.astext(id);
                if self.gfm() {
                    Out::Blocks(vec![code_block(&code, "math")])
                } else {
                    self.lose(id, "math has no CommonMark syntax");
                    Out::Blocks(vec![code_block(&code, "latex")])
                }
            }
            K::Math => {
                let code = self.astext(id);
                if self.gfm() && !code.contains('`') {
                    Out::Inline(format!("$`{}`$", code.replace('\n', " ")))
                } else {
                    self.lose(id, "inline math has no CommonMark syntax");
                    Out::Inline(code_span(&code))
                }
            }
            K::Comment if self.myst() => {
                let lines = self
                    .astext(id)
                    .split('\n')
                    .map(|l| format!("% {l}").trim_end().to_owned())
                    .collect();
                Out::Blocks(vec![Block::new(Kind::Other, lines)])
            }
            K::Comment => {
                let text = self.astext(id);
                let mut escaped = String::new();
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    escaped.push(c);
                    if c == '-' && matches!(chars.peek(), Some('-' | '>')) {
                        escaped.push(' ');
                    }
                }
                let lines = format!("<!-- {escaped} -->")
                    .lines()
                    .map(str::to_owned)
                    .collect();
                Out::Blocks(vec![Block::new(Kind::Other, lines)])
            }
            K::Raw => {
                let format = self.attr(id, "format").unwrap_or_default();
                if !format.split_whitespace().any(|f| f == "html") {
                    self.lose(id, format!("raw {format} content"));
                    return Some(Out::Inline(String::new()));
                }
                let text = self.astext(id);
                if parent_kind.is_some_and(is_text_element) {
                    Out::Inline(text)
                } else {
                    Out::Blocks(vec![Block::new(
                        Kind::Other,
                        text.lines().map(str::to_owned).collect(),
                    )])
                }
            }
            K::Image if self.myst() && !parent_kind.is_some_and(is_text_element) => {
                Out::Blocks(vec![self.image_directive("image", id, &[])])
            }
            K::Image => {
                let uri = self.attr(id, "uri").unwrap_or_default();
                let alt = self.attr(id, "alt").unwrap_or_default();
                if ["width", "height", "scale", "align"]
                    .iter()
                    .any(|a| self.attr(id, a).is_some())
                {
                    self.lose(id, "image size and alignment");
                }
                let image = format!(
                    "![{}]({})",
                    escape(&alt, self.opts.flavor, in_table),
                    destination(&uri)
                );
                if parent_kind.is_some_and(is_text_element) {
                    Out::Inline(image)
                } else {
                    Out::Blocks(vec![Block::new(Kind::Paragraph, vec![image])])
                }
            }
            K::Table => Out::Blocks(vec![self.table(id)]),
            K::SubstitutionDefinition
            | K::Pending
            | K::Meta
            | K::Index
            | K::TabularColSpec
            | K::Toctree => Out::Inline(String::new()),
            K::Target => {
                // Targets are anchors; an inline one shows its text.
                if parent_kind.is_some_and(is_text_element)
                    && self.doc.children(id).next().is_some()
                {
                    return None;
                }
                Out::Inline(String::new())
            }
            K::Generated => Out::Inline(escape(
                self.astext(id).trim_end_matches('\u{a0}'),
                self.opts.flavor,
                in_table,
            )),
            _ => return None,
        })
    }

    fn in_table(&self, id: NodeId) -> bool {
        let mut cur = self.parent(id);
        while let Some(p) = cur {
            if self.kind(Some(p)) == Some(NodeKind::Entry) {
                return true;
            }
            cur = self.parent(p);
        }
        false
    }

    /// A table: a GFM pipe table if it is simple enough, else HTML (in
    /// `MyST`, a `list-table` directive or the reStructuredText source).
    fn table(&mut self, id: NodeId) -> Block {
        if self.extended()
            && let Some(block) = self.pipe_table(id)
        {
            return block;
        }
        if self.myst() {
            if let Some(block) = self.list_table(id) {
                return block;
            }
            if let Some(source) = self.source_text(id) {
                return directive("eval-rst", "", &[], &source);
            }
        }
        self.lose(id, "table written as HTML");
        self.html_block(id)
    }

    /// A pipe table: one table group, at most one header row, no spans,
    /// and at most one paragraph in each cell.
    fn pipe_table(&mut self, table: NodeId) -> Option<Block> {
        use NodeKind as K;
        let mut lines = Vec::new();
        let mut title = None;
        let mut tgroups = Vec::new();
        for child in self.doc.children(table) {
            match self.kind(Some(child)) {
                Some(K::Title) => title = Some(child),
                Some(K::Tgroup) => tgroups.push(child),
                _ => return None,
            }
        }
        let [tgroup] = tgroups.as_slice() else {
            return None;
        };
        let columns = self
            .doc
            .children(*tgroup)
            .filter(|&c| self.kind(Some(c)) == Some(K::Colspec))
            .count();
        let mut head_rows = Vec::new();
        let mut body_rows = Vec::new();
        for part in self.doc.children(*tgroup) {
            match self.kind(Some(part)) {
                Some(K::Thead) => head_rows.extend(self.doc.children(part)),
                Some(K::Tbody) => body_rows.extend(self.doc.children(part)),
                _ => {}
            }
        }
        if head_rows.len() > 1 || columns == 0 {
            return None;
        }
        let mut rows = Vec::new();
        for &row in head_rows.iter().chain(&body_rows) {
            let mut cells = Vec::new();
            for entry in self.doc.children(row) {
                if self.attr(entry, "morerows").is_some() || self.attr(entry, "morecols").is_some()
                {
                    return None;
                }
                let content: Vec<NodeId> = self.doc.children(entry).collect();
                let cell = match content.as_slice() {
                    [] => String::new(),
                    [p] if self.kind(Some(*p)) == Some(K::Paragraph) => {
                        let out = self.render(*p);
                        Self::inline(vec![(*p, out)]).replace('\n', " ")
                    }
                    _ => return None,
                };
                cells.push(cell);
            }
            if cells.len() != columns {
                return None;
            }
            rows.push(cells);
        }
        let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
        if let Some(title) = title {
            let out = self.render(title);
            lines.push(format!("**{}**", Self::inline(vec![(title, out)])));
            lines.push(String::new());
        }
        let header = if head_rows.is_empty() {
            vec![String::new(); columns]
        } else {
            rows.remove(0)
        };
        lines.push(line(&header));
        lines.push(line(&vec!["---".to_owned(); columns]));
        for row in &rows {
            lines.push(line(row));
        }
        Some(Block::new(Kind::Other, lines))
    }

    // ---- nodes rendered from their children ----

    #[allow(clippy::too_many_lines)]
    fn finish(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        use NodeKind as K;
        let Some(kind) = self.kind(Some(id)) else {
            return Out::Inline(String::new());
        };
        let parent = self.parent(id);
        let parent_kind = self.kind(parent);
        if self.myst()
            && let Some(out) = self.myst_directive(id, kind, &outs)
        {
            return self.labelled_blocks(id, out);
        }
        if let Some((alert, label)) = alert(kind) {
            let blocks = Self::blocks(outs);
            if self.gfm() {
                return Out::Blocks(vec![Block::new(
                    Kind::Other,
                    prefix(
                        &[Block::new(Kind::Other, vec![format!("[!{alert}]")])],
                        "> ",
                        "> ",
                        false,
                    )
                    .into_iter()
                    .chain(prefix(&blocks, "> ", "> ", false))
                    .collect(),
                )]);
            }
            let title = self.doc.label(label).unwrap_or(label).to_owned();
            return Out::Blocks(vec![Self::quote(Some(format!("**{title}**")), &blocks)]);
        }
        let out = match kind {
            K::Emphasis | K::TitleReference | K::LiteralEmphasis | K::Manpage => {
                let inner = Self::inline(outs);
                Out::Inline(if delimitable(&inner) {
                    format!("*{inner}*")
                } else {
                    format!("<em>{inner}</em>")
                })
            }
            K::Strong | K::LiteralStrong => {
                let inner = Self::inline(outs);
                Out::Inline(if delimitable(&inner) {
                    format!("**{inner}**")
                } else {
                    format!("<strong>{inner}</strong>")
                })
            }
            K::Subscript | K::Superscript if self.myst() => {
                let role = if kind == K::Subscript { "sub" } else { "sup" };
                Out::Inline(format!("{{{role}}}{}", code_span(&self.astext(id))))
            }
            K::Subscript => Out::Inline(format!("<sub>{}</sub>", Self::inline(outs))),
            K::Superscript => Out::Inline(format!("<sup>{}</sup>", Self::inline(outs))),
            K::Reference => self.reference(id, outs),
            K::FootnoteReference => {
                let refid = self.attr(id, "refid").unwrap_or_default();
                if self.extended() {
                    Out::Inline(format!("[^{refid}]"))
                } else {
                    Out::Inline(format!("[\\[{}\\]](#{refid})", Self::inline(outs)))
                }
            }
            K::CitationReference => {
                let refid = self.attr(id, "refid").unwrap_or_default();
                Out::Inline(format!("[\\[{}\\]](#{refid})", Self::inline(outs)))
            }
            K::Title => {
                let text = Self::inline(outs).replace('\n', " ");
                match parent_kind {
                    Some(K::Section | K::Document) => {
                        let level = if parent_kind == Some(K::Document) {
                            1
                        } else {
                            self.section_level(id)
                        };
                        if level > 6 {
                            self.lose(id, "section nested deeper than six levels");
                            return Out::Blocks(vec![paragraph(&format!("**{text}**"))]);
                        }
                        Out::Blocks(vec![Block::new(
                            Kind::Other,
                            vec![format!("{} {text}", "#".repeat(level))],
                        )])
                    }
                    Some(K::Table) => Out::Inline(text),
                    _ => Out::Blocks(vec![paragraph(&format!("**{text}**"))]),
                }
            }
            K::Seealso => Out::Blocks(vec![Self::quote(
                Some("**See also**".to_owned()),
                &Self::blocks(outs),
            )]),
            K::DescSignature => Out::Blocks(vec![paragraph(&format!(
                "**{}**",
                code_span(&crate::signature_text(self.doc, id))
            ))]),
            K::Subtitle | K::Rubric | K::Centered => Out::Blocks(vec![paragraph(&format!(
                "**{}**",
                Self::inline(outs).replace('\n', " ")
            ))]),
            K::Paragraph | K::Caption | K::Attribution => {
                let text = Self::inline(outs);
                let in_figure = parent_kind == Some(K::Figure);
                let text = if kind == K::Caption && self.myst() && in_figure {
                    text
                } else if kind == K::Caption {
                    format!("*{}*", text.trim())
                } else if kind == K::Attribution && self.myst() {
                    // reStructuredText's attribution syntax, which must not
                    // be escaped.
                    let mut block = paragraph(&text);
                    if let Some(first) = block.lines.first_mut() {
                        first.insert_str(0, "-- ");
                    }
                    return Out::Blocks(vec![block]);
                } else if kind == K::Attribution {
                    format!("\u{2014}{text}")
                } else {
                    text
                };
                Out::Blocks(vec![paragraph(&text)])
            }
            K::BulletList | K::EnumeratedList => self.list_block(id, kind, outs),
            K::ListItem => Out::Blocks(Self::blocks(outs)),
            K::BlockQuote => {
                let blocks = Self::blocks(outs);
                Out::Blocks(vec![Self::quote(None, &blocks)])
            }
            K::Admonition => {
                let mut outs = outs.into_iter();
                let title = outs
                    .next()
                    .map(|(t, out)| Self::inline(vec![(t, out)]).replace('\n', " "));
                let blocks = Self::blocks(outs.collect());
                Out::Blocks(vec![Self::quote(
                    title.map(|t| format!("**{t}**")),
                    &blocks,
                )])
            }
            K::SystemMessage => {
                let kind = self.attr(id, "type").unwrap_or_default();
                let level = self.attr(id, "level").unwrap_or_default();
                let source = escape(
                    &self.attr(id, "source").unwrap_or_default(),
                    self.opts.flavor,
                    false,
                );
                let line = self
                    .attr(id, "line")
                    .map(|l| format!(", line {l}"))
                    .unwrap_or_default();
                let blocks = Self::blocks(outs);
                let title = format!("**System Message: {kind}/{level}** ({source}{line})");
                Out::Blocks(vec![Self::quote(Some(title), &blocks)])
            }
            K::Footnote | K::Citation => self.note(id, kind, outs),
            K::Label => Out::Inline(String::new()),
            K::Transition => Out::Blocks(vec![Block::new(Kind::Other, vec!["---".to_owned()])]),
            K::LineBlock => self.line_block(id, outs),
            K::Line => Out::Inline(Self::inline(outs)),
            K::DefinitionListItem if self.myst() => self.deflist_item(outs),
            K::DefinitionListItem => self.definition_item(outs),
            K::Term | K::Classifier | K::FieldName => {
                Out::Inline(Self::inline(outs).replace('\n', " "))
            }
            K::Field if self.myst() => self.myst_field(outs),
            K::Field => self.field(outs),
            K::OptionListItem => self.option_item(outs),
            K::OptionGroup => {
                let options: Vec<String> =
                    outs.into_iter().map(|o| Self::inline(vec![o])).collect();
                Out::Inline(options.join(", "))
            }
            K::Option => {
                let text = self.astext(id);
                Out::Inline(code_span(&text))
            }
            K::OptionList => {
                let items: Vec<Block> = Self::blocks(outs);
                let lines = items.iter().flat_map(|b| b.lines.clone()).collect();
                Out::Blocks(vec![Block::new(Kind::List(false), lines)])
            }
            K::Author
            | K::Organization
            | K::Address
            | K::Contact
            | K::Version
            | K::Revision
            | K::Status
            | K::Date
            | K::Copyright => self.docinfo_item(kind, parent_kind, outs),
            K::Authors => {
                let names: Vec<String> = outs.into_iter().map(|o| Self::inline(vec![o])).collect();
                let label = self.doc.label("authors").unwrap_or("Authors");
                Out::Blocks(vec![paragraph(&format!(
                    "**{label}:** {}",
                    names.join(", ")
                ))])
            }
            K::Decoration => {
                // The header goes first, the footer last.
                let mut header = Vec::new();
                for (child, out) in outs {
                    let blocks = Self::blocks(vec![(child, out)]);
                    if self.kind(Some(child)) == Some(K::Footer) {
                        self.footer.extend(blocks);
                    } else {
                        header.extend(blocks);
                    }
                }
                Out::Blocks(header)
            }
            K::Figure => {
                if self.attr(id, "align").is_some() || self.attr(id, "width").is_some() {
                    self.lose(id, "figure size and alignment");
                }
                Out::Blocks(Self::blocks(outs))
            }
            _ if is_text_element(kind) => Out::Inline(Self::inline(outs)),
            _ => Out::Blocks(Self::blocks(outs)),
        };
        if self.myst() {
            self.labelled_blocks(id, out)
        } else {
            out
        }
    }

    /// `MyST`: `(id)=` labels before the blocks of an element whose ids
    /// references point to.
    fn labelled_blocks(&self, id: NodeId, out: Out) -> Out {
        let Out::Blocks(mut blocks) = out else {
            return out;
        };
        if matches!(
            self.kind(Some(id)),
            Some(NodeKind::Footnote | NodeKind::Citation)
        ) {
            return Out::Blocks(blocks);
        }
        let labels: Vec<String> = self
            .list(id, "ids")
            .iter()
            .filter(|i| self.referenced.contains(*i))
            .map(|i| format!("({i})="))
            .collect();
        if !labels.is_empty() && !blocks.is_empty() {
            blocks.insert(0, Block::new(Kind::Other, labels));
        }
        Out::Blocks(blocks)
    }

    /// The source of `id`, dedented, if its span has any.
    fn source_text(&self, id: NodeId) -> Option<Vec<String>> {
        let span = self.node(id)?.span();
        let text = self.doc.source().get(span.start..span.end)?;
        if text.trim().is_empty() {
            return None;
        }
        // The 0-based byte column; the indentation before it is spaces.
        let (_, column) = self.doc.line_col(span.start);
        let indent = column;
        let lines = text
            .trim_end()
            .split('\n')
            .enumerate()
            .map(|(i, line)| {
                let line = line.trim_end_matches('\r');
                if i == 0 {
                    return line.to_owned();
                }
                let strip = line.chars().take(indent).take_while(|c| *c == ' ').count();
                line.get(strip..).unwrap_or(line).to_owned()
            })
            .collect();
        Some(lines)
    }

    /// An `image` or `figure` directive for image `image`, with `content`.
    fn image_directive(&self, name: &str, image: NodeId, content: &[String]) -> Block {
        let uri = self.attr(image, "uri").unwrap_or_default();
        let mut options = Vec::new();
        for option in ["alt", "height", "width", "scale", "align", "loading"] {
            if let Some(value) = self.attr(image, option) {
                options.push((option.to_owned(), value));
            }
        }
        options.extend(self.common_options(image));
        directive(name, &uri, &options, content)
    }

    /// `MyST` directives for the elements that have one; `None` for the
    /// others.
    #[allow(clippy::too_many_lines)]
    fn myst_directive(
        &mut self,
        id: NodeId,
        kind: NodeKind,
        outs: &[(NodeId, Out)],
    ) -> Option<Out> {
        use NodeKind as K;
        let classes = self.list(id, "classes");
        let has = |c: &str| classes.iter().any(|x| x == c);
        // The title (a first child) and the content of the rest.
        let titled = |this: &Self, outs: &[(NodeId, Out)]| -> (String, Vec<String>) {
            let mut title = String::new();
            let mut rest = Vec::new();
            for (child, out) in outs {
                let blocks = match out {
                    Out::Inline(text) => vec![paragraph(text)],
                    Out::Blocks(blocks) => blocks.clone(),
                };
                if this.kind(Some(*child)) == Some(K::Title) && title.is_empty() && rest.is_empty()
                {
                    title = this.astext(*child).replace('\n', " ");
                } else {
                    rest.extend(blocks);
                }
            }
            (title, join(&rest, false))
        };
        let name = match kind {
            K::Attention
            | K::Caution
            | K::Danger
            | K::Error
            | K::Hint
            | K::Important
            | K::Note
            | K::Tip
            | K::Warning => kind.name(),
            K::Admonition => "admonition",
            K::Seealso => "seealso",
            // A directive the Sphinx subset does not know, as it was.
            K::Generic if self.attr(id, "directive").is_some() => {
                let name = self.attr(id, "directive").unwrap_or_default();
                let argument = self.attr(id, "arguments").unwrap_or_default();
                let options: Vec<(String, String)> = self
                    .node(id)
                    .map(|n| {
                        n.attrs()
                            .iter()
                            .filter_map(|a| {
                                let option = a.name.strip_prefix("option:")?;
                                Some((option.to_owned(), self.attr(id, &a.name)?))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let content: Vec<String> = self
                    .doc
                    .children(id)
                    .flat_map(|c| {
                        self.astext(c)
                            .split('\n')
                            .map(str::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .collect();
                return Some(Out::Blocks(vec![directive(
                    &name, &argument, &options, &content,
                )]));
            }
            K::VersionModified => {
                // The label is the directive's; the content is the rest.
                let name = self.attr(id, "type").unwrap_or_default();
                let version = self.attr(id, "version").unwrap_or_default();
                let blocks: Vec<Block> =
                    Self::blocks(outs.iter().map(|(c, o)| (*c, clone_out(o))).collect())
                        .into_iter()
                        .filter(|b| b.lines.iter().any(|l| !l.trim().is_empty()))
                        .collect();
                return Some(Out::Blocks(vec![directive(
                    &name,
                    &version,
                    &[],
                    &join(&blocks, false),
                )]));
            }
            K::Topic if has("contents") => {
                let (title, _) = titled(self, outs);
                let label = self.doc.label("contents").unwrap_or("Contents");
                let argument = if title == label { String::new() } else { title };
                let mut options = Vec::new();
                if has("local") {
                    options.push(("local".to_owned(), String::new()));
                }
                return Some(Out::Blocks(vec![directive(
                    "contents",
                    &argument,
                    &options,
                    &[],
                )]));
            }
            K::Topic => "topic",
            K::Sidebar => "sidebar",
            K::Rubric => {
                let options = self.common_options(id);
                let title = self.astext(id).replace('\n', " ");
                return Some(Out::Blocks(vec![directive(
                    "rubric",
                    &title,
                    &options,
                    &[],
                )]));
            }
            K::BlockQuote if has("epigraph") || has("highlights") || has("pull-quote") => {
                let name = ["epigraph", "highlights", "pull-quote"]
                    .into_iter()
                    .find(|c| has(c))?;
                let options: Vec<(String, String)> = self
                    .common_options(id)
                    .into_iter()
                    .filter(|(_, v)| v != name)
                    .collect();
                let content = join(
                    &Self::blocks(outs.iter().map(|(c, o)| (*c, clone_out(o))).collect()),
                    false,
                );
                return Some(Out::Blocks(vec![directive(name, "", &options, &content)]));
            }
            K::Container => {
                let content = join(
                    &Self::blocks(outs.iter().map(|(c, o)| (*c, clone_out(o))).collect()),
                    false,
                );
                return Some(Out::Blocks(vec![directive(
                    "container",
                    &classes.join(" "),
                    &[],
                    &content,
                )]));
            }
            K::Compound => "compound",
            K::LineBlock if self.kind(self.parent(id)) != Some(K::LineBlock) => {
                let lines = self.line_block_lines(id, 0);
                return Some(Out::Blocks(vec![directive(
                    "line-block",
                    "",
                    &self.common_options(id),
                    &lines,
                )]));
            }
            K::Raw => {
                let format = self.attr(id, "format").unwrap_or_default();
                let content: Vec<String> = self.astext(id).split('\n').map(str::to_owned).collect();
                return Some(Out::Blocks(vec![directive("raw", &format, &[], &content)]));
            }
            K::Figure => {
                let image = self
                    .doc
                    .children(id)
                    .find(|&c| self.kind(Some(c)) == Some(K::Image))?;
                let rest: Vec<(NodeId, Out)> = outs
                    .iter()
                    .filter(|(c, _)| *c != image)
                    .map(|(c, o)| (*c, clone_out(o)))
                    .collect();
                let content = join(&Self::blocks(rest), false);
                let mut block = self.image_directive("figure", image, &content);
                if let Some(width) = self.attr(id, "width") {
                    block.lines.insert(1, format!(":figwidth: {width}"));
                }
                if let Some(align) = self.attr(id, "align") {
                    block.lines.insert(1, format!(":align: {align}"));
                }
                return Some(Out::Blocks(vec![block]));
            }
            _ => return None,
        };
        let (title, content) = if matches!(kind, K::Admonition | K::Topic | K::Sidebar) {
            titled(self, outs)
        } else {
            let blocks = Self::blocks(outs.iter().map(|(c, o)| (*c, clone_out(o))).collect());
            (String::new(), join(&blocks, false))
        };
        let options = self.common_options(id);
        let options: Vec<(String, String)> = if kind == K::Compound {
            options
        } else {
            options
                .into_iter()
                .map(|(k, v)| {
                    let v = v
                        .split(' ')
                        .filter(|c| *c != kind.name())
                        .collect::<Vec<_>>()
                        .join(" ");
                    (k, v)
                })
                .filter(|(_, v)| !v.is_empty())
                .collect()
        };
        Some(Out::Blocks(vec![directive(
            name, &title, &options, &content,
        )]))
    }

    /// The lines of a line block, nested ones indented.
    fn line_block_lines(&self, id: NodeId, indent: usize) -> Vec<String> {
        let mut lines = Vec::new();
        for child in self.doc.children(id) {
            match self.kind(Some(child)) {
                Some(NodeKind::LineBlock) => lines.extend(self.line_block_lines(child, indent + 4)),
                _ => lines.push(format!("{}{}", " ".repeat(indent), self.astext(child))),
            }
        }
        lines
    }

    /// `MyST`'s `deflist` syntax: the term, then `: ` before the definition.
    fn deflist_item(&mut self, outs: Vec<(NodeId, Out)>) -> Out {
        let mut term = String::new();
        let mut blocks = Vec::new();
        for (child, out) in outs {
            match self.kind(Some(child)) {
                Some(NodeKind::Term) => term = Self::inline(vec![(child, out)]),
                Some(NodeKind::Classifier) => {
                    let _ = write!(term, " : *{}*", Self::inline(vec![(child, out)]));
                }
                _ => blocks.extend(Self::blocks(vec![(child, out)])),
            }
        }
        let mut lines = vec![term];
        lines.extend(prefix(&blocks, ": ", "  ", false));
        Out::Blocks(vec![Block::new(Kind::Other, lines)])
    }

    /// `MyST`'s `fieldlist` syntax: `:name: body`.
    fn myst_field(&mut self, outs: Vec<(NodeId, Out)>) -> Out {
        let mut name = String::new();
        let mut blocks = Vec::new();
        for (child, out) in outs {
            if self.kind(Some(child)) == Some(NodeKind::FieldName) {
                name = Self::inline(vec![(child, out)]);
            } else {
                blocks.extend(Self::blocks(vec![(child, out)]));
            }
        }
        let lines = prefix(&blocks, &format!(":{name}: "), "  ", false);
        Out::Blocks(vec![Block::new(Kind::Other, lines)])
    }

    /// A `list-table` directive: one table group, no spanning cells.
    fn list_table(&mut self, table: NodeId) -> Option<Block> {
        use NodeKind as K;
        let mut title = String::new();
        let mut tgroup = None;
        for child in self.doc.children(table) {
            match self.kind(Some(child)) {
                Some(K::Title) => title = self.astext(child).replace('\n', " "),
                Some(K::Tgroup) if tgroup.is_none() => tgroup = Some(child),
                _ => return None,
            }
        }
        let tgroup = tgroup?;
        let mut widths = Vec::new();
        let mut stubs = 0;
        let mut header_rows = 0;
        let mut rows = Vec::new();
        for part in self.doc.children(tgroup) {
            match self.kind(Some(part)) {
                Some(K::Colspec) => {
                    widths.push(
                        self.attr(part, "colwidth")
                            .unwrap_or_else(|| "1".to_owned()),
                    );
                    if self.attr(part, "stub").is_some_and(|s| s != "0") {
                        stubs += 1;
                    }
                }
                Some(K::Thead) => {
                    header_rows += self.doc.children(part).count();
                    rows.extend(self.doc.children(part));
                }
                Some(K::Tbody) => rows.extend(self.doc.children(part)),
                _ => {}
            }
        }
        let mut content = Vec::new();
        for row in rows {
            let mut first = true;
            for entry in self.doc.children(row) {
                if self.attr(entry, "morerows").is_some() || self.attr(entry, "morecols").is_some()
                {
                    return None;
                }
                let out = self.render(entry);
                let blocks = Self::blocks(vec![(entry, out)]);
                let marker = if first { "* - " } else { "  - " };
                content.extend(prefix(&blocks, marker, "    ", false));
                first = false;
            }
        }
        let mut options = vec![("header-rows".to_owned(), header_rows.to_string())];
        if stubs > 0 {
            options.push(("stub-columns".to_owned(), stubs.to_string()));
        }
        if self
            .list(table, "classes")
            .iter()
            .any(|c| c == "colwidths-given")
        {
            options.push(("widths".to_owned(), widths.join(" ")));
        }
        options.extend(
            self.common_options(table)
                .into_iter()
                .filter(|(_, v)| v != "colwidths-given"),
        );
        Some(directive("list-table", &title, &options, &content))
    }

    /// A block quote, with an optional first line.
    fn quote(title: Option<String>, blocks: &[Block]) -> Block {
        let mut all = Vec::new();
        if let Some(title) = title {
            all.push(paragraph(&title));
        }
        all.extend(blocks.iter().cloned());
        Block::new(Kind::Other, prefix(&all, "> ", "> ", false))
    }

    fn reference(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let text = Self::inline(outs);
        let url = if let Some(uri) = self.attr(id, "refuri") {
            uri
        } else if let Some(refid) = self.attr(id, "refid") {
            format!("#{refid}")
        } else {
            return Out::Inline(text);
        };
        // A standalone URL or email address: an autolink.
        let plain = self.astext(id);
        let has_scheme = url.split_once(':').is_some_and(|(s, _)| {
            s.len() > 1
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        });
        if has_scheme && !url.contains([' ', '<', '>']) {
            if plain == url {
                return Out::Inline(format!("<{url}>"));
            }
            if url.strip_prefix("mailto:") == Some(plain.as_str()) {
                return Out::Inline(format!("<{plain}>"));
            }
        }
        Out::Inline(format!("[{text}]({})", destination(&url)))
    }

    fn list_block(&mut self, id: NodeId, kind: NodeKind, outs: Vec<(NodeId, Out)>) -> Out {
        let items: Vec<Vec<Block>> = outs
            .into_iter()
            .map(|(_, out)| match out {
                Out::Blocks(blocks) => blocks,
                Out::Inline(text) => vec![paragraph(&text)],
            })
            .collect();
        // Tight: each item a paragraph, maybe followed by a list.
        let tight = items.iter().all(|blocks| match blocks.as_slice() {
            [] | [_] => blocks.iter().all(|b| b.kind == Kind::Paragraph),
            [p, l] => p.kind == Kind::Paragraph && matches!(l.kind, Kind::List(_)),
            _ => false,
        });
        let mut start: usize = 1;
        if kind == NodeKind::EnumeratedList {
            if let Some(s) = self.attr(id, "start").and_then(|s| s.parse().ok()) {
                start = s;
            }
            let enumtype = self.attr(id, "enumtype").unwrap_or_default();
            if enumtype != "arabic" {
                self.lose(
                    id,
                    format!("{enumtype} enumeration written as arabic numbers"),
                );
            }
        }
        let mut lines = Vec::new();
        for (i, blocks) in items.iter().enumerate() {
            if i > 0 && !tight {
                lines.push(String::new());
            }
            let marker = if kind == NodeKind::BulletList {
                "-".to_owned()
            } else {
                format!("{}.", start + i)
            };
            let indent = " ".repeat(marker.len() + 1);
            lines.extend(prefix(blocks, &format!("{marker} "), &indent, tight));
        }
        let ordered = kind == NodeKind::EnumeratedList;
        Out::Blocks(vec![Block::new(Kind::List(ordered), lines)])
    }

    /// A footnote or citation: a GFM footnote definition, or a paragraph
    /// starting with its label.
    fn note(&mut self, id: NodeId, kind: NodeKind, outs: Vec<(NodeId, Out)>) -> Out {
        let label = self
            .doc
            .children(id)
            .find(|&c| self.kind(Some(c)) == Some(NodeKind::Label))
            .map(|l| self.astext(l))
            .unwrap_or_default();
        let blocks = Self::blocks(outs);
        if kind == NodeKind::Footnote && self.extended() {
            let refid = self.list(id, "ids").first().cloned().unwrap_or_default();
            return Out::Blocks(vec![Block::new(
                Kind::Other,
                prefix(&blocks, &format!("[^{refid}]: "), "    ", false),
            )]);
        }
        if kind == NodeKind::Footnote {
            self.lose(id, "footnote written as a paragraph");
        }
        // An anchor for the references, which link to the note's id.
        let anchor = self
            .list(id, "ids")
            .first()
            .map(|i| format!("<a id=\"{i}\"></a>"))
            .unwrap_or_default();
        let label = format!("{anchor}\\[{}\\]", escape(&label, self.opts.flavor, false));
        let mut blocks = blocks;
        match blocks.first_mut() {
            Some(first) if first.kind == Kind::Paragraph => {
                if let Some(line) = first.lines.first_mut() {
                    line.insert_str(0, &format!("{label} "));
                }
            }
            _ => blocks.insert(0, paragraph(&label)),
        }
        let lines = join(&blocks, false);
        Out::Blocks(vec![Block::new(Kind::Other, lines)])
    }

    fn line_block(&mut self, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
        let nested = self.kind(self.parent(id)) == Some(NodeKind::LineBlock);
        let mut lines = Vec::new();
        for (_, out) in outs {
            match out {
                Out::Inline(text) => lines.push(text),
                Out::Blocks(blocks) => {
                    // A nested line block: its lines, indented.
                    for line in join(&blocks, true) {
                        lines.push(format!("\u{a0}\u{a0}\u{a0}\u{a0}{line}"));
                    }
                }
            }
        }
        if nested {
            return Out::Blocks(vec![Block::new(Kind::Other, lines)]);
        }
        let count = lines.len();
        let lines = lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                let line = if line.is_empty() {
                    "\u{a0}".to_owned()
                } else {
                    escape_line_start(&line)
                };
                if i + 1 < count {
                    format!("{line}\\")
                } else {
                    line
                }
            })
            .collect();
        Out::Blocks(vec![Block::new(Kind::Paragraph, lines)])
    }

    /// A definition list item: the term in bold, then the definition.
    fn definition_item(&mut self, outs: Vec<(NodeId, Out)>) -> Out {
        let mut term = String::new();
        let mut classifiers = Vec::new();
        let mut blocks = Vec::new();
        for (child, out) in outs {
            match self.kind(Some(child)) {
                Some(NodeKind::Term) => term = Self::inline(vec![(child, out)]),
                Some(NodeKind::Classifier) => classifiers.push(Self::inline(vec![(child, out)])),
                _ => blocks.extend(Self::blocks(vec![(child, out)])),
            }
        }
        let mut head = if delimitable(&term) {
            format!("**{term}**")
        } else {
            term
        };
        for classifier in classifiers {
            let _ = write!(head, " : *{classifier}*");
        }
        let mut all = vec![paragraph(&head)];
        all.extend(blocks);
        Out::Blocks(all)
    }

    /// A field: the name in bold, then the body.
    fn field(&mut self, outs: Vec<(NodeId, Out)>) -> Out {
        let mut name = String::new();
        let mut blocks = Vec::new();
        for (child, out) in outs {
            if self.kind(Some(child)) == Some(NodeKind::FieldName) {
                name = Self::inline(vec![(child, out)]);
            } else {
                blocks.extend(Self::blocks(vec![(child, out)]));
            }
        }
        Out::Blocks(Self::labelled(&name, blocks))
    }

    /// Blocks led by a bold label: on the first paragraph's line if the
    /// first block is a paragraph.
    fn labelled(label: &str, mut blocks: Vec<Block>) -> Vec<Block> {
        let head = format!("**{label}:**");
        match blocks.first_mut() {
            Some(first) if first.kind == Kind::Paragraph => {
                if let Some(line) = first.lines.first_mut() {
                    line.insert_str(0, &format!("{head} "));
                }
                blocks
            }
            _ => {
                let mut all = vec![paragraph(&head)];
                all.extend(blocks);
                all
            }
        }
    }

    /// An option list item: a list item with the options and their
    /// description.
    fn option_item(&mut self, outs: Vec<(NodeId, Out)>) -> Out {
        let mut options = String::new();
        let mut blocks = Vec::new();
        for (child, out) in outs {
            if self.kind(Some(child)) == Some(NodeKind::OptionGroup) {
                options = Self::inline(vec![(child, out)]);
            } else {
                blocks.extend(Self::blocks(vec![(child, out)]));
            }
        }
        let mut all = vec![paragraph(&options)];
        all.extend(blocks);
        let tight = all.len() <= 2;
        let lines = prefix(&all, "- ", "  ", tight);
        Out::Blocks(vec![Block::new(Kind::Other, lines)])
    }

    fn docinfo_item(
        &mut self,
        kind: NodeKind,
        parent_kind: Option<NodeKind>,
        outs: Vec<(NodeId, Out)>,
    ) -> Out {
        let text = Self::inline(outs);
        if parent_kind == Some(NodeKind::Authors) {
            return Out::Inline(text);
        }
        let label = self
            .doc
            .label(kind.name())
            .unwrap_or(kind.name())
            .to_owned();
        let text = if kind == NodeKind::Address {
            text.split('\n')
                .map(str::to_owned)
                .collect::<Vec<_>>()
                .join("\\\n")
        } else {
            text
        };
        Out::Blocks(vec![paragraph(&format!("**{label}:** {text}"))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes() {
        assert_eq!(escape("a*b_c[d]", Flavor::Gfm, false), "a\\*b\\_c\\[d\\]");
        assert_eq!(escape("$1 ~", Flavor::CommonMark, false), "$1 ~");
        assert_eq!(escape("a|b", Flavor::Gfm, true), "a\\|b");
        assert_eq!(escape_line_start("- x"), "\\- x");
        assert_eq!(escape_line_start("12. x"), "12\\. x");
        assert_eq!(escape_line_start("x 1."), "x 1.");
    }

    #[test]
    fn code_spans() {
        assert_eq!(code_span("a"), "`a`");
        assert_eq!(code_span("a`b"), "``a`b``");
        assert_eq!(code_span("`a"), "`` `a ``");
    }

    #[test]
    fn destinations() {
        assert_eq!(destination("http://x/a_(b)"), "http://x/a_(b)");
        assert_eq!(destination("a b"), "<a b>");
        assert_eq!(destination("a)"), "<a)>");
    }
}
