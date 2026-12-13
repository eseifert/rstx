// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Core reStructuredText parser of [rstx](https://crates.io/crates/rstx).
//!
//! This crate is an implementation detail of the `rstx` crate, released with
//! it in lockstep: its API may change in any release. Depend on `rstx`,
//! which re-exports what is stable.
//!
//! ```
//! use rstx_core::{parse, ParseOptions, NodeKind};
//!
//! let doc = parse("Hello, *world*!\n", &ParseOptions::default()).unwrap();
//! let first = doc.children(doc.root()).next().unwrap();
//! assert_eq!(doc.get(first).unwrap().kind(), NodeKind::Paragraph);
//! ```
//!
//! This crate contains no `unsafe` code and performs no I/O: files that
//! directives read come from the host's [`FileResolver`].

pub mod catalog;
pub mod diagnostics;
pub mod extension;
pub mod hash;
pub mod host;
pub mod options;
pub mod pending;
pub mod tree;

mod block;
mod csv;
mod encodings;
mod escape;
mod highlight;
mod inline;
mod language_tables;
mod languages;
mod lines;
mod names;
mod py;
#[cfg(feature = "serde")]
mod serialize;
mod smartquotes;
mod std_includes;
mod strftime;
mod transforms;
mod unicode;
mod unicode_tables;

pub use diagnostics::{Diagnostic, Level};
pub use host::{FileError, FileRequest, FileResolver, Host, Xref, XrefRequest, XrefResolver};
pub use names::TargetName;
pub use options::{Dialect, Limits, ParseOptions, SmartQuotes, SyntaxHighlight, TocBacklinks};
pub use pending::{Detail, Pending, Transform};
pub use tree::{Attr, AttrValue, Children, Document, Node, NodeId, NodeKind, Span};
pub use unicode::column_width;

use std::fmt;

/// Input the parser refuses to process at all.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputError {
    /// The input is larger than [`Limits::max_input_bytes`].
    TooLarge {
        /// Input size in bytes.
        size: usize,
        /// The configured limit.
        limit: usize,
    },
    /// The input is not valid UTF-8 and [`ParseOptions::lossy_utf8`] is off.
    InvalidUtf8 {
        /// Byte offset of the first invalid sequence.
        offset: usize,
    },
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InputError::TooLarge { size, limit } => {
                write!(
                    f,
                    "input of {size} bytes exceeds the limit of {limit} bytes"
                )
            }
            InputError::InvalidUtf8 { offset } => {
                write!(f, "input is not valid UTF-8 (first error at byte {offset})")
            }
        }
    }
}

impl std::error::Error for InputError {}

/// Parses reStructuredText into a [`Document`].
///
/// Problems inside the document never cause an error: they are reported as
/// [`Document::diagnostics`].
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`Limits::max_input_bytes`].
pub fn parse(src: &str, opts: &ParseOptions) -> Result<Document, InputError> {
    parse_with(src, opts, &Host::default())
}

/// Parses reStructuredText like [`parse`], with what the host supplies
/// (such as a [`FileResolver`] for directives that read files).
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`Limits::max_input_bytes`].
pub fn parse_with(src: &str, opts: &ParseOptions, host: &Host<'_>) -> Result<Document, InputError> {
    check_size(src.len(), opts)?;
    let mut doc = Document::new(src.to_owned(), &opts.source_name, opts.limits.max_nodes);
    doc.set_nodes_per_input_byte(opts.limits.max_nodes_per_input_byte);
    doc.set_legacy_ids(opts.legacy_ids);
    doc.set_auto_id_prefix(&opts.auto_id_prefix);
    doc.set_language_code(&opts.language_code);
    doc.set_syntax_highlight(opts.syntax_highlight);
    // `lines` borrows from `src`, the caller's copy; the document owns its own.
    let start = if opts.strip_bom && src.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let lines = lines::split_lines(src, start, opts.tab_width);
    // What the host's extensions keep while the document is parsed and
    // transformed.
    let mut data = extension::Data::default();
    block::parse_document(&mut doc, lines, opts, *host, &mut data);
    if opts.apply_transforms {
        transforms::apply(&mut doc, opts, host, &mut data);
    }
    Ok(doc)
}

/// Parses reStructuredText given as bytes, which must be UTF-8 unless
/// [`ParseOptions::lossy_utf8`] is set.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`Limits::max_input_bytes`], and
/// [`InputError::InvalidUtf8`] for invalid UTF-8 unless lossy decoding is on.
pub fn parse_bytes(src: &[u8], opts: &ParseOptions) -> Result<Document, InputError> {
    parse_bytes_with(src, opts, &Host::default())
}

