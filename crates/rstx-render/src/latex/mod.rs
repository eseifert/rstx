// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! LaTeX, as docutils' `latex2e` writer (`rst2latex`) writes it, or for
//! XeTeX and LuaTeX as its `xetex` writer (`rst2xetex`) does.
//!
//! The output is docutils' byte for byte, except for the generator comment
//! (which names rstx). Stylesheets are linked, never embedded, and only
//! the built-in templates and templates given as text are used; nothing is
//! read from files. Where docutils' writer fails on a node it does not
//! know (Sphinx's nodes, for example), rstx writes the node's content.
//!
//! docutils' LaTeX writer changes how docutils parses: it leaves the table
//! of contents to LaTeX by default (`use_latex_toc`), and the transforms
//! then keep the options of the `contents` directive, and with footnote
//! references as superscripts (the default), the space before them is
//! removed. For docutils' output, parse with
//! [`ParseOptions::toc_by_writer`](rstx_core::ParseOptions::toc_by_writer)
//! and
//! [`ParseOptions::trim_footnote_reference_space`](rstx_core::ParseOptions::trim_footnote_reference_space),
//! as `rstx::convert` does. Documents parsed without the first get a plain
//! `\tableofcontents`. With
//! [`ParseOptions::sectnum_by_writer`](rstx_core::ParseOptions::sectnum_by_writer),
//! LaTeX numbers the sections instead of the `sectnum` directive.

mod tables;
mod translator;

use rstx_core::{Diagnostic, Document};

pub use crate::html::{Attribution, FootnoteReferences};

/// The TeX engine the LaTeX is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Engine {
    /// pdfLaTeX and other 8-bit engines (docutils' `latex2e` writer).
    #[default]
    PdfTex,
    /// XeTeX and LuaTeX, with Unicode fonts (docutils' `xetex` writer).
    XeTex,
}

/// The template the parts of the document are filled in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Template {
    /// docutils' default for the engine (`default.tex` or `xelatex.tex`).
    #[default]
    Default,
    /// docutils' `titlepage.tex`: the title on a page of its own.
    TitlePage,
    /// docutils' `titlingpage.tex`, for the `memoir` class.
    TitlingPage,
    /// A template of its own, with docutils' `$part` placeholders (see
    /// [`LatexParts`]).
    Custom(String),
}

