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
//! document tree, which the modules [`html`], [`json`], [`markdown`],
//! [`pseudoxml`] and [`text`] render with all their options:
//!
//! ```
//! let doc = rstx::parse("Hello, world!\n", &rstx::ParseOptions::default())?;
//! assert!(rstx::pseudoxml::to_string(&doc).contains("<paragraph>"));
//! # Ok::<(), rstx::InputError>(())
//! ```
//!
//! # What the host supplies
//!
//! [`parse_with`] takes a [`Host`] with what the library cannot know: a
//! [`FileResolver`] for the directives that read files (such as
//! [`fs::DirResolver`], for the files below a directory), an
//! [`XrefResolver`] for cross-references to other documents, and
//! [`Extensions`], the host's own directives, roles and transforms (see
//! [`extension`]). [`Parser`] combines options and host in a builder.
//!
//! # Sphinx and docstrings
//!
//! With [`Dialect::SphinxSubset`] in [`ParseOptions::dialect`] (feature
//! `sphinx`, on by default), documents may use a single-document subset of
//! Sphinx's directives and roles; the library never reads `conf.py`. The
//! module `docstring` (feature `docstring`, on by default) parses Python
//! docstrings, also in the Google and NumPy conventions. [`catalog`] lists
//! the directives and roles a document can use, for editors.
//!
//! # Syntax highlighting
//!
//! With [`ParseOptions::syntax_highlight`], code is highlighted with the
//! lexers of rubricator, which give Pygments' tokens (feature
//! `highlighting`, on by default): for the most used of Pygments' languages
//! (56; the set may grow), with the feature `all-lexers` for all of
//! rubricator's (about 520; it adds about 6.3 MB to a binary). Without
//! `highlighting`, code in a language is reported as docutils reports it
//! without Pygments.
//!
//! # Security
//!
//! Defaults are safe for untrusted input: no file access, `raw` disabled, and
//! bounded resource use (see [`Limits`]). The parser never panics on any input;
//! problems are reported as [`Diagnostic`]s.

pub use rstx_core::{
    Attr, AttrValue, Children, Diagnostic, Dialect, Document, FileError, FileRequest, FileResolver,
    Host, InputError, Level, Limits, Node, NodeId, NodeKind, ParseOptions, SmartQuotes, Span,
    SyntaxHighlight, TargetName, TocBacklinks, Xref, XrefRequest, XrefResolver, column_width,
};

pub use rstx_core::extension;
pub use rstx_core::extension::Extensions;
pub use rstx_core::hash::set_hash_seed;
pub use rstx_core::pending;

/// The hash maps of rstx's own crates (see [`set_hash_seed`]); not part of
/// the stable API.
#[doc(hidden)]
pub use rstx_core::hash;

pub use rstx_render::{
    docbook, html, json, latex, man, markdown, odt, pseudoxml, text, typst, xml,
};

#[doc(hidden)]
pub use rstx_core::__testing;

pub mod catalog;
mod convert;
#[cfg(feature = "docstring")]
pub mod docstring;
pub mod formatter;
pub mod fs;
mod parse;

pub use parse::{parse, parse_bytes, parse_bytes_with, parse_with};

pub use convert::{Converted, Format, Parser, convert, to_html, to_json, to_markdown, to_text};