/// Parses reStructuredText given as bytes like [`parse_bytes`], with what
/// the host supplies.
///
/// # Errors
///
/// As [`parse_bytes`].
pub fn parse_bytes_with(
    src: &[u8],
    opts: &ParseOptions,
    host: &Host<'_>,
) -> Result<Document, InputError> {
    check_size(src.len(), opts)?;
    match std::str::from_utf8(src) {
        Ok(s) => parse_with(s, opts, host),
        Err(_) if opts.lossy_utf8 => parse_with(&String::from_utf8_lossy(src), opts, host),
        Err(e) => Err(InputError::InvalidUtf8 {
            offset: e.valid_up_to(),
        }),
    }
}

/// Helpers for the other rstx crates; not part of the API.
#[doc(hidden)]
pub mod __private {
    /// Python's `\w` in regular expressions: `str.isalnum()` or `_`.
    pub fn is_py_word(c: char) -> bool {
        c == '_' || crate::unicode::is_alnum(c)
    }

    /// Python's `str.isalpha()` for one character.
    pub fn is_py_alpha(c: char) -> bool {
        crate::unicode::is_alpha(c)
    }

    /// Python's `str.isdigit()` for one character.
    pub fn is_py_digit(c: char) -> bool {
        crate::unicode::is_digit(c)
    }

    /// docutils' `directives.length_or_percentage_or_unitless`: a CSS
    /// length or percentage, normalised, or a number with unit `default`.
    pub fn length_or_percentage_or_unitless(argument: &str, default: &str) -> Option<String> {
        crate::block::length_or_percentage_or_unitless(argument, default)
    }

    /// docutils' `RomanNumeral(n).to_uppercase()`, for 1 to 4999.
    pub fn roman_numeral(n: u32) -> Option<String> {
        (1..=4999)
            .contains(&n)
            .then(|| crate::block::roman_numeral(n))
    }

    /// docutils' `document.nameids[name]`: the id of the element named
    /// `name`, if one element has the name.
    pub fn nameid(doc: &crate::Document, name: &str) -> Option<String> {
        doc.nameid(name)
    }

    /// docutils' `document.nametypes[name]`: whether `name` is the name of
    /// an explicit target.
    pub fn is_explicit_name(doc: &crate::Document, name: &str) -> bool {
        doc.is_explicit_name(name)
    }

    /// Whether elements refer to `name` (docutils' `document.refnames`).
    pub fn is_referenced_name(doc: &crate::Document, name: &str) -> bool {
        doc.notes()
            .refnames
            .get(name)
            .is_some_and(|r| !r.is_empty())
    }

    /// The depth (none for all levels) and the first number of the section
    /// numbers left to the writer
    /// ([`ParseOptions::sectnum_by_writer`](crate::ParseOptions::sectnum_by_writer)),
    /// if a `sectnum` directive asked for them.
    pub fn sectnum_by_writer(doc: &crate::Document) -> Option<(Option<i64>, i64)> {
        doc.notes().sectnum_by_writer
    }

    /// The name of the document's source (docutils' `source_path`).
    pub fn source_name(doc: &crate::Document) -> &str {
        doc.source_name()
    }

