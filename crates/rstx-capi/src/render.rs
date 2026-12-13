// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rendering documents into buffers, and one-call conversion.

use std::ffi::c_char;

use rstx::html::{HtmlOptions, MathOutput, Stylesheet};
use rstx::latex::{Engine, LatexOptions};
use rstx::man::ManOptions;
use rstx::markdown::{Flavor, MarkdownOptions};
use rstx::odt::OdtOptions;
use rstx::typst::TypstOptions;
use rstx::xml::XmlOptions;

use crate::guard::{Error, guard};
use crate::nodes::{write, write_bytes};
use crate::{rstx_document, rstx_status};

/// Output text that the library allocated. Read it with `rstx_buffer_data`,
/// free it with `rstx_buffer_free`.
pub struct rstx_buffer {
    data: Vec<u8>,
}

/// An output format, for `rstx_render` and `rstx_convert`.
pub type rstx_format = i32;

/// The body of an HTML page: a `<main>` element with the document (and the
/// header and footer, if any), as docutils' HTML5 writer writes it.
pub const RSTX_FORMAT_HTML: rstx_format = 0;
/// A whole HTML page, by default with docutils' stylesheets.
pub const RSTX_FORMAT_HTML_PAGE: rstx_format = 1;
/// The document tree as JSON (the format of `docs/json.md`).
pub const RSTX_FORMAT_JSON: rstx_format = 2;
/// GitHub Flavored Markdown.
pub const RSTX_FORMAT_MARKDOWN: rstx_format = 3;
/// `CommonMark`.
pub const RSTX_FORMAT_COMMONMARK: rstx_format = 4;
/// `MyST` Markdown.
pub const RSTX_FORMAT_MYST: rstx_format = 5;
/// Plain text.
pub const RSTX_FORMAT_TEXT: rstx_format = 6;
/// docutils' pseudo-XML.
pub const RSTX_FORMAT_PSEUDOXML: rstx_format = 7;
/// The parts of an HTML page, as docutils' `publish_parts` returns them: a
/// JSON object of strings with the keys `whole`, `head_prefix`, `head`,
/// `stylesheet`, `body_prefix`, `body_pre_docinfo`, `body_suffix`,
/// `html_body`, `body`, `html_title`, `html_subtitle`, `title`,
/// `subtitle`, `docinfo`, `header`, `footer` and `meta` (more may be
/// added).
pub const RSTX_FORMAT_HTML_PARTS: rstx_format = 8;
/// docutils' XML (of the Docutils Generic DTD), with an XML declaration
/// and the document type.
pub const RSTX_FORMAT_XML: rstx_format = 9;
/// A manual page in roff with the `man` macros, as docutils' `manpage`
/// writer writes it.
pub const RSTX_FORMAT_MAN: rstx_format = 10;
/// A LaTeX document for pdfTeX, as docutils' `latex` writer writes it.
/// Parse with `RSTX_OPT_TOC_BY_WRITER` and
/// `RSTX_OPT_TRIM_FOOTNOTE_REFERENCE_SPACE` for docutils' output, as
/// `rstx_convert` does.
pub const RSTX_FORMAT_LATEX: rstx_format = 11;
/// A LaTeX document for XeTeX and LuaTeX, as docutils' `xetex` writer
/// writes it (see `RSTX_FORMAT_LATEX`).
pub const RSTX_FORMAT_XETEX: rstx_format = 12;
/// `OpenDocument` text (`.odt`), as docutils' `odf_odt` writer writes it: a
/// zip archive, so the buffer's data is binary. Its images are read through
/// the render options' file reader or below their file root, relative to
/// the document's source.
pub const RSTX_FORMAT_ODT: rstx_format = 13;
/// Typst markup, by default with a preamble that defines the functions it
/// calls (see `RSTX_RENDER_TYPST_PREAMBLE`).
pub const RSTX_FORMAT_TYPST: rstx_format = 14;
/// A DocBook 5 article.
pub const RSTX_FORMAT_DOCBOOK: rstx_format = 15;

/// Options of the writers. Create them with `rstx_render_options_new`
/// (the defaults, safe for untrusted input), free them with
/// `rstx_render_options_free`.
pub struct rstx_render_options {
    writers: Writers,
    /// What the HTML writer reads images with, if anything.
    pub(crate) files: Option<crate::files::Files>,
}

/// The options of each writer.
#[derive(Default)]
struct Writers {
    html: HtmlOptions,
    xml: XmlOptions,
    man: ManOptions,
    latex: LatexOptions,
    odt: OdtOptions,
    typst: TypstOptions,
}

/// A render option id, for `rstx_render_options_set_int` and
/// `rstx_render_options_set_str`.
pub type rstx_render_option = i32;

