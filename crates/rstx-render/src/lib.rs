// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Output writers for [rstx](https://crates.io/crates/rstx) documents.
//!
//! Writers only read the document tree; they never change it.
//!
//! Available now: [`html`] (HTML5 like docutils' `html5_polyglot` writer)
//! and [`pseudoxml`] (docutils' test format). Planned: Markdown
//! (CommonMark, GFM, MyST), JSON, plain text and a normalising
//! reStructuredText writer.

pub mod html;
pub mod pseudoxml;
