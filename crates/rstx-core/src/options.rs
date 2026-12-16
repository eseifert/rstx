// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parser options and resource limits.
//!
//! All defaults are chosen to be safe for untrusted input: file insertion and
//! `raw` are disabled, and every resource has an upper bound.

use crate::diagnostics::Level;

/// Which directive and role set is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Dialect {
    /// Plain docutils reStructuredText.
    #[default]
    Docutils,
    /// docutils plus the single-document Sphinx subset, whose directives,
    /// roles and transforms the `rstx` crate adds (with its `sphinx`
    /// feature, on by default). `rstx_core`'s own parse functions, and
    /// `rstx` without the feature, parse like [`Dialect::Docutils`].
    SphinxSubset,
}

/// docutils' `syntax_highlight` setting: how code is highlighted.
///
/// With `Long` or `Short`, the `code` directive and role split code into
/// tokens with the lexers of rubricator (Pygments' lexers compiled to Rust),
/// as docutils does with Pygments: each token becomes an `inline` element
/// with the classes of its Pygments token type. Code in a language that
/// Pygments does not know is reported, as docutils reports it; code in a
/// language that Pygments knows but rubricator has no lexer for, or that
/// the build leaves out (all are built in with the feature `all-lexers`),
/// stays plain text. Without the feature `highlighting` (on by default in
/// the `rstx` crate), there are no lexers: code in a language is reported
/// as docutils reports it without Pygments, and the Sphinx subset's code
/// stays plain without warnings. rstx's default is `None`, which leaves code
/// plain (docutils' is `Long`).
///
/// In [`Dialect::SphinxSubset`], Sphinx's code blocks (`code-block`,
/// `sourcecode`, Sphinx's `code` and literal blocks, in the language of
/// the last `highlight` directive or `default`) and code roles with a
/// language stay plain in the tree, as in Sphinx, and the HTML writer
/// highlights them as Sphinx does with Pygments when this is `Long` or
/// `Short`. It always writes Pygments' short classes there (`kn`), which
/// Sphinx writes and Sphinx's and Pygments' style sheets use, so both
/// values mean the same for these. The warnings Sphinx logs about unknown
/// languages and code that its lexer does not accept are then diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SyntaxHighlight {
    /// Long token class names (docutils' default), such as `keyword
    /// constant`.
    Long,
    /// Short token class names, as Pygments' HTML formatter writes them,
    /// such as `kc`.
    Short,
    /// No highlighting (rstx's default).
    #[default]
    None,
}

/// docutils' `smart_quotes` setting: whether the transforms replace ASCII
/// quotation marks, `--`, `---` and `...` with typographic characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SmartQuotes {
    /// Keep the ASCII characters (docutils' default).
    #[default]
    Off,
    /// Use the quotation marks of the text's language.
    On,
    /// Use the language's alternative quotation marks (docutils' `alt`).
    Alternative,
}

/// Where the section titles of a table of contents link back to (docutils'
/// `toc_backlinks`), unless the `contents` directive's `backlinks` option
/// says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum TocBacklinks {
    /// To the title's entry in the table of contents (docutils' default).
    #[default]
    Entry,
    /// To the table of contents.
    Top,
    /// Nowhere.
    None,
}

/// Upper bounds on resources the parser may use.
///
/// Exceeding a limit never panics: the parser stops descending or expanding and
/// reports a diagnostic, or rejects the input up front (see [`crate::InputError`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// Maximum input size in bytes: of the document and the files its
    /// directives read (`include`, also the standard files such as
    /// `<isonum.txt>`, `raw` and `csv-table`) together. A file that would
    /// exceed it is not used, with an error.
    pub max_input_bytes: usize,
    /// Maximum nesting depth of body elements (block quotes, lists,
    /// directives, line blocks, ...), counted through documents that
    /// `include` parses separately (with a `parser` option) too. It also
    /// bounds the depth of the document tree, to a few times this number,
    /// for consumers that walk it recursively.
    pub max_nesting_depth: u32,
    /// Maximum number of nodes in one document, 2 million by default. Every
    /// 256 bytes of the text and attribute values of the nodes count as a
    /// node too, so text that transforms copy (such as the URL of a target
    /// into each reference to it) is bounded as well. A node takes 250 to
    /// 450 bytes of memory, so the default allows about 0.5 to 0.9 GB: the
    /// documentation of `CPython`, Linux, Sphinx and docutils needs at most
    /// 17,000 per document, and 2 million is about 15 MB of such text. See
    /// also [`Limits::max_nodes_per_input_byte`].
    pub max_nodes: u32,
    /// Maximum number of nodes per byte of input (the document and the
    /// files directives read), 2 by default, but at least 100,000 nodes in
    /// all; 0 turns this limit off. Documents of 25 KB or more in the
    /// documentation of `CPython`, Linux, Sphinx and docutils need at most
    /// 0.2 per byte, but transforms can make many more, such as a table of
    /// contents of all sections for each of many `contents` directives:
    /// this keeps a small document from taking gigabytes of memory.
    pub max_nodes_per_input_byte: u32,
    /// Maximum depth of substitution references in the expansions of other
    /// substitution references; deeper ones become errors. This also ends
    /// expansions that go round in circles.
    pub max_substitution_depth: u32,
    /// Maximum total number of bytes produced by substitution expansion.
    pub max_substitution_bytes: usize,
    /// Maximum depth of nested `include` directives.
    pub max_include_depth: u32,
    /// Maximum number of cells in one table.
    pub max_table_cells: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_nesting_depth: 128,
            max_nodes: 2_000_000,
            max_nodes_per_input_byte: 2,
            max_substitution_depth: 16,
            max_substitution_bytes: 16 * 1024 * 1024,
            max_include_depth: 8,
            max_table_cells: 1_000_000,
        }
    }
}

