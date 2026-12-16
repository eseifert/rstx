// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! JavaScript option objects: `ParseOptions` and `RenderOptions`, with
//! camelCase keys. Unknown keys and values of the wrong type are
//! `TypeError`s, values out of range `RangeError`s, so that typos do not
//! go unnoticed.

use js_sys::{Array, Function, Object, RangeError, Reflect, TypeError};
use rstx::docstring::{CustomSection, DocstringOptions, DocstringStyle};
use rstx::html::{HtmlFlavor, HtmlOptions, HtmlProfile, MathOutput, Stylesheet};
use rstx::{Dialect, ParseOptions, SmartQuotes, SyntaxHighlight, TocBacklinks};
use wasm_bindgen::{JsCast, JsValue};

/// The entries of an options object; none for `undefined` or `null`.
fn entries(options: &JsValue, what: &str) -> Result<Vec<(String, JsValue)>, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(Vec::new());
    }
    let Some(object) = options.dyn_ref::<Object>() else {
        return Err(TypeError::new(&format!("{what} must be an object")).into());
    };
    Object::entries(object)
        .iter()
        .map(|entry| {
            let pair: Array = entry.unchecked_into();
            let key = pair.get(0).as_string().unwrap_or_default();
            Ok((key, pair.get(1)))
        })
        .collect()
}

fn type_error(key: &str, expected: &str) -> JsValue {
    TypeError::new(&format!("option {key} must be {expected}")).into()
}

fn range_error(key: &str, expected: &str) -> JsValue {
    RangeError::new(&format!("option {key} must be {expected}")).into()
}

fn boolean(key: &str, value: &JsValue) -> Result<bool, JsValue> {
    value.as_bool().ok_or_else(|| type_error(key, "a boolean"))
}

fn string(key: &str, value: &JsValue) -> Result<String, JsValue> {
    value.as_string().ok_or_else(|| type_error(key, "a string"))
}

/// A whole number from `min` to `max`.
fn number(key: &str, value: &JsValue, min: u32, max: u32) -> Result<u32, JsValue> {
    let n = value.as_f64().ok_or_else(|| type_error(key, "a number"))?;
    if n.fract() != 0.0 || !(f64::from(min)..=f64::from(max)).contains(&n) {
        return Err(range_error(
            key,
            &format!("a whole number from {min} to {max}"),
        ));
    }
    // A whole number in the range of u32.
    #[allow(clippy::cast_sign_loss)]
    Ok(n as u32)
}

fn count32(key: &str, value: &JsValue) -> Result<u32, JsValue> {
    number(key, value, 0, u32::MAX)
}

fn size(key: &str, value: &JsValue) -> Result<usize, JsValue> {
    // Wasm's usize has 32 bits, so larger sizes cannot be needed.
    let n = count32(key, value)?;
    usize::try_from(n).map_err(|_| range_error(key, "smaller"))
}

/// One of `choices`, given by name.
fn choice<T: Copy>(key: &str, value: &JsValue, choices: &[(&str, T)]) -> Result<T, JsValue> {
    let names = choices
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let name = value
        .as_string()
        .ok_or_else(|| type_error(key, &format!("one of {names}")))?;
    choices
        .iter()
        .find(|(n, _)| *n == name)
        .map(|&(_, v)| v)
        .ok_or_else(|| range_error(key, &format!("one of {names}")))
}

/// Strings given as an array of strings, or as one string.
fn strings(key: &str, value: &JsValue) -> Result<Vec<String>, JsValue> {
    if let Some(s) = value.as_string() {
        return Ok(vec![s]);
    }
    if !Array::is_array(value) {
        return Err(type_error(key, "an array of strings"));
    }
    Array::from(value)
        .iter()
        .map(|item| {
            item.as_string()
                .ok_or_else(|| type_error(key, "an array of strings"))
        })
        .collect()
}

/// A string of comma-separated items or an array of strings (each of
/// which may have commas too), as a list of the items.
fn comma_list(key: &str, value: &JsValue) -> Result<Vec<String>, JsValue> {
    Ok(strings(key, value)?
        .iter()
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect())
}

fn function(key: &str, value: &JsValue) -> Result<Function, JsValue> {
    value
        .dyn_ref::<Function>()
        .cloned()
        .ok_or_else(|| type_error(key, "a function"))
}

/// What a `ParseOptions` object gives: the parser options and the
/// functions the parser calls.
pub(crate) struct Parse {
    pub(crate) opts: ParseOptions,
    pub(crate) files: Option<Function>,
    pub(crate) xrefs: Option<Function>,
    pub(crate) extensions: Option<JsValue>,
}

