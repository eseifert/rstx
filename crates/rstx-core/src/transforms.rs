// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Document transforms, applied in docutils' order after parsing.
//!
//! **M0 placeholder.** Planned for M1, in order: document title and subtitle
//! promotion, docinfo, substitutions, footnote auto-numbering and symbols,
//! citations, hyperlink target resolution (named, anonymous, indirect),
//! `contents` and `sectnum`, and removal of resolved `pending` nodes.

use crate::options::ParseOptions;
use crate::tree::Document;

/// Applies all transforms to `doc`.
pub(crate) fn apply(_doc: &mut Document, _opts: &ParseOptions) {}
