// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Python docstrings: their reStructuredText, the Google and NumPy
//! conventions (as Sphinx's napoleon converts them) and Markdown code
//! fences, parsed into a document whose positions point into the
//! docstring.
//!
//! ```
//! use rstx::docstring::DocstringOptions;
//!
//! let src = "Sum two numbers.\n\n    Args:\n        a (int): The first.\n";
//! let mut opts = rstx::ParseOptions::default();
//! opts.dialect = rstx::Dialect::SphinxSubset;
//! let doc = rstx::docstring::parse(src, &DocstringOptions::default(), &opts)?;
//! // `Args:` became a `:param:` field, which the Sphinx subset shows so.
//! let html = rstx::html::to_string(&doc, &rstx::html::HtmlOptions::default());
//! assert!(html.contains("Parameters"));
//! # Ok::<(), rstx::InputError>(())
//! ```

pub use rstx_docstring::{Converted, CustomSection, DocstringOptions, DocstringStyle, convert};

use crate::{Document, Host, InputError, ParseOptions};

/// Parses the docstring `src`: converts it with `options` and parses the
/// result with `parse_options` (with the Sphinx subset's directives and
/// roles if its dialect is [`crate::Dialect::SphinxSubset`], as for
/// docstrings it usually should be). The spans of the document and its
/// diagnostics point into `src`.
///
/// # Errors
///
/// As [`crate::parse`].
pub fn parse(
    src: &str,
    options: &DocstringOptions,
    parse_options: &ParseOptions,
) -> Result<Document, InputError> {
    parse_with(src, options, parse_options, &Host::default())
}

/// Parses the docstring `src` like [`parse`], with what the host supplies.
///
/// # Errors
///
/// As [`crate::parse`].
pub fn parse_with(
    src: &str,
    options: &DocstringOptions,
    parse_options: &ParseOptions,
    host: &Host<'_>,
) -> Result<Document, InputError> {
    let converted = convert(src, options);
    let text = converted.text();
    // In the Sphinx dialect, the docstring is the content of a directive
    // that treats its fields as autodoc's descriptions do.
    let wrap = cfg!(feature = "sphinx") && parse_options.dialect == crate::Dialect::SphinxSubset;
    if !wrap {
        let mut doc = crate::parse_with(text, parse_options, host)?;
        doc.map_source(src.to_owned(), |offset| converted.source_offset(offset));
        return Ok(doc);
    }
    let wrapped = Wrapped::new(text);
    let mut doc = crate::parse_with(&wrapped.text, parse_options, host)?;
    doc.map_source(src.to_owned(), |offset| {
        converted.source_offset(wrapped.inner_offset(offset))
    });
    Ok(doc)
}

/// The reStructuredText of a docstring as the content of the Sphinx
/// subset's `rstx-docstring` directive.
struct Wrapped {
    text: String,
    /// The start of each line of the content in `text` and in the
    /// docstring's reStructuredText, and its indentation.
    lines: Vec<(usize, usize, usize)>,
}

impl Wrapped {
    const HEADER: &'static str = ".. rstx-docstring::\n\n";
    const INDENT: &'static str = "   ";

    fn new(inner: &str) -> Self {
        let mut text = String::from(Self::HEADER);
        let mut lines = Vec::new();
        let mut start = 0;
        for line in inner.split_inclusive('\n') {
            let indent = if line.trim().is_empty() {
                0
            } else {
                Self::INDENT.len()
            };
            lines.push((text.len(), start, indent));
            if indent > 0 {
                text.push_str(Self::INDENT);
            }
            text.push_str(line);
            start += line.len();
        }
        Wrapped { text, lines }
    }

    /// The offset in the docstring's reStructuredText of the byte at
    /// `offset` in `text`.
    fn inner_offset(&self, offset: usize) -> usize {
        let index = self.lines.partition_point(|&(s, _, _)| s <= offset);
        let Some(&(start, inner, indent)) = index.checked_sub(1).and_then(|i| self.lines.get(i))
        else {
            return 0;
        };
        inner + (offset - start).saturating_sub(indent)
    }
}