/// The options of the LaTeX writer, docutils' settings of the same names.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LatexOptions {
    /// The TeX engine (default: pdfTeX).
    pub engine: Engine,
    /// The document class (`documentclass`; default `article`).
    pub documentclass: String,
    /// The options of the document class, separated by commas
    /// (`documentoptions`; default `a4paper`).
    pub documentoptions: String,
    /// Footnote references as superscripts (the default) or in brackets.
    pub footnote_references: FootnoteReferences,
    /// Citations with `\cite` and a bibliography (`use_latex_citations`;
    /// default off: citations are figures).
    pub use_latex_citations: bool,
    /// How block quote attributions are marked (default: a dash).
    pub attribution: Attribution,
    /// The stylesheets (packages or files of LaTeX code), linked with
    /// `\usepackage` or `\input` (`stylesheet`); `docutils` is docutils'
    /// `docutils.sty`, which replaces the fallback definitions.
    pub stylesheets: Vec<String>,
    /// LaTeX for the preamble (`latex_preamble`; `None`: docutils'
    /// default, which selects fonts).
    pub latex_preamble: Option<String>,
    /// The template.
    pub template: Template,
    /// The table of contents by LaTeX (`use_latex_toc`; default on).
    pub use_latex_toc: bool,
    /// Parts above the sections (`use_part_section`; default off).
    pub use_part_section: bool,
    /// Authors and the date in the title, not in a table of bibliographic
    /// fields (`use_latex_docinfo`; default off).
    pub use_latex_docinfo: bool,
    /// LaTeX's `abstract` environment for the abstract
    /// (`use_latex_abstract`; default off).
    pub use_latex_abstract: bool,
    /// The color of links, or `false` for none (`hyperlink_color`;
    /// default `blue`).
    pub hyperlink_color: String,
    /// Further options of the `hyperref` package (`hyperref_options`).
    pub hyperref_options: String,
    /// Compound enumerators for nested enumerated lists, such as `1.a`
    /// (`compound_enumerators`; default off).
    pub compound_enumerators: bool,
    /// Section numbers before compound enumerators
    /// (`section_prefix_for_enumerators`; default off).
    pub section_prefix_for_enumerators: bool,
    /// The separator after the section number
    /// (`section_enumerator_separator`; default `-`).
    pub section_enumerator_separator: String,
    /// The environment of literal blocks, with options, such as `verbatim`
    /// or `lstlisting` (`literal_block_env`; default: `alltt`).
    pub literal_block_env: String,
    /// The style of tables: `standard`, `booktabs`, `borderless` and
    /// `colwidths-auto` (`table_style`; default `standard`).
    pub table_style: Vec<String>,
    /// The option of the `graphicx` package (`graphicx_option`).
    pub graphicx_option: String,
    /// The font encodings of the `fontenc` package (`font_encoding`;
    /// default `T1`; ignored for XeTeX).
    pub font_encoding: String,
    /// The command for internal references, such as `ref` or `pageref`,
    /// instead of their text (`reference_label`).
    pub reference_label: String,
    /// The BibTeX style and databases (`use_bibtex`). Citation references
    /// without a citation are cited from the databases when the document
    /// is parsed with
    /// [`ParseOptions::citations_by_writer`](rstx_core::ParseOptions::citations_by_writer).
    pub use_bibtex: Vec<String>,
    /// docutils' older functions with class values for titles and
    /// admonitions (`legacy_class_functions`; default off).
    pub legacy_class_functions: bool,
    /// docutils' older column widths of tables (`legacy_column_widths`;
    /// default on, as in docutils 0.23).
    pub legacy_column_widths: bool,
    /// Footnotes with LaTeX's `\footnote` (`latex_footnotes`; default off).
    pub latex_footnotes: bool,
    /// Safe for untrusted input (default on): the document's text cannot
    /// become TeX's commands that read or write files, run programs or
    /// define commands. Math that uses one (`\input`, `\write`, `\def`,
    /// `\csname`, catcode changes such as `\makeatletter`, the primitives of
    /// pdfTeX, XeTeX and LuaTeX, ... or `^^`) is written as text; link
    /// targets with `^^` or unbalanced braces, which would end the link's
    /// argument, get `^`, `{` and `}` percent-encoded; `^^` in literal
    /// blocks is broken up (`^{}^`), as TeX reads `^^5c` as a backslash
    /// where a block is in a command's argument; and literal blocks in a
    /// verbatim `literal_block_env` that contain its `\end` or `^^` are
    /// written escaped. docutils writes all of them as they are, so that a document
    /// can make LaTeX read files into its output. Image paths with
    /// characters LaTeX reads as markup are always left out. Images are
    /// still read from any path the document names: compile untrusted
    /// documents with TeX Live's `openin_any=p`, which also refuses reading
    /// files outside the working directory.
    pub safe: bool,
}

impl Default for LatexOptions {
    fn default() -> Self {
        LatexOptions {
            engine: Engine::default(),
            documentclass: "article".to_owned(),
            documentoptions: "a4paper".to_owned(),
            footnote_references: FootnoteReferences::Superscript,
            use_latex_citations: false,
            attribution: Attribution::default(),
            stylesheets: Vec::new(),
            latex_preamble: None,
            template: Template::default(),
            use_latex_toc: true,
            use_part_section: false,
            use_latex_docinfo: false,
            use_latex_abstract: false,
            hyperlink_color: "blue".to_owned(),
            hyperref_options: String::new(),
            compound_enumerators: false,
            section_prefix_for_enumerators: false,
            section_enumerator_separator: "-".to_owned(),
            literal_block_env: String::new(),
            table_style: vec!["standard".to_owned()],
            graphicx_option: String::new(),
            font_encoding: "T1".to_owned(),
            reference_label: String::new(),
            use_bibtex: Vec::new(),
            legacy_class_functions: false,
            legacy_column_widths: true,
            latex_footnotes: false,
            safe: true,
        }
    }
}

