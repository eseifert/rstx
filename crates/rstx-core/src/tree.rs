// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The document tree: an arena of nodes addressed by [`NodeId`].
//!
//! Node kinds mirror docutils' node classes one to one, so a tree can be
//! compared with docutils' output directly (see the pseudo-XML writer in
//! `rstx-render`).

use std::collections::BTreeMap;

use crate::diagnostics::{Diagnostic, Level};
use crate::languages::Language;
use crate::names::Registry;
use crate::pending::Pending;

/// Index of a node inside its [`Document`].
///
/// Ids are only meaningful for the document that produced them. Looking up an
/// id that does not exist returns `None`; it never panics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    /// The document root always has this id.
    pub const ROOT: NodeId = NodeId(0);

    /// Builds an id from its raw value (as used by the C API).
    pub const fn from_u32(raw: u32) -> Self {
        NodeId(raw)
    }

    /// The raw value of the id.
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A byte range into the document source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Span {
    /// Offset of the first byte.
    pub start: usize,
    /// Offset one past the last byte.
    pub end: usize,
}

impl Span {
    /// Creates a span.
    pub const fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }
}

macro_rules! node_kinds {
    ($($variant:ident => $name:literal,)*) => {
        /// Kind of a node. Each kind corresponds to a docutils node class,
        /// those after [`NodeKind::Generic`] to Sphinx's.
        ///
        /// The numeric values are part of the C ABI: new kinds are only ever
        /// appended, and consumers must accept kinds they do not know.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        #[repr(u16)]
        pub enum NodeKind {
            $(
                #[doc = concat!("The `", $name, "` node.")]
                $variant,
            )*
        }

        impl NodeKind {
            /// Whether docutils' content model of this element includes body
            /// elements (where docutils may append a system message).
            pub(crate) fn accepts_body(self) -> bool {
                matches!(
                    self,
                    NodeKind::Admonition
                        | NodeKind::Attention
                        | NodeKind::BlockQuote
                        | NodeKind::Caution
                        | NodeKind::Citation
                        | NodeKind::Compound
                        | NodeKind::Container
                        | NodeKind::Danger
                        | NodeKind::Definition
                        | NodeKind::Description
                        | NodeKind::Document
                        | NodeKind::Entry
                        | NodeKind::Error
                        | NodeKind::FieldBody
                        | NodeKind::Footer
                        | NodeKind::Footnote
                        | NodeKind::Header
                        | NodeKind::Hint
                        | NodeKind::Important
                        | NodeKind::Legend
                        | NodeKind::ListItem
                        | NodeKind::Note
                        | NodeKind::Section
                        | NodeKind::Sidebar
                        | NodeKind::SystemMessage
                        | NodeKind::Tip
                        | NodeKind::Topic
                        | NodeKind::Warning
                )
            }

            /// Whether docutils' node class is an `Inline` element.
            pub(crate) fn is_inline(self) -> bool {
                matches!(
                    self,
                    NodeKind::Abbreviation
                        | NodeKind::Acronym
                        | NodeKind::CitationReference
                        | NodeKind::Emphasis
                        | NodeKind::FootnoteReference
                        | NodeKind::Generated
                        | NodeKind::LiteralEmphasis
                        | NodeKind::LiteralStrong
                        | NodeKind::Manpage
                        | NodeKind::PendingXref
                        | NodeKind::Production
                        | NodeKind::DescName
                        | NodeKind::DescAddname
                        | NodeKind::DescAnnotation
                        | NodeKind::DescInline
                        | NodeKind::DescParameterlist
                        | NodeKind::DescParameter
                        | NodeKind::DescOptional
                        | NodeKind::DescReturns
                        | NodeKind::DescTypeParameterList
                        | NodeKind::DescTypeParameter
                        | NodeKind::DescSigSpace
                        | NodeKind::DescSigName
                        | NodeKind::DescSigOperator
                        | NodeKind::DescSigPunctuation
                        | NodeKind::DescSigKeyword
                        | NodeKind::DescSigKeywordType
                        | NodeKind::DescSigLiteralNumber
                        | NodeKind::DescSigLiteralString
                        | NodeKind::DescSigLiteralChar
                        | NodeKind::Index
                        | NodeKind::DownloadReference
                        | NodeKind::Image
                        | NodeKind::Inline
                        | NodeKind::Literal
                        | NodeKind::Math
                        | NodeKind::Problematic
                        | NodeKind::Raw
                        | NodeKind::Reference
                        | NodeKind::Strong
                        | NodeKind::Subscript
                        | NodeKind::SubstitutionReference
                        | NodeKind::Superscript
                        | NodeKind::Target
                        | NodeKind::TitleReference
                )
            }

            /// Every kind, in ABI order.
            pub const ALL: &'static [NodeKind] = &[$(NodeKind::$variant,)*];

            /// The docutils tag name, e.g. `"bullet_list"`.
            pub fn name(self) -> &'static str {
                match self {
                    $(NodeKind::$variant => $name,)*
                }
            }
        }
    };
}

node_kinds! {
    Document => "document",
    Text => "#text",
    // Structural elements.
    Section => "section",
    Topic => "topic",
    Sidebar => "sidebar",
    Transition => "transition",
    // Titles and bibliographic elements.
    Title => "title",
    Subtitle => "subtitle",
    Rubric => "rubric",
    Docinfo => "docinfo",
    Author => "author",
    Authors => "authors",
    Organization => "organization",
    Address => "address",
    Contact => "contact",
    Version => "version",
    Revision => "revision",
    Status => "status",
    Date => "date",
    Copyright => "copyright",
    // Decorations.
    Decoration => "decoration",
    Header => "header",
    Footer => "footer",
    // Body elements.
    Paragraph => "paragraph",
    Compound => "compound",
    Container => "container",
    BulletList => "bullet_list",
    EnumeratedList => "enumerated_list",
    ListItem => "list_item",
    DefinitionList => "definition_list",
    DefinitionListItem => "definition_list_item",
    Term => "term",
    Classifier => "classifier",
    Definition => "definition",
    FieldList => "field_list",
    Field => "field",
    FieldName => "field_name",
    FieldBody => "field_body",
    OptionList => "option_list",
    OptionListItem => "option_list_item",
    OptionGroup => "option_group",
    Option => "option",
    OptionString => "option_string",
    OptionArgument => "option_argument",
    Description => "description",
    LiteralBlock => "literal_block",
    DoctestBlock => "doctest_block",
    MathBlock => "math_block",
    LineBlock => "line_block",
    Line => "line",
    BlockQuote => "block_quote",
    Attribution => "attribution",
    Attention => "attention",
    Caution => "caution",
    Danger => "danger",
    Error => "error",
    Important => "important",
    Note => "note",
    Tip => "tip",
    Hint => "hint",
    Warning => "warning",
    Admonition => "admonition",
    Comment => "comment",
    SubstitutionDefinition => "substitution_definition",
    Target => "target",
    Footnote => "footnote",
    Citation => "citation",
    Label => "label",
    Figure => "figure",
    Caption => "caption",
    Legend => "legend",
    Table => "table",
    Tgroup => "tgroup",
    Colspec => "colspec",
    Thead => "thead",
    Tbody => "tbody",
    Row => "row",
    Entry => "entry",
    SystemMessage => "system_message",
    Pending => "pending",
    Raw => "raw",
    Meta => "meta",
    // Inline elements.
    Emphasis => "emphasis",
    Strong => "strong",
    Literal => "literal",
    Reference => "reference",
    FootnoteReference => "footnote_reference",
    CitationReference => "citation_reference",
    SubstitutionReference => "substitution_reference",
    TitleReference => "title_reference",
    Abbreviation => "abbreviation",
    Acronym => "acronym",
    Superscript => "superscript",
    Subscript => "subscript",
    Math => "math",
    Image => "image",
    Inline => "inline",
    Problematic => "problematic",
    Generated => "generated",
    // Placeholder for directives/roles from unknown extensions.
    Generic => "generic",
    // Sphinx's nodes, which the Sphinx subset makes.
    VersionModified => "versionmodified",
    Seealso => "seealso",
    Centered => "centered",
    Highlightlang => "highlightlang",
    LiteralEmphasis => "literal_emphasis",
    LiteralStrong => "literal_strong",
    Manpage => "manpage",
    PendingXref => "pending_xref",
    Glossary => "glossary",
    Index => "index",
    Hlist => "hlist",
    Hlistcol => "hlistcol",
    Acks => "acks",
    TabularColSpec => "tabular_col_spec",
    Only => "only",
    DownloadReference => "download_reference",
    Desc => "desc",
    DescSignature => "desc_signature",
    DescContent => "desc_content",
    Toctree => "toctree",
    CompactParagraph => "compact_paragraph",
    Productionlist => "productionlist",
    Production => "production",
    DescName => "desc_name",
    DescAddname => "desc_addname",
    DescAnnotation => "desc_annotation",
    DescInline => "desc_inline",
    DescParameterlist => "desc_parameterlist",
    DescParameter => "desc_parameter",
    DescOptional => "desc_optional",
    DescReturns => "desc_returns",
    DescTypeParameterList => "desc_type_parameter_list",
    DescTypeParameter => "desc_type_parameter",
    DescSigSpace => "desc_sig_space",
    DescSigName => "desc_sig_name",
    DescSigOperator => "desc_sig_operator",
    DescSigPunctuation => "desc_sig_punctuation",
    DescSigKeyword => "desc_sig_keyword",
    DescSigKeywordType => "desc_sig_keyword_type",
    DescSigLiteralNumber => "desc_sig_literal_number",
    DescSigLiteralString => "desc_sig_literal_string",
    DescSigLiteralChar => "desc_sig_literal_char",
}

