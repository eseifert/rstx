// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! rstx for JavaScript: the WebAssembly module of the npm package in
//! `bindings/js`, made with wasm-bindgen. It parses reStructuredText into
//! a document whose tree it gives as plain objects in unist's shape, and
//! writes HTML, Markdown, plain text, JSON and pseudo-XML.
//!
//! The functions take option objects with camelCase keys (the
//! TypeScript types `ParseOptions` and `RenderOptions` below); unknown
//! keys and values of the wrong type throw `TypeError`s, values out of
//! range `RangeError`s, and input the parser refuses an `Error` named
//! `InputError` whose `code` is `TOO_LARGE` or `INVALID_UTF8`.

// wasm-bindgen passes JavaScript values to exported functions by value.
#![allow(clippy::needless_pass_by_value)]

mod callbacks;
mod extensions;
mod options;
mod tree;

use js_sys::{Array, Reflect, TypeError};
use rstx::markdown::{Flavor, MarkdownOptions};
use rstx::{Document as Doc, InputError};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &'static str = r##"
/** An output format of `render` and `convert`. */
export type Format = "html" | "html-page" | "json" | "markdown" | "commonmark" | "myst" | "text" | "pseudoxml" | "xml" | "man" | "latex" | "xetex" | "typst" | "docbook";

/** A binary output format of `renderBytes` and `convertBytes`:
 * OpenDocument text. */
export type BinaryFormat = "odt";

/** A point in the source: 1-based line and column, and the 0-based offset,
 * in UTF-16 code units, as JavaScript strings count them. */
export interface Point { line: number; column: number; offset: number }

/** Where a node or diagnostic is in the source. */
export interface Position { start: Point; end: Point }

/** A node of the document tree, in the shape of unist: `type` is docutils'
 * name of the element (such as `"paragraph"`), or `"#text"` for text, whose
 * text is `value`. Readers must accept types and attributes they do not
 * know. */
export interface Node {
  type: string;
  value?: string;
  attributes?: Record<string, string | string[] | number | boolean | null>;
  position: Position;
  children?: Node[];
}

/** A problem found in the document. `level` is docutils' (0 debug, 1 info,
 * 2 warning, 3 error, 4 severe), `type` its name; `line` is the line
 * docutils reports, and `source` the file it is in if it is not the
 * document (a file `include` inserted). */
export interface Diagnostic {
  level: 0 | 1 | 2 | 3 | 4;
  type: "DEBUG" | "INFO" | "WARNING" | "ERROR" | "SEVERE";
  message: string;
  position: Position;
  line?: number;
  source?: string;
}

/** Reads the file at `path` (relative to the document's directory, as
 * docutils resolves it, `/` separated; for images the HTML writer embeds,
 * the path of the image's URI) that `directive` (`include`, `csv-table`,
 * `image`, ...) asks for. It returns its text or bytes, or `null` if there
 * is no such file; errors with the `code` `ENOENT`, `EACCES` or
 * `ERR_ACCESS_DENIED` (as Node.js's `fs` throws them) are reported as
 * missing, unreadable or forbidden files, and the messages of others in
 * the document. The host decides which files may be read. */
export type FileReader = (path: string, directive: string) => string | Uint8Array | null | undefined;

/** A cross-reference the document cannot resolve itself: `domain` is
 * Sphinx's (`"std"` for `:ref:` and `:doc:`, `"py"`, ...; empty for
 * `:any:`), `kind` the role's name without the domain, `title` the title
 * written with the reference, if any. */
export interface Xref { domain: string; kind: string; target: string; title?: string }

/** Says where a cross-reference leads: a URI, or a URI and a title to show
 * if the reference has none; `null` for references it does not know,
 * which are shown as text. An exception is thrown again by `parse`. */
export type XrefResolver = (ref: Xref) => string | { uri: string; title?: string } | null | undefined;

/** A directive or role function: it builds nodes with `cx` and returns the
 * ids of those that take its place. A thrown error becomes a system
 * message: of the error's `level` (0 to 4) with its `message` if it has a
 * numeric `level`, else an error naming it. */
