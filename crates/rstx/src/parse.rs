// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parsing in the chosen dialect: with `Dialect::SphinxSubset`, the
//! directives, roles and transforms of the Sphinx subset come first, and
//! the host's own extensions on top of them.

#[cfg(feature = "sphinx")]
use rstx_core::Dialect;
use rstx_core::{Document, Host, InputError, ParseOptions};

/// Runs `parse` with `host`, to which the dialect's extensions are added.
#[cfg(feature = "sphinx")]
pub(crate) fn in_dialect<T>(
    opts: &ParseOptions,
    host: &Host<'_>,
    parse: impl FnOnce(&Host<'_>) -> T,
) -> T {
    if opts.dialect != Dialect::SphinxSubset {
        return parse(host);
    }
    let sphinx = rstx_sphinx::extensions();
    let combined;
    let mut host = *host;
    host.extensions = Some(match host.extensions {
        Some(own) => {
            let mut all = sphinx.clone();
            all.extend(own);
            combined = all;
            &combined
        }
        None => sphinx,
    });
    parse(&host)
}

/// Runs `parse` with `host`: without the Sphinx subset, every dialect
/// parses as docutils does.
#[cfg(not(feature = "sphinx"))]
pub(crate) fn in_dialect<T>(
    _: &ParseOptions,
    host: &Host<'_>,
    parse: impl FnOnce(&Host<'_>) -> T,
) -> T {
    parse(host)
}

/// Parses reStructuredText into a document tree, with the standard
/// transforms unless [`ParseOptions::apply_transforms`] is off, and the
/// Sphinx subset if [`ParseOptions::dialect`] asks for it.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`crate::Limits::max_input_bytes`].
pub fn parse(src: &str, opts: &ParseOptions) -> Result<Document, InputError> {
    parse_with(src, opts, &Host::default())
}

/// Parses reStructuredText like [`parse`], with what the host supplies
/// (such as a [`crate::FileResolver`] for directives that read files, and
/// directives of its own, which take precedence over those of the Sphinx
/// subset).
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`crate::Limits::max_input_bytes`].
pub fn parse_with(src: &str, opts: &ParseOptions, host: &Host<'_>) -> Result<Document, InputError> {
    in_dialect(opts, host, |host| rstx_core::parse_with(src, opts, host))
}

/// Parses reStructuredText given as bytes, which must be UTF-8 unless
/// [`ParseOptions::lossy_utf8`] is set.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`crate::Limits::max_input_bytes`], and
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
    in_dialect(opts, host, |host| {
        rstx_core::parse_bytes_with(src, opts, host)
    })
}