/// Value of a node attribute, following docutils' attribute types.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AttrValue {
    /// A string value.
    Str(String),
    /// A list of names (`ids`, `names`, `classes`, `backrefs`, `dupnames`).
    List(Vec<String>),
    /// An integer.
    Int(i64),
    /// A boolean.
    Bool(bool),
    /// No value (Python's `None`), which Sphinx gives some attributes, such
    /// as the `label` of an equation without one. docutils writes it as
    /// `True` in pseudo-XML.
    None,
}

impl AttrValue {
    /// The bytes of the strings of the value.
    fn stored_bytes(&self) -> usize {
        match self {
            AttrValue::Str(s) => s.len(),
            AttrValue::List(items) => items.iter().map(String::len).sum(),
            AttrValue::Int(_) | AttrValue::Bool(_) | AttrValue::None => 0,
        }
    }
}

/// Bytes of text and attribute values that count as a node toward the
/// node limit: about the memory a node takes.
const BYTES_PER_NODE: usize = 256;

/// A named attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Attr {
    /// Attribute name, e.g. `"ids"`.
    pub name: String,
    /// Attribute value.
    pub value: AttrValue,
}

/// A link between nodes: a [`NodeId`] or none, in four bytes (`u32::MAX`
/// is none, and never an id).
#[derive(Debug, Clone, Copy)]
struct Link(u32);

impl Link {
    const NONE: Link = Link(u32::MAX);

    fn new(id: Option<NodeId>) -> Self {
        id.map_or(Link::NONE, |id| Link(id.0))
    }

    fn get(self) -> Option<NodeId> {
        (self.0 != u32::MAX).then_some(NodeId(self.0))
    }
}

/// docutils' internal `line` of a node, or none, in four bytes (`u32::MAX`
/// is none; lines beyond it, which no input within the limits has, are
/// stored as the line before it).
#[derive(Debug, Clone, Copy)]
struct LineNo(u32);

impl LineNo {
    const NONE: LineNo = LineNo(u32::MAX);

    fn new(line: Option<usize>) -> Self {
        line.map_or(LineNo::NONE, |line| {
            LineNo(u32::try_from(line).unwrap_or(u32::MAX).min(u32::MAX - 1))
        })
    }

    fn get(self) -> Option<usize> {
        (self.0 != u32::MAX).then_some(self.0 as usize)
    }
}

/// One node of the tree.
#[derive(Debug, Clone)]
pub struct Node {
    kind: NodeKind,
    parent: Link,
    first_child: Link,
    last_child: Link,
    next_sibling: Link,
    /// The previous sibling, so that a node is removed or replaced without
    /// looking for it among its siblings.
    prev_sibling: Link,
    span: Span,
    /// docutils' internal `line` attribute (1-based), where it matters.
    line: LineNo,
    /// Whether the parser has attached the node but docutils would not
    /// have yet, as its content is parsed: nodes below it are not attached
    /// to the document for `setup_child`.
    building: bool,
    text: Option<String>,
    attrs: Vec<Attr>,
}

impl Node {
    /// The node's kind.
    pub fn kind(&self) -> NodeKind {
        self.kind
    }
    /// The parent, `None` for the root.
    pub fn parent(&self) -> Option<NodeId> {
        self.parent.get()
    }
    /// The first child.
    pub fn first_child(&self) -> Option<NodeId> {
        self.first_child.get()
    }
    /// The last child.
    pub fn last_child(&self) -> Option<NodeId> {
        self.last_child.get()
    }
    /// The next sibling.
    pub fn next_sibling(&self) -> Option<NodeId> {
        self.next_sibling.get()
    }
    /// The previous sibling.
    pub fn prev_sibling(&self) -> Option<NodeId> {
        self.prev_sibling.get()
    }
    /// Where the node came from in the source.
    pub fn span(&self) -> Span {
        self.span
    }
    /// The text of a [`NodeKind::Text`] node.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
    /// The attributes, in insertion order.
    pub fn attrs(&self) -> &[Attr] {
        &self.attrs
    }
    /// Looks up an attribute by name.
    pub fn attr(&self, name: &str) -> Option<&AttrValue> {
        self.attrs.iter().find(|a| a.name == name).map(|a| &a.value)
    }
    /// docutils' internal `line` attribute, where rstx sets it.
    pub(crate) fn line(&self) -> Option<usize> {
        self.line.get()
    }
}

/// Where a run of inserted lines comes from.
#[derive(Debug, Clone)]
struct LineSource {
    /// The 0-based internal line offset of the first line.
    first: usize,
    /// The first line's number in its source.
    line: usize,
    /// The source's name; `None` for the document itself.
    source: Option<String>,
    /// The directive that inserted the lines.
    span: Span,
}

/// A parsed document: the source, the node arena and the diagnostics.
#[derive(Debug, Clone)]
pub struct Document {
    source: String,
    nodes: Vec<Node>,
    line_starts: Vec<usize>,
    diagnostics: Vec<Diagnostic>,
    max_nodes: u32,
    /// [`crate::Limits::max_nodes_per_input_byte`].
    nodes_per_input_byte: u32,
    /// The bytes of input: the source and the files directives read.
    input_bytes: usize,
    /// The bytes of text and attribute values stored in nodes, which count
    /// toward the node limit (see [`BYTES_PER_NODE`]).
    stored_bytes: usize,
    node_limit_hit: bool,
    source_name: String,
    names: Registry,
    /// Target of `list_attr_mut` for invalid ids.
    scratch: Vec<String>,
    /// The operations of the `pending` nodes (docutils' `note_pending`).
    pending: BTreeMap<NodeId, Pending>,
    /// Line numbers of inserted text (files the `include` directive
    /// inserted), sorted by offset. Lines before the first entry are the
    /// document's.
    line_sources: Vec<LineSource>,
    /// The next free internal line offset (see [`Document::reserve_lines`]).
    next_line_offset: usize,
    /// The nodes that have a line but, unlike docutils' nodes usually, no
    /// source yet, with docutils' number of that line: docutils' reporter
    /// takes such a number for a line of the root state machine's input
    /// (the `line` here is that line), and attaching the node to the
    /// document gives it the current source (see `setup_child`).
    unsourced_lines: crate::hash::HashMap<NodeId, usize>,
    /// Every system message, in the order they were made (docutils'
    /// `parse_messages` and `transform_messages`).
    messages: Vec<NodeId>,
    /// How many of `messages` were made while parsing, once transforms run.
    parse_message_count: Option<usize>,
    /// docutils' `rawsource` of the nodes whose transforms need it: the
    /// source text of a substitution reference or definition.
    raw_sources: crate::hash::HashMap<NodeId, String>,
    /// The line docutils' reporter gives messages without a line once
    /// parsing ended: the one after the root state machine's last line.
    end_line: Option<usize>,
    /// docutils' `document.current_line`: the line of the state machine that
    /// moved last, which nodes attached to the document get as their line.
    current_line: Option<usize>,
    /// The parent a node was removed from. docutils' nodes keep their
    /// `parent` when removed, so their line is still found through it.
    former_parents: crate::hash::HashMap<NodeId, NodeId>,
    /// docutils' `legacy_ids` setting.
    legacy_ids: bool,
    /// docutils' `auto_id_prefix` setting.
    auto_id_prefix: String,
    /// docutils' `str()` of text nodes whose text had escapes: the text with
    /// a NUL before each escaped character (see `escape2null`).
    escaped_texts: crate::hash::HashMap<NodeId, String>,
    /// The language module of the document's language, once looked up
    /// (docutils' `languages.get_language`, which caches it).
    language: Option<&'static Language>,
    /// The `language_code` the document was parsed with.
    language_code: String,
    /// The `syntax_highlight` the document was parsed with.
    syntax_highlight: crate::SyntaxHighlight,
    /// The diagnostic of each system message node.
    message_diagnostics: crate::hash::HashMap<NodeId, usize>,
    /// For each kind (by its number), whether a node of the kind was made.
    kinds_made: Vec<bool>,
}