export type ExtensionFunction = (cx: Context) => number[] | undefined;

/** A directive written in JavaScript: the numbers of arguments it requires
 * and accepts besides, whether the last may contain whitespace, and whether
 * it takes content, with the names of docutils' `Directive` attributes.
 * Options are given as text. */
export interface DirectiveDescription {
  run: ExtensionFunction;
  requiredArguments?: number;
  optionalArguments?: number;
  finalArgumentWhitespace?: boolean;
  hasContent?: boolean;
}

/** Directives and roles written in JavaScript, by name. A directive of a
 * standard directive's name takes its place. */
export interface Extensions {
  directives?: Record<string, DirectiveDescription>;
  roles?: Record<string, ExtensionFunction>;
}

/** The parser options; the defaults are safe for untrusted input. */
export interface ParseOptions {
  /** Allow the `raw` directive and role (default false). */
  rawEnabled?: boolean;
  /** Lets directives such as `include` read files with this function;
   * turns `fileInsertionEnabled` on. */
  files?: FileReader;
  /** Allow directives that read files (default: whether `files` is given). */
  fileInsertionEnabled?: boolean;
  /** Resolves the cross-references the document cannot resolve itself
   * (in the `"sphinx"` dialect). */
  xrefs?: XrefResolver;
  /** Directives and roles written in JavaScript. */
  extensions?: Extensions;
  /** Replace invalid UTF-8 in a `Uint8Array` instead of refusing it. */
  lossyUtf8?: boolean;
  /** Ignore a byte order mark at the start (default false). */
  stripBom?: boolean;
  /** The lowest level of system messages kept in the tree, 0 to 5 (none);
   * default 2. `diagnostics` has all of them. */
  reportLevel?: number;
  tabWidth?: number;
  /** The time the `date` directive formats: a `Date` or milliseconds. */
  date?: Date | number;
  lineLengthLimit?: number;
  doctitleXform?: boolean;
  docinfoXform?: boolean;
  sectsubtitleXform?: boolean;
  /** Run the standard transforms (default true). */
  applyTransforms?: boolean;
  smartQuotes?: boolean | "alternative";
  syntaxHighlight?: "none" | "long" | "short";
  legacyIds?: boolean;
  stripComments?: boolean;
  trimFootnoteReferenceSpace?: boolean;
  tocBacklinks?: "entry" | "top" | "none";
  /** Leave tables of contents to the writer: LaTeX's `\\tableofcontents`
   * (docutils' `use_latex_toc`; default false). */
  tocByWriter?: boolean;
  /** Leave section numbers to the writer: LaTeX numbers the sections
   * (docutils' `sectnum_xform` off; default false). */
  sectnumByWriter?: boolean;
  /** Leave citation references without a citation to the writer, for
   * `latexBibtex` (default false). */
  citationsByWriter?: boolean;
  maxInputBytes?: number;
  maxNestingDepth?: number;
  maxNodes?: number;
  maxNodesPerInputByte?: number;
  maxSubstitutionDepth?: number;
  maxSubstitutionBytes?: number;
  maxIncludeDepth?: number;
  maxTableCells?: number;
  /** The document's language, such as `"de"` (default `"en"`). */
  languageCode?: string;
  sourceName?: string;
  autoIdPrefix?: string;
  /** `"sphinx"` adds the single-document Sphinx subset. */
  dialect?: "docutils" | "sphinx";
  /** Sphinx's tags, for the `only` directive. */
  tags?: string[];
  defaultRole?: string;
}

/** The options of `parseDocstring`: those of `parse` (the dialect is
 * `"sphinx"` unless they say otherwise) and napoleon's settings. */