/// Safe for untrusted input (0 or 1; default 1): HTML links only to
/// harmless URLs and has no `<meta http-equiv>`, and LaTeX keeps the
/// document from making TeX read or write files or define commands.
pub const RSTX_RENDER_SAFE: rstx_render_option = 1;
/// HTML: the heading level of top-level sections, 1 to 6 (default 2).
pub const RSTX_RENDER_INITIAL_HEADER_LEVEL: rstx_render_option = 2;
/// HTML: mark simple bullet and enumerated lists as compact (0 or 1;
/// default 1).
pub const RSTX_RENDER_COMPACT_LISTS: rstx_render_option = 3;
/// HTML: mark simple field and definition lists as compact (0 or 1;
/// default 1).
pub const RSTX_RENDER_COMPACT_FIELD_LISTS: rstx_render_option = 4;
/// HTML: link footnote labels back to the references (0 or 1; default 1).
pub const RSTX_RENDER_FOOTNOTE_BACKLINKS: rstx_render_option = 5;
/// HTML: link the title of a table of contents to the top (0 or 1;
/// default 1).
pub const RSTX_RENDER_CONTENTS_TITLE_BACKLINK: rstx_render_option = 6;
/// HTML: append a link to itself to each section heading (0 or 1; default
/// 0).
pub const RSTX_RENDER_SECTION_SELF_LINK: rstx_render_option = 7;
/// HTML: obfuscate email addresses (0 or 1; default 0).
pub const RSTX_RENDER_CLOAK_EMAIL_ADDRESSES: rstx_render_option = 8;
/// HTML: let browsers load images lazily (0 or 1; default 0).
pub const RSTX_RENDER_LAZY_IMAGES: rstx_render_option = 9;
/// HTML pages: start with an XML declaration (0 or 1; default 0).
pub const RSTX_RENDER_XML_DECLARATION: rstx_render_option = 10;
/// HTML: write math for the `MathJax` script at this URL (a string
/// option); an empty string writes math as LaTeX again (the default).
pub const RSTX_RENDER_MATHJAX_URL: rstx_render_option = 11;
/// HTML pages: link these stylesheets, a comma-separated list of URLs (a
/// string option), instead of embedding docutils' stylesheets; an empty
/// string leaves stylesheets out.
pub const RSTX_RENDER_STYLESHEET_LINKS: rstx_render_option = 12;
/// HTML: whose HTML to write, `RSTX_HTML_FLAVOR_DOCUTILS` (the default) or
/// `RSTX_HTML_FLAVOR_SPHINX` (Sphinx's, for its themes).
pub const RSTX_RENDER_FLAVOR: rstx_render_option = 13;

/// `RSTX_RENDER_FLAVOR`: docutils' HTML.
pub const RSTX_HTML_FLAVOR_DOCUTILS: i64 = 0;
/// `RSTX_RENDER_FLAVOR`: Sphinx's HTML.
pub const RSTX_HTML_FLAVOR_SPHINX: i64 = 1;

/// HTML: what renders it, `RSTX_HTML_PROFILE_BROWSER` (the default) or
/// `RSTX_HTML_PROFILE_QT` (Qt's rich text, as in `QTextBrowser`: HTML 4,
/// with admonitions, field lists and footnotes as tables; whole pages and
/// the `stylesheet` part embed a stylesheet for Qt instead of docutils').
pub const RSTX_RENDER_PROFILE: rstx_render_option = 14;

/// `RSTX_RENDER_PROFILE`: web browsers.
pub const RSTX_HTML_PROFILE_BROWSER: i64 = 0;
/// `RSTX_RENDER_PROFILE`: Qt's rich text.
pub const RSTX_HTML_PROFILE_QT: i64 = 1;

/// HTML: how math is written, `RSTX_MATH_OUTPUT_LATEX` (the default) or
/// `RSTX_MATH_OUTPUT_MATHML`; `RSTX_RENDER_MATHJAX_URL` selects `MathJax`.
/// The option set last decides.
pub const RSTX_RENDER_MATH_OUTPUT: rstx_render_option = 15;

/// `RSTX_RENDER_MATH_OUTPUT`: LaTeX source.
pub const RSTX_MATH_OUTPUT_LATEX: i64 = 0;
/// `RSTX_RENDER_MATH_OUTPUT`: `MathML`, converted from LaTeX as docutils
/// converts it.
pub const RSTX_MATH_OUTPUT_MATHML: i64 = 1;

/// HTML: embed images in the page (docutils' `image_loading` `embed`; 0 or
/// 1, default 0), as images with the `loading` option `embed` always are:
/// raster images as `data:` URLs, SVG images as `<svg>` elements (with
/// `RSTX_RENDER_SAFE`, as `data:` URLs too). The files are read with the
/// reader of `rstx_render_options_set_file_reader` or below the directory
/// of `rstx_render_options_set_file_root`; without either, nothing is
/// embedded.
pub const RSTX_RENDER_EMBED_IMAGES: rstx_render_option = 16;