/// The offsets at which the lines of `source` start (after each `\n`).
///
/// The bytes are compared eight at a time.
fn line_starts(source: &str) -> Vec<usize> {
    const LOW7: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    const NEWLINES: u64 = 0x0a0a_0a0a_0a0a_0a0a;
    let bytes = source.as_bytes();
    let mut starts = vec![0];
    let (words, rest) = bytes.as_chunks::<8>();
    let mut base = 0;
    for &word in words {
        // The bytes that are 0 in `x` are newlines; their high bit is set
        // in `found` (and only theirs: adding 0x7f to the low seven bits
        // of a byte carries into its high bit, never into the next byte).
        let x = u64::from_le_bytes(word) ^ NEWLINES;
        let mut found = !(((x & LOW7) + LOW7) | x) & !LOW7;
        while found != 0 {
            starts.push(base + (found.trailing_zeros() / 8) as usize + 1);
            found &= found - 1;
        }
        base += 8;
    }
    for (i, &b) in rest.iter().enumerate() {
        if b == b'\n' {
            starts.push(base + i + 1);
        }
    }
    starts
}

impl Document {
    pub(crate) fn new(source: String, source_name: &str, max_nodes: u32) -> Self {
        let line_starts = line_starts(&source);
        let input_bytes = source.len();
        let root = Node {
            kind: NodeKind::Document,
            parent: Link::NONE,
            first_child: Link::NONE,
            last_child: Link::NONE,
            next_sibling: Link::NONE,
            prev_sibling: Link::NONE,
            span: Span::new(0, source.len()),
            line: LineNo::NONE,
            building: false,
            text: None,
            attrs: vec![Attr {
                name: "source".into(),
                value: AttrValue::Str(source_name.into()),
            }],
        };
        Document {
            source,
            nodes: vec![root],
            line_starts,
            diagnostics: Vec::new(),
            max_nodes: max_nodes.max(1),
            nodes_per_input_byte: 0,
            input_bytes,
            stored_bytes: 0,
            node_limit_hit: false,
            source_name: source_name.into(),
            names: Registry::default(),
            scratch: Vec::new(),
            pending: BTreeMap::new(),
            line_sources: Vec::new(),
            next_line_offset: 0,
            unsourced_lines: crate::hash::HashMap::default(),
            messages: Vec::new(),
            parse_message_count: None,
            raw_sources: crate::hash::HashMap::default(),
            end_line: None,
            current_line: None,
            former_parents: crate::hash::HashMap::default(),
            legacy_ids: true,
            auto_id_prefix: String::from("%"),
            escaped_texts: crate::hash::HashMap::default(),
            language: None,
            language_code: String::from("en"),
            syntax_highlight: crate::SyntaxHighlight::default(),
            message_diagnostics: crate::hash::HashMap::default(),
            kinds_made: NodeKind::ALL
                .iter()
                .map(|&k| k == NodeKind::Document)
                .collect(),
        }
    }

    /// The root node id (always [`NodeId::ROOT`]).
    pub fn root(&self) -> NodeId {
        NodeId::ROOT
    }

    /// The full source text the document was parsed from.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The name of the source (docutils' `source_path`, `<string>` by
    /// default).
    pub(crate) fn source_name(&self) -> &str {
        &self.source_name
    }