export interface DocstringOptions extends ParseOptions {
  /** The convention: `"auto"` (Google's and NumPy's, the default),
   * `"rest"`, `"google"` or `"numpy"`. */
  style?: "auto" | "rest" | "google" | "numpy";
  /** What the docstring documents, such as `"function"` or `"class"`. */
  what?: string;
  /** The name of what it documents. */
  name?: string;
  useAdmonitionForExamples?: boolean;
  useAdmonitionForNotes?: boolean;
  useAdmonitionForReferences?: boolean;
  /** Attributes as `:ivar:` fields (default false). */
  useIvar?: boolean;
  /** Parameters as `:param:` fields (default true). */
  useParam?: boolean;
  /** Return types as `:rtype:` fields (default true). */
  useRtype?: boolean;
  /** Keyword arguments as `:keyword:` fields (default true). */
  useKeyword?: boolean;
  /** Types as cross-references (default false). */
  preprocessTypes?: boolean;
  /** Markdown code fences as `code-block` directives (default false). */
  markdownFences?: boolean;
  /** Types written as others, with `preprocessTypes`. */
  typeAliases?: Record<string, string>;
  /** Sections napoleon does not know: a name (a generic section), or the
   * name and the section it is parsed as (a known section,
   * `"params_style"` or `"returns_style"`). */
  customSections?: (string | [string, string])[];
}

/** The writers' options; the defaults are safe for untrusted input. */
export interface RenderOptions {
  /** Safe for untrusted input (default true): HTML with only harmless
   * URLs and no `<meta http-equiv>`, LaTeX that keeps the document from
   * making TeX read or write files or define commands. */
  safe?: boolean;
  /** Embed images in HTML: raster images as `data:` URLs, SVG images as
   * `<svg>` elements (with `safe`, as `data:` URLs too), read with `files`. */
  embedImages?: boolean;
  /** Reads the images the HTML writer embeds, and the sizes of scaled
   * images. */
  files?: FileReader;
  initialHeaderLevel?: 1 | 2 | 3 | 4 | 5 | 6;
  compactLists?: boolean;
  compactFieldLists?: boolean;
  footnoteBacklinks?: boolean;
  contentsTitleBacklink?: boolean;
  sectionSelfLink?: boolean;
  cloakEmailAddresses?: boolean;
  lazyImages?: boolean;
  xmlDeclaration?: boolean;
  /** Put the elements of docutils' XML (`"xml"`) that are not inline on
   * lines of their own, indented (docutils' `indents`; default false). */
  xmlIndents?: boolean;
  /** Write the references of manual pages (`"man"`) with the macros `UR`
   * and `MT` instead of as text (docutils' `--macro-references`; default
   * false). */
  manMacroReferences?: boolean;
  /** The LaTeX document class (default `"article"`). */
  latexDocumentClass?: string;
  /** The options of the LaTeX document class (default `"a4paper"`). */
  latexDocumentOptions?: string;
  /** The LaTeX preamble, instead of docutils' default (PDF standard
   * fonts). */
  latexPreamble?: string;
  /** LaTeX packages or `.tex` files, referred to, not embedded. */
  latexStylesheets?: string | string[];
  /** The styles of LaTeX tables, such as `"booktabs"`, `"borderless"` or
   * `"colwidths-auto"` (default `"standard"`). */
  latexTableStyle?: string | string[];
  /** The BibTeX style and databases, for citation references without a
   * citation (parse with `citationsByWriter`). */
  latexBibtex?: string | string[];
  /** Write the authors, the date and the other bibliographic fields with
   * `\\maketitle` (docutils' `use_latex_docinfo`; default false). */
  latexDocinfo?: boolean;
  /** Write footnotes with LaTeX's `\\footnote` (default false). */
  latexFootnotes?: boolean;
  /** Write citations with LaTeX's `thebibliography` (docutils'
   * `use_latex_citations`; default false). */
  latexCitations?: boolean;
  /** The `styles.xml` of another ODT stylesheet. */
  odtStylesheet?: string;
  /** Links for references in ODT (docutils' `create_links`; default
   * false). */
  odtLinks?: boolean;
  /** ODT sections for the document's sections (default true). */
  odtSections?: boolean;
  /** Endnotes instead of footnotes in ODT (default false). */
  odtEndnotes?: boolean;
  /** Tables of contents as ODF's own (default true), not as lists. */
  odtNativeToc?: boolean;
  /** A line in the header of each ODT page, with fields such as `%p%`
   * (the page number; docutils' `custom_header`). */
  odtHeader?: string;
  /** A line in the footer of each ODT page. */
  odtFooter?: string;
  /** The author of comments and the creator of ODT documents. */
  odtCreator?: string;
  /** The creation time of ODT documents (default: none). */
  odtDate?: Date | number;
  /** Start Typst (`"typst"`) with the preamble that defines the `rst-*`
   * functions the body calls (default true); without it, a template
   * defines them. */
  typstPreamble?: boolean;
  /** Write math for the MathJax script at this URL (not with `mathOutput`). */
  mathjaxUrl?: string;
  mathOutput?: "latex" | "mathml";
  stylesheetLinks?: string | string[];
  flavor?: "docutils" | "sphinx";
  profile?: "browser" | "qt";
}
"##;

