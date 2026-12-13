// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2016 David Goodger, Günter Milde
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! HTML5, as docutils' `html5_polyglot` writer produces it.
//!
//! The structure and class names are docutils', so stylesheets written for
//! docutils work unchanged. The writer is a port of docutils'
//! `writers/_html_base.py` and `writers/html5_polyglot` (both under the
//! 2-Clause BSD license), and its output is checked against docutils'.
//!
//! [`to_string`] returns a whole HTML page; [`parts`] returns its parts,
//! such as the body to embed in a page of one's own.
//!
//! ```
//! use rstx_render::html::{HtmlOptions, parts, to_string};
//!
//! let doc = rstx_core::parse("Hello, *world*!\n", &Default::default()).unwrap();
//! let html = parts(&doc, &HtmlOptions::default());
//! assert_eq!(html.html_body, "<main>\n<p>Hello, <em>world</em>!</p>\n</main>\n");
//! assert!(to_string(&doc, &HtmlOptions::default()).starts_with("<!DOCTYPE html>"));
//! ```

pub(crate) mod imagesize;
mod math_tables;
mod mathml;
mod pygments;
mod qt;
mod svg;
mod translator;
pub(crate) use mathml::{tex2mathml, tex2typst};
pub(crate) use translator::format_g;
pub(crate) mod uni2tex;

pub use qt::QT_CSS;

use rstx_core::{Document, FileResolver};

/// How footnote references look (docutils' `footnote_references`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum FootnoteReferences {
    /// In brackets: `[1]` (docutils' default).
    #[default]
    Brackets,
    /// Superscript.
    Superscript,
}

impl FootnoteReferences {
    /// docutils' name of the style, which is also a class name.
    fn name(self) -> &'static str {
        match self {
            FootnoteReferences::Brackets => "brackets",
            FootnoteReferences::Superscript => "superscript",
        }
    }
}

/// Whose HTML the writer writes: docutils' `html5_polyglot` writer's, or
/// Sphinx's `HTML5Translator`'s, which differs for some elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum HtmlFlavor {
    /// docutils' HTML (the default).
    #[default]
    Docutils,
    /// Sphinx's HTML, for Sphinx's themes: permalinks after the titles of
    /// sections, tables and figures, literals as `<code>` with words in
    /// `<span class="pre">`, admonitions and block quotes in `<div>`s,
    /// tables with Sphinx's classes, and no comments. Use it with
    /// [`HtmlOptions::initial_header_level`] 1, as Sphinx does.
    Sphinx,
}

/// What renders the HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum HtmlProfile {
    /// Web browsers (the default).
    #[default]
    Browser,
    /// Qt's rich text (`QTextDocument`, `QTextBrowser`, `QLabel`), which
    /// knows HTML 4 and a part of CSS: HTML5's sectioning elements become
    /// `<div>`s, admonitions, topics and sidebars tables of one cell with a
    /// border, field lists, option lists and the bibliographic information
    /// tables of two columns, footnotes tables with the label beside the
    /// text, and inline literals `<code>`; tables get borders. A whole page
    /// embeds [`QT_CSS`] instead of docutils' stylesheets if
    /// [`HtmlOptions::stylesheets`] are the default ones; for a part, give
    /// it to `QTextDocument::setDefaultStyleSheet`. Mathematics is best
    /// written as LaTeX ([`MathOutput::Latex`]): Qt has no `MathML`.
    QtRichText,
}

/// How block quote attributions are marked (docutils' `attribution`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Attribution {
    /// An em dash before the attribution (docutils' default).
    #[default]
    Dash,
    /// Parentheses around the attribution.
    Parentheses,
    /// No marks.
    None,
}

/// How mathematics is written (docutils' `math_output`). Either way,
/// Unicode symbols become LaTeX commands first, as docutils does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MathOutput {
    /// The LaTeX source, in `<tt class="math">` or `<pre class="math">`.
    #[default]
    Latex,
    /// LaTeX for the `MathJax` script at `url`, which a whole page loads
    /// (with `?config=TeX-AMS_CHTML` if the URL has no query).
    MathJax {
        /// The URL of `MathJax.js`.
        url: String,
    },
    /// `MathML`, which browsers show without scripts (docutils' default),
    /// converted as docutils' `latex2mathml` converts LaTeX. Math it cannot
    /// convert is written as LaTeX (with the classes `math problematic`),
    /// followed by a warning.
    MathMl,
}

/// docutils' `minimal.css`: the rules that make the structure of a document
/// visible (2-Clause BSD license, by Günter Milde).
pub const MINIMAL_CSS: &str = include_str!("../../data/minimal.css");

/// docutils' `plain.css`: rules for a pleasant reading experience
/// (2-Clause BSD license, by Günter Milde).
pub const PLAIN_CSS: &str = include_str!("../../data/plain.css");

/// The URL schemes that [`HtmlOptions::safe`] allows in links and images.
/// Images may also be `data:` URLs of PNG, GIF, JPEG or WebP images.
pub const SAFE_URL_SCHEMES: &[&str] = &[
    "http", "https", "ftp", "ftps", "mailto", "tel", "news", "nntp", "irc", "ircs", "xmpp", "sip",
    "sips",
];