/// Options controlling a single parse.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParseOptions {
    /// Active directive/role set.
    pub dialect: Dialect,
    /// Resource limits.
    pub limits: Limits,
    /// Column width of a tab stop (docutils `tab_width`, default 8).
    pub tab_width: u32,
    /// Allow directives that read files (docutils `file_insertion_enabled`).
    /// Even when enabled, files are only read through a host-supplied resolver.
    pub file_insertion_enabled: bool,
    /// Allow the `raw` directive and role (docutils `raw_enabled`).
    pub raw_enabled: bool,
    /// Replace invalid UTF-8 with U+FFFD instead of rejecting the input.
    pub lossy_utf8: bool,
    /// Ignore a byte order mark at the start of the input. Off by default,
    /// like docutils 0.23 (default input encoding `utf-8`), which keeps it as
    /// text unless the input encoding is `utf-8-sig`.
    pub strip_bom: bool,
    /// The time the `date` directive formats, in seconds since the Unix
    /// epoch; it is formatted as UTC (hosts that want local time add their
    /// UTC offset). The parser reads no clock, so without a time the
    /// directive reports an error. docutils uses the current local time.
    pub date: Option<i64>,
    /// Value of the document's `source` attribute.
    pub source_name: String,
    /// docutils' `smart_quotes` (see [`SmartQuotes`]). The language of a
    /// text is the one of a `language-*` class of its element or an
    /// ancestor, or else `language_code`.
    pub smart_quotes: SmartQuotes,
    /// docutils' `smartquotes_locales`: quotation marks for languages
    /// (opening and closing primary, then secondary quotes), which take
    /// precedence over docutils' table. Language tags are lowercase, with
    /// `-` between subtags, such as `de-ch`.
    pub smartquotes_locales: Vec<(String, [String; 4])>,
    /// docutils' `syntax_highlight` (see [`SyntaxHighlight`]).
    pub syntax_highlight: SyntaxHighlight,
    /// docutils' `language_code` (default `en`): the BCP 47 tag of the
    /// document's language, which selects the localised directive and role
    /// names, bibliographic field names and generated labels (such as the
    /// title of a table of contents). An unsupported language falls back
    /// to English, with a warning.
    pub language_code: String,
    /// docutils' `line_length_limit` (default 10 000): a document with a
    /// longer line (in characters, tabs expanded) is not parsed, only an
    /// error reported; the limit also applies to included files and the
    /// text of substitution definitions.
    pub line_length_limit: usize,
    /// docutils' `doctitle_xform` (default on): the title of a lone
    /// top-level section becomes the document title.
    pub doctitle_xform: bool,
    /// docutils' `docinfo_xform` (default on): a field list at the start
    /// becomes the bibliographic information.
    pub docinfo_xform: bool,
    /// docutils' `sectsubtitle_xform` (default off, as in docutils'
    /// standalone reader): the title of a section's lone subsection becomes
    /// its subtitle.
    pub sectsubtitle_xform: bool,
    /// docutils' `strip_comments` (default off): the transforms remove
    /// comments.
    pub strip_comments: bool,
    /// docutils' `toc_backlinks`: where section titles link back to from a
    /// table of contents (default: its entries).
    pub toc_backlinks: TocBacklinks,
    /// Leave tables of contents to the writer (docutils' `use_latex_toc`,
    /// which its LaTeX writer sets; default off): a `contents` topic keeps
    /// its `pending` node with the directive's options instead of the list
    /// of sections. The LaTeX writer ([`rstx::latex`]) then writes
    /// `\tableofcontents`.
    ///
    /// [`rstx::latex`]: https://docs.rs/rstx/latest/rstx/latex/
    pub toc_by_writer: bool,
    /// Leave section numbers to the writer (docutils' `sectnum_xform` off;
    /// default off): the `sectnum` directive numbers no titles, and the
    /// LaTeX writer ([`rstx::latex`]) has LaTeX number the sections instead,
    /// with the directive's `depth` and `start`.
    ///
    /// [`rstx::latex`]: https://docs.rs/rstx/latest/rstx/latex/
    pub sectnum_by_writer: bool,
    /// Leave citation references without a citation to the writer (docutils'
    /// `use_bibtex`, which its LaTeX writer reads; default off): they are
    /// not reported as unknown, and the LaTeX writer ([`rstx::latex`])
    /// cites them from a BibTeX database.
    ///
    /// [`rstx::latex`]: https://docs.rs/rstx/latest/rstx/latex/
    pub citations_by_writer: bool,
    /// docutils' `trim_footnote_reference_space` (default off): the
    /// whitespace before footnote references is removed, as docutils' LaTeX
    /// writer and superscript footnote references want.
    pub trim_footnote_reference_space: bool,
    /// docutils' `strip_elements_with_classes`: the transforms remove
    /// elements with any of these classes.
    pub strip_elements_with_classes: Vec<String>,
    /// docutils' `strip_classes`: the transforms remove these classes.
    pub strip_classes: Vec<String>,
    /// docutils' `legacy_ids` (default on): implicit targets such as
    /// sections get ids while parsing. Without it, explicit targets get the
    /// ids that match their names first, and sections get theirs from the
    /// `SectionIDs` transform.
    pub legacy_ids: bool,
    /// Sphinx's tags, against which the Sphinx subset's `only` directive
    /// evaluates its expression, such as `html`. `None` (the default)
    /// keeps the content of every `only`, with an info diagnostic.
    pub tags: Option<Vec<String>>,
    /// Sphinx's `keep_warnings` (default off): with the Sphinx subset,
    /// system messages stay in the document, as with docutils alone.
    /// Without it, the subset removes them as Sphinx does; they remain
    /// [`crate::Document::diagnostics`] either way.
    pub keep_warnings: bool,
    /// The role of interpreted text without one at the start of the
    /// document (Sphinx's `default_role` setting), such as `literal` or
    /// `py:obj`, looked up by its English name; `None` (the default) keeps
    /// docutils' `title-reference`. An unknown role is a warning
    /// diagnostic. The `default-role` directive changes it.
    pub default_role: Option<String>,
    /// docutils' `auto_id_prefix` (default `%`): the prefix of the ids
    /// made for elements without a name. A `%` at its end stands for the
    /// element's tag name and a hyphen (as in `figure-1`); Sphinx uses `id`
    /// (as in `id1`).
    pub auto_id_prefix: String,
    /// The lowest level of system messages kept in the document: docutils'
    /// `report_level`, 0 to 4 for the [`Level`]s, 5 for none. Default 2
    /// (warnings). The transforms remove lower ones; [`crate::Document::diagnostics`]
    /// keeps them all.
    pub report_level: u8,
    /// Run the standard transforms after parsing (on by default). Turning
    /// this off gives the raw parser output, like docutils' `Parser.parse()`
    /// without a publisher, which is mainly useful for testing and debugging.
    pub apply_transforms: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            dialect: Dialect::default(),
            limits: Limits::default(),
            tab_width: 8,
            file_insertion_enabled: false,
            raw_enabled: false,
            lossy_utf8: false,
            strip_bom: false,
            date: None,
            legacy_ids: true,
            auto_id_prefix: String::from("%"),
            tags: None,
            keep_warnings: false,
            default_role: None,
            line_length_limit: 10_000,
            strip_comments: false,
            trim_footnote_reference_space: false,
            strip_elements_with_classes: Vec::new(),
            strip_classes: Vec::new(),
            doctitle_xform: true,
            sectsubtitle_xform: false,
            docinfo_xform: true,
            report_level: Level::Warning as u8,
            source_name: String::from("<string>"),
            language_code: String::from("en"),
            syntax_highlight: SyntaxHighlight::default(),
            smart_quotes: SmartQuotes::default(),
            toc_backlinks: TocBacklinks::default(),
            toc_by_writer: false,
            sectnum_by_writer: false,
            citations_by_writer: false,
            smartquotes_locales: Vec::new(),
            apply_transforms: true,
        }
    }
}