#[wasm_bindgen]
extern "C" {
    /// A `ParseOptions` object.
    #[wasm_bindgen(typescript_type = "ParseOptions")]
    pub type ParseOptions;
    /// A `DocstringOptions` object.
    #[wasm_bindgen(typescript_type = "DocstringOptions")]
    pub type DocstringOptions;
    /// A `RenderOptions` object.
    #[wasm_bindgen(typescript_type = "RenderOptions")]
    pub type RenderOptions;
    /// The name of a format.
    #[wasm_bindgen(typescript_type = "Format")]
    pub type FormatName;
    /// The name of a format of `renderBytes`.
    #[wasm_bindgen(typescript_type = "Format | BinaryFormat")]
    pub type AnyFormatName;
    /// The source of a document: a string, or UTF-8 bytes.
    #[wasm_bindgen(typescript_type = "string | Uint8Array")]
    pub type Source;
    /// A node of the tree, as an object.
    #[wasm_bindgen(typescript_type = "Node")]
    pub type NodeObject;
    /// An array of diagnostics.
    #[wasm_bindgen(typescript_type = "Diagnostic[]")]
    pub type Diagnostics;
    /// The parts of an HTML page.
    #[wasm_bindgen(typescript_type = "Record<string, string>")]
    pub type Parts;
}

/// Seeds the parser's hash maps when the module is instantiated:
/// WebAssembly has no source of randomness of its own, so hashes would
/// otherwise be the same in every run, and documents could be crafted to
/// make them collide (see `rstx::set_hash_seed`). The seed comes from
/// `crypto.getRandomValues`, which browsers, Node.js and Deno have; where
/// it is missing, from `Math.random` and the time, which is weaker.
#[wasm_bindgen(start)]
fn seed_hashes() {
    let bytes = js_sys::Uint8Array::new_with_length(16);
    let crypto = Reflect::get(&js_sys::global(), &JsValue::from_str("crypto"));
    let filled = crypto.is_ok_and(|crypto| {
        Reflect::get(&crypto, &JsValue::from_str("getRandomValues"))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .is_some_and(|get| get.call1(&crypto, &bytes).is_ok())
    });
    let mut seed = [0u8; 16];
    if filled {
        bytes.copy_to(&mut seed);
    } else {
        let now = js_sys::Date::now().to_bits().to_le_bytes();
        let random = js_sys::Math::random().to_bits().to_le_bytes();
        for (i, b) in seed.iter_mut().enumerate() {
            *b = if i < 8 { now.get(i) } else { random.get(i - 8) }
                .copied()
                .unwrap_or(0);
        }
    }
    rstx::set_hash_seed(seed);
}

/// The version of rstx, such as `"0.3.0"`.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// An `Error` named `InputError` for input the parser refuses, with the
/// `code` `TOO_LARGE` or `INVALID_UTF8`.
fn input_error(e: &InputError) -> JsValue {
    let error = js_sys::Error::new(&e.to_string());
    error.set_name("InputError");
    let code = match e {
        InputError::TooLarge { .. } => "TOO_LARGE",
        _ => "INVALID_UTF8",
    };
    let _ = Reflect::set(&error, &"code".into(), &code.into());
    error.into()
}

/// A parsed document. Free it with `free()` (or `using`) when it is no
/// longer needed; the garbage collector frees it too, later, where
/// JavaScript has `FinalizationRegistry`.
#[wasm_bindgen]
pub struct Document {
    doc: Doc,
    /// The tree and diagnostics as objects, made on first use.
    root: Option<JsValue>,
    diagnostics: Option<JsValue>,
}