/// XML: put elements that are not inline on lines of their own, indented
/// by four spaces per level (docutils' `indents`; 0 or 1, default 0).
pub const RSTX_RENDER_XML_INDENTS: rstx_render_option = 17;
/// Manual pages: write references with the macros `UR` and `MT` instead of
/// as text (docutils' `--macro-references`; 0 or 1, default 0).
pub const RSTX_RENDER_MAN_MACRO_REFERENCES: rstx_render_option = 18;
/// LaTeX: the document class (a string option; default `article`).
pub const RSTX_RENDER_LATEX_DOCUMENTCLASS: rstx_render_option = 19;
/// LaTeX: the options of the document class (a string option; default
/// `a4paper`).
pub const RSTX_RENDER_LATEX_DOCUMENTOPTIONS: rstx_render_option = 20;
/// LaTeX: the preamble, instead of docutils' default (PDF standard fonts;
/// a string option).
pub const RSTX_RENDER_LATEX_PREAMBLE: rstx_render_option = 21;
/// LaTeX: the stylesheets (packages or `.tex` files), a comma-separated
/// list (a string option), which are referred to, not embedded.
pub const RSTX_RENDER_LATEX_STYLESHEETS: rstx_render_option = 22;
/// LaTeX: the table styles, a comma-separated list (a string option;
/// default `standard`), such as `booktabs`, `borderless` or
/// `colwidths-auto`.
pub const RSTX_RENDER_LATEX_TABLE_STYLE: rstx_render_option = 23;
/// LaTeX: the BibTeX style and databases, a comma-separated list (a string
/// option; default empty), for citation references without a citation
/// (parse with `RSTX_OPT_CITATIONS_BY_WRITER`).
pub const RSTX_RENDER_LATEX_BIBTEX: rstx_render_option = 24;
/// LaTeX: write the authors, the date and the other bibliographic fields
/// with `\maketitle` (docutils' `use_latex_docinfo`; 0 or 1, default 0).
pub const RSTX_RENDER_LATEX_DOCINFO: rstx_render_option = 25;
/// LaTeX: write footnotes with LaTeX's `\footnote` (docutils'
/// `latex_footnotes`; 0 or 1, default 0).
pub const RSTX_RENDER_LATEX_FOOTNOTES: rstx_render_option = 26;
/// LaTeX: write citations with LaTeX's `thebibliography` (docutils'
/// `use_latex_citations`; 0 or 1, default 0).
pub const RSTX_RENDER_LATEX_CITATIONS: rstx_render_option = 27;
/// ODT: the `styles.xml` of another stylesheet (a string option; empty for
/// docutils' default stylesheet).
pub const RSTX_RENDER_ODT_STYLESHEET: rstx_render_option = 28;
/// ODT: links for references (docutils' `create_links`; 0 or 1, default 0).
pub const RSTX_RENDER_ODT_LINKS: rstx_render_option = 29;
/// ODT: sections for the document's sections (docutils'
/// `create_sections`; 0 or 1, default 1).
pub const RSTX_RENDER_ODT_SECTIONS: rstx_render_option = 30;
/// ODT: endnotes instead of footnotes (docutils' `endnotes_end_doc`; 0 or
/// 1, default 0).
pub const RSTX_RENDER_ODT_ENDNOTES: rstx_render_option = 31;
/// ODT: tables of contents as ODF's own, not as lists (docutils'
/// `generate_oowriter_toc`; 0 or 1, default 1).
pub const RSTX_RENDER_ODT_NATIVE_TOC: rstx_render_option = 32;
/// ODT: a line in the header of each page, with fields such as `%p%` (a
/// string option; docutils' `custom_header`).
pub const RSTX_RENDER_ODT_HEADER: rstx_render_option = 33;
/// ODT: a line in the footer of each page (a string option; docutils'
/// `custom_footer`).
pub const RSTX_RENDER_ODT_FOOTER: rstx_render_option = 34;
/// ODT: the author of comments and the document's creator (a string
/// option; default empty).
pub const RSTX_RENDER_ODT_CREATOR: rstx_render_option = 35;
/// ODT: the creation time, in seconds since 1970-01-01 UTC (default: none,
/// which leaves it out and dates the package's files 1980-01-01).
pub const RSTX_RENDER_ODT_DATE: rstx_render_option = 36;
/// Typst: start with the preamble that defines the `rst-*` functions the
/// body calls (0 or 1; default 1); without it, a template defines them.
pub const RSTX_RENDER_TYPST_PREAMBLE: rstx_render_option = 37;

