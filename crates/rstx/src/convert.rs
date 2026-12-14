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
use rstx_render::{docbook, html, json, latex, man, markdown, odt, pseudoxml, text, typst, xml};

/// An output format of [`convert`]. `OpenDocument` text, which is binary,
/// is written by [`Parser::to_odt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// The body of an HTML page ([`crate::html::HtmlParts::html_body`]): a `<main>`
    /// element with the document, and the header and footer, if any.
    Html,
    /// A whole HTML page with docutils' stylesheets ([`crate::html::to_string`]).
    HtmlPage,
    /// The document tree as JSON ([`crate::json`]).
    Json,
    /// Markdown ([`crate::markdown`]): GitHub Flavored Markdown, unless
    /// [`Parser::markdown_options`] chose another flavor. What Markdown
    /// cannot express is reported in [`Converted::diagnostics`] as warnings.
    Markdown,
    /// docutils' pseudo-XML ([`crate::pseudoxml`]).
    PseudoXml,
    /// Plain text ([`crate::text`]).
    Text,
    /// docutils' XML ([`crate::xml`]), with docutils' default settings
    /// unless [`Parser::xml_options`] set others.
    Xml,
    /// A manual page in roff ([`crate::man`]). What the page cannot show
    /// is reported in [`Converted::diagnostics`].
    Man,
    /// A LaTeX document for pdfTeX ([`crate::latex`]), as docutils' `latex`
    /// writer writes it. The document is parsed as for docutils' LaTeX
    /// writer: tables of contents are left to LaTeX
    /// ([`ParseOptions::toc_by_writer`]) and the space before footnote
    /// references is removed
    /// ([`ParseOptions::trim_footnote_reference_space`]).
    Latex,
    /// A LaTeX document for XeTeX and LuaTeX ([`crate::latex`]), as
    /// docutils' `xetex` writer writes it, parsed as for [`Format::Latex`].
    XeTex,
    /// Typst markup ([`crate::typst`]), with the preamble that defines the
    /// functions it calls. What Typst cannot show is reported in
    /// [`Converted::diagnostics`].
    Typst,
    /// A DocBook 5 article ([`crate::docbook`]). What DocBook cannot show is
    /// reported in [`Converted::diagnostics`].
    DocBook,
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
    latex: latex::LatexOptions,
    odt: odt::OdtOptions,
    markdown: markdown::MarkdownOptions,
    man: man::ManOptions,
    typst: typst::TypstOptions,
    xml: xml::XmlOptions,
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

    /// The options of the LaTeX writer, for [`Format::Latex`] and
    /// [`Format::XeTex`] (whose engine replaces the options').
    #[must_use]
    pub fn latex_options(mut self, options: latex::LatexOptions) -> Self {
        self.latex = options;
        self
    }

    /// The options of the ODT writer, for [`Parser::to_odt`].
    #[must_use]
    pub fn odt_options(mut self, options: odt::OdtOptions) -> Self {
        self.odt = options;
        self
    }

    /// The options of the Markdown writer, for [`Format::Markdown`]: its
    /// flavor, GitHub Flavored Markdown by default.
    ///
    /// ```
    /// use rstx::markdown::{Flavor, MarkdownOptions};
    ///
    /// let mut options = MarkdownOptions::default();
    /// options.flavor = Flavor::Myst;
    /// let myst = rstx::Parser::new()
    ///     .markdown_options(options)
    ///     .to_markdown(".. note:: Text\n")?;
    /// assert_eq!(myst, "```{note}\nText\n```\n");
    /// # Ok::<(), rstx::InputError>(())
    /// ```
    #[must_use]
    pub fn markdown_options(mut self, options: markdown::MarkdownOptions) -> Self {
        self.markdown = options;
        self
    }

    /// The options of the manual page writer, for [`Format::Man`].
    #[must_use]
    pub fn man_options(mut self, options: man::ManOptions) -> Self {
        self.man = options;
        self
    }

    /// The options of the Typst writer, for [`Format::Typst`].
    #[must_use]
    pub fn typst_options(mut self, options: typst::TypstOptions) -> Self {
        self.typst = options;
        self
    }

    /// The options of docutils' XML writer, for [`Format::Xml`].
    #[must_use]
    pub fn xml_options(mut self, options: xml::XmlOptions) -> Self {
        self.xml = options;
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
        let doc = if matches!(format, Format::Latex | Format::XeTex) {
            // The settings docutils' LaTeX writers change.
            let mut opts = self.opts.clone();
            opts.toc_by_writer = self.latex.use_latex_toc;
            opts.trim_footnote_reference_space = true;
            opts.citations_by_writer = !self.latex.use_bibtex.is_empty();
            crate::parse_with(src, &opts, &self.host)?
        } else {
            self.parse(src)?
        };
        let mut diagnostics = doc.diagnostics().to_vec();
        let output = match format {
            Format::Html => html::parts_with(&doc, &self.html, self.host.files).html_body,
            Format::HtmlPage => html::to_string_with(&doc, &self.html, self.host.files),
            Format::Json => json::to_string(&doc),
            Format::Markdown => {
                let converted = markdown::convert(&doc, &self.markdown);
                diagnostics.extend(converted.losses.into_iter().map(|loss| {
                    let message = format!("Markdown cannot express this: {}", loss.message);
                    Diagnostic::new(Level::Warning, message, loss.span)
                }));
                converted.text
            }
            Format::PseudoXml => pseudoxml::to_string(&doc),
            Format::Text => text::to_string(&doc),
            Format::Xml => xml::to_string(&doc, &self.xml),
            Format::Man => {
                let page = man::convert(&doc, &self.man);
                diagnostics.extend(page.diagnostics);
                page.text
            }
            Format::DocBook => {
                let docbook = docbook::convert(&doc, &docbook::DocBookOptions::default());
                diagnostics.extend(docbook.diagnostics);
                docbook.text
            }
            Format::Typst => {
                let typst = typst::convert(&doc, &self.typst);
                diagnostics.extend(typst.diagnostics);
                typst.text
            }
            Format::Latex | Format::XeTex => {
                let engine = if format == Format::Latex {
                    latex::Engine::PdfTex
                } else {
                    latex::Engine::XeTex
                };
                let mut opts = self.latex.clone();
                opts.engine = engine;
                let parts = latex::parts(&doc, &opts);
                diagnostics.extend(parts.diagnostics);
                parts.whole
            }
        };
        Ok(Converted {
            output,
            diagnostics,
        })
    }

    /// Formats `src` ([`crate::formatter`]), parsed with the parser's
    /// options and what the host supplies.
    ///
    /// # Errors
    ///
    /// As [`crate::formatter::format`].
    pub fn format(
        &self,
        src: &str,
        options: &crate::formatter::FormatOptions,
    ) -> Result<String, crate::formatter::FormatError> {
        crate::formatter::format_with(src, &self.opts, &self.host, options)
    }

    /// Converts `src` to the body of an HTML page ([`Format::Html`]).
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_html(&self, src: &str) -> Result<String, InputError> {
        self.convert(src, Format::Html).map(|c| c.output)
    }

    /// Converts `src` to an `OpenDocument` text package ([`crate::odt`]),
    /// whose images are read through the host's file resolver, with the
    /// problems found, as in [`Converted`].
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_odt(&self, src: &str) -> Result<odt::Odt, InputError> {
        let doc = self.parse(src)?;
        let mut package = odt::convert_with(&doc, &self.odt, self.host.files);
        let mut diagnostics = doc.diagnostics().to_vec();
        diagnostics.append(&mut package.diagnostics);
        package.diagnostics = diagnostics;
        Ok(package)
    }

    /// Converts `src` to Markdown ([`Format::Markdown`]), GitHub Flavored
    /// unless [`Parser::markdown_options`] chose another flavor.
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_markdown(&self, src: &str) -> Result<String, InputError> {
        self.convert(src, Format::Markdown).map(|c| c.output)
    }

    /// Converts `src` to plain text ([`Format::Text`]).
    ///
    /// # Errors
    ///
    /// [`InputError::TooLarge`] if `src` exceeds the input size limit.
    pub fn to_text(&self, src: &str) -> Result<String, InputError> {
        self.convert(src, Format::Text).map(|c| c.output)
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
