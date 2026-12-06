// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fast, safe reStructuredText parser and converter.
//!
//! `rstx` parses reStructuredText into a docutils-compatible document tree
//! and converts it to other formats. This crate is the stable entry point; the
//! `rstx-*` crates behind it are implementation details.
//!
//! The common conversions take one call:
//!
//! ```
//! let html = rstx::to_html("Hello, *world*!\n")?;
//! assert_eq!(html, "<main>\n<p>Hello, <em>world</em>!</p>\n</main>\n");
//! # Ok::<(), rstx::InputError>(())
//! ```
//!
//! [`convert`] also returns the problems found, and [`parse`] gives the
//! document tree, which the modules [`html`], [`json`] and [`pseudoxml`]
//! render with all their options:
//!
//! ```
//! let doc = rstx::parse("Hello, world!\n", &rstx::ParseOptions::default())?;
//! assert!(rstx::pseudoxml::to_string(&doc).contains("<paragraph>"));
//! # Ok::<(), rstx::InputError>(())
//! ```
//!
//! # Security
//!
//! Defaults are safe for untrusted input: no file access, `raw` disabled, and
//! bounded resource use (see [`Limits`]). The parser never panics on any input;
//! problems are reported as [`Diagnostic`]s.

pub use rstx_core::{
    Attr, AttrValue, Children, Detail, Diagnostic, Dialect, Document, FileError, FileRequest,
    FileResolver, Host, InputError, Level, Limits, Node, NodeId, NodeKind, ParseOptions, Pending,
    SmartQuotes, Span, SyntaxHighlight, Transform, parse, parse_bytes, parse_bytes_with,
    parse_with,
};

pub use rstx_render::{html, json, pseudoxml};

#[doc(hidden)]
pub use rstx_core::__testing;

/// An output format of [`convert`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// The body of an HTML page ([`html::Parts::html_body`]): a `<main>`
    /// element with the document, and the header and footer, if any.
    Html,
    /// A whole HTML page with docutils' stylesheets ([`html::to_string`]).
    HtmlPage,
    /// The document tree as JSON ([`json`]).
    Json,
    /// docutils' pseudo-XML ([`pseudoxml`]).
    PseudoXml,
}

/// The result of [`convert`]: the output and the problems found.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Converted {
    /// The document in the requested format.
    pub output: String,
    /// Every problem the parser reported, also those below the report level
    /// ([`ParseOptions::report_level`]), which the output leaves out.
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses `src` with `opts` and converts it to `format`, with the default
/// options of the writer (for HTML, safe for untrusted input).
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`Limits::max_input_bytes`].
///
/// ```
/// let converted = rstx::convert("*oops\n", rstx::Format::Html, &rstx::ParseOptions::default())?;
/// assert!(converted.output.contains("system-message"));
/// assert_eq!(converted.diagnostics.len(), 1);
/// # Ok::<(), rstx::InputError>(())
/// ```
pub fn convert(src: &str, format: Format, opts: &ParseOptions) -> Result<Converted, InputError> {
    let doc = parse(src, opts)?;
    let html_opts = html::HtmlOptions::default();
    let output = match format {
        Format::Html => html::parts(&doc, &html_opts).html_body,
        Format::HtmlPage => html::to_string(&doc, &html_opts),
        Format::Json => json::to_string(&doc),
        Format::PseudoXml => pseudoxml::to_string(&doc),
    };
    Ok(Converted {
        output,
        diagnostics: doc.diagnostics().to_vec(),
    })
}

/// Converts `src` to HTML with the secure defaults: the body of a page
/// ([`Format::Html`]), with no files read, no raw HTML and only harmless
/// URLs. Problems show in the output as docutils shows them (warnings and
/// worse).
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds the default input size limit.
pub fn to_html(src: &str) -> Result<String, InputError> {
    convert(src, Format::Html, &ParseOptions::default()).map(|c| c.output)
}

/// Converts `src` to JSON ([`json`]) with the secure defaults: the
/// document tree and the diagnostics.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds the default input size limit.
pub fn to_json(src: &str) -> Result<String, InputError> {
    convert(src, Format::Json, &ParseOptions::default()).map(|c| c.output)
}

pub mod fs;

// Linked but not exposed: the Sphinx subset is not wired into parsing yet.
#[cfg(feature = "sphinx")]
use rstx_sphinx as _;