/// Renders `doc` in `format` with `opts`, reading the images the HTML
/// writer embeds through `files`.
fn render(
    doc: &rstx::Document,
    format: rstx_format,
    writers: &Writers,
    files: Option<&dyn rstx::FileResolver>,
) -> Result<Vec<u8>, Error> {
    let opts = &writers.html;
    let markdown = |flavor| {
        let mut o = MarkdownOptions::default();
        o.flavor = flavor;
        rstx::markdown::to_string(doc, &o)
    };
    let text = match format {
        RSTX_FORMAT_ODT => return Ok(rstx::odt::convert_with(doc, &writers.odt, files).bytes),
        RSTX_FORMAT_HTML => rstx::html::parts_with(doc, opts, files).html_body,
        RSTX_FORMAT_HTML_PAGE => rstx::html::to_string_with(doc, opts, files),
        RSTX_FORMAT_JSON => rstx::json::to_string(doc),
        RSTX_FORMAT_MARKDOWN => markdown(Flavor::Gfm),
        RSTX_FORMAT_COMMONMARK => markdown(Flavor::CommonMark),
        RSTX_FORMAT_MYST => markdown(Flavor::Myst),
        RSTX_FORMAT_TEXT => rstx::text::to_string(doc),
        RSTX_FORMAT_PSEUDOXML => rstx::pseudoxml::to_string(doc),
        RSTX_FORMAT_HTML_PARTS => rstx::html::parts_with(doc, opts, files).to_json(),
        RSTX_FORMAT_XML => rstx::xml::to_string(doc, &writers.xml),
        RSTX_FORMAT_MAN => rstx::man::to_string(doc, &writers.man),
        RSTX_FORMAT_TYPST => rstx::typst::to_string(doc, &writers.typst),
        RSTX_FORMAT_DOCBOOK => {
            rstx::docbook::to_string(doc, &rstx::docbook::DocBookOptions::default())
        }
        RSTX_FORMAT_LATEX | RSTX_FORMAT_XETEX => {
            let mut latex = writers.latex.clone();
            latex.engine = if format == RSTX_FORMAT_LATEX {
                Engine::PdfTex
            } else {
                Engine::XeTex
            };
            rstx::latex::to_string(doc, &latex)
        }
        _ => return Err(Error::InvalidArgument(format!("unknown format {format}"))),
    };
    Ok(text.into_bytes())
}

/// Stores a new buffer with `data` in `*out`.
///
/// # Safety
///
/// `out` must be `NULL` or valid for writing.
pub(crate) unsafe fn new_buffer(data: Vec<u8>, out: *mut *mut rstx_buffer) -> Result<(), Error> {
    if out.is_null() {
        return Err(Error::NullPointer);
    }
    let handle = Box::into_raw(Box::new(rstx_buffer { data }));
    // SAFETY: non-NULL, and the caller guarantees it is writable.
    unsafe { out.write(handle) };
    Ok(())
}

/// Renders `doc` in `format` (`RSTX_FORMAT_*`) with `options` (`NULL` for
/// the defaults) and stores the new buffer in `*out`.
///
/// # Safety
///
/// `doc` must be a live document, `options` `NULL` or live render options,
/// and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render(
    doc: *const rstx_document,
    format: rstx_format,
    options: *const rstx_render_options,
    out: *mut *mut rstx_buffer,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
        let defaults = Writers::default();
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_ref() };
        let opts = options.map_or(&defaults, |o| &o.writers);
        let files = options
            .and_then(|o| o.files.as_ref())
            .map(|f| f as &dyn rstx::FileResolver);
        let data = render(doc, format, opts, files)?;
        // SAFETY: guaranteed by the caller.
        unsafe { new_buffer(data, out) }
    })
}

/// Parses the `len` bytes of reStructuredText at `src` with the default
/// options, which are safe for untrusted input, renders the document in
/// `format` and stores the new buffer in `*out`: a conversion in one call.
///
/// # Safety
///
/// `src` must point to `len` readable bytes (it may be `NULL` if `len` is
/// 0) and `out` must be valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_convert(
    src: *const c_char,
    len: usize,
    format: rstx_format,
    out: *mut *mut rstx_buffer,
) -> rstx_status {
    guard(|| {
        if src.is_null() && len > 0 {
            return Err(Error::NullPointer);
        }
        let input: &[u8] = if len == 0 {
            &[]
        } else {
            // SAFETY: the caller guarantees `len` readable bytes at `src`.
            unsafe { std::slice::from_raw_parts(src.cast::<u8>(), len) }
        };
        let mut opts = rstx::ParseOptions::default();
        if matches!(format, RSTX_FORMAT_LATEX | RSTX_FORMAT_XETEX) {
            // The settings docutils' LaTeX writers change.
            opts.toc_by_writer = true;
            opts.trim_footnote_reference_space = true;
        }
        let doc = rstx::parse_bytes(input, &opts).map_err(Error::Input)?;
        let data = render(&doc, format, &Writers::default(), None)?;
        // SAFETY: guaranteed by the caller.
        unsafe { new_buffer(data, out) }
    })
}