/// A stylesheet of a whole HTML page.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stylesheet {
    /// A link to the stylesheet at this URL.
    Link(String),
    /// The stylesheet itself, embedded in the page.
    Embed(String),
}

/// Options of the HTML writer: docutils' HTML writer settings.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HtmlOptions {
    /// The heading level of top-level sections, 1 to 6 (docutils'
    /// `initial_header_level`, default 2; the document title is `<h1>`).
    pub initial_header_level: u8,
    /// Whose HTML to write (see [`HtmlFlavor`]); docutils' by default.
    pub flavor: HtmlFlavor,
    /// What renders it (see [`HtmlProfile`]); web browsers by default.
    pub profile: HtmlProfile,
    /// How footnote references look.
    pub footnote_references: FootnoteReferences,
    /// How block quote attributions are marked.
    pub attribution: Attribution,
    /// Mark simple bullet and enumerated lists as compact (class `simple`;
    /// default on).
    pub compact_lists: bool,
    /// Mark simple field and definition lists as compact (default on).
    pub compact_field_lists: bool,
    /// Classes for every table (docutils' `table_style`), such as
    /// `borderless` or `colwidths-grid`.
    pub table_style: Vec<String>,
    /// How mathematics is written.
    pub math_output: MathOutput,
    /// Obfuscate email addresses (docutils' `cloak_email_addresses`).
    pub cloak_email_addresses: bool,
    /// Link footnote labels back to the references (default on).
    pub footnote_backlinks: bool,
    /// Link the title of a table of contents to the top (docutils'
    /// `toc_backlinks` other than `none`, which is a parser option too,
    /// [`ParseOptions::toc_backlinks`](rstx_core::ParseOptions::toc_backlinks);
    /// default on).
    pub contents_title_backlink: bool,
    /// Append a link to itself to each section heading (docutils'
    /// `section_self_link`, default off).
    pub section_self_link: bool,
    /// Let browsers load images lazily (docutils' `image_loading` `lazy`;
    /// default off: `link`).
    pub lazy_images: bool,
    /// Embed images in the page (docutils' `image_loading` `embed`;
    /// default off), as images with a `loading` option of `embed` always
    /// are: raster images as `data:` URLs, SVG images as `<svg>` elements
    /// with the image's size, classes and `alt` text as title, as docutils
    /// embeds them. Videos are embedded only by their `loading` option.
    /// The files are read through the resolver given to [`parts_with`] or
    /// [`to_string_with`], at the image's URI (a relative path, or a
    /// `file:` URI), which the resolver takes relative to where the page
    /// goes; an image that cannot be read stays a link, with an error in
    /// the page. With [`safe`](Self::safe) on, SVG images become `data:`
    /// URLs too, as browsers do not run the scripts of an `<img>`.
    pub embed_images: bool,
    /// The stylesheets of a whole page. By default docutils' own,
    /// [`MINIMAL_CSS`] and [`PLAIN_CSS`], embedded (as docutils does).
    pub stylesheets: Vec<Stylesheet>,
    /// Start a whole page with an XML declaration (default off).
    pub xml_declaration: bool,
    /// Make the output safe to show for untrusted input (default on):
    /// links and images may only have relative URLs or URLs with one of
    /// the [`SAFE_URL_SCHEMES`] (others become empty), and `<meta
    /// http-equiv>` elements, which can redirect a page, are left out.
    /// Text and attribute values are always escaped. Off, the writer
    /// writes what docutils writes. Raw HTML is controlled by the parser
    /// option `raw_enabled`, which is off by default.
    pub safe: bool,
}

impl Default for HtmlOptions {
    fn default() -> Self {
        Self {
            initial_header_level: 2,
            flavor: HtmlFlavor::Docutils,
            profile: HtmlProfile::Browser,
            footnote_references: FootnoteReferences::default(),
            attribution: Attribution::default(),
            compact_lists: true,
            compact_field_lists: true,
            table_style: Vec::new(),
            math_output: MathOutput::default(),
            cloak_email_addresses: false,
            footnote_backlinks: true,
            contents_title_backlink: true,
            section_self_link: false,
            lazy_images: false,
            embed_images: false,
            stylesheets: vec![
                Stylesheet::Embed(MINIMAL_CSS.to_owned()),
                Stylesheet::Embed(PLAIN_CSS.to_owned()),
            ],
            xml_declaration: false,
            safe: true,
        }
    }
}

