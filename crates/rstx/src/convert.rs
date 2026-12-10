// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The convenience API: conversions in one call, and a builder for the
//! options and what the host supplies.

use rstx_core::Level;
use rstx_core::XrefResolver;
use rstx_core::extension::Extensions;
use rstx_core::{
    Diagnostic, Dialect, Document, FileResolver, Host, InputError, Limits, ParseOptions,
    SmartQuotes,
};
use rstx_render::{html, json, man, markdown, pseudoxml, text, xml};

/// An output format of [`convert`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// The body of an HTML page ([`crate::html::Parts::html_body`]): a `<main>`
    /// element with the document, and the header and footer, if any.
    Html,
    /// A whole HTML page with docutils' stylesheets ([`crate::html::to_string`]).
    HtmlPage,
    /// The document tree as JSON ([`crate::json`]).
    Json,
    /// GitHub Flavored Markdown ([`crate::markdown`]). What Markdown cannot
    /// express is reported in [`Converted::diagnostics`] as warnings.
    Markdown,
    /// docutils' pseudo-XML ([`crate::pseudoxml`]).
    PseudoXml,
    /// Plain text ([`crate::text`]).
    Text,
    /// docutils' XML ([`crate::xml`]), with its default settings.
    Xml,
    /// A manual page in roff ([`crate::man`]). What the page cannot show
    /// is reported in [`Converted::diagnostics`].
    Man,
}

/// The result of [`convert`]: the output and the problems found.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Converted {
    /// The document in the requested format.
    pub output: String,
    /// Every problem the parser reported, also those below the report level
    /// ([`ParseOptions::report_level`]), which the output leaves out, and
    /// then those of the writer.
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses `src` with `opts` and converts it to `format`, with the default
/// options of the writer (for HTML, safe for untrusted input).
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds [`crate::Limits::max_input_bytes`].
///
/// ```
/// let converted = rstx::convert("*oops\n", rstx::Format::Html, &rstx::ParseOptions::default())?;
/// assert!(converted.output.contains("system-message"));
/// assert_eq!(converted.diagnostics.len(), 1);
/// # Ok::<(), rstx::InputError>(())
/// ```
pub fn convert(src: &str, format: Format, opts: &ParseOptions) -> Result<Converted, InputError> {
    Parser::with_options(opts.clone()).convert(src, format)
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

/// Converts `src` to GitHub Flavored Markdown ([`crate::markdown`]) with
/// the secure defaults.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds the default input size limit.
///
/// ```
/// assert_eq!(rstx::to_markdown("Some *text*.\n")?, "Some *text*.\n");
/// # Ok::<(), rstx::InputError>(())
/// ```
pub fn to_markdown(src: &str) -> Result<String, InputError> {
    convert(src, Format::Markdown, &ParseOptions::default()).map(|c| c.output)
}

/// Converts `src` to plain text ([`crate::text`]) with the secure
/// defaults, for search indexes and previews.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds the default input size limit.
///
/// ```
/// assert_eq!(rstx::to_text("Some *text*.\n")?, "Some text.\n");
/// # Ok::<(), rstx::InputError>(())
/// ```
pub fn to_text(src: &str) -> Result<String, InputError> {
    convert(src, Format::Text, &ParseOptions::default()).map(|c| c.output)
}

/// Converts `src` to JSON ([`crate::json`]) with the secure defaults: the
/// document tree and the diagnostics.
///
/// # Errors
///
/// [`InputError::TooLarge`] if `src` exceeds the default input size limit.
pub fn to_json(src: &str) -> Result<String, InputError> {
    convert(src, Format::Json, &ParseOptions::default()).map(|c| c.output)
}

/// Parses and converts documents with options set one by one, and what the
/// host supplies (the options structs cannot be written as literals outside
/// rstx, as they may grow).
///
/// ```
/// let html = rstx::Parser::new()
///     .language("de")
///     .smart_quotes(rstx::SmartQuotes::On)
///     .to_html("\"Hallo\"\n\n.. note:: Text\n")?;
/// assert!(html.contains("<p>„Hallo“</p>"));
/// assert!(html.contains("<p class=\"admonition-title\">Bemerkung</p>"));
/// # Ok::<(), rstx::InputError>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct Parser<'h> {
    opts: ParseOptions,
    host: Host<'h>,
    html: html::HtmlOptions,
}

impl<'h> Parser<'h> {
    /// A parser with the secure defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// A parser with the options `opts`.
    pub fn with_options(opts: ParseOptions) -> Self {
        Parser {
            opts,
            ..Self::default()
        }
    }

    /// The directive and role set ([`ParseOptions::dialect`]).
    #[must_use]
    pub fn dialect(mut self, dialect: Dialect) -> Self {
        self.opts.dialect = dialect;
        self
    }

    /// Allows the `raw` directive and role ([`ParseOptions::raw_enabled`]).
    #[must_use]
    pub fn raw(mut self, enabled: bool) -> Self {
        self.opts.raw_enabled = enabled;
        self
    }