/// Stores the data of `buffer` in `*ptr` and `*len`: UTF-8 text, except for
/// `RSTX_FORMAT_ODT` and the binary format of `rstx_document_serialize`.
/// It stays valid until the buffer is freed.
///
/// # Safety
///
/// `buffer` must be a live buffer and `ptr` and `len` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_buffer_data(
    buffer: *const rstx_buffer,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let buffer = unsafe { buffer.as_ref() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        unsafe { write_bytes(&buffer.data, ptr, len) }
    })
}

/// Frees a buffer. `NULL` is ignored.
///
/// # Safety
///
/// `buffer` must be `NULL` or a buffer from the library that was not freed
/// before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_buffer_free(buffer: *mut rstx_buffer) {
    if !buffer.is_null() {
        // SAFETY: the caller guarantees the handle came from `Box::into_raw`
        // in `new_buffer` and is freed only once.
        drop(unsafe { Box::from_raw(buffer) });
    }
}

/// Creates render options with the defaults and stores them in `*out`.
///
/// # Safety
///
/// `out` must be valid for writing a pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render_options_new(
    out: *mut *mut rstx_render_options,
) -> rstx_status {
    guard(|| {
        if out.is_null() {
            return Err(Error::NullPointer);
        }
        let handle = Box::into_raw(Box::new(rstx_render_options {
            writers: Writers::default(),
            files: None,
        }));
        // SAFETY: non-NULL, and the caller guarantees it is writable.
        unsafe { write(out, handle) }
    })
}

/// Frees render options. `NULL` is ignored.
///
/// # Safety
///
/// `options` must be `NULL` or render options from
/// `rstx_render_options_new` that were not freed before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render_options_free(options: *mut rstx_render_options) {
    if !options.is_null() {
        // SAFETY: the caller guarantees the handle came from
        // `Box::into_raw` and is freed only once.
        drop(unsafe { Box::from_raw(options) });
    }
}

/// Sets the integer (or flag) render option `option` to `value`. Fails with
/// `RSTX_ERROR_INVALID_ARGUMENT` for an unknown or string option, or a
/// value out of range.
///
/// # Safety
///
/// `options` must be live render options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render_options_set_int(
    options: *mut rstx_render_options,
    option: rstx_render_option,
    value: i64,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let writers = &mut unsafe { options.as_mut() }
            .ok_or(Error::NullPointer)?
            .writers;
        let html = &mut writers.html;
        let invalid =
            || Error::InvalidArgument(format!("value {value} out of range for option {option}"));
        let flag = || match value {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(invalid()),
        };
        match option {
            RSTX_RENDER_SAFE => {
                html.safe = flag()?;
                writers.latex.safe = html.safe;
            }
            RSTX_RENDER_INITIAL_HEADER_LEVEL => {
                html.initial_header_level = u8::try_from(value)
                    .ok()
                    .filter(|l| (1..=6).contains(l))
                    .ok_or_else(invalid)?;
            }
            RSTX_RENDER_COMPACT_LISTS => html.compact_lists = flag()?,
            RSTX_RENDER_COMPACT_FIELD_LISTS => html.compact_field_lists = flag()?,
            RSTX_RENDER_FOOTNOTE_BACKLINKS => html.footnote_backlinks = flag()?,
            RSTX_RENDER_CONTENTS_TITLE_BACKLINK => html.contents_title_backlink = flag()?,
            RSTX_RENDER_SECTION_SELF_LINK => html.section_self_link = flag()?,
            RSTX_RENDER_CLOAK_EMAIL_ADDRESSES => html.cloak_email_addresses = flag()?,
            RSTX_RENDER_LAZY_IMAGES => html.lazy_images = flag()?,
            RSTX_RENDER_EMBED_IMAGES => html.embed_images = flag()?,
            RSTX_RENDER_XML_DECLARATION => html.xml_declaration = flag()?,
            RSTX_RENDER_XML_INDENTS => writers.xml.indents = flag()?,
            RSTX_RENDER_MAN_MACRO_REFERENCES => writers.man.macro_references = flag()?,
            RSTX_RENDER_LATEX_DOCINFO => writers.latex.use_latex_docinfo = flag()?,
            RSTX_RENDER_LATEX_FOOTNOTES => writers.latex.latex_footnotes = flag()?,
            RSTX_RENDER_LATEX_CITATIONS => writers.latex.use_latex_citations = flag()?,
            RSTX_RENDER_ODT_LINKS => writers.odt.create_links = flag()?,
            RSTX_RENDER_ODT_SECTIONS => writers.odt.create_sections = flag()?,
            RSTX_RENDER_ODT_ENDNOTES => writers.odt.endnotes_end_doc = flag()?,
            RSTX_RENDER_ODT_NATIVE_TOC => writers.odt.generate_oowriter_toc = flag()?,
            RSTX_RENDER_ODT_DATE => writers.odt.date = Some(value),
            RSTX_RENDER_TYPST_PREAMBLE => writers.typst.preamble = flag()?,
            RSTX_RENDER_FLAVOR => {
                html.flavor = match value {
                    RSTX_HTML_FLAVOR_DOCUTILS => rstx::html::HtmlFlavor::Docutils,
                    RSTX_HTML_FLAVOR_SPHINX => rstx::html::HtmlFlavor::Sphinx,
                    _ => return Err(invalid()),
                };
            }
            RSTX_RENDER_MATH_OUTPUT => {
                html.math_output = match value {
                    RSTX_MATH_OUTPUT_LATEX => MathOutput::Latex,
                    RSTX_MATH_OUTPUT_MATHML => MathOutput::MathMl,
                    _ => return Err(invalid()),
                };
            }
            RSTX_RENDER_PROFILE => {
                html.profile = match value {
                    RSTX_HTML_PROFILE_BROWSER => rstx::html::HtmlProfile::Browser,
                    RSTX_HTML_PROFILE_QT => rstx::html::HtmlProfile::QtRichText,
                    _ => return Err(invalid()),
                };
            }
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "{option} is not an integer option"
                )));
            }
        }
        Ok(())
    })
}