/// The parts of an HTML document, as docutils' `publish_parts` returns
/// them for its HTML5 writer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HtmlParts {
    /// The whole page.
    pub whole: String,
    /// The start of the page up to `<head>`.
    pub head_prefix: String,
    /// The content of `<head>` except the stylesheets: `<meta>` elements
    /// and the `<title>`.
    pub head: String,
    /// The stylesheets (`<link>` or `<style>` elements).
    pub stylesheet: String,
    /// From `</head>` to the start of the `<main>` element (with the
    /// header).
    pub body_prefix: String,
    /// The title and subtitle elements.
    pub body_pre_docinfo: String,
    /// From the end of the `<main>` element to the end of the page (with
    /// the footer).
    pub body_suffix: String,
    /// Everything inside `<body>`: the header, the `<main>` element with
    /// the title, the bibliographic information and the body, and the
    /// footer. This is what an HTML page embeds.
    pub html_body: String,
    /// The body without the title, subtitle and bibliographic information
    /// (docutils' `body` and `fragment`).
    pub body: String,
    /// The `<h1>` element of the document title, if any.
    pub html_title: String,
    /// The element of the document subtitle, if any.
    pub html_subtitle: String,
    /// The content of the document title, if any.
    pub title: String,
    /// The content of the document subtitle, if any.
    pub subtitle: String,
    /// The bibliographic information (a `<dl class="docinfo">`), if any.
    pub docinfo: String,
    /// The page header (a `<header>`), if any.
    pub header: String,
    /// The page footer (a `<footer>`), if any.
    pub footer: String,
    /// The `<meta>` elements of `<head>`.
    pub meta: String,
}

impl HtmlParts {
    /// The parts as one JSON object, keyed by docutils' names of the parts
    /// (the names of the fields), in the order of the fields.
    pub fn to_json(&self) -> String {
        let parts = [
            ("whole", &self.whole),
            ("head_prefix", &self.head_prefix),
            ("head", &self.head),
            ("stylesheet", &self.stylesheet),
            ("body_prefix", &self.body_prefix),
            ("body_pre_docinfo", &self.body_pre_docinfo),
            ("body_suffix", &self.body_suffix),
            ("html_body", &self.html_body),
            ("body", &self.body),
            ("html_title", &self.html_title),
            ("html_subtitle", &self.html_subtitle),
            ("title", &self.title),
            ("subtitle", &self.subtitle),
            ("docinfo", &self.docinfo),
            ("header", &self.header),
            ("footer", &self.footer),
            ("meta", &self.meta),
        ];
        let mut out = String::from("{");
        for (i, (name, value)) in parts.into_iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            // Writing to a `String` cannot fail.
            let _ = crate::json::write_str(name, &mut out);
            out.push(':');
            let _ = crate::json::write_str(value, &mut out);
        }
        out.push('}');
        out
    }
}

/// Renders `doc` as HTML5 and returns its parts.
pub fn parts(doc: &Document, opts: &HtmlOptions) -> HtmlParts {
    parts_with(doc, opts, None)
}

/// Renders `doc` as HTML5 and returns its parts, reading the images it
/// embeds (see [`HtmlOptions::embed_images`]) and the sizes of the scaled
/// images without a width or height through `files`, at the paths of
/// their URIs. Raster images' sizes are read from the headers of PNG, GIF,
/// JPEG, BMP, WebP, TIFF, portable anymap and ICO files, as Pillow reads
/// them for docutils; for an image whose size cannot be read (or without
/// `files`), a warning follows it in the page, as in docutils.
pub fn parts_with(
    doc: &Document,
    opts: &HtmlOptions,
    files: Option<&dyn FileResolver>,
) -> HtmlParts {
    let translator = |opts| translator::Translator::new(doc, opts).with_files(files);
    match opts.profile {
        HtmlProfile::Browser => translator(opts).run(),
        HtmlProfile::QtRichText => {
            let own;
            let opts = if opts.stylesheets == HtmlOptions::default().stylesheets {
                let mut qt = opts.clone();
                qt.stylesheets = vec![Stylesheet::Embed(QT_CSS.to_owned())];
                own = qt;
                &own
            } else {
                opts
            };
            let mut parts = translator(opts).run();
            for part in [
                &mut parts.whole,
                &mut parts.body_prefix,
                &mut parts.body_pre_docinfo,
                &mut parts.body_suffix,
                &mut parts.html_body,
                &mut parts.body,
                &mut parts.html_title,
                &mut parts.html_subtitle,
                &mut parts.docinfo,
                &mut parts.header,
                &mut parts.footer,
            ] {
                *part = qt::rewrite(part);
            }
            parts
        }
    }
}

/// Renders node `id` of `doc` and its descendants as HTML5, as they
/// appear in the body of the document's page.
pub fn node_to_string(doc: &Document, id: rstx_core::NodeId, opts: &HtmlOptions) -> String {
    let html = translator::Translator::new(doc, opts).run_node(id);
    match opts.profile {
        HtmlProfile::Browser => html,
        HtmlProfile::QtRichText => qt::rewrite(&html),
    }
}

/// Renders `doc` as a whole HTML5 page ([`HtmlParts::whole`]).
pub fn to_string(doc: &Document, opts: &HtmlOptions) -> String {
    parts(doc, opts).whole
}

/// Renders `doc` as a whole HTML5 page, reading images through `files` as
/// [`parts_with`] does.
pub fn to_string_with(
    doc: &Document,
    opts: &HtmlOptions,
    files: Option<&dyn FileResolver>,
) -> String {
    parts_with(doc, opts, files).whole
}