impl LatexOptions {
    /// docutils' defaults for `engine`: XeTeX has no font encoding.
    pub fn for_engine(engine: Engine) -> Self {
        let mut opts = LatexOptions {
            engine,
            ..LatexOptions::default()
        };
        if engine == Engine::XeTex {
            opts.font_encoding = String::new();
        }
        opts
    }
}

/// The parts of a LaTeX document, as docutils' `publish_parts` returns
/// them for its LaTeX writers; the template has a `$name` placeholder for
/// each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct LatexParts {
    /// The whole document.
    pub whole: String,
    /// `\documentclass`.
    pub head_prefix: String,
    /// The packages and settings the document needs.
    pub requirements: String,
    /// [`LatexOptions::latex_preamble`].
    pub latex_preamble: String,
    /// The stylesheets.
    pub stylesheet: String,
    /// Definitions of docutils' commands the stylesheets lack.
    pub fallbacks: String,
    /// The setup of the `hyperref` package and the PDF's properties.
    pub pdfsetup: String,
    /// `\title`, `\author` and `\date`.
    pub titledata: String,
    /// The document's title.
    pub title: String,
    /// The document's subtitle.
    pub subtitle: String,
    /// `\maketitle`, if the document has a title.
    pub body_pre_docinfo: String,
    /// The table of bibliographic fields.
    pub docinfo: String,
    /// The dedication.
    pub dedication: String,
    /// The abstract.
    pub abstract_: String,
    /// The document's body.
    pub body: String,
    /// What the writer reported, as docutils' reporter reports it.
    pub diagnostics: Vec<Diagnostic>,
}

/// Writes `doc` as a LaTeX document.
pub fn to_string(doc: &Document, opts: &LatexOptions) -> String {
    parts(doc, opts).whole
}

/// Writes `doc` as LaTeX and returns its parts.
pub fn parts(doc: &Document, opts: &LatexOptions) -> LatexParts {
    translator::Translator::new(doc, opts).run()
}

/// The template's text for `opts`.
fn template(opts: &LatexOptions) -> &str {
    let name = match &opts.template {
        Template::Custom(text) => return text,
        Template::Default if opts.engine == Engine::XeTex => "xelatex.tex",
        Template::Default => "default.tex",
        Template::TitlePage => "titlepage.tex",
        Template::TitlingPage => "titlingpage.tex",
    };
    tables::TEMPLATES
        .iter()
        .find(|&&(n, _)| n == name)
        .map_or("", |&(_, text)| text)
}

/// Python's `string.Template(template).substitute(parts)`: `$name` and
/// `${name}` are replaced by the parts, `$$` by `$`; unknown names stay.
fn substitute(template: &str, part: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(i) = rest.find('$') {
        out.push_str(rest.get(..i).unwrap_or_default());
        let after = rest.get(i + 1..).unwrap_or_default();
        if let Some(tail) = after.strip_prefix('$') {
            out.push('$');
            rest = tail;
            continue;
        }
        let (name, len) = if let Some(braced) = after.strip_prefix('{') {
            match braced.find('}') {
                Some(end) => (braced.get(..end).unwrap_or_default(), end + 2),
                None => ("", 0),
            }
        } else {
            let end = after
                .char_indices()
                .find(|&(j, c)| {
                    !(c == '_' || c.is_ascii_alphabetic() || (j > 0 && c.is_ascii_digit()))
                })
                .map_or(after.len(), |(j, _)| j);
            (after.get(..end).unwrap_or_default(), end)
        };
        if let Some(value) = part(name).filter(|_| !name.is_empty()) {
            out.push_str(&value);
            rest = after.get(len..).unwrap_or_default();
        } else {
            out.push('$');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_filled_like_python_templates() {
        let part = |name: &str| (name == "a").then(|| "A".to_owned());
        assert_eq!(substitute("$a ${a}b $$a $b x$", part), "A Ab $a $b x$");
    }
}
