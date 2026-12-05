// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Output writers for [rstx](https://crates.io/crates/rstx) documents.
//!
//! Writers only read the document tree; they never change it.
//!
//! Available now: [`pseudoxml`] (docutils' test format).
//! Planned (M2): HTML5, Markdown (CommonMark, GFM, MyST), JSON, plain text and
//! a normalising reStructuredText writer.

pub mod pseudoxml;