/// Sets the string render option `option` to the `len` bytes of UTF-8 at
/// `value`. Fails with `RSTX_ERROR_INVALID_ARGUMENT` for an unknown or
/// integer option, and `RSTX_ERROR_INVALID_UTF8` for a value that is not
/// UTF-8.
///
/// # Safety
///
/// `options` must be live render options and `value` must point to `len`
/// readable bytes (it may be `NULL` if `len` is 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render_options_set_str(
    options: *mut rstx_render_options,
    option: rstx_render_option,
    value: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let writers = &mut unsafe { options.as_mut() }
            .ok_or(Error::NullPointer)?
            .writers;
        let html = &mut writers.html;
        // SAFETY: guaranteed by the caller.
        let value = unsafe { crate::str_arg(value, len) }?;
        let list = || -> Vec<String> {
            value
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        };
        match option {
            RSTX_RENDER_LATEX_DOCUMENTCLASS => value.clone_into(&mut writers.latex.documentclass),
            RSTX_RENDER_LATEX_DOCUMENTOPTIONS => {
                value.clone_into(&mut writers.latex.documentoptions);
            }
            RSTX_RENDER_LATEX_PREAMBLE => writers.latex.latex_preamble = Some(value.to_owned()),
            RSTX_RENDER_LATEX_STYLESHEETS => writers.latex.stylesheets = list(),
            RSTX_RENDER_LATEX_TABLE_STYLE => writers.latex.table_style = list(),
            RSTX_RENDER_LATEX_BIBTEX => writers.latex.use_bibtex = list(),
            RSTX_RENDER_ODT_STYLESHEET => {
                writers.odt.stylesheet = (!value.is_empty()).then(|| value.to_owned());
            }
            RSTX_RENDER_ODT_HEADER => value.clone_into(&mut writers.odt.custom_header),
            RSTX_RENDER_ODT_FOOTER => value.clone_into(&mut writers.odt.custom_footer),
            RSTX_RENDER_ODT_CREATOR => value.clone_into(&mut writers.odt.creator),
            RSTX_RENDER_MATHJAX_URL => {
                html.math_output = if value.is_empty() {
                    MathOutput::Latex
                } else {
                    MathOutput::MathJax {
                        url: value.to_owned(),
                    }
                };
            }
            RSTX_RENDER_STYLESHEET_LINKS => {
                html.stylesheets = value
                    .split(',')
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .map(|u| Stylesheet::Link(u.to_owned()))
                    .collect();
            }
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "{option} is not a string option"
                )));
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_ERROR_INVALID_ARGUMENT, RSTX_OK, rstx_document_free, rstx_parse};
    use std::ptr;

    /// The text of a buffer, which is then freed.
    fn take(buffer: *mut rstx_buffer) -> String {
        let (mut p, mut n) = (ptr::null(), 0);
        // SAFETY: a live buffer from the library, freed once.
        unsafe {
            assert_eq!(rstx_buffer_data(buffer, &raw mut p, &raw mut n), RSTX_OK);
            let text =
                String::from_utf8(std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec()).unwrap();
            rstx_buffer_free(buffer);
            text
        }
    }

    #[test]
    fn converts() {
        let src = "Hi *there*\n";
        let mut buffer = ptr::null_mut();
        // SAFETY: valid arguments.
        unsafe {
            assert_eq!(
                rstx_convert(
                    src.as_ptr().cast(),
                    src.len(),
                    RSTX_FORMAT_HTML,
                    &raw mut buffer
                ),
                RSTX_OK
            );
            assert_eq!(take(buffer), "<main>\n<p>Hi <em>there</em></p>\n</main>\n");
            assert_eq!(
                rstx_convert(
                    src.as_ptr().cast(),
                    src.len(),
                    RSTX_FORMAT_MARKDOWN,
                    &raw mut buffer
                ),
                RSTX_OK
            );
            assert_eq!(take(buffer), "Hi *there*\n");
            let src = "Title\n=====\n\nHi \"*there*\"\n";
            assert_eq!(
                rstx_convert(
                    src.as_ptr().cast(),
                    src.len(),
                    RSTX_FORMAT_HTML_PARTS,
                    &raw mut buffer
                ),
                RSTX_OK
            );
            let parts = take(buffer);
            assert!(
                parts.starts_with("{\"whole\":\"<!DOCTYPE html>\\n"),
                "{parts}"
            );
            assert!(
                parts.contains(",\"body\":\"<p>Hi &quot;<em>there</em>&quot;</p>\\n\","),
                "{parts}"
            );
            assert!(parts.contains(",\"title\":\"Title\","), "{parts}");
            assert!(parts.contains(",\"meta\":\"<meta charset="), "{parts}");
            assert_eq!(
                rstx_convert(src.as_ptr().cast(), src.len(), 99, &raw mut buffer),
                RSTX_ERROR_INVALID_ARGUMENT
            );
        }
    }

    #[test]
    fn renders_xml() {
        let src = "Hi *there*\n";
        let (mut doc, mut options, mut buffer) =
            (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_XML, ptr::null(), &raw mut buffer),
                RSTX_OK
            );
            let xml = take(buffer);
            assert!(
                xml.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE document")
            );
            assert!(xml.ends_with(
                "<document source=\"&lt;string&gt;\"><paragraph>Hi <emphasis>there</emphasis>\
                 </paragraph></document>"
            ));
            assert_eq!(rstx_render_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_XML_INDENTS, 1),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_XML, options, &raw mut buffer),
                RSTX_OK
            );
            assert!(take(buffer).ends_with(
                "<document source=\"&lt;string&gt;\">\n    <paragraph>Hi <emphasis>there\
                 </emphasis></paragraph>\n</document>\n"
            ));
            rstx_render_options_free(options);
            rstx_document_free(doc);
        }
    }

    #[test]
    fn renders_man_pages() {
        let src = "Name\n====\n\nSee https://example.org.\n";
        let (mut doc, mut options, mut buffer) =
            (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_MAN, ptr::null(), &raw mut buffer),
                RSTX_OK
            );
            let page = take(buffer);
            assert!(page.contains(".TH \"Name\""), "{page}");
            assert!(
                page.contains("See \\%<https://\\:example\\:.org>\\&."),
                "{page}"
            );
            assert_eq!(rstx_render_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_MAN_MACRO_REFERENCES, 1),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_MAN, options, &raw mut buffer),
                RSTX_OK
            );
            let page = take(buffer);
            assert!(
                page.contains(".UR \\%https://\\:example\\:.org\n.UE \\c\n"),
                "{page}"
            );
            rstx_render_options_free(options);
            rstx_document_free(doc);
        }
    }

    #[test]
    fn renders_latex() {
        let src = "Title\n=====\n\n.. contents::\n\nSection\n-------\n\nText.\n";
        let (mut options, mut buffer) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_convert(
                    src.as_ptr().cast(),
                    src.len(),
                    RSTX_FORMAT_LATEX,
                    &raw mut buffer
                ),
                RSTX_OK
            );
            let latex = take(buffer);
            assert!(
                latex.starts_with("\\documentclass[a4paper]{article}\n"),
                "{latex}"
            );
            assert!(latex.contains("\\usepackage[T1]{fontenc}"), "{latex}");
            assert!(latex.contains("\n\\tableofcontents\n"), "{latex}");
            assert!(latex.contains("\\section{Section}"), "{latex}");
            let mut doc = ptr::null_mut();
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(rstx_render_options_new(&raw mut options), RSTX_OK);
            let class = "book";
            assert_eq!(
                rstx_render_options_set_str(
                    options,
                    RSTX_RENDER_LATEX_DOCUMENTCLASS,
                    class.as_ptr().cast(),
                    class.len()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_XETEX, options, &raw mut buffer),
                RSTX_OK
            );
            let latex = take(buffer);
            assert!(
                latex.starts_with("\\documentclass[a4paper]{book}\n"),
                "{latex}"
            );
            assert!(latex.contains("\\usepackage{fontspec}"), "{latex}");
            // Parsed without RSTX_OPT_TOC_BY_WRITER, the table of contents
            // is LaTeX's too.
            assert!(latex.contains("\\tableofcontents"), "{latex}");
            assert!(latex.contains("\\chapter{Section%"), "{latex}");
            rstx_render_options_free(options);
            rstx_document_free(doc);
        }
    }

    #[test]
    fn renders_odt() {
        let src = "Hi\n\n.. comment\n";
        let (mut doc, mut options, mut buffer) =
            (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(rstx_render_options_new(&raw mut options), RSTX_OK);
            let creator = "Me";
            assert_eq!(
                rstx_render_options_set_str(
                    options,
                    RSTX_RENDER_ODT_CREATOR,
                    creator.as_ptr().cast(),
                    creator.len()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_ODT_DATE, 1_796_908_456),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_ODT, options, &raw mut buffer),
                RSTX_OK
            );
            let (mut p, mut n) = (ptr::null(), 0);
            assert_eq!(rstx_buffer_data(buffer, &raw mut p, &raw mut n), RSTX_OK);
            let data = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
            rstx_buffer_free(buffer);
            assert!(data.starts_with(b"PK\x03\x04"));
            let text = String::from_utf8_lossy(&data);
            assert!(
                text.contains("<dc:creator>Me</dc:creator><text:p>comment"),
                "{text}"
            );
            assert!(text.contains("<meta:creation-date>2026-12-10T"), "{text}");
            rstx_render_options_free(options);
            rstx_document_free(doc);
        }
    }

    #[test]
    fn renders_typst() {
        let src = "Hi *there*\n";
        let (mut doc, mut options, mut buffer) =
            (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_convert(
                    src.as_ptr().cast(),
                    src.len(),
                    RSTX_FORMAT_TYPST,
                    &raw mut buffer
                ),
                RSTX_OK
            );
            let typst = take(buffer);
            assert!(typst.starts_with("// The functions"), "{typst}");
            assert!(typst.ends_with("\nHi #emph[there]\n"), "{typst}");
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(rstx_render_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_TYPST_PREAMBLE, 0),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_TYPST, options, &raw mut buffer),
                RSTX_OK
            );
            assert_eq!(take(buffer), "Hi #emph[there]\n");
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_DOCBOOK, ptr::null(), &raw mut buffer),
                RSTX_OK
            );
            let docbook = take(buffer);
            assert!(
                docbook.contains("<para>Hi <emphasis>there</emphasis></para>"),
                "{docbook}"
            );
            rstx_render_options_free(options);
            rstx_document_free(doc);
        }
    }

    #[test]
    fn renders_with_options() {
        let src = "Title\n=====\n\nIntro.\n\nSection\n-------\n\n:math:`x`\n";
        let (mut doc, mut options, mut buffer) =
            (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(rstx_render_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_INITIAL_HEADER_LEVEL, 3),
                RSTX_OK
            );
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_INITIAL_HEADER_LEVEL, 7),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            let url = "https://example.org/MathJax.js";
            assert_eq!(
                rstx_render_options_set_str(
                    options,
                    RSTX_RENDER_MATHJAX_URL,
                    url.as_ptr().cast(),
                    url.len()
                ),
                RSTX_OK
            );
            let links = "a.css, b.css";
            assert_eq!(
                rstx_render_options_set_str(
                    options,
                    RSTX_RENDER_STYLESHEET_LINKS,
                    links.as_ptr().cast(),
                    links.len()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_HTML_PAGE, options, &raw mut buffer),
                RSTX_OK
            );
            let page = take(buffer);
            assert!(page.contains("<h3>Section</h3>"), "{page}");
            assert!(
                page.contains(r#"<span class="math">\(x\)</span>"#),
                "{page}"
            );
            assert!(
                page.contains(r#"<link rel="stylesheet" href="b.css" type="text/css" />"#),
                "{page}"
            );
            assert!(page.contains("MathJax.js?config=TeX-AMS_CHTML"), "{page}");
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_PROFILE, RSTX_HTML_PROFILE_QT),
                RSTX_OK
            );
            assert_eq!(
                rstx_render_options_set_int(options, RSTX_RENDER_PROFILE, 2),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_HTML, options, &raw mut buffer),
                RSTX_OK
            );
            let body = take(buffer);
            assert!(
                body.starts_with("<div id=\"title\">\n<h1 class=\"title\">"),
                "{body}"
            );
            assert_eq!(
                rstx_render_options_set_int(
                    options,
                    RSTX_RENDER_MATH_OUTPUT,
                    RSTX_MATH_OUTPUT_MATHML
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_render(doc, RSTX_FORMAT_HTML, options, &raw mut buffer),
                RSTX_OK
            );
            let body = take(buffer);
            assert!(
                body.contains("<msub>") || body.contains("<mi>x</mi>"),
                "{body}"
            );
            rstx_render_options_free(options);
            rstx_document_free(doc);
        }
    }
}