/// The parser options of a `ParseOptions` object, and for a docstring
/// (`docstring` given) napoleon's settings of a `DocstringOptions` object,
/// in the Sphinx dialect unless the options say otherwise.
pub(crate) fn parse_options(
    options: &JsValue,
    mut docstring: Option<&mut DocstringOptions>,
) -> Result<Parse, JsValue> {
    let mut opts = ParseOptions::default();
    if docstring.is_some() {
        opts.dialect = Dialect::SphinxSubset;
    }
    let (mut files, mut xrefs, mut insertion, mut extensions) = (None, None, None, None);
    for (key, value) in entries(options, "options")? {
        if value.is_undefined() {
            continue;
        }
        let k = key.as_str();
        match k {
            "rawEnabled" => opts.raw_enabled = boolean(k, &value)?,
            "fileInsertionEnabled" => insertion = Some(boolean(k, &value)?),
            "files" => files = Some(function(k, &value)?),
            "xrefs" => xrefs = Some(function(k, &value)?),
            "extensions" => extensions = Some(value),
            "lossyUtf8" => opts.lossy_utf8 = boolean(k, &value)?,
            "stripBom" => opts.strip_bom = boolean(k, &value)?,
            "reportLevel" => opts.report_level = number(k, &value, 0, 5)? as u8,
            "tabWidth" => opts.tab_width = number(k, &value, 0, 64)?,
            "date" => opts.date = Some(timestamp(k, &value)?),
            "lineLengthLimit" => opts.line_length_limit = size(k, &value)?,
            "doctitleXform" => opts.doctitle_xform = boolean(k, &value)?,
            "docinfoXform" => opts.docinfo_xform = boolean(k, &value)?,
            "sectsubtitleXform" => opts.sectsubtitle_xform = boolean(k, &value)?,
            "applyTransforms" => opts.apply_transforms = boolean(k, &value)?,
            "smartQuotes" => {
                opts.smart_quotes = match value.as_bool() {
                    Some(true) => SmartQuotes::On,
                    Some(false) => SmartQuotes::Off,
                    None if value.as_string().as_deref() == Some("alternative") => {
                        SmartQuotes::Alternative
                    }
                    None => return Err(type_error(k, "a boolean or \"alternative\"")),
                };
            }
            "syntaxHighlight" => {
                opts.syntax_highlight = choice(
                    k,
                    &value,
                    &[
                        ("none", SyntaxHighlight::None),
                        ("long", SyntaxHighlight::Long),
                        ("short", SyntaxHighlight::Short),
                    ],
                )?;
            }
            "legacyIds" => opts.legacy_ids = boolean(k, &value)?,
            "stripComments" => opts.strip_comments = boolean(k, &value)?,
            "trimFootnoteReferenceSpace" => {
                opts.trim_footnote_reference_space = boolean(k, &value)?;
            }
            "tocByWriter" => opts.toc_by_writer = boolean(k, &value)?,
            "sectnumByWriter" => opts.sectnum_by_writer = boolean(k, &value)?,
            "citationsByWriter" => opts.citations_by_writer = boolean(k, &value)?,
            "tocBacklinks" => {
                opts.toc_backlinks = choice(
                    k,
                    &value,
                    &[
                        ("entry", TocBacklinks::Entry),
                        ("top", TocBacklinks::Top),
                        ("none", TocBacklinks::None),
                    ],
                )?;
            }
            "languageCode" => opts.language_code = string(k, &value)?,
            "sourceName" => opts.source_name = string(k, &value)?,
            "autoIdPrefix" => opts.auto_id_prefix = string(k, &value)?,
            "dialect" => {
                opts.dialect = choice(
                    k,
                    &value,
                    &[
                        ("docutils", Dialect::Docutils),
                        ("sphinx", Dialect::SphinxSubset),
                    ],
                )?;
            }
            "tags" => opts.tags = Some(strings(k, &value)?),
            "keepWarnings" => opts.keep_warnings = boolean(k, &value)?,
            "defaultRole" => {
                let role = string(k, &value)?;
                opts.default_role = (!role.is_empty()).then_some(role);
            }
            _ if limit_option(&mut opts.limits, k, &value)? => {}
            _ => match docstring.as_deref_mut() {
                Some(d) => docstring_option(d, k, &value)?,
                None => return Err(TypeError::new(&format!("unknown parse option {key}")).into()),
            },
        }
    }
    // A files function turns file insertion on, unless the options say.
    opts.file_insertion_enabled = insertion.unwrap_or(files.is_some());
    Ok(Parse {
        opts,
        files,
        xrefs,
        extensions,
    })
}