    /// The `author_separators` of docutils' language module for the
    /// document's language (English if there is none).
    pub fn author_separators(doc: &crate::Document) -> &'static [&'static str] {
        crate::languages::get_language(doc.language_code())
            .0
            .author_separators
    }

    /// Python's `repr()` of a string.
    pub fn repr(s: &str) -> String {
        crate::py::repr(s)
    }

    /// The message of `error` for the file at `path`, as Python's `str()`
    /// of the corresponding `OSError`.
    pub fn file_error_message(error: &crate::FileError, path: &str) -> String {
        error.message(path)
    }

    /// Python's `int()` of a string, or `None` if it raises `ValueError`.
    pub fn int(s: &str) -> Option<i128> {
        crate::py::int(s)
    }

    /// Python's `str.split()` without arguments.
    pub fn split(s: &str) -> impl Iterator<Item = &str> {
        crate::py::split(s)
    }

    /// docutils' `get_source_line` with the reporter's mapping of lines
    /// that `include` inserted: the source and line that a message about
    /// node `id` names, as a writer's messages name them.
    pub fn source_line(doc: &crate::Document, id: crate::NodeId) -> (String, Option<usize>) {
        let located = doc.source_line_of(id).map(|l| doc.locate_line(l));
        let name = doc.source_name().to_owned();
        match located {
            Some((source, line)) => (source.map_or(name, str::to_owned), Some(line)),
            None => (name, None),
        }
    }

    /// docutils' `nodes.make_id`.
    pub fn make_id(name: &str) -> String {
        crate::names::make_id(name)
    }

    /// Sphinx's `_make_id`: docutils' `make_id` keeping uppercase
    /// letters, dots and underscores.
    pub fn sphinx_make_id(name: &str) -> String {
        crate::names::sphinx_make_id(name)
    }

    /// The ASCII characters of the NFKD decomposition of `c` (Python's
    /// `normalize('NFKD', c).encode('ascii', 'ignore')`).
    pub fn ascii_fold(c: char) -> String {
        match crate::unicode::ascii_fold(c) {
            Some(crate::unicode::FoldedChar::Ascii(a)) => a.to_string(),
            Some(crate::unicode::FoldedChar::Str(s)) => s.to_owned(),
            None => String::new(),
        }
    }

    /// Python's `time.strftime(format, time.gmtime(timestamp))` in the C
    /// locale.
    pub fn strftime(format: &str, timestamp: i64) -> String {
        crate::strftime::strftime(format, timestamp)
    }

    /// Python's `str.strip()` without arguments.
    pub fn strip(s: &str) -> &str {
        crate::lines::py_strip(s)
    }

    /// Sphinx's `PygmentsBridge.highlight_block`: the tokens of `code` in
    /// `language` (the classes of Pygments' HTML formatter, empty for plain
    /// text, and the text; the last ends with a line end), and the warnings
    /// Sphinx logs about the language and lexing errors.
    #[allow(clippy::type_complexity)]
    pub fn sphinx_highlight(
        code: &str,
        language: &str,
        force: bool,
    ) -> (Vec<(std::borrow::Cow<'static, str>, String)>, Vec<String>) {
        let highlighted = crate::highlight::sphinx::highlight_block(code, language, force);
        (highlighted.tokens, highlighted.warnings)
    }
}

/// Hooks for rstx's own tests; not part of the API.
#[doc(hidden)]
pub mod __testing {
    /// A Python list of simple strings (`['a', 'b']`).
    fn py_str_list(value: &str) -> Result<Vec<String>, String> {
        let inner = value
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .ok_or_else(|| format!("setting value {value}"))?;
        Ok(inner
            .split(',')
            .map(|item| item.trim().trim_matches('\'').to_owned())
            .filter(|item| !item.is_empty())
            .collect())
    }

    use super::{
        Document, Host, InputError, ParseOptions, SmartQuotes, SyntaxHighlight, transforms,
    };

    /// A Python list of pairs of simple strings, the second of four
    /// characters (`[('de', '«»‹›')]`), as language tags and quotes.
    fn py_locales(value: &str) -> Option<Vec<(String, [String; 4])>> {
        let inner = value.strip_prefix('[')?.strip_suffix(']')?.trim();
        let mut locales = Vec::new();
        for item in inner.split("),").map(str::trim).filter(|i| !i.is_empty()) {
            let item = item.strip_prefix('(')?.trim_end_matches(')');
            let (tag, quotes) = item.split_once(',')?;
            let tag = tag.trim().strip_prefix('\'')?.strip_suffix('\'')?;
            let quotes = quotes.trim().strip_prefix('\'')?.strip_suffix('\'')?;
            let quotes: Vec<String> = quotes.chars().map(String::from).collect();
            locales.push((tag.to_owned(), quotes.try_into().ok()?));
        }
        Some(locales)
    }

