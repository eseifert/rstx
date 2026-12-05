// SPDX-FileCopyrightText: 2026 The rstx contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Core reStructuredText parser of [rstx](https://crates.io/crates/rstx).
//!
//! Most users should depend on the `rstx` crate, which re-exports this one.
//!
//! This crate contains no `unsafe` code and performs no I/O.

pub mod diagnostics;
pub mod options;
pub mod tree;

pub use diagnostics::{Diagnostic, Level};
pub use options::{Dialect, Limits, ParseOptions};
pub use tree::{Attr, AttrValue, Children, Document, Node, NodeId, NodeKind, Span};
