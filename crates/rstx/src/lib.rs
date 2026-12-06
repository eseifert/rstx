// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fast, safe reStructuredText parser and converter.
//!
//! `rstx` parses reStructuredText into a docutils-compatible document tree
//! and converts it to other formats. This crate is the stable entry point; the
//! `rstx-*` crates behind it are implementation details.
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

pub use rstx_render::{html, pseudoxml};

#[doc(hidden)]
pub use rstx_core::__testing;

pub mod fs;

// Linked but not exposed: the Sphinx subset is not wired into parsing yet.
#[cfg(feature = "sphinx")]
use rstx_sphinx as _;
