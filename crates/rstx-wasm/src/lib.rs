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

mod options;
mod tree;

use js_sys::{Array, Reflect, TypeError};
use rstx::markdown::{Flavor, MarkdownOptions};
use rstx::{Document as Doc, InputError};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &'static str = r##"
/** An output format of `render` and `convert`. */
export type Format = "html" | "html-page" | "json" | "markdown" | "commonmark" | "myst" | "text" | "pseudoxml";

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

/** The parser options; the defaults are safe for untrusted input. */
export interface ParseOptions {
  /** Allow the `raw` directive and role (default false). */
  rawEnabled?: boolean;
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

/** The writers' options; the defaults are safe for untrusted input. */
export interface RenderOptions {
  /** Only harmless URLs, no `<meta http-equiv>` (default true). */
  safe?: boolean;
  initialHeaderLevel?: 1 | 2 | 3 | 4 | 5 | 6;
  compactLists?: boolean;
  compactFieldLists?: boolean;
  footnoteBacklinks?: boolean;
  tocBacklinks?: boolean;
  sectionSelfLink?: boolean;
  cloakEmailAddresses?: boolean;
  lazyImages?: boolean;
  xmlDeclaration?: boolean;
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
    /// A `RenderOptions` object.
    #[wasm_bindgen(typescript_type = "RenderOptions")]
    pub type RenderOptions;
    /// The name of a format.
    #[wasm_bindgen(typescript_type = "Format")]
    pub type FormatName;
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
    let opts =
        options::parse_options(options.as_ref().map_or(&JsValue::UNDEFINED, |o| o.as_ref()))?;
    let value: &JsValue = source.as_ref();
    let doc = if let Some(text) = value.as_string() {
        rstx::parse(&text, &opts)
    } else if let Some(bytes) = value.dyn_ref::<js_sys::Uint8Array>() {
        rstx::parse_bytes(&bytes.to_vec(), &opts)
    } else {
        return Err(TypeError::new("the source must be a string or a Uint8Array").into());
    }
    .map_err(|e| input_error(&e))?;
    Ok(Document {
        doc,
        root: None,
        diagnostics: None,
    })
}

fn format_name(name: Option<FormatName>) -> Result<String, JsValue> {
    match name {
        None => Ok("html".to_owned()),
        Some(name) => {
            let value: &JsValue = name.as_ref();
            value
                .as_string()
                .ok_or_else(|| TypeError::new("the format must be a string").into())
        }
    }
}

fn render(doc: &Doc, format: &str, html: &rstx::html::HtmlOptions) -> Result<String, JsValue> {
    let markdown = |flavor| {
        let mut o = MarkdownOptions::default();
        o.flavor = flavor;
        rstx::markdown::to_string(doc, &o)
    };
    Ok(match format {
        "html" => rstx::html::parts_with(doc, html, None).html_body,
        "html-page" => rstx::html::to_string_with(doc, html, None),
        "json" => rstx::json::to_string(doc),
        "markdown" => markdown(Flavor::Gfm),
        "commonmark" => markdown(Flavor::CommonMark),
        "myst" => markdown(Flavor::Myst),
        "text" => rstx::text::to_string(doc),
        "pseudoxml" => rstx::pseudoxml::to_string(doc),
        _ => {
            return Err(js_sys::RangeError::new(&format!(
                "unknown format \"{format}\"; expected one of \"html\", \"html-page\", \"json\", \
                 \"markdown\", \"commonmark\", \"myst\", \"text\", \"pseudoxml\""
            ))
            .into());
        }
    })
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
        let html =
            options::render_options(options.as_ref().map_or(&JsValue::UNDEFINED, |o| o.as_ref()))?;
        render(&self.doc, &format_name(format)?, &html)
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
        let html =
            options::render_options(options.as_ref().map_or(&JsValue::UNDEFINED, |o| o.as_ref()))?;
        let json = rstx::html::parts_with(&self.doc, &html, None).to_json();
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
    let doc = rstx::parse(source, &rstx::ParseOptions::default()).map_err(|e| input_error(&e))?;
    render(&doc, &format, &rstx::html::HtmlOptions::default())
}
