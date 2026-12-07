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
//! # Security
//!
//! Defaults are safe for untrusted input: no file access, `raw` disabled, and
//! bounded resource use (see [`Limits`]). The parser never panics on any input;
//! problems are reported as [`Diagnostic`]s.

pub use rstx_core::{
    Attr, AttrValue, Children, Detail, Diagnostic, Dialect, Document, FileError, FileRequest,
    FileResolver, Host, InputError, Level, Limits, Node, NodeId, NodeKind, ParseOptions, Pending,
    SmartQuotes, Span, SyntaxHighlight, TargetName, Transform, Xref, XrefRequest, XrefResolver,
    column_width,
};

pub use rstx_core::extension;
pub use rstx_core::extension::Extensions;

pub use rstx_render::{html, json, markdown, pseudoxml, text};

#[doc(hidden)]
pub use rstx_core::__testing;

pub mod catalog;
mod convert;
#[cfg(feature = "docstring")]
pub mod docstring;
pub mod fs;
mod parse;

pub use parse::{parse, parse_bytes, parse_bytes_with, parse_with};

pub use convert::{Converted, Format, Parser, convert, to_html, to_json, to_markdown, to_text};