/// Parses reStructuredText (a string, or UTF-8 bytes) with `options`.
/// Problems in the document do not make it fail: they become system
/// messages in the tree and `diagnostics`.
///
/// # Errors
///
/// An `InputError` for input that is too large or not UTF-8, and a
/// `TypeError` or `RangeError` for invalid options.
#[wasm_bindgen]
pub fn parse(source: &Source, options: Option<ParseOptions>) -> Result<Document, JsValue> {
    let options: JsValue = options.map_or(JsValue::UNDEFINED, Into::into);
    let parse = options::parse_options(&options, None)?;
    let files = parse.files.map(callbacks::Files);
    let xrefs = parse.xrefs.map(|function| callbacks::Xrefs {
        function,
        thrown: callbacks::Thrown::default(),
    });
    // The registry's functions stay registered until the parse is done.
    let extensions = parse
        .extensions
        .as_ref()
        .map(extensions::extensions)
        .transpose()?;
    let mut host = rstx::Host::default();
    host.files = files.as_ref().map(|f| f as &dyn rstx::FileResolver);
    host.xrefs = xrefs.as_ref().map(|x| x as &dyn rstx::XrefResolver);
    host.extensions = extensions.as_ref().map(|(ext, _)| ext);
    let value: &JsValue = source.as_ref();
    let doc = if let Some(text) = value.as_string() {
        rstx::parse_with(&text, &parse.opts, &host)
    } else if let Some(bytes) = value.dyn_ref::<js_sys::Uint8Array>() {
        rstx::parse_bytes_with(&bytes.to_vec(), &parse.opts, &host)
    } else {
        return Err(TypeError::new("the source must be a string or a Uint8Array").into());
    };
    if let Some(xrefs) = &xrefs {
        xrefs.thrown.take()?;
    }
    Document::new(doc)
}

/// Parses a Python docstring: its indentation removed, the sections of
/// Google's and NumPy's conventions converted as Sphinx's napoleon
/// converts them, and parsed with `options`, in the `"sphinx"` dialect
/// unless they say otherwise. The options are those of `parse` and
/// napoleon's settings. Positions point into `source`.
///
/// # Errors
///
/// As `parse`.
#[wasm_bindgen(js_name = parseDocstring)]
pub fn parse_docstring(
    source: &str,
    options: Option<DocstringOptions>,
) -> Result<Document, JsValue> {
    let options: JsValue = options.map_or(JsValue::UNDEFINED, Into::into);
    let mut docstring = rstx::docstring::DocstringOptions::default();
    let parse = options::parse_options(&options, Some(&mut docstring))?;
    let files = parse.files.map(callbacks::Files);
    let xrefs = parse.xrefs.map(|function| callbacks::Xrefs {
        function,
        thrown: callbacks::Thrown::default(),
    });
    // The registry's functions stay registered until the parse is done.
    let extensions = parse
        .extensions
        .as_ref()
        .map(extensions::extensions)
        .transpose()?;
    let mut host = rstx::Host::default();
    host.files = files.as_ref().map(|f| f as &dyn rstx::FileResolver);
    host.xrefs = xrefs.as_ref().map(|x| x as &dyn rstx::XrefResolver);
    host.extensions = extensions.as_ref().map(|(ext, _)| ext);
    let doc = rstx::docstring::parse_with(source, &docstring, &parse.opts, &host);
    if let Some(xrefs) = &xrefs {
        xrefs.thrown.take()?;
    }
    Document::new(doc)
}

fn format_name(name: Option<FormatName>) -> Result<String, JsValue> {
    format_string(name.as_ref().map(AsRef::as_ref))
}

fn format_string(name: Option<&JsValue>) -> Result<String, JsValue> {
    match name {
        None => Ok("html".to_owned()),
        Some(value) => value
            .as_string()
            .ok_or_else(|| TypeError::new("the format must be a string").into()),
    }
}