    /// Number of nodes in the document.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Always `false`: a document has at least its root node.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Looks up a node.
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    /// Iterates over the children of `id` (empty if `id` is invalid).
    pub fn children(&self, id: NodeId) -> Children<'_> {
        Children {
            doc: self,
            next: self.get(id).and_then(Node::first_child),
        }
    }

    /// The descendants of `id` in document order (depth first, `id`
    /// itself excluded).
    pub(crate) fn descendants(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = if id == self.root() {
            Vec::with_capacity(self.nodes.len())
        } else {
            Vec::new()
        };
        self.walk(id, |_| true, &mut out);
        out
    }

    /// Appends the descendants of `id` for which `keep` holds to `out`, in
    /// document order.
    fn walk(&self, id: NodeId, keep: impl Fn(&Node) -> bool, out: &mut Vec<NodeId>) {
        // Pre-order through the links: down to the first child, else to
        // the next sibling of the node or of its closest ancestor below
        // `id` that has one. Each node is looked up once on the way down.
        let Some(mut next) = self.get(id).and_then(Node::first_child) else {
            return;
        };
        loop {
            let Some(node) = self.get(next) else {
                return;
            };
            if keep(node) {
                out.push(next);
            }
            if let Some(child) = node.first_child() {
                next = child;
                continue;
            }
            let (mut up, mut up_id) = (node, next);
            next = loop {
                if up_id == id {
                    return;
                }
                if let Some(sibling) = up.next_sibling() {
                    break sibling;
                }
                let Some(parent) = up.parent() else {
                    return;
                };
                up_id = parent;
                let Some(n) = self.get(parent) else {
                    return;
                };
                up = n;
            };
        }
    }

    /// Limits the number of nodes to `n` per byte of input as well (0: no
    /// such limit; see [`crate::Limits::max_nodes_per_input_byte`]).
    pub(crate) fn set_nodes_per_input_byte(&mut self, n: u32) {
        self.nodes_per_input_byte = n;
    }

    /// The bytes of input: the source and the files directives read.
    pub(crate) fn input_bytes(&self) -> usize {
        self.input_bytes
    }

    /// Counts `n` more bytes of input (a file a directive read).
    pub(crate) fn add_input_bytes(&mut self, n: usize) {
        self.input_bytes = self.input_bytes.saturating_add(n);
    }

    /// The most nodes the document may have now.
    fn node_limit(&self) -> usize {
        /// The relative limit allows at least this many nodes.
        const FLOOR: usize = 100_000;
        let absolute = self.max_nodes as usize;
        match self.nodes_per_input_byte {
            0 => absolute,
            n => absolute.min(FLOOR.max(self.input_bytes.saturating_mul(n as usize))),
        }
    }

    /// How many more bytes of text and attribute values the document can
    /// store before it reaches the node limit (see
    /// [`Limits::max_nodes_per_input_byte`](crate::Limits::max_nodes_per_input_byte)),
    /// if it gets no more nodes; 0 once the limit was reached. Extensions
    /// that build large text, such as a directive that repeats the lines of
    /// a file, can stop building it once it outgrows this: storing it
    /// would fail anyway.
    pub fn remaining_bytes(&self) -> usize {
        if self.node_limit_hit {
            return 0;
        }
        self.node_limit()
            .saturating_sub(self.nodes.len())
            .saturating_mul(BYTES_PER_NODE)
            .saturating_sub(self.stored_bytes)
    }

    /// Whether `nodes` more nodes and `bytes` more bytes of text and
    /// attribute values fit into the node limit, where [`BYTES_PER_NODE`]
    /// bytes count as a node. If they do, the bytes are counted as stored;
    /// if not, a severe diagnostic (at `span`) is recorded the first time.
    ///
    /// Without counting the bytes, the memory a document takes was bounded
    /// only by its number of nodes: transforms copy text and attributes,
    /// such as the URL of a target into each reference to it, or the
    /// section titles into each table of contents, and a few hundred
    /// kilobytes of such references took gigabytes.
    fn fits(&mut self, nodes: usize, bytes: usize, span: Span) -> bool {
        let limit = self.node_limit();
        let stored = self.stored_bytes.saturating_add(bytes);
        let used = self
            .nodes
            .len()
            .saturating_add(nodes)
            .saturating_add(stored / BYTES_PER_NODE);
        if used <= limit {
            self.stored_bytes = stored;
            return true;
        }
        if !self.node_limit_hit {
            self.node_limit_hit = true;
            self.diagnostics.push(Diagnostic {
                level: Level::Severe,
                message: format!("node limit of {limit} reached; rest of the document ignored"),
                span,
                line: None,
                source: None,
            });
        }
        false
    }

    /// Whether a node of `kind` was ever made (it may have been removed).
    pub(crate) fn made(&self, kind: NodeKind) -> bool {
        self.kinds_made.get(kind as usize) == Some(&true)
    }

    /// The descendants of `id` of any of `kinds`, in document order.
    ///
    /// The tree is not walked if the document never had a node of these
    /// kinds, which is common for the kinds transforms look for.
    pub(crate) fn descendants_of(&self, id: NodeId, kinds: &[NodeKind]) -> Vec<NodeId> {
        if !kinds.iter().any(|&k| self.made(k)) {
            return Vec::new();
        }
        let mut nodes = Vec::new();
        self.walk(id, |n| kinds.contains(&n.kind), &mut nodes);
        nodes
    }

    /// The operation of a [`NodeKind::Pending`] node.
    pub fn pending(&self, id: NodeId) -> Option<&Pending> {
        self.pending.get(&id)
    }

    /// The pending nodes and their operations, in the order they were made.
    pub(crate) fn pending_nodes(&self) -> Vec<(NodeId, Pending)> {
        self.pending
            .iter()
            .map(|(&id, pending)| (id, pending.clone()))
            .collect()
    }

    /// Marks the end of parsing: messages made from now on are transform
    /// messages.
    pub(crate) fn start_transforms(&mut self) {
        if self.parse_message_count.is_none() {
            self.parse_message_count = Some(self.messages.len());
        }
    }

    /// docutils' `parse_messages` (before transforms ran: all messages).
    pub(crate) fn parse_messages(&self) -> &[NodeId] {
        let count = self.parse_message_count.unwrap_or(self.messages.len());
        self.messages.get(..count).unwrap_or_default()
    }

    /// docutils' `transform_messages`.
    pub(crate) fn transform_messages(&self) -> &[NodeId] {
        let count = self.parse_message_count.unwrap_or(self.messages.len());
        self.messages.get(count..).unwrap_or_default()
    }

    /// The current number of system messages and diagnostics, for
    /// [`Document::rollback_messages`].
    pub(crate) fn message_mark(&self) -> (usize, usize) {
        (self.messages.len(), self.diagnostics.len())
    }

    /// Forgets the system messages and diagnostics made since `mark`.
    pub(crate) fn rollback_messages(&mut self, (messages, diagnostics): (usize, usize)) {
        self.messages.truncate(messages);
        self.diagnostics.truncate(diagnostics);
        self.message_diagnostics.retain(|_, &mut i| i < diagnostics);
    }

    /// Forgets the transform messages (docutils: `transform_messages[:] = []`).
    pub(crate) fn clear_transform_messages(&mut self) {
        if let Some(count) = self.parse_message_count {
            self.messages.truncate(count);
        }
    }

    /// docutils' `rawsource` of `id`, where rstx keeps it (empty otherwise).
    pub(crate) fn rawsource(&self, id: NodeId) -> &str {
        self.raw_sources.get(&id).map_or("", String::as_str)
    }

    /// Sets docutils' `rawsource` of `id`.
    pub(crate) fn set_rawsource(&mut self, id: NodeId, raw: String) {
        self.raw_sources.insert(id, raw);
    }

    /// docutils' `legacy_ids` setting.
    pub(crate) fn legacy_ids(&self) -> bool {
        self.legacy_ids
    }

    /// docutils' `auto_id_prefix` setting.
    pub(crate) fn auto_id_prefix(&self) -> &str {
        &self.auto_id_prefix
    }

    /// Sets docutils' `auto_id_prefix` setting.
    pub(crate) fn set_auto_id_prefix(&mut self, prefix: &str) {
        prefix.clone_into(&mut self.auto_id_prefix);
    }

    /// Sets docutils' `legacy_ids` setting.
    pub(crate) fn set_legacy_ids(&mut self, legacy_ids: bool) {
        self.legacy_ids = legacy_ids;
    }

    /// Sets docutils' `document.current_line`.
    pub(crate) fn set_current_line(&mut self, line: Option<usize>) {
        self.current_line = line;
    }

    /// Marks `id` as being built (see [`Node`]'s `building`), or no longer.
    pub(crate) fn set_building(&mut self, id: NodeId, building: bool) {
        if let Some(n) = self.nodes.get_mut(id.index()) {
            n.building = building;
        }
    }

    /// docutils' `setup_child`: a node attached to the document without a
    /// line gets the current line, and one with a line but no source the
    /// current source, with which its line number is reported from then on.
    fn setup_child(&mut self, parent: NodeId, child: NodeId) {
        let unsourced = self.unsourced_lines.contains_key(&child);
        if !unsourced && self.get(child).is_some_and(|n| n.line.get().is_some()) {
            return;
        }
        let mut cur = Some(parent);
        while let Some(id) = cur {
            if self.get(id).is_some_and(|n| n.building) {
                return;
            }
            if id == NodeId::ROOT {
                let line = self.current_line;
                if !unsourced {
                    if let Some(n) = self.nodes.get_mut(child.index()) {
                        n.line = LineNo::new(line);
                    }
                } else if let Some(current) = line
                    && let Some(number) = self.unsourced_lines.remove(&child)
                {
                    // Past the end of the input, docutils has no current
                    // source either.
                    let source = self.locate_line(current).0.map(str::to_owned);
                    let line = self.line_of_source(source, number, self.span_of(child));
                    self.set_line(child, Some(line));
                }
                return;
            }
            cur = self.get(id).and_then(Node::parent);
        }
    }

    /// docutils' `str()` of text node `id`: its text with a NUL before each
    /// escaped character.
    pub(crate) fn escaped_text(&self, id: NodeId) -> Option<&str> {
        self.escaped_texts
            .get(&id)
            .map(String::as_str)
            .or_else(|| self.get(id).and_then(Node::text))
    }

    /// Replaces the text of text node `id` with `escaped`, docutils' `str()`
    /// of a text node (a NUL before each escaped character).
    pub(crate) fn set_escaped_text_only(&mut self, id: NodeId, escaped: String) {
        self.set_text(id, crate::escape::unescape(&escaped));
        if escaped.contains('\0') {
            self.escaped_texts.insert(id, escaped);
        } else {
            self.escaped_texts.remove(&id);
        }
    }

    /// Keeps the text with escapes of text node `id`.
    pub(crate) fn set_escaped_text(&mut self, id: NodeId, escaped: String) {
        self.escaped_texts.insert(id, escaped);
    }

    /// The language the document was parsed with
    /// ([`ParseOptions::language_code`](crate::ParseOptions::language_code)).
    pub fn language_code(&self) -> &str {
        &self.language_code
    }

    /// docutils' label for `key` in the document's language, as writers
    /// generate it: the title of an admonition (`note`, ...) or the name of
    /// a bibliographic field (`author`, ...). Languages docutils does not
    /// have get the English labels.
    ///
    /// ```
    /// let mut opts = rstx_core::ParseOptions::default();
    /// opts.language_code = "de".into();
    /// let doc = rstx_core::parse("text\n", &opts).unwrap();
    /// assert_eq!(doc.label("note"), Some("Bemerkung"));
    /// assert_eq!(doc.label("nonexistent"), None);
    /// ```
    pub fn label(&self, key: &str) -> Option<&'static str> {
        let label = crate::languages::get_language(&self.language_code)
            .0
            .label(key);
        (!label.is_empty()).then_some(label)
    }

    /// Sets the language the document was parsed with.
    pub(crate) fn set_language_code(&mut self, language_code: &str) {
        language_code.clone_into(&mut self.language_code);
    }

    /// How the document's code is highlighted
    /// ([`ParseOptions::syntax_highlight`](crate::ParseOptions::syntax_highlight)).
    /// The HTML writer highlights the code blocks (and the code roles with
    /// a language) of the Sphinx subset when it is not
    /// [`SyntaxHighlight::None`](crate::SyntaxHighlight::None), as Sphinx
    /// highlights them when it writes them.
    pub fn syntax_highlight(&self) -> crate::SyntaxHighlight {
        self.syntax_highlight
    }

    /// Sets how the document's code is highlighted.
    pub(crate) fn set_syntax_highlight(&mut self, syntax_highlight: crate::SyntaxHighlight) {
        self.syntax_highlight = syntax_highlight;
    }

    /// docutils' `languages.get_language(language_code, reporter)`: the
    /// language module for `language_code`. The first call reports the
    /// lookup in detached system messages at `line` (docutils caches the
    /// module, so it reports only once).
    pub(crate) fn language(
        &mut self,
        language_code: &str,
        line: Option<usize>,
    ) -> &'static Language {
        if let Some(language) = self.language {
            return language;
        }
        let (language, messages) = crate::languages::get_language(language_code);
        for (level, message) in messages {
            let _ = self.system_message(level, &message, line, Span::default());
        }
        self.language = Some(language);
        language
    }

    /// The line of messages without a line after parsing.
    pub(crate) fn end_line(&self) -> Option<usize> {
        self.end_line
    }

    /// Sets the line of messages without a line after parsing.
    pub(crate) fn set_end_line(&mut self, line: Option<usize>) {
        self.end_line = line;
    }

    /// A detached copy of `id` and its descendants (docutils' `deepcopy`);
    /// `None` once the node limit is reached.
    pub(crate) fn deep_copy(&mut self, id: NodeId) -> Option<NodeId> {
        let copy = self.copy_node(id)?;
        let mut stack: Vec<(NodeId, NodeId)> = vec![(id, copy)];
        while let Some((orig, new)) = stack.pop() {
            for child in self.children(orig).collect::<Vec<_>>() {
                let child_copy = self.copy_node(child)?;
                self.append_child(new, child_copy);
                stack.push((child, child_copy));
            }
        }
        Some(copy)
    }

    /// A detached copy of `id` without its children (docutils' `copy`).
    pub(crate) fn shallow_copy(&mut self, id: NodeId) -> Option<NodeId> {
        self.copy_node(id)
    }

    /// A detached copy of `id` without its children.
    fn copy_node(&mut self, id: NodeId) -> Option<NodeId> {
        let node = self.get(id)?.clone();
        let bytes = node.text.as_ref().map_or(0, String::len)
            + node
                .attrs
                .iter()
                .map(|a| a.value.stored_bytes())
                .sum::<usize>();
        if !self.fits(1, bytes, node.span) {
            return None;
        }
        let copy = self.new_node(node.kind, node.span)?;
        if let Some(n) = self.nodes.get_mut(copy.index()) {
            n.line = node.line;
            n.text = node.text;
            n.attrs = node.attrs;
        }
        if let Some(raw) = self.raw_sources.get(&id).cloned() {
            self.raw_sources.insert(copy, raw);
        }
        if let Some(escaped) = self.escaped_texts.get(&id).cloned() {
            self.escaped_texts.insert(copy, escaped);
        }
        Some(copy)
    }

    /// Removes `id` from its parent; it stays in the arena, detached.
    pub(crate) fn detach(&mut self, id: NodeId) {
        let Some(parent) = self.get(id).and_then(Node::parent) else {
            return;
        };
        let next = self.get(id).and_then(Node::next_sibling);
        let prev = self.get(id).and_then(|n| n.prev_sibling.get());
        self.link(parent, prev, next);
        if let Some(n) = self.nodes.get_mut(id.index()) {
            n.parent = Link::NONE;
            n.next_sibling = Link::NONE;
            n.prev_sibling = Link::NONE;
        }
        self.former_parents.insert(id, parent);
    }

    /// Makes `next` follow `prev` among the children of `parent` (`None`
    /// standing for the start and the end of the children).
    fn link(&mut self, parent: NodeId, prev: Option<NodeId>, next: Option<NodeId>) {
        match prev.and_then(|p| self.nodes.get_mut(p.index())) {
            Some(prev) => prev.next_sibling = Link::new(next),
            None => {
                if let Some(p) = self.nodes.get_mut(parent.index()) {
                    p.first_child = Link::new(next);
                }
            }
        }
        match next.and_then(|n| self.nodes.get_mut(n.index())) {
            Some(next) => next.prev_sibling = Link::new(prev),
            None => {
                if let Some(p) = self.nodes.get_mut(parent.index()) {
                    p.last_child = Link::new(prev);
                }
            }
        }
    }

    /// docutils' `replace_self`: puts the detached `new` nodes where `old`
    /// is and detaches `old`. The first of them, if an element, takes over
    /// the ids, classes, names and dupnames of `old` (`update_basic_atts`).
    pub(crate) fn replace_self(&mut self, old: NodeId, new: &[NodeId]) {
        if let Some(&first) = new.first()
            && self.get(first).is_some_and(|n| n.kind != NodeKind::Text)
        {
            for name in ["ids", "classes", "names", "dupnames"] {
                for value in self.list_attr(old, name).to_vec() {
                    let list = self.list_attr_mut(first, name);
                    if !list.contains(&value) {
                        list.push(value);
                    }
                }
            }
        }
        let Some(parent) = self.get(old).and_then(Node::parent) else {
            return;
        };
        // Link the new nodes in one pass: they take the place of `old`,
        // which is removed.
        let prev = self.get(old).and_then(|n| n.prev_sibling.get());
        let next = self.get(old).and_then(Node::next_sibling);
        let new: Vec<NodeId> = new
            .iter()
            .copied()
            .filter(|&n| n != NodeId::ROOT && self.get(n).is_some_and(|n| n.parent.get().is_none()))
            .collect();
        let mut link = prev;
        for &node in &new {
            self.link(parent, link, Some(node));
            if let Some(n) = self.nodes.get_mut(node.index()) {
                n.parent = Link::new(Some(parent));
            }
            self.setup_child(parent, node);
            link = Some(node);
        }
        self.link(parent, link, next);
        if let Some(n) = self.nodes.get_mut(old.index()) {
            n.parent = Link::NONE;
            n.next_sibling = Link::NONE;
            n.prev_sibling = Link::NONE;
        }
        self.former_parents.insert(old, parent);
    }

    /// Puts the detached `new` where `old` is, and detaches `old`.
    pub(crate) fn replace(&mut self, old: NodeId, new: NodeId) {
        let Some(parent) = self.get(old).and_then(Node::parent) else {
            return;
        };
        self.insert_before(parent, old, new);
        self.detach(old);
    }

    /// The diagnostics collected while parsing, in source order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Replaces the source with `source`, of which the parsed text was made,
    /// and maps the spans of the nodes and diagnostics through `map` (from
    /// offsets in the parsed text to offsets in `source`), so that they
    /// point into `source`, as `rstx::docstring` does for docstrings. The
    /// line of a diagnostic becomes the line of its mapped span in
    /// `source`.
    pub fn map_source(&mut self, source: String, map: impl Fn(usize) -> usize) {
        let len = source.len();
        let span = |span: Span| {
            let start = map(span.start).min(len);
            Span::new(start, map(span.end).clamp(start, len))
        };
        for node in &mut self.nodes {
            node.span = span(node.span);
        }
        self.line_starts = line_starts(&source);
        self.source = source;
        let diagnostics = std::mem::take(&mut self.diagnostics);
        self.diagnostics = diagnostics
            .into_iter()
            .map(|mut d| {
                d.span = span(d.span);
                if d.line.is_some() && d.source.is_none() {
                    d.line = Some(self.line_col(d.span.start).0);
                }
                d
            })
            .collect();
    }

    /// Converts a byte offset into a 1-based line and a 0-based byte column.
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let line = self.line_starts.partition_point(|&s| s <= offset);
        let start = self
            .line_starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        (line.max(1), offset.saturating_sub(start))
    }

    // ---- building (crate-internal) ----

    /// Creates a detached `pending` node for `pending` (docutils'
    /// `nodes.pending` and `document.note_pending`).
    pub(crate) fn new_pending(&mut self, pending: Pending, span: Span) -> Option<NodeId> {
        let id = self.new_node(NodeKind::Pending, span)?;
        self.pending.insert(id, pending);
        Some(id)
    }

    /// Creates a node that is not attached to the tree yet (see
    /// [`Document::append_child`]).
    ///
    /// Returns `None` once the node limit is reached; the first time that
    /// happens a severe diagnostic is recorded.
    pub(crate) fn new_node(&mut self, kind: NodeKind, span: Span) -> Option<NodeId> {
        if !self.fits(1, 0, span) {
            return None;
        }
        // `u32::MAX` is not an id: a `Link` stores it for no node.
        let id = NodeId(
            u32::try_from(self.nodes.len())
                .ok()
                .filter(|&i| i != u32::MAX)?,
        );
        if let Some(made) = self.kinds_made.get_mut(kind as usize) {
            *made = true;
        }
        self.nodes.push(Node {
            kind,
            parent: Link::NONE,
            first_child: Link::NONE,
            last_child: Link::NONE,
            next_sibling: Link::NONE,
            prev_sibling: Link::NONE,
            span,
            line: LineNo::NONE,
            building: false,
            text: None,
            attrs: Vec::new(),
        });
        Some(id)
    }

    /// Adds a node as the last child of `parent`.
    ///
    /// Returns `None` once the node limit is reached (see [`Document::new_node`]).
    pub(crate) fn append(&mut self, parent: NodeId, kind: NodeKind, span: Span) -> Option<NodeId> {
        let id = self.new_node(kind, span)?;
        self.append_child(parent, id);
        Some(id)
    }

    /// Inserts the detached node `child` into `parent` before its child
    /// `next`; appends it if `next` is not a child of `parent`.
    pub(crate) fn insert_before(&mut self, parent: NodeId, next: NodeId, child: NodeId) {
        if self.get(next).and_then(Node::parent) != Some(parent) {
            self.append_child(parent, child);
            return;
        }
        if child == NodeId::ROOT || self.get(child).is_none_or(|c| c.parent.get().is_some()) {
            return;
        }
        let prev = self.get(next).and_then(|n| n.prev_sibling.get());
        self.link(parent, prev, Some(child));
        self.link(parent, Some(child), Some(next));
        if let Some(c) = self.nodes.get_mut(child.index()) {
            c.parent = Link::new(Some(parent));
        }
        self.setup_child(parent, child);
    }

    /// Attaches the detached node `child` as the last child of `parent`.
    ///
    /// Does nothing if `child` is the root, already has a parent, or either id
    /// is invalid.
    pub(crate) fn append_child(&mut self, parent: NodeId, child: NodeId) {
        if child == NodeId::ROOT
            || parent == child
            || self.get(parent).is_none()
            || self.get(child).is_none_or(|c| c.parent.get().is_some())
        {
            return;
        }
        let prev_last = self
            .nodes
            .get(parent.index())
            .and_then(|p| p.last_child.get());
        self.link(parent, prev_last, Some(child));
        self.link(parent, Some(child), None);
        if let Some(c) = self.nodes.get_mut(child.index()) {
            c.parent = Link::new(Some(parent));
        }
        self.setup_child(parent, child);
    }

    /// Creates a detached text node.
    pub(crate) fn new_text(&mut self, text: String, span: Span) -> Option<NodeId> {
        if !self.fits(1, text.len(), span) {
            return None;
        }
        let id = self.new_node(NodeKind::Text, span)?;
        if let Some(n) = self.nodes.get_mut(id.index()) {
            n.text = Some(text);
        }
        Some(id)
    }

    /// Replaces the text of text node `id`.
    pub(crate) fn set_text(&mut self, id: NodeId, text: String) {
        if !self.fits(0, text.len(), self.span_of(id)) {
            return;
        }
        if let Some(n) = self.nodes.get_mut(id.index()) {
            n.text = Some(text);
        }
    }

    /// Adds a text node as the last child of `parent`.
    pub(crate) fn append_text(
        &mut self,
        parent: NodeId,
        text: String,
        span: Span,
    ) -> Option<NodeId> {
        let id = self.new_text(text, span)?;
        self.append_child(parent, id);
        Some(id)
    }

    /// Detaches all children of `id` and returns them in order.
    pub(crate) fn take_children(&mut self, id: NodeId) -> Vec<NodeId> {
        let children: Vec<NodeId> = self.children(id).collect();
        for c in &children {
            if let Some(n) = self.nodes.get_mut(c.index()) {
                n.parent = Link::NONE;
                n.next_sibling = Link::NONE;
                n.prev_sibling = Link::NONE;
            }
            self.former_parents.insert(*c, id);
        }
        if let Some(n) = self.nodes.get_mut(id.index()) {
            n.first_child = Link::NONE;
            n.last_child = Link::NONE;
        }
        children
    }

    /// Sets attribute `name` of `id`, replacing an existing value.
    pub(crate) fn set_attr(&mut self, id: NodeId, name: &str, value: AttrValue) {
        if !self.fits(0, value.stored_bytes(), self.span_of(id)) {
            return;
        }
        let Some(node) = self.nodes.get_mut(id.index()) else {
            return;
        };
        if let Some(attr) = node.attrs.iter_mut().find(|a| a.name == name) {
            attr.value = value;
        } else {
            node.attrs.push(Attr {
                name: name.into(),
                value,
            });
        }
    }

    /// Removes attribute `name` of `id`, if it has one.
    pub(crate) fn remove_attr(&mut self, id: NodeId, name: &str) {
        if let Some(node) = self.nodes.get_mut(id.index()) {
            node.attrs.retain(|a| a.name != name);
        }
    }

    /// Creates a detached `system_message` node like docutils'
    /// `Reporter.system_message()`: attributes `level`, `type`, `source` and
    /// (if known) `line`, and a paragraph child with `message`. Also records
    /// the message as a [`Diagnostic`].
    /// Records a diagnostic that is not a system message in the tree.
    pub(crate) fn diagnostic(
        &mut self,
        level: Level,
        message: &str,
        line: Option<usize>,
        span: Span,
    ) {
        let (source, line) = match line.map(|l| self.locate_line(l)) {
            Some((source, line)) => (source.map(str::to_owned), Some(line)),
            None => (None, None),
        };
        self.diagnostics.push(Diagnostic {
            level,
            message: message.into(),
            span,
            line,
            source,
        });
    }

    pub(crate) fn system_message(
        &mut self,
        level: Level,
        message: &str,
        line: Option<usize>,
        span: Span,
    ) -> Option<NodeId> {
        let msg = self.new_node(NodeKind::SystemMessage, span)?;
        self.set_attr(msg, "level", AttrValue::Int(level as i64));
        self.set_attr(msg, "type", AttrValue::Str(level.as_str().into()));
        let (source, line) = match line.map(|l| self.locate_line(l)) {
            Some((source, line)) => (source.map(str::to_owned), Some(line)),
            None => (None, None),
        };
        let name = source.clone().unwrap_or_else(|| self.source_name.clone());
        self.set_attr(msg, "source", AttrValue::Str(name));
        if let Some(line) = line {
            self.set_attr(
                msg,
                "line",
                AttrValue::Int(i64::try_from(line).unwrap_or(i64::MAX)),
            );
        }
        self.messages.push(msg);
        let para = self.append(msg, NodeKind::Paragraph, span)?;
        self.append_text(para, message.into(), span)?;
        self.message_diagnostics.insert(msg, self.diagnostics.len());
        self.diagnostics.push(Diagnostic {
            level,
            message: message.into(),
            span,
            line,
            source,
        });
        Some(msg)
    }

    /// Sets the span of node `id` and its descendants; for a system
    /// message, also of its diagnostic.
    pub(crate) fn set_span_deep(&mut self, id: NodeId, span: Span) {
        // Most nodes are leaves (text): no stack needed.
        if let Some(n) = self.nodes.get_mut(id.index())
            && n.first_child.get().is_none()
            && n.kind != NodeKind::SystemMessage
        {
            n.span = span;
            return;
        }
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            let Some(n) = self.nodes.get_mut(node.index()) else {
                continue;
            };
            n.span = span;
            if n.kind == NodeKind::SystemMessage
                && let Some(&i) = self.message_diagnostics.get(&node)
                && let Some(d) = self.diagnostics.get_mut(i)
            {
                d.span = span;
            }
            stack.extend(self.children(node));
        }
    }

    /// Registers inserted text: internal line offsets from `first` on are
    /// lines of `source`, starting with line number `line`; `span` is the
    /// directive that inserted them. Offsets must increase from call to
    /// call.
    pub(crate) fn add_line_source(
        &mut self,
        first: usize,
        line: usize,
        source: String,
        span: Span,
    ) {
        self.line_sources.push(LineSource {
            first,
            line,
            source: Some(source),
            span,
        });
    }

    /// Reserves `count` internal line offsets, followed by a gap, and
    /// returns the first. The document's own lines take the first ones;
    /// inserted text takes later ones, so that offsets increase.
    pub(crate) fn reserve_lines(&mut self, count: usize) -> usize {
        let first = self.next_line_offset;
        self.next_line_offset = first
            .saturating_add(count)
            .saturating_add(crate::block::LINE_OFFSET_GAP);
        first
    }

    /// An internal line number that stands for line `line` of `source`
    /// (`None`: the document itself), whatever the lines around it are;
    /// `span` is what the line is reported at.
    pub(crate) fn line_of_source(
        &mut self,
        source: Option<String>,
        line: usize,
        span: Span,
    ) -> usize {
        let first = self.reserve_lines(1);
        self.line_sources.push(LineSource {
            first,
            line,
            source,
            span,
        });
        first + 1
    }

    /// Sets the line of `id` as docutils does for nodes without a source:
    /// `number` is docutils' line number, and `line` the internal line
    /// number of the line of the root state machine's input it stands for
    /// (`None`: there is none).
    pub(crate) fn set_unsourced_line(&mut self, id: NodeId, number: usize, line: Option<usize>) {
        let span = self.span_of(id);
        // docutils' reporter takes a number past the end of the input for
        // a line of the document.
        let line = line.unwrap_or_else(|| self.line_of_source(None, number, span));
        self.set_line(id, Some(line));
        self.unsourced_lines.insert(id, number);
    }

    /// The inserted run of lines that internal line number `line` (1-based)
    /// belongs to.
    fn line_source(&self, line: usize) -> Option<&LineSource> {
        let offset = line.saturating_sub(1);
        let i = self.line_sources.partition_point(|s| s.first <= offset);
        self.line_sources.get(i.checked_sub(1)?)
    }

    /// The source and line number of internal line number `line` (1-based);
    /// `None` for the document itself.
    pub(crate) fn locate_line(&self, line: usize) -> (Option<&str>, usize) {
        match self.line_source(line) {
            Some(s) => (
                s.source.as_deref(),
                s.line + (line.saturating_sub(1) - s.first),
            ),
            None => (None, line),
        }
    }

    /// The span of the directive that inserted internal line number `line`,
    /// if it is an inserted line.
    pub(crate) fn inserted_line_span(&self, line: usize) -> Option<Span> {
        self.line_source(line).map(|s| s.span)
    }

    /// The value of list attribute `name` (empty if unset).
    pub(crate) fn list_attr(&self, id: NodeId, name: &str) -> &[String] {
        match self.get(id).and_then(|n| n.attr(name)) {
            Some(AttrValue::List(v)) => v,
            _ => &[],
        }
    }

    /// List attribute `name`, created empty if unset (or not a list).
    pub(crate) fn list_attr_mut(&mut self, id: NodeId, name: &str) -> &mut Vec<String> {
        if !matches!(
            self.get(id).and_then(|n| n.attr(name)),
            Some(AttrValue::List(_))
        ) {
            self.set_attr(id, name, AttrValue::List(Vec::new()));
        }
        let attr = self
            .nodes
            .get_mut(id.index())
            .and_then(|n| n.attrs.iter_mut().find(|a| a.name == name));
        if let Some(Attr {
            value: AttrValue::List(v),
            ..
        }) = attr
        {
            return v;
        }
        // Only reachable for an invalid id: hand out a scratch list.
        self.scratch.clear();
        &mut self.scratch
    }

    /// The value of string attribute `name`.
    pub(crate) fn str_attr(&self, id: NodeId, name: &str) -> Option<&str> {
        match self.get(id)?.attr(name)? {
            AttrValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Sets docutils' internal `line` of `id`.
    pub(crate) fn set_line(&mut self, id: NodeId, line: Option<usize>) {
        if let Some(n) = self.nodes.get_mut(id.index()) {
            n.line = LineNo::new(line);
        }
    }

    /// docutils' `get_source_line`: the line of `id` or its closest ancestor
    /// that has one.
    pub(crate) fn source_line_of(&self, id: NodeId) -> Option<usize> {
        let mut cur = Some(id);
        // Former parents can form a cycle; no path is longer than the arena.
        let mut steps = self.nodes.len();
        while let Some(node) = cur.and_then(|c| self.get(c)) {
            if let Some(line) = node.line.get() {
                return Some(line);
            }
            steps = steps.checked_sub(1)?;
            cur = node
                .parent
                .get()
                .or_else(|| cur.and_then(|c| self.former_parents.get(&c).copied()));
        }
        None
    }

    /// The text content of `id`: its text nodes concatenated in document
    /// order (docutils' `astext()` of a text element).
    pub(crate) fn astext(&self, id: NodeId) -> String {
        let mut out = String::new();
        let mut stack: Vec<NodeId> = vec![id];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.get(cur) else {
                continue;
            };
            if let Some(text) = node.text() {
                out.push_str(text);
            }
            let children: Vec<NodeId> = self.children(cur).collect();
            stack.extend(children.into_iter().rev());
        }
        out
    }

    /// The span of `id` (empty for an invalid id).
    pub(crate) fn span_of(&self, id: NodeId) -> Span {
        self.get(id).map(Node::span).unwrap_or_default()
    }

    pub(crate) fn names(&self) -> &Registry {
        &self.names
    }

    pub(crate) fn names_mut(&mut self) -> &mut Registry {
        &mut self.names
    }

    /// `true` once [`Limits::max_nodes`](crate::Limits::max_nodes) was hit.
    pub(crate) fn node_limit_hit(&self) -> bool {
        self.node_limit_hit
    }
}