/// Sets the limit `key`; false if there is no such limit.
fn limit_option(limits: &mut rstx::Limits, key: &str, value: &JsValue) -> Result<bool, JsValue> {
    match key {
        "maxInputBytes" => limits.max_input_bytes = size(key, value)?,
        "maxNestingDepth" => limits.max_nesting_depth = count32(key, value)?,
        "maxNodes" => limits.max_nodes = count32(key, value)?,
        "maxNodesPerInputByte" => limits.max_nodes_per_input_byte = count32(key, value)?,
        "maxSubstitutionDepth" => limits.max_substitution_depth = count32(key, value)?,
        "maxSubstitutionBytes" => limits.max_substitution_bytes = size(key, value)?,
        "maxIncludeDepth" => limits.max_include_depth = count32(key, value)?,
        "maxTableCells" => limits.max_table_cells = count32(key, value)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Sets napoleon's setting `key` of a `DocstringOptions` object.
fn docstring_option(d: &mut DocstringOptions, key: &str, value: &JsValue) -> Result<(), JsValue> {
    match key {
        "style" => {
            d.style = choice(
                key,
                value,
                &[
                    ("auto", DocstringStyle::Auto),
                    ("rest", DocstringStyle::Rest),
                    ("google", DocstringStyle::Google),
                    ("numpy", DocstringStyle::Numpy),
                ],
            )?;
        }
        "what" => d.what = string(key, value)?,
        "name" => d.name = string(key, value)?,
        "useAdmonitionForExamples" => d.use_admonition_for_examples = boolean(key, value)?,
        "useAdmonitionForNotes" => d.use_admonition_for_notes = boolean(key, value)?,
        "useAdmonitionForReferences" => d.use_admonition_for_references = boolean(key, value)?,
        "useIvar" => d.use_ivar = boolean(key, value)?,
        "useParam" => d.use_param = boolean(key, value)?,
        "useRtype" => d.use_rtype = boolean(key, value)?,
        "useKeyword" => d.use_keyword = boolean(key, value)?,
        "preprocessTypes" => d.preprocess_types = boolean(key, value)?,
        "markdownFences" => d.markdown_fences = boolean(key, value)?,
        "typeAliases" => {
            for (name, target) in entries(value, "option typeAliases")? {
                d.type_aliases.push((name, string(key, &target)?));
            }
        }
        "customSections" => {
            if !Array::is_array(value) {
                return Err(type_error(key, "an array"));
            }
            for section in Array::from(value).iter() {
                let expected = "an array of names and [name, like] pairs";
                d.custom_sections
                    .push(if let Some(name) = section.as_string() {
                        CustomSection::Generic(name)
                    } else if Array::is_array(&section) {
                        let pair = Array::from(&section);
                        match (
                            pair.length(),
                            pair.get(0).as_string(),
                            pair.get(1).as_string(),
                        ) {
                            (2, Some(name), Some(like)) => CustomSection::Alias(name, like),
                            _ => return Err(type_error(key, expected)),
                        }
                    } else {
                        return Err(type_error(key, expected));
                    });
            }
        }
        _ => return Err(TypeError::new(&format!("unknown docstring option {key}")).into()),
    }
    Ok(())
}

/// Seconds since the Unix epoch of a `Date` or a number of milliseconds,
/// as `Date.now()` gives them.
fn timestamp(key: &str, value: &JsValue) -> Result<i64, JsValue> {
    let millis = match value.dyn_ref::<js_sys::Date>() {
        Some(date) => date.get_time(),
        None => value
            .as_f64()
            .ok_or_else(|| type_error(key, "a Date or a number of milliseconds"))?,
    };
    if !millis.is_finite() {
        return Err(range_error(key, "a valid time"));
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok((millis / 1000.0).floor() as i64)
}

/// The options of each writer.
#[derive(Default)]
pub(crate) struct Writers {
    pub(crate) html: HtmlOptions,
    pub(crate) xml: rstx::xml::XmlOptions,
    pub(crate) man: rstx::man::ManOptions,
    pub(crate) latex: rstx::latex::LatexOptions,
    pub(crate) odt: rstx::odt::OdtOptions,
    pub(crate) typst: rstx::typst::TypstOptions,
}

/// The writer options of a `RenderOptions` object, and its files
/// function.
#[allow(clippy::too_many_lines)]
pub(crate) fn render_options(options: &JsValue) -> Result<(Writers, Option<Function>), JsValue> {
    let mut writers = Writers::default();
    let html = &mut writers.html;
    let mut files = None;
    let entries = entries(options, "options")?;
    // Both choose how math is written; an object's keys have no order that
    // could decide between them.
    let given = |name: &str| entries.iter().any(|(k, v)| k == name && !v.is_undefined());
    if given("mathOutput") && given("mathjaxUrl") {
        let error: JsValue =
            TypeError::new("options mathOutput and mathjaxUrl cannot both be given").into();
        Reflect::set(
            &error,
            &"code".into(),
            &"ERR_INCOMPATIBLE_OPTION_PAIR".into(),
        )?;
        return Err(error);
    }
    for (key, value) in entries {
        if value.is_undefined() {
            continue;
        }
        let k = key.as_str();
        match k {
            "safe" => {
                html.safe = boolean(k, &value)?;
                writers.latex.safe = html.safe;
            }
            "embedImages" => html.embed_images = boolean(k, &value)?,
            "files" => files = Some(function(k, &value)?),
            "initialHeaderLevel" => html.initial_header_level = number(k, &value, 1, 6)? as u8,
            "compactLists" => html.compact_lists = boolean(k, &value)?,
            "compactFieldLists" => html.compact_field_lists = boolean(k, &value)?,
            "footnoteBacklinks" => html.footnote_backlinks = boolean(k, &value)?,
            "contentsTitleBacklink" => html.contents_title_backlink = boolean(k, &value)?,
            "sectionSelfLink" => html.section_self_link = boolean(k, &value)?,
            "cloakEmailAddresses" => html.cloak_email_addresses = boolean(k, &value)?,
            "lazyImages" => html.lazy_images = boolean(k, &value)?,
            "xmlDeclaration" => html.xml_declaration = boolean(k, &value)?,
            "xmlIndents" => writers.xml.indents = boolean(k, &value)?,
            "manMacroReferences" => writers.man.macro_references = boolean(k, &value)?,
            "latexDocumentClass" => writers.latex.documentclass = string(k, &value)?,
            "latexDocumentOptions" => writers.latex.documentoptions = string(k, &value)?,
            "latexPreamble" => writers.latex.latex_preamble = Some(string(k, &value)?),
            "latexStylesheets" => writers.latex.stylesheets = comma_list(k, &value)?,
            "latexTableStyle" => writers.latex.table_style = comma_list(k, &value)?,
            "latexBibtex" => writers.latex.use_bibtex = comma_list(k, &value)?,
            "latexDocinfo" => writers.latex.use_latex_docinfo = boolean(k, &value)?,
            "latexFootnotes" => writers.latex.latex_footnotes = boolean(k, &value)?,
            "latexCitations" => writers.latex.use_latex_citations = boolean(k, &value)?,
            "odtStylesheet" => {
                let xml = string(k, &value)?;
                writers.odt.stylesheet = (!xml.is_empty()).then_some(xml);
            }
            "odtLinks" => writers.odt.create_links = boolean(k, &value)?,
            "odtSections" => writers.odt.create_sections = boolean(k, &value)?,
            "odtEndnotes" => writers.odt.endnotes_end_doc = boolean(k, &value)?,
            "odtNativeToc" => writers.odt.generate_oowriter_toc = boolean(k, &value)?,
            "odtHeader" => writers.odt.custom_header = string(k, &value)?,
            "odtFooter" => writers.odt.custom_footer = string(k, &value)?,
            "odtCreator" => writers.odt.creator = string(k, &value)?,
            "odtDate" => writers.odt.date = Some(timestamp(k, &value)?),
            "typstPreamble" => writers.typst.preamble = boolean(k, &value)?,
            "mathjaxUrl" => {
                let url = string(k, &value)?;
                html.math_output = if url.is_empty() {
                    MathOutput::Latex
                } else {
                    MathOutput::MathJax { url }
                };
            }
            "mathOutput" => {
                let mathml = choice(k, &value, &[("latex", false), ("mathml", true)])?;
                html.math_output = if mathml {
                    MathOutput::MathMl
                } else {
                    MathOutput::Latex
                };
            }
            "stylesheetLinks" => {
                html.stylesheets = strings(k, &value)?
                    .into_iter()
                    .flat_map(|links| {
                        links
                            .split(',')
                            .map(str::trim)
                            .filter(|u| !u.is_empty())
                            .map(|u| Stylesheet::Link(u.to_owned()))
                            .collect::<Vec<_>>()
                    })
                    .collect();
            }
            "flavor" => {
                html.flavor = choice(
                    k,
                    &value,
                    &[
                        ("docutils", HtmlFlavor::Docutils),
                        ("sphinx", HtmlFlavor::Sphinx),
                    ],
                )?;
            }
            "profile" => {
                html.profile = choice(
                    k,
                    &value,
                    &[
                        ("browser", HtmlProfile::Browser),
                        ("qt", HtmlProfile::QtRichText),
                    ],
                )?;
            }
            _ => return Err(TypeError::new(&format!("unknown render option {key}")).into()),
        }
    }
    Ok((writers, files))
}