/// The document in `format` as bytes: OpenDocument text, or the UTF-8
/// of a text format.
fn render_bytes(
    doc: &Doc,
    format: &str,
    writers: &options::Writers,
    files: Option<&dyn rstx::FileResolver>,
) -> Result<Vec<u8>, JsValue> {
    if format == "odt" {
        return Ok(rstx::odt::convert_with(doc, &writers.odt, files).bytes);
    }
    render(doc, format, writers, files).map(String::into_bytes)
}

fn render(
    doc: &Doc,
    format: &str,
    writers: &options::Writers,
    files: Option<&dyn rstx::FileResolver>,
) -> Result<String, JsValue> {
    let html = &writers.html;
    let markdown = |flavor| {
        let mut o = MarkdownOptions::default();
        o.flavor = flavor;
        rstx::markdown::to_string(doc, &o)
    };
    Ok(match format {
        "html" => rstx::html::parts_with(doc, html, files).html_body,
        "html-page" => rstx::html::to_string_with(doc, html, files),
        "json" => rstx::json::to_string(doc),
        "markdown" => markdown(Flavor::Gfm),
        "commonmark" => markdown(Flavor::CommonMark),
        "myst" => markdown(Flavor::Myst),
        "text" => rstx::text::to_string(doc),
        "pseudoxml" => rstx::pseudoxml::to_string(doc),
        "xml" => rstx::xml::to_string(doc, &writers.xml),
        "man" => rstx::man::to_string(doc, &writers.man),
        "typst" => rstx::typst::to_string(doc, &writers.typst),
        "docbook" => rstx::docbook::to_string(doc, &rstx::docbook::DocBookOptions::default()),
        "odt" => {
            return Err(js_sys::RangeError::new(
                "\"odt\" is a binary format; use renderBytes or convertBytes",
            )
            .into());
        }
        "latex" | "xetex" => {
            let mut latex = writers.latex.clone();
            latex.engine = if format == "latex" {
                rstx::latex::Engine::PdfTex
            } else {
                rstx::latex::Engine::XeTex
            };
            rstx::latex::to_string(doc, &latex)
        }
        _ => {
            return Err(js_sys::RangeError::new(&format!(
                "unknown format \"{format}\"; expected one of \"html\", \"html-page\", \"json\", \
                 \"markdown\", \"commonmark\", \"myst\", \"text\", \"pseudoxml\", \"xml\", \"man\", \
                 \"latex\", \"xetex\", \"typst\", \"docbook\""
            ))
            .into());
        }
    })
}

impl Document {
    fn new(doc: Result<Doc, InputError>) -> Result<Document, JsValue> {
        Ok(Document {
            doc: doc.map_err(|e| input_error(&e))?,
            root: None,
            diagnostics: None,
        })
    }
}

#[wasm_bindgen]
impl Document {
    /// The source the document was parsed from; positions are offsets
    /// into it.
    #[wasm_bindgen(getter)]
    pub fn source(&self) -> String {
        self.doc.source().to_owned()
    }

    /// The root of the tree, of type `"document"`: plain objects, made on
    /// first use, which stay valid after `free()`.
    #[wasm_bindgen(getter)]
    pub fn root(&mut self) -> NodeObject {
        let doc = &self.doc;
        self.root
            .get_or_insert_with(|| tree::node(&tree::Positions::new(doc), doc.root()).into())
            .clone()
            .unchecked_into()
    }

    /// Every problem found, also those below the report level, which the
    /// tree leaves out.
    #[wasm_bindgen(getter)]
    pub fn diagnostics(&mut self) -> Diagnostics {
        let doc = &self.doc;
        self.diagnostics
            .get_or_insert_with(|| {
                let positions = tree::Positions::new(doc);
                doc.diagnostics()
                    .iter()
                    .map(|d| tree::diagnostic(&positions, d))
                    .collect::<Array>()
                    .into()
            })
            .clone()
            .unchecked_into()
    }