/// Iterator over the children of a node.
#[derive(Debug, Clone)]
pub struct Children<'a> {
    doc: &'a Document,
    next: Option<NodeId>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let id = self.next?;
        self.next = self.doc.get(id).and_then(Node::next_sibling);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_starts_after_each_newline() {
        let texts = [
            "",
            "\n",
            "a\nb",
            "\n\u{0b}\n\u{0b}\u{0b}\n\n\u{8a}\u{0a}\u{1a}\n",
            "0123456\n89abcdef\n\n\n\n\n\n\n\n\nxyz\n",
            "\u{0b}\u{0b}\u{0b}\u{0b}\u{0b}\u{0b}\u{0b}\n\u{0b}\n\u{8b}",
        ];
        for text in texts {
            let expected: Vec<usize> = std::iter::once(0)
                .chain(
                    text.bytes()
                        .enumerate()
                        .filter(|&(_, b)| b == b'\n')
                        .map(|(i, _)| i + 1),
                )
                .collect();
            assert_eq!(line_starts(text), expected, "{text:?}");
        }
    }

    /// Checks that the links of the attached nodes agree with each other.
    fn assert_links(doc: &Document) {
        let mut stack = vec![NodeId::ROOT];
        while let Some(parent) = stack.pop() {
            let children: Vec<NodeId> = doc.children(parent).collect();
            let node = doc.get(parent).unwrap();
            assert_eq!(node.first_child(), children.first().copied());
            assert_eq!(node.last_child(), children.last().copied());
            for (i, &child) in children.iter().enumerate() {
                let c = doc.get(child).unwrap();
                assert_eq!(c.parent(), Some(parent));
                let prev = i.checked_sub(1).and_then(|i| children.get(i)).copied();
                assert_eq!(c.prev_sibling(), prev, "previous sibling of {child:?}");
            }
            stack.extend(children);
        }
    }

    #[test]
    fn sibling_links_stay_consistent() {
        let mut doc = Document::new("abc".into(), "<string>", 100);
        let span = Span::new(0, 1);
        let ids: Vec<NodeId> = (0..5)
            .map(|_| doc.append(NodeId::ROOT, NodeKind::Paragraph, span).unwrap())
            .collect();
        assert_links(&doc);
        doc.detach(ids[0]);
        doc.detach(ids[4]);
        doc.detach(ids[2]);
        assert_links(&doc);
        let new = doc.new_node(NodeKind::Comment, span).unwrap();
        doc.insert_before(NodeId::ROOT, ids[1], new);
        assert_links(&doc);
        let a = doc.new_node(NodeKind::Comment, span).unwrap();
        let b = doc.new_node(NodeKind::Comment, span).unwrap();
        doc.replace_self(ids[3], &[a, b]);
        assert_links(&doc);
        doc.replace_self(new, &[]);
        assert_links(&doc);
        assert_eq!(
            doc.children(NodeId::ROOT).collect::<Vec<_>>(),
            [ids[1], a, b]
        );
        let taken = doc.take_children(NodeId::ROOT);
        assert_eq!(taken, [ids[1], a, b]);
        for id in taken {
            doc.append_child(ids[0], id);
        }
        doc.append_child(NodeId::ROOT, ids[0]);
        assert_links(&doc);
    }

    #[test]
    fn transforms_keep_sibling_links() {
        let src = "\
|s| and |t| and *x* ref_ and [1]_ and `unknown`_

.. |s| replace:: *sub* |t|
.. |t| replace:: tee
.. _ref: https://example.org
.. [1] note
.. comment

.. note:: A note.

:info: |s|
";
        let opts = crate::ParseOptions {
            strip_comments: true,
            ..Default::default()
        };
        let doc = crate::parse(src, &opts).unwrap();
        assert_links(&doc);
    }

    #[test]
    fn kind_names_are_unique() {
        let mut names: Vec<_> = NodeKind::ALL.iter().map(|k| k.name()).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len());
    }

    #[test]
    fn append_links_siblings_and_respects_limit() {
        let mut doc = Document::new("abc".into(), "<string>", 3);
        let a = doc.append(NodeId::ROOT, NodeKind::Paragraph, Span::new(0, 1));
        let b = doc.append(NodeId::ROOT, NodeKind::Paragraph, Span::new(1, 2));
        assert!(a.is_some() && b.is_some());
        assert_eq!(
            doc.children(NodeId::ROOT).collect::<Vec<_>>(),
            vec![a.unwrap(), b.unwrap()]
        );
        assert!(
            doc.append(NodeId::ROOT, NodeKind::Paragraph, Span::new(2, 3))
                .is_none()
        );
        assert_eq!(doc.diagnostics().len(), 1);
        assert!(doc.get(NodeId::from_u32(99)).is_none());
        assert_eq!(doc.children(NodeId::from_u32(99)).count(), 0);
    }

    #[test]
    fn insert_before_links_siblings() {
        let mut doc = Document::new("abc".into(), "<string>", 10);
        let span = Span::new(0, 1);
        let b = doc.append(NodeId::ROOT, NodeKind::Paragraph, span).unwrap();
        let a = doc.new_node(NodeKind::Title, span).unwrap();
        doc.insert_before(NodeId::ROOT, b, a);
        let c = doc.new_node(NodeKind::Comment, span).unwrap();
        doc.insert_before(NodeId::ROOT, b, c);
        let d = doc.new_node(NodeKind::Comment, span).unwrap();
        // `a` is not a child of `b`: appended to the root instead.
        doc.insert_before(b, a, d);
        assert_eq!(doc.children(NodeId::ROOT).collect::<Vec<_>>(), [a, c, b]);
        assert_eq!(doc.children(b).collect::<Vec<_>>(), [d]);
        assert_eq!(doc.get(NodeId::ROOT).unwrap().last_child(), Some(b));
    }

    #[test]
    fn line_sources() {
        let mut doc = Document::new("abc".into(), "<string>", 10);
        doc.add_line_source(100, 0, "padding".into(), Span::new(1, 2));
        doc.add_line_source(101, 1, "a.rst".into(), Span::new(1, 2));
        assert_eq!(doc.locate_line(5), (None, 5));
        assert_eq!(doc.locate_line(101), (Some("padding"), 0));
        assert_eq!(doc.locate_line(102), (Some("a.rst"), 1));
        assert_eq!(doc.locate_line(110), (Some("a.rst"), 9));
    }

    #[test]
    fn detach_and_replace() {
        let mut doc = Document::new("abc".into(), "<string>", 10);
        let span = Span::new(0, 1);
        let a = doc.append(NodeId::ROOT, NodeKind::Paragraph, span).unwrap();
        let b = doc.append(NodeId::ROOT, NodeKind::Paragraph, span).unwrap();
        let c = doc.append(NodeId::ROOT, NodeKind::Paragraph, span).unwrap();
        doc.detach(c);
        assert_eq!(doc.children(NodeId::ROOT).collect::<Vec<_>>(), [a, b]);
        assert_eq!(doc.get(NodeId::ROOT).unwrap().last_child(), Some(b));
        doc.detach(a);
        assert_eq!(doc.children(NodeId::ROOT).collect::<Vec<_>>(), [b]);
        let t = doc.new_text("t".into(), span).unwrap();
        doc.replace(b, t);
        assert_eq!(doc.children(NodeId::ROOT).collect::<Vec<_>>(), [t]);
        assert_eq!(doc.get(NodeId::ROOT).unwrap().last_child(), Some(t));
        assert!(doc.get(b).unwrap().parent().is_none());
        // Several nodes, in the middle and at the end, and none.
        let last = doc.append(NodeId::ROOT, NodeKind::Comment, span).unwrap();
        let first_new = doc.new_node(NodeKind::Comment, span).unwrap();
        let second_new = doc.new_node(NodeKind::Comment, span).unwrap();
        doc.replace_self(t, &[first_new, second_new]);
        let children: Vec<_> = doc.children(NodeId::ROOT).collect();
        assert_eq!(children, [first_new, second_new, last]);
        doc.replace_self(last, &[]);
        let children: Vec<_> = doc.children(NodeId::ROOT).collect();
        assert_eq!(children, [first_new, second_new]);
        assert_eq!(
            doc.get(NodeId::ROOT).unwrap().last_child(),
            Some(second_new)
        );
    }

    #[test]
    fn deep_copies() {
        let mut doc = Document::new("abc".into(), "<string>", 20);
        let span = Span::new(0, 1);
        let p = doc.append(NodeId::ROOT, NodeKind::Paragraph, span).unwrap();
        doc.set_attr(p, "classes", AttrValue::List(vec!["x".into()]));
        doc.append_text(p, "a".into(), span).unwrap();
        let e = doc.append(p, NodeKind::Emphasis, span).unwrap();
        doc.append_text(e, "b".into(), span).unwrap();
        let copy = doc.deep_copy(p).unwrap();
        assert!(doc.get(copy).unwrap().parent().is_none());
        assert_eq!(doc.astext(copy), "ab");
        assert_eq!(doc.list_attr(copy, "classes"), ["x"]);
        assert_ne!(doc.children(copy).nth(1), Some(e));
        assert_eq!(doc.children(NodeId::ROOT).count(), 1);
    }

    #[test]
    fn line_col() {
        let doc = Document::new("ab\ncd\n".into(), "<string>", 10);
        assert_eq!(doc.line_col(0), (1, 0));
        assert_eq!(doc.line_col(4), (2, 1));
        assert_eq!(doc.line_col(6), (3, 0));
    }
}