    /// Lets directives such as `include` read files through `resolver`
    /// (and turns [`ParseOptions::file_insertion_enabled`] on); the HTML
    /// writer reads the images it embeds through it too (see
    /// [`html::HtmlOptions::embed_images`]), and the sizes of scaled ones.
    #[must_use]
    pub fn files(mut self, resolver: &'h dyn FileResolver) -> Self {
        self.host.files = Some(resolver);
        self.opts.file_insertion_enabled = true;
        self
    }

    /// Lets `resolver` resolve the cross-references the document cannot
    /// (in the Sphinx subset).
    #[must_use]
    pub fn xrefs(mut self, resolver: &'h dyn XrefResolver) -> Self {
        self.host.xrefs = Some(resolver);
        self
    }

    /// Adds the directives of `extensions` ([`crate::extension`]).
    #[must_use]
    pub fn extensions(mut self, extensions: &'h Extensions) -> Self {
        self.host.extensions = Some(extensions);
        self
    }

    /// The time the `date` directive formats, in seconds since the Unix
    /// epoch ([`ParseOptions::date`]).
    #[must_use]
    pub fn date(mut self, seconds: i64) -> Self {
        self.opts.date = Some(seconds);
        self
    }

    /// The document's language ([`ParseOptions::language_code`]).
    #[must_use]
    pub fn language(mut self, code: &str) -> Self {
        code.clone_into(&mut self.opts.language_code);
        self
    }

    /// Typographic quotes and dashes ([`ParseOptions::smart_quotes`]).
    #[must_use]
    pub fn smart_quotes(mut self, smart_quotes: SmartQuotes) -> Self {
        self.opts.smart_quotes = smart_quotes;
        self
    }

    /// The resource limits ([`ParseOptions::limits`]).
    #[must_use]
    pub fn limits(mut self, limits: Limits) -> Self {
        self.opts.limits = limits;
        self
    }

    /// The name of the source, for messages ([`ParseOptions::source_name`]).
    #[must_use]
    pub fn source_name(mut self, name: &str) -> Self {
        name.clone_into(&mut self.opts.source_name);
        self
    }

    /// The options of the HTML writer.
    #[must_use]
    pub fn html_options(mut self, options: html::HtmlOptions) -> Self {
        self.html = options;
        self
    }

    /// The parser options set so far.
    pub fn options(&self) -> &ParseOptions {
        &self.opts
    }

    /// Parses `src`.
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn parse(&self, src: &str) -> Result<Document, InputError> {
        crate::parse_with(src, &self.opts, &self.host)
    }

    /// Parses `src`, which must be UTF-8 unless [`ParseOptions::lossy_utf8`]
    /// is set.
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit, and
    /// [`InputError::InvalidUtf8`] for invalid UTF-8.
    pub fn parse_bytes(&self, src: &[u8]) -> Result<Document, InputError> {
        crate::parse_bytes_with(src, &self.opts, &self.host)
    }

    /// Parses `src` and converts it to `format`.
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn convert(&self, src: &str, format: Format) -> Result<Converted, InputError> {
        let doc = self.parse(src)?;
        let mut diagnostics = doc.diagnostics().to_vec();
        let output = match format {
            Format::Html => html::parts_with(&doc, &self.html, self.host.files).html_body,
            Format::HtmlPage => html::to_string_with(&doc, &self.html, self.host.files),
            Format::Json => json::to_string(&doc),
            Format::Markdown => {
                let converted = markdown::convert(&doc, &markdown::MarkdownOptions::default());
                diagnostics.extend(converted.losses.into_iter().map(|loss| {
                    let message = format!("Markdown cannot express this: {}", loss.message);
                    Diagnostic::new(Level::Warning, message, loss.span)
                }));
                converted.text
            }
            Format::PseudoXml => pseudoxml::to_string(&doc),
            Format::Text => text::to_string(&doc),
            Format::Xml => xml::to_string(&doc, &xml::XmlOptions::default()),
            Format::Man => {
                let page = man::convert(&doc, &man::ManOptions::default());
                diagnostics.extend(page.diagnostics);
                page.text
            }
        };
        Ok(Converted {
            output,
            diagnostics,
        })
    }

    /// Converts `src` to the body of an HTML page ([`Format::Html`]).
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_html(&self, src: &str) -> Result<String, InputError> {
        self.convert(src, Format::Html).map(|c| c.output)
    }

    /// Converts `src` to GitHub Flavored Markdown ([`Format::Markdown`]).
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_markdown(&self, src: &str) -> Result<String, InputError> {
        self.convert(src, Format::Markdown).map(|c| c.output)
    }

    /// Converts `src` to JSON ([`Format::Json`]).
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_json(&self, src: &str) -> Result<String, InputError> {
        self.convert(src, Format::Json).map(|c| c.output)
    }
}