    /// Parses `src` and applies the transforms named like docutils' classes
    /// (`references.Substitutions`, with an optional priority) and those of
    /// the pending nodes, with the docutils settings `settings` (values as
    /// Python literals), as docutils' transform tests do. `Err` names what
    /// rstx does not support.
    ///
    /// # Errors
    ///
    /// An unsupported transform or setting, or unparsable input.
    pub fn parse_with_transforms(
        src: &[u8],
        opts: &ParseOptions,
        host: &Host<'_>,
        names: &[(&str, Option<u32>)],
        settings: &[(&str, &str)],
    ) -> Result<Document, String> {
        let mut opts = opts.clone();
        opts.apply_transforms = false;
        for &(name, value) in settings {
            match (name, value) {
                ("report_level", level) => {
                    opts.report_level = level
                        .parse()
                        .map_err(|_| format!("setting {name} {value}"))?;
                }
                ("legacy_ids", "True" | "False") => opts.legacy_ids = value == "True",
                ("doctitle_xform", "True" | "False") => opts.doctitle_xform = value == "True",
                ("strip_comments", "True" | "False") => opts.strip_comments = value == "True",
                ("line_length_limit", limit) => {
                    opts.line_length_limit = limit
                        .parse()
                        .map_err(|_| format!("setting {name} {value}"))?;
                }
                ("strip_elements_with_classes", list) => {
                    opts.strip_elements_with_classes = py_str_list(list)?;
                }
                ("strip_classes", list) => opts.strip_classes = py_str_list(list)?,
                ("sectsubtitle_xform", "True" | "False") => {
                    opts.sectsubtitle_xform = value == "True";
                }
                ("smart_quotes", "True") => opts.smart_quotes = SmartQuotes::On,
                ("smart_quotes", "False") => opts.smart_quotes = SmartQuotes::Off,
                ("smart_quotes", v) if v.starts_with("'alt") => {
                    opts.smart_quotes = SmartQuotes::Alternative;
                }
                ("smartquotes_locales", list) => {
                    opts.smartquotes_locales =
                        py_locales(list).ok_or_else(|| format!("setting {name} {value}"))?;
                }
                // docutils reads `trim_footnote_reference_space`; this name
                // (used by its smart quotes tests) has no effect.
                ("trim_footnote_ref_space", _) => {}
                ("trim_footnote_reference_space", "True" | "False") => {
                    opts.trim_footnote_reference_space = value == "True";
                }
                ("syntax_highlight", "'long'") => opts.syntax_highlight = SyntaxHighlight::Long,
                ("syntax_highlight", "'short'") => opts.syntax_highlight = SyntaxHighlight::Short,
                ("syntax_highlight", "'none'") => opts.syntax_highlight = SyntaxHighlight::None,
                ("language_code", code) => {
                    let code = code
                        .strip_prefix('\'')
                        .and_then(|c| c.strip_suffix('\''))
                        .ok_or_else(|| format!("setting {name} {value}"))?;
                    code.clone_into(&mut opts.language_code);
                }
                _ => return Err(format!("setting {name} {value}")),
            }
        }
        let mut doc =
            super::parse_bytes_with(src, &opts, host).map_err(|e: InputError| e.to_string())?;
        transforms::apply_named(&mut doc, &opts, names)?;
        Ok(doc)
    }
}

fn check_size(size: usize, opts: &ParseOptions) -> Result<(), InputError> {
    let limit = opts.limits.max_input_bytes;
    if size > limit {
        Err(InputError::TooLarge { size, limit })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_oversized_input() {
        let mut opts = ParseOptions::default();
        opts.limits.max_input_bytes = 4;
        assert_eq!(
            parse("hello", &opts).unwrap_err(),
            InputError::TooLarge { size: 5, limit: 4 }
        );
    }

    #[test]
    fn utf8_handling() {
        let opts = ParseOptions::default();
        assert_eq!(
            parse_bytes(b"ok\xff", &opts).unwrap_err(),
            InputError::InvalidUtf8 { offset: 2 }
        );
        let lossy = ParseOptions {
            lossy_utf8: true,
            ..ParseOptions::default()
        };
        assert!(parse_bytes(b"ok\xff", &lossy).is_ok());
    }

    #[test]
    fn line_length_limit() {
        let opts = ParseOptions {
            line_length_limit: 5,
            ..ParseOptions::default()
        };
        let doc = parse("short\n\nlonger\n", &opts).unwrap();
        let children: Vec<_> = doc.children(doc.root()).collect();
        assert_eq!(children.len(), 1);
        let message = &doc.diagnostics()[0].message;
        assert_eq!(message, "Line 3 exceeds the line-length-limit.");
    }

    #[test]
    fn paragraphs() {
        let doc = parse("one\ntwo\n\n\nthree\n", &ParseOptions::default()).unwrap();
        let paras: Vec<_> = doc.children(doc.root()).collect();
        assert_eq!(paras.len(), 2);
        let text = doc.children(paras[0]).next().unwrap();
        assert_eq!(doc.get(text).unwrap().text(), Some("one\ntwo"));
    }
}