    /// Writes the document in `format` (default `"html"`, the body of a
    /// page) with `options`.
    ///
    /// # Errors
    ///
    /// A `TypeError` or `RangeError` for an unknown format or invalid
    /// options.
    pub fn render(
        &self,
        format: Option<FormatName>,
        options: Option<RenderOptions>,
    ) -> Result<String, JsValue> {
        let (writers, files) =
            options::render_options(&options.map_or(JsValue::UNDEFINED, Into::into))?;
        let files = files.map(callbacks::Files);
        render(
            &self.doc,
            &format_name(format)?,
            &writers,
            files.as_ref().map(|f| f as &dyn rstx::FileResolver),
        )
    }

    /// The document in `format` (`"odt"`, OpenDocument text, or a text
    /// format as UTF-8) with `options`, as bytes. The ODT writer reads the
    /// images it stores through `files`, with their paths relative to the
    /// document's source.
    ///
    /// # Errors
    ///
    /// A `TypeError` or `RangeError` for an unknown format or invalid
    /// options.
    #[wasm_bindgen(js_name = renderBytes)]
    pub fn render_bytes(
        &self,
        format: Option<AnyFormatName>,
        options: Option<RenderOptions>,
    ) -> Result<Vec<u8>, JsValue> {
        let (writers, files) =
            options::render_options(&options.map_or(JsValue::UNDEFINED, Into::into))?;
        let files = files.map(callbacks::Files);
        render_bytes(
            &self.doc,
            &format_string(format.as_ref().map(AsRef::as_ref))?,
            &writers,
            files.as_ref().map(|f| f as &dyn rstx::FileResolver),
        )
    }

    /// The parts of the document's HTML page, as docutils' `publish_parts`
    /// returns them: `whole`, `head`, `stylesheet`, `body`, `html_body`,
    /// `title`, `docinfo` and the others (more may be added).
    ///
    /// # Errors
    ///
    /// A `TypeError` or `RangeError` for invalid options.
    #[wasm_bindgen(js_name = htmlParts)]
    pub fn html_parts(&self, options: Option<RenderOptions>) -> Result<Parts, JsValue> {
        let (writers, files) =
            options::render_options(&options.map_or(JsValue::UNDEFINED, Into::into))?;
        let files = files.map(callbacks::Files);
        let parts = rstx::html::parts_with(
            &self.doc,
            &writers.html,
            files.as_ref().map(|f| f as &dyn rstx::FileResolver),
        );
        let json = parts.to_json();
        Ok(js_sys::JSON::parse(&json)?.unchecked_into())
    }
}

/// Parses `source` with the default options, which are safe for untrusted
/// input, and writes it in `format` (default `"html"`): a conversion in one
/// call.
///
/// # Errors
///
/// An `InputError` for input that is too large, and a `TypeError` or
/// `RangeError` for an unknown format.
#[wasm_bindgen]
pub fn convert(source: &str, format: Option<FormatName>) -> Result<String, JsValue> {
    let format = format_name(format)?;
    let mut opts = rstx::ParseOptions::default();
    if matches!(format.as_str(), "latex" | "xetex") {
        // The settings docutils' LaTeX writers change.
        opts.toc_by_writer = true;
        opts.trim_footnote_reference_space = true;
    }
    let doc = rstx::parse(source, &opts).map_err(|e| input_error(&e))?;
    render(&doc, &format, &options::Writers::default(), None)
}

/// Parses `source` with the default options, which are safe for untrusted
/// input, and writes the document in `format` as bytes, as `"odt"`
/// (OpenDocument text) needs.
///
/// # Errors
///
/// An `InputError` for input that is too large, and a `TypeError` or
/// `RangeError` for an unknown format.
#[wasm_bindgen(js_name = convertBytes)]
pub fn convert_bytes(source: &str, format: Option<AnyFormatName>) -> Result<Vec<u8>, JsValue> {
    let format = format_string(format.as_ref().map(AsRef::as_ref))?;
    let mut opts = rstx::ParseOptions::default();
    if matches!(format.as_str(), "latex" | "xetex") {
        opts.toc_by_writer = true;
        opts.trim_footnote_reference_space = true;
    }
    let doc = rstx::parse(source, &opts).map_err(|e| input_error(&e))?;
    render_bytes(&doc, &format, &options::Writers::default(), None)
}
