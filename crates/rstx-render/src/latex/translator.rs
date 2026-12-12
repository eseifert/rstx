// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2004-2025 Engelbert Gruber, Günter Milde
// SPDX-FileCopyrightText: 2010 Günter Milde
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause AND LicenseRef-Docutils-Public-Domain

//! docutils' `LaTeXTranslator` (and `XeLaTeXTranslator`), visit by visit.
//!
//! docutils' translator changes a few nodes (it adds classes, takes the
//! alignment from classes, drops the title of an abstract); this one keeps
//! such changes to itself. The `Admonitions` transform, which docutils'
//! LaTeX writer adds, is applied on the fly: specific admonitions are
//! written as generic ones with their label as the title.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;

use rstx_core::__private::{
    author_separators, is_explicit_name, is_py_word, is_referenced_name, nameid, roman_numeral,
};
use rstx_core::hash::{HashMap, HashSet};
use rstx_core::{AttrValue, Diagnostic, Document, Level, Node, NodeId, NodeKind};

use super::tables;
use super::{Engine, LatexOptions, LatexParts};
use crate::classes::{astext, is_text_element};
use crate::html::{Attribution, FootnoteReferences, format_g};
use crate::math::{pick_math_environment, translate_uni2tex};

/// The table styles of docutils' writer, which are not class wrappers of
/// tables.
const TABLE_STYLE_VALUES: &[&str] = &[
    "booktabs",
    "borderless",
    "colwidths-auto",
    "nolines",
    "standard",
    "colwidths-given",
];

/// A snippet of the preamble (`PreambleCmds`).
fn preamble(name: &str) -> &'static str {
    tables::PREAMBLE
        .binary_search_by_key(&name, |&(n, _)| n)
        .ok()
        .and_then(|i| tables::PREAMBLE.get(i))
        .map_or("", |&(_, text)| text)
}

fn has_preamble(name: &str) -> bool {
    tables::PREAMBLE
        .binary_search_by_key(&name, |&(n, _)| n)
        .is_ok()
}

fn char_map(table: &'static [(char, &'static str)], c: char) -> Option<&'static str> {
    table
        .binary_search_by_key(&c, |&(k, _)| k)
        .ok()
        .and_then(|i| table.get(i))
        .map(|&(_, s)| s)
}

fn str_map(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table
        .binary_search_by_key(&key, |&(k, _)| k)
        .ok()
        .and_then(|i| table.get(i))
        .map(|&(_, s)| s)
}

/// What happens after a node is visited.
enum Flow {
    Continue,
    SkipChildren,
    SkipNode,
}

/// An entry of docutils' heterogeneous `context` stack.
#[derive(Debug, Clone)]
enum Ctx {
    Str(String),
    Int(usize),
}

/// The output collectors that are parts of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Body,
    Docinfo,
    Title,
    Subtitle,
    Abstract,
    Dedication,
    Caption,
    Temp,
}

/// docutils' `normalize_language_tag`: the tag and its shorter forms.
fn normalize_language_tag(tag: &str) -> Vec<String> {
    let tag = tag.to_lowercase().replace('-', "_");
    // Singletons mark the following subtag as non-standard.
    let mut parts: Vec<String> = Vec::new();
    let pieces: Vec<&str> = tag.split('_').collect();
    let mut i = 0;
    while let Some(&piece) = pieces.get(i) {
        if i > 0
            && piece.len() == 1
            && piece.chars().all(|c| c.is_ascii_alphanumeric())
            && let Some(&next) = pieces.get(i + 1)
        {
            parts.push(format!("{piece}-{next}"));
            i += 2;
            continue;
        }
        parts.push(piece.to_owned());
        i += 1;
    }
    let mut subtags = parts.into_iter();
    let base = subtags.next().unwrap_or_default();
    let subtags: Vec<String> = subtags.collect();
    let mut tags = Vec::new();
    // All combinations of the subtags, the longest first, in order.
    for n in (1..=subtags.len()).rev() {
        combinations(&subtags, n, &mut Vec::new(), 0, &mut |combo| {
            let mut tag = base.clone();
            for s in combo {
                tag.push('-');
                tag.push_str(s);
            }
            tags.push(tag);
        });
    }
    tags.push(base);
    tags
}

/// Python's `itertools.combinations(items, n)`, in its order.
fn combinations<'s>(
    items: &'s [String],
    n: usize,
    current: &mut Vec<&'s str>,
    start: usize,
    each: &mut dyn FnMut(&[&'s str]),
) {
    if current.len() == n {
        each(current);
        return;
    }
    for i in start..items.len() {
        if let Some(item) = items.get(i) {
            current.push(item);
            combinations(items, n, current, i + 1, each);
            current.pop();
        }
    }
}

/// docutils' `Babel` (or, for XeTeX, its Polyglossia variant).
struct Babel {
    xetex: bool,
    language: String,
    otherlanguages: Vec<String>,
}

impl Babel {
    fn new(language_code: &str, xetex: bool, diagnostics: &mut Vec<Diagnostic>) -> Self {
        let mut babel = Babel {
            xetex,
            language: String::new(),
            otherlanguages: Vec::new(),
        };
        babel.language = babel.language_name(language_code, Some(diagnostics));
        babel
    }

    /// The TeX name of the language with tag `code`, or "" (with a
    /// warning).
    fn language_name(&self, code: &str, diagnostics: Option<&mut Vec<Diagnostic>>) -> String {
        let table = if self.xetex {
            tables::POLYGLOSSIA_LANGUAGES
        } else {
            tables::BABEL_LANGUAGES
        };
        for tag in normalize_language_tag(code) {
            if let Some(name) = str_map(table, &tag) {
                return name.to_owned();
            }
        }
        if let Some(diagnostics) = diagnostics {
            let msg = if self.xetex {
                format!("Language \"{code}\" not supported by Polyglossia.")
            } else {
                format!("Language \"{code}\" not supported by LaTeX (babel)")
            };
            diagnostics.push(Diagnostic::new(
                Level::Warning,
                msg,
                rstx_core::Span::default(),
            ));
        }
        String::new()
    }

    fn add_other(&mut self, language: &str) {
        if !self.otherlanguages.iter().any(|l| l == language) {
            self.otherlanguages.push(language.to_owned());
        }
    }

    /// The setup of the package, as `Babel.__call__` writes it.
    fn setup(&self) -> String {
        let mut others = self.otherlanguages.clone();
        others.sort();
        if self.xetex {
            let mut setup = vec![
                "\\usepackage{polyglossia}".to_owned(),
                format!("\\setdefaultlanguage{{{}}}", self.language),
            ];
            if !others.is_empty() {
                setup.push(format!("\\setotherlanguages{{{}}}", others.join(",")));
            }
            return setup.join("\n");
        }
        let main = if self.language.is_empty() {
            "english"
        } else {
            &self.language
        };
        let mut languages = others.clone();
        if others.is_empty() {
            languages.push(main.to_owned());
        } else {
            languages.push(format!("main={main}"));
        }
        let mut setup = vec![format!("\\usepackage[{}]{{babel}}", languages.join(","))];
        let mut shorthands = String::new();
        for language in &languages {
            for c in str_map(tables::BABEL_ACTIVE_CHARS, language)
                .unwrap_or_default()
                .chars()
            {
                if !shorthands.contains(c) {
                    shorthands.push(c);
                }
            }
        }
        if !shorthands.is_empty() {
            setup.push(format!(
                "\\AtBeginDocument{{\\shorthandoff{{{shorthands}}}}}"
            ));
        }
        let has = |name: &str| languages.iter().any(|l| l == name);
        if has("galician") {
            setup.push("\\deactivatetilden % restore ~ in Galician".to_owned());
        }
        for name in ["estonian", "basque"] {
            if has(name) {
                setup.push("\\makeatletter".to_owned());
                setup.push(format!("  \\addto\\extras{name}{{\\bbl@deactivate{{~}}}}"));
                setup.push("\\makeatother".to_owned());
            }
        }
        if languages.last().is_some_and(|l| l == "main=english")
            && others.iter().any(|l| l == "french")
        {
            setup.push(
                "% Prevent side-effects if French hyphenation patterns are not loaded:".to_owned(),
            );
            setup.push("\\frenchbsetup{StandardLayout}".to_owned());
            setup.push(format!(
                "\\AtBeginDocument{{\\selectlanguage{{{}}}\\noextrasfrench}}",
                self.language
            ));
        }
        setup.join("\n")
    }
}

/// docutils' `DocumentClass`: the sectioning commands of the class.
struct DocumentClass {
    sections: Vec<&'static str>,
}

impl DocumentClass {
    fn new(document_class: &str, with_part: bool) -> Self {
        let mut sections = vec![
            "section",
            "subsection",
            "subsubsection",
            "paragraph",
            "subparagraph",
        ];
        if document_class.ends_with("book")
            || document_class.ends_with("report")
            || matches!(
                document_class,
                "ctexrep" | "memoir" | "mwbk" | "mwrep" | "scrreprt"
            )
        {
            sections.insert(0, "chapter");
        }
        if with_part {
            sections.insert(0, "part");
        }
        DocumentClass { sections }
    }

    /// The command of section `level` (1 is the first).
    fn section(&self, level: usize) -> &'static str {
        level
            .checked_sub(1)
            .and_then(|i| self.sections.get(i))
            .copied()
            .unwrap_or("DUtitle")
    }

    /// LaTeX's `tocdepth` or `secnumdepth` for docutils' depth.
    fn latex_section_depth(&self, depth: i64) -> i64 {
        let mut depth = depth.min(i64::try_from(self.sections.len()).unwrap_or(i64::MAX));
        if self.sections.contains(&"chapter") {
            depth -= 1;
        }
        if self.sections.first() == Some(&"part") {
            depth -= 1;
        }
        depth
    }
}

/// A table being written (docutils' `Table`).
struct Table {
    latex_type: &'static str,
    legacy_column_widths: bool,
    open: bool,
    col_specs: Vec<NodeId>,
    caption: Vec<String>,
    align: Option<String>,
    preamble_written: bool,
    stubs: Vec<bool>,
    colwidths_auto: bool,
    borders: String,
    colwidths: Vec<f64>,
    rowspan: Vec<i64>,
    cell_in_row: Option<usize>,
}

impl Table {
    fn new(latex_type: &'static str) -> Self {
        Table {
            latex_type,
            legacy_column_widths: false,
            open: false,
            col_specs: Vec::new(),
            caption: Vec::new(),
            align: None,
            preamble_written: false,
            stubs: Vec::new(),
            colwidths_auto: false,
            borders: "standard".to_owned(),
            colwidths: Vec::new(),
            rowspan: Vec::new(),
            cell_in_row: None,
        }
    }

    fn open(&mut self) {
        self.open = true;
        self.col_specs.clear();
        self.caption.clear();
        self.align = None;
        self.preamble_written = false;
    }

    fn close(&mut self) {
        self.open = false;
        self.col_specs.clear();
        self.caption.clear();
        self.align = None;
        self.preamble_written = false;
        self.stubs.clear();
        self.colwidths_auto = false;
    }

    fn latex_type(&self) -> &'static str {
        if self.latex_type == "longtable" && self.caption.is_empty() {
            // Without advancing the counter of tables.
            return "longtable*";
        }
        self.latex_type
    }

    fn vertical_bar(&self) -> &'static str {
        if self.borders == "standard" { "|" } else { "" }
    }

    fn opening(&self, width: &str) -> String {
        let mut opening = Vec::new();
        let mut align = match self.align.as_deref() {
            Some("left") => "[l]",
            Some("center") => "[c]",
            Some("right") => "[r]",
            _ => "",
        };
        let latex_type = self.latex_type();
        if !align.is_empty() && !latex_type.starts_with("longtable") {
            opening.push(format!("\\noindent\\makebox[\\linewidth]{align}{{%"));
            align = "";
        }
        if !self.colwidths_auto {
            if self.borders == "standard" && !self.legacy_column_widths {
                opening.push(format!(
                    "\\setlength{{\\DUtablewidth}}{{\\dimexpr{width}-{}\\arrayrulewidth\\relax}}%",
                    self.col_specs.len() + 1
                ));
            } else {
                opening.push(format!("\\setlength{{\\DUtablewidth}}{{{width}}}%"));
            }
        }
        opening.push(format!("\\begin{{{latex_type}}}{align}"));
        opening.join("\n")
    }

    fn closing(&self) -> String {
        let mut closing = Vec::new();
        if self.borders == "booktabs" {
            closing.push("\\bottomrule".to_owned());
        }
        closing.push(format!("\\end{{{}}}", self.latex_type()));
        if self.align.is_some() && !self.latex_type().starts_with("longtable") {
            closing.push("}".to_owned());
        }
        closing.join("\n")
    }

    fn column_width(&self) -> String {
        let Some(&width) = self.cell_in_row.and_then(|c| self.colwidths.get(c)) else {
            return "*".to_owned();
        };
        if self.legacy_column_widths {
            format!("{width:.2}\\DUtablewidth")
        } else {
            format!("\\DUcolumnwidth{{{width:.2}}}")
        }
    }

    fn multicolumn_width(&self, start: usize, len: usize) -> String {
        let widths: Option<Vec<f64>> = (start..start + len)
            .map(|c| self.colwidths.get(c).copied())
            .collect();
        let Some(widths) = widths else {
            return "l".to_owned();
        };
        let width: f64 = widths.iter().sum();
        if self.legacy_column_widths {
            format!("p{{{width:.2}\\DUtablewidth}}")
        } else {
            format!("p{{\\DUcolumnwidth{{{width:.3}}}}}")
        }
    }

    fn rowspan(&self, cell: Option<usize>) -> i64 {
        cell.and_then(|c| self.rowspan.get(c)).copied().unwrap_or(0)
    }

    fn set_rowspan(&mut self, cell: Option<usize>, value: i64) {
        if let Some(slot) = cell.and_then(|c| self.rowspan.get_mut(c)) {
            *slot = value;
        }
    }

    fn visit_entry(&mut self) {
        self.cell_in_row = Some(self.cell_in_row.map_or(1, |c| c + 1));
    }

    fn is_stub_column(&self) -> bool {
        self.cell_in_row
            .and_then(|c| self.stubs.get(c))
            .copied()
            .unwrap_or(false)
    }

    fn depart_row(&mut self) -> Vec<String> {
        let mut res = vec![" \\\\\n".to_owned()];
        self.cell_in_row = None;
        for span in &mut self.rowspan {
            if *span > 0 {
                *span -= 1;
            }
        }
        if self.borders == "standard" {
            let free: Vec<usize> = (0..self.rowspan.len())
                .filter(|&i| self.rowspan.get(i).is_some_and(|&s| s <= 0))
                .map(|i| i + 1)
                .collect();
            if free.len() == self.rowspan.len() {
                res.push("\\hline\n".to_owned());
            } else {
                let mut cline = String::new();
                for c in free {
                    let _ = writeln!(cline, "\\cline{{{c}-{c}}}");
                }
                res.push(cline);
            }
        }
        res
    }
}

/// docutils' `nodes.parse_measure`: the number (as written: an integer or
/// a float) and the unit.
fn parse_measure(measure: &str) -> Option<(Number, &str)> {
    let len = measure
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && c == '-')))
        .map_or(measure.len(), |(i, _)| i);
    let (number, rest) = measure.split_at(len);
    let unit = rest.trim_start_matches(' ');
    let unit_ok = unit.chars().all(|c| c.is_ascii_alphabetic() || c == 'µ') || unit == "%";
    if !unit_ok || number.trim_start_matches('-').is_empty() {
        return None;
    }
    let value = match number.parse::<i64>() {
        Ok(n) => Number::Int(n),
        Err(_) => Number::Float(number.parse().ok()?),
    };
    Some((value, unit))
}

/// A number as Python has it: an integer or a float.
#[derive(Clone, Copy)]
enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    fn value(self) -> f64 {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Number::Int(n) => n as f64,
            Number::Float(f) => f,
        }
    }

    /// Python's `str()`.
    fn to_py(self) -> String {
        match self {
            Number::Int(n) => n.to_string(),
            Number::Float(f) => py_float(f),
        }
    }
}

/// Python's `str()` of a float.
fn py_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 {
        return format!("{value:.1}");
    }
    let s = format!("{value}");
    if s.contains('e') || s.contains('.') || !value.is_finite() {
        s
    } else {
        format!("{s}.0")
    }
}

/// docutils' `uri2path(uri, output_path='')`, as a POSIX path.
fn uri_to_path(uri: &str) -> String {
    let path = uri
        .strip_prefix("file://")
        .or_else(|| uri.strip_prefix("file:"));
    let path = path.unwrap_or_else(|| {
        // The path of a relative URI reference (without query and
        // fragment).
        uri.split(['?', '#']).next().unwrap_or_default()
    });
    let decoded = percent_decode(path);
    // pathlib's normalisation: no empty or "." components.
    let absolute = decoded.starts_with('/');
    let double = decoded.starts_with("//") && !decoded.starts_with("///");
    let parts: Vec<&str> = decoded
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let joined = parts.join("/");
    if double {
        format!("//{joined}")
    } else if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_owned()
    } else {
        joined
    }
}

/// `urllib.parse.unquote`.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%'
            && let Some(hex) = bytes.get(i + 1..i + 3)
            && let Ok(hex) = std::str::from_utf8(hex)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file suffix of a POSIX path (`PurePath.suffix`).
fn path_suffix(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name.get(i..).unwrap_or_default(),
        _ => "",
    }
}

/// docutils' `LaTeXTranslator`.
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Translator<'a> {
    doc: &'a Document,
    opts: &'a LatexOptions,
    xetex: bool,
    // The parts.
    head_prefix: Vec<String>,
    requirements: BTreeMap<String, String>,
    latex_preamble: Vec<String>,
    stylesheet: Vec<String>,
    fallbacks: BTreeMap<String, String>,
    pdfsetup: Vec<String>,
    titledata: Vec<String>,
    title: Vec<String>,
    subtitle: Vec<String>,
    body_pre_docinfo: Vec<String>,
    docinfo: Vec<String>,
    dedication: Vec<String>,
    abstract_: Vec<String>,
    body: Vec<String>,
    /// The collector being written to and its kind (`self.out`).
    out: Vec<String>,
    out_kind: Part,
    out_stack: Vec<(Part, Vec<String>)>,
    context: Vec<Ctx>,
    title_labels: Vec<String>,
    subtitle_labels: Vec<String>,
    author_stack: Vec<Vec<String>>,
    date: Vec<String>,
    pdfauthor: Vec<String>,
    pdfinfo: Vec<String>,
    section_number: Vec<usize>,
    section_level: usize,
    enumeration_counters: Vec<String>,
    bibitems: Vec<Vec<String>>,
    table_stack: Vec<Table>,
    active_table: Table,
    thead_depth: usize,
    footnote_queue: VecDeque<String>,
    processed_footnotes: HashSet<String>,
    refids: HashSet<String>,
    babel: Babel,
    fallback_stylesheet: bool,
    hyperref_options: String,
    documentoptions: String,
    d_class: DocumentClass,
    graphicx_package: String,
    literal_block_env: String,
    literal_block_options: String,
    section_enumerator_separator: String,
    use_latex_citations: bool,
    inside_citation_reference_label: bool,
    verbatim: bool,
    insert_non_breaking_blanks: bool,
    insert_newline: bool,
    literal: bool,
    alltt: bool,
    has_latex_toc: bool,
    /// Classes docutils' translator changed, by node.
    classes: HashMap<NodeId, Vec<String>>,
    /// Alignments docutils' translator set, by node.
    aligns: HashMap<NodeId, String>,
    /// Abstracts whose title LaTeX writes.
    skip_title: HashSet<NodeId>,
    diagnostics: Vec<Diagnostic>,
}

/// The specific admonitions, which the `Admonitions` transform turns into
/// generic ones with their label as title.
fn specific_admonition(kind: NodeKind) -> Option<&'static str> {
    use NodeKind as K;
    Some(match kind {
        K::Attention => "attention",
        K::Caution => "caution",
        K::Danger => "danger",
        K::Error => "error",
        K::Hint => "hint",
        K::Important => "important",
        K::Note => "note",
        K::Tip => "tip",
        K::Warning => "warning",
        _ => return None,
    })
}

/// docutils' `nodes.Admonition`.
fn is_admonition(kind: NodeKind) -> bool {
    kind == NodeKind::Admonition || specific_admonition(kind).is_some()
}

/// docutils' `nodes.Invisible`.
fn is_invisible(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Comment | NodeKind::SubstitutionDefinition | NodeKind::Target | NodeKind::Pending
    )
}

/// The nodes `use_latex_docinfo` writes in the title data.
fn is_titledata(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Address
            | NodeKind::Author
            | NodeKind::Authors
            | NodeKind::Contact
            | NodeKind::Date
            | NodeKind::Organization
    )
}

impl<'a> Translator<'a> {
    #[allow(clippy::too_many_lines)]
    pub(super) fn new(doc: &'a Document, opts: &'a LatexOptions) -> Self {
        let xetex = opts.engine == Engine::XeTex;
        let mut diagnostics = Vec::new();
        let babel = Babel::new(doc.language_code(), xetex, &mut diagnostics);
        let mut d_options = vec![opts.documentoptions.clone()];
        if !matches!(babel.language.as_str(), "english" | "") {
            d_options.push(babel.language.clone());
        }
        let documentoptions = d_options
            .into_iter()
            .filter(|o| !o.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let graphicx_package = if opts.graphicx_option.is_empty() {
            "\\usepackage{graphicx}".to_owned()
        } else {
            format!("\\usepackage[{}]{{graphicx}}", opts.graphicx_option)
        };
        // `re.split(r'(\w+)(.*)', literal_block_env)`.
        let (literal_block_env, literal_block_options) = {
            let env = &opts.literal_block_env;
            match env.char_indices().find(|&(_, c)| is_py_word(c)) {
                Some((start, _)) => {
                    let rest = env.get(start..).unwrap_or_default();
                    let len = rest
                        .char_indices()
                        .find(|&(_, c)| !is_py_word(c))
                        .map_or(rest.len(), |(i, _)| i);
                    let options = rest.get(len..).unwrap_or_default();
                    // `.*` stops at a line end.
                    let options = options.split('\n').next().unwrap_or_default();
                    (
                        rest.get(..len).unwrap_or_default().to_owned(),
                        options.to_owned(),
                    )
                }
                None => (String::new(), String::new()),
            }
        };
        let mut refids = HashSet::default();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            if let Some(node) = doc.get(id) {
                if node.kind() == NodeKind::Reference
                    && let Some(AttrValue::Str(refid)) = node.attr("refid")
                {
                    refids.insert(refid.clone());
                }
                stack.extend(doc.children(id));
            }
        }
        let latex_preamble = opts.latex_preamble.clone().unwrap_or_else(|| {
            if xetex {
                tables::XETEX_PREAMBLE
            } else {
                tables::DEFAULT_PREAMBLE
            }
            .to_owned()
        });
        let mut t = Translator {
            doc,
            opts,
            xetex,
            head_prefix: vec![format!(
                "\\documentclass[{documentoptions}]{{{}}}",
                opts.documentclass
            )],
            requirements: BTreeMap::new(),
            latex_preamble: vec![latex_preamble],
            stylesheet: Vec::new(),
            fallbacks: BTreeMap::new(),
            pdfsetup: Vec::new(),
            titledata: Vec::new(),
            title: Vec::new(),
            subtitle: Vec::new(),
            body_pre_docinfo: Vec::new(),
            docinfo: Vec::new(),
            dedication: Vec::new(),
            abstract_: Vec::new(),
            body: Vec::new(),
            out: Vec::new(),
            out_kind: Part::Body,
            out_stack: Vec::new(),
            context: Vec::new(),
            title_labels: Vec::new(),
            subtitle_labels: Vec::new(),
            author_stack: vec![vec![String::new()]],
            date: Vec::new(),
            pdfauthor: Vec::new(),
            pdfinfo: Vec::new(),
            section_number: vec![0],
            section_level: 0,
            enumeration_counters: Vec::new(),
            bibitems: Vec::new(),
            table_stack: Vec::new(),
            active_table: Table::new("longtable"),
            thead_depth: 0,
            footnote_queue: VecDeque::new(),
            processed_footnotes: HashSet::default(),
            refids,
            babel,
            fallback_stylesheet: false,
            hyperref_options: String::new(),
            documentoptions,
            d_class: DocumentClass::new(&opts.documentclass, opts.use_part_section),
            graphicx_package,
            literal_block_env,
            literal_block_options,
            section_enumerator_separator: opts.section_enumerator_separator.replace('_', "\\_"),
            use_latex_citations: opts.use_latex_citations || !opts.use_bibtex.is_empty(),
            inside_citation_reference_label: false,
            verbatim: false,
            insert_non_breaking_blanks: false,
            insert_newline: false,
            literal: false,
            alltt: false,
            has_latex_toc: false,
            classes: HashMap::default(),
            aligns: HashMap::default(),
            skip_title: HashSet::default(),
            diagnostics,
        };
        if doc.language_code() != "en" {
            t.pdfinfo
                .push(format!("  pdflang={{{}}},", doc.language_code()));
        }
        // The font encoding.
        if !xetex {
            if !opts.font_encoding.is_empty() {
                t.requirements.insert(
                    "_fontenc".to_owned(),
                    format!("\\usepackage[{}]{{fontenc}}", opts.font_encoding),
                );
            }
            for enc in opts.font_encoding.split(',') {
                let enc = enc.trim();
                if enc == "OT1" {
                    t.requirements.insert(
                        "_textquotedblOT1".to_owned(),
                        "\\DeclareTextSymbol{\\textquotedbl}{OT1}{`\\\"}".to_owned(),
                    );
                } else if !matches!(enc, "T1" | "T2A" | "T2B" | "T2C" | "T4" | "T5") {
                    t.requirements.insert(
                        "_textquotedbl".to_owned(),
                        "\\DeclareTextSymbolDefault{\\textquotedbl}{T1}".to_owned(),
                    );
                }
            }
        }
        if !opts.documentclass.starts_with("scr")
            && (t.documentoptions.contains("DIV") || t.documentoptions.contains("BCOR"))
        {
            t.requirements
                .insert("typearea".to_owned(), "\\usepackage{typearea}".to_owned());
        }
        // The stylesheets.
        let mut stylesheets: Vec<String> = opts
            .stylesheets
            .iter()
            .flat_map(|s| s.split(','))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(i) = stylesheets.iter().position(|s| s == "docutils") {
            stylesheets.remove(i);
            if !opts.legacy_class_functions {
                t.fallback_stylesheet = true;
                t.fallbacks.insert(
                    "_docutils.sty".to_owned(),
                    "\\usepackage{docutils}[2026-05-06]".to_owned(),
                );
            }
        }
        t.stylesheet = stylesheets.iter().map(|p| stylesheet_call(p)).collect();
        // The setup of `hyperref`.
        let mut hyperref = Vec::new();
        if !opts.latex_footnotes {
            hyperref.push("hyperfootnotes=false".to_owned());
        }
        let color = &opts.hyperlink_color;
        if !matches!(
            color.to_lowercase().as_str(),
            "0" | "off" | "no" | "false" | ""
        ) {
            hyperref.push(format!(
                "colorlinks=true,linkcolor={color},urlcolor={color}"
            ));
        }
        if !opts.hyperref_options.is_empty() {
            hyperref.push(opts.hyperref_options.clone());
        }
        t.hyperref_options = hyperref.join(",\n              ");
        t
    }

    pub(super) fn run(mut self) -> LatexParts {
        let root = self.doc.root();
        self.walkabout(root);
        self.out_kind_check();
        let body = std::mem::take(&mut self.out);
        self.body = body;
        let head = |lines: &[String]| {
            if lines.is_empty() {
                String::new()
            } else {
                let mut joined = lines.join("\n");
                joined.push('\n');
                joined
            }
        };
        let requirements: Vec<String> = self.requirements.values().cloned().collect();
        let fallbacks: Vec<String> = self.fallbacks.values().cloned().collect();
        let mut parts = LatexParts {
            whole: String::new(),
            head_prefix: head(&self.head_prefix),
            requirements: head(&requirements),
            latex_preamble: head(&self.latex_preamble),
            stylesheet: head(&self.stylesheet),
            fallbacks: head(&fallbacks),
            pdfsetup: head(&self.pdfsetup),
            titledata: head(&self.titledata),
            title: self.title.concat(),
            subtitle: self.subtitle.concat(),
            body_pre_docinfo: self.body_pre_docinfo.concat(),
            docinfo: self.docinfo.concat(),
            dedication: self.dedication.concat(),
            abstract_: self.abstract_.concat(),
            body: self.body.concat(),
            diagnostics: std::mem::take(&mut self.diagnostics),
        };
        let template = super::template(self.opts).replace(
            "% generated by Docutils <https://docutils.sourceforge.io/>",
            &format!(
                "% generated by rstx {} <https://github.com/eseifert/rstx>",
                env!("CARGO_PKG_VERSION")
            ),
        );
        let whole = super::substitute(&template, |name| {
            Some(match name {
                "head_prefix" => parts.head_prefix.clone(),
                "requirements" => parts.requirements.clone(),
                "latex_preamble" => parts.latex_preamble.clone(),
                "stylesheet" => parts.stylesheet.clone(),
                "fallbacks" => parts.fallbacks.clone(),
                "pdfsetup" => parts.pdfsetup.clone(),
                "titledata" => parts.titledata.clone(),
                "title" => parts.title.clone(),
                "subtitle" => parts.subtitle.clone(),
                "body_pre_docinfo" => parts.body_pre_docinfo.clone(),
                "docinfo" => parts.docinfo.clone(),
                "dedication" => parts.dedication.clone(),
                "abstract" => parts.abstract_.clone(),
                "body" => parts.body.clone(),
                "encoding" => "utf-8".to_owned(),
                "version" => env!("CARGO_PKG_VERSION").to_owned(),
                _ => return None,
            })
        });
        parts.whole = whole;
        parts
    }

    /// Puts the collectors left open back, should the tree have been
    /// unbalanced.
    fn out_kind_check(&mut self) {
        while !self.out_stack.is_empty() {
            self.pop_output_collector();
        }
    }

    /// docutils' `walkabout` from `start`, with an explicit stack.
    fn walkabout(&mut self, start: NodeId) {
        let mut stack = vec![(start, false)];
        while let Some((id, leaving)) = stack.pop() {
            if leaving {
                self.depart(id);
                continue;
            }
            match self.visit(id) {
                Flow::Continue => {
                    stack.push((id, true));
                    let mut children: Vec<NodeId> = self.doc.children(id).collect();
                    if self.skip_title.contains(&id)
                        && children
                            .first()
                            .is_some_and(|&c| self.kind(Some(c)) == Some(NodeKind::Title))
                    {
                        children.remove(0);
                    }
                    stack.extend(children.into_iter().rev().map(|c| (c, false)));
                }
                Flow::SkipChildren => stack.push((id, true)),
                Flow::SkipNode => {}
            }
        }
    }

    // ---- tree access ----

    fn node(&self, id: NodeId) -> Option<&'a Node> {
        self.doc.get(id)
    }

    fn kind(&self, id: Option<NodeId>) -> Option<NodeKind> {
        id.and_then(|id| self.doc.get(id)).map(Node::kind)
    }

    fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::parent)
    }

    fn parent_kind(&self, id: NodeId) -> Option<NodeKind> {
        self.kind(self.parent(id))
    }

    fn astext(&self, id: NodeId) -> String {
        astext(self.doc, id)
    }

    /// `str()` of an attribute's value.
    fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        Some(match self.node(id)?.attr(name)? {
            AttrValue::Str(s) => s.clone(),
            AttrValue::Int(n) => n.to_string(),
            AttrValue::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            AttrValue::List(items) => format!("{items:?}"),
            _ => "None".to_owned(),
        })
    }

    fn int_attr(&self, id: NodeId, name: &str) -> Option<i64> {
        match self.node(id)?.attr(name)? {
            AttrValue::Int(n) => Some(*n),
            AttrValue::Str(s) => s.parse().ok(),
            _ => None,
        }
    }

    fn list(&self, id: NodeId, name: &str) -> Vec<String> {
        match self.node(id).and_then(|n| n.attr(name)) {
            Some(AttrValue::List(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    fn has_attr(&self, id: NodeId, name: &str) -> bool {
        self.node(id).is_some_and(|n| n.attr(name).is_some())
    }

    /// The node's classes, as docutils' translator left them.
    fn node_classes(&self, id: NodeId) -> Vec<String> {
        self.classes
            .get(&id)
            .cloned()
            .unwrap_or_else(|| self.list(id, "classes"))
    }

    /// The node's alignment, as docutils' translator left it.
    fn align(&self, id: NodeId) -> Option<String> {
        self.aligns
            .get(&id)
            .cloned()
            .or_else(|| self.attr(id, "align"))
    }

    fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.doc.children(id).collect()
    }

    fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::next_sibling)
    }

    /// `node.next_node()`: the first child.
    fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::first_child)
    }

    /// The index of `id` among its parent's children.
    /// The node's index among its siblings (`parent.index(node)`), up to
    /// `limit`: counting further back would make writing long sequences of
    /// siblings quadratic.
    fn index_up_to(&self, id: NodeId, limit: usize) -> usize {
        let mut index = 0;
        let mut node = id;
        while index < limit {
            match self.node(node).and_then(rstx_core::Node::prev_sibling) {
                Some(previous) => {
                    index += 1;
                    node = previous;
                }
                None => break,
            }
        }
        index
    }

    /// docutils' `is_inline`: whether the parent is a text element.
    fn is_inline(&self, id: NodeId) -> bool {
        self.parent_kind(id).is_some_and(is_text_element)
    }

    fn warn(&mut self, id: Option<NodeId>, level: Level, message: &str) {
        let span = id
            .and_then(|id| self.node(id))
            .map(Node::span)
            .unwrap_or_default();
        let mut diagnostic = Diagnostic::new(level, message, span);
        if id.is_some() {
            diagnostic.line = Some(self.doc.line_col(span.start).0);
        }
        self.diagnostics.push(diagnostic);
    }

    fn label(&self, key: &str) -> String {
        self.doc.label(key).unwrap_or(key).to_owned()
    }

    // ---- output ----

    fn push(&mut self, piece: impl Into<String>) {
        self.out.push(piece.into());
    }

    fn extend(&mut self, pieces: impl IntoIterator<Item = String>) {
        self.out.extend(pieces);
    }

    fn named(&mut self, kind: Part) -> &mut Vec<String> {
        match kind {
            Part::Docinfo => &mut self.docinfo,
            Part::Title => &mut self.title,
            Part::Subtitle => &mut self.subtitle,
            Part::Abstract => &mut self.abstract_,
            Part::Dedication => &mut self.dedication,
            Part::Caption => &mut self.active_table.caption,
            Part::Body | Part::Temp => &mut self.body,
        }
    }

    fn push_output_collector(&mut self, kind: Part) {
        let new = if kind == Part::Temp {
            Vec::new()
        } else {
            std::mem::take(self.named(kind))
        };
        let old = std::mem::replace(&mut self.out, new);
        let old_kind = std::mem::replace(&mut self.out_kind, kind);
        self.out_stack.push((old_kind, old));
    }

    fn pop_output_collector(&mut self) -> Vec<String> {
        let (kind, previous) = self.out_stack.pop().unwrap_or((Part::Body, Vec::new()));
        let current = std::mem::replace(&mut self.out, previous);
        let current_kind = std::mem::replace(&mut self.out_kind, kind);
        if matches!(current_kind, Part::Temp | Part::Body) {
            current
        } else {
            self.named(current_kind).clone_from(&current);
            current
        }
    }

    fn provide_fallback(&mut self, feature: &str, key: Option<&str>) {
        if self.fallback_stylesheet {
            return;
        }
        let key = key.unwrap_or(feature);
        self.fallbacks
            .insert(key.to_owned(), preamble(feature).to_owned());
    }

    fn require(&mut self, key: &str, value: impl Into<String>) {
        self.requirements.insert(key.to_owned(), value.into());
    }

    // ---- encoding ----

    /// docutils' `encode`: the text with LaTeX's special characters
    /// escaped and characters LaTeX does not know replaced.
    fn encode(&mut self, text: &str) -> String {
        if self.verbatim {
            return text.to_owned();
        }
        let ot1 = !self.xetex && matches!(self.opts.font_encoding.as_str(), "OT1" | "");
        let plain = text.bytes().all(|b| b.is_ascii() && !self.special(b, ot1));
        if !self.xetex && !plain {
            // Characters that need a package or a definition.
            for c in text
                .chars()
                .filter(|&c| !c.is_ascii() || ascii_special(c as u8))
            {
                if char_map(tables::TEXTCOMP, c).is_some() && !self.fallback_stylesheet {
                    self.require("textcomp", preamble("textcomp"));
                } else if char_map(tables::PIFONT, c).is_some() {
                    self.require("pifont", "\\usepackage{pifont}");
                } else if let Some(tex) = char_map(tables::UNSUPPORTED_UNICODE, c) {
                    self.require(
                        &format!("_inputenc{}", u32::from(c)),
                        format!("\\DeclareUnicodeCharacter{{{:04X}}}{{{tex}}}", u32::from(c)),
                    );
                }
            }
        }
        if ot1 && self.literal {
            let graphicx = self.graphicx_package.clone();
            self.require("graphicx", graphicx);
        }
        let mut text = if plain {
            text.to_owned()
        } else {
            let mut out = String::with_capacity(text.len() + 8);
            for c in text.chars() {
                if c.is_ascii() && !self.special(c as u8, ot1) {
                    out.push(c);
                    continue;
                }
                match self.map_char(c, ot1) {
                    Some(s) => out.push_str(&s),
                    None => out.push(c),
                }
            }
            out
        };
        // Break up input ligatures, such as `--`.
        if !self.xetex {
            const PAIRS: [(&str, &str); 7] = [
                ("--", "-{}-"),
                (",,", ",{},"),
                ("``", "`{}`"),
                ("''", "'{}'"),
                ("\"\"", "\"{}\""),
                ("<<", "<{}<"),
                (">>", ">{}>"),
            ];
            let pairs = if self.literal {
                &PAIRS[..]
            } else {
                &PAIRS[..1]
            };
            for _ in 0..2 {
                for (pair, separated) in pairs {
                    if text.contains(pair) {
                        text = text.replace(pair, separated);
                    }
                }
            }
        }
        // alltt keeps `^` as it is, but where TeX has read the text before
        // (a literal block in a table in a footnote is in a command's
        // argument), `^^5c` is a backslash: with `safe`, the pairs are
        // broken up as ligatures are.
        if self.alltt && self.opts.safe {
            while text.contains("^^") {
                text = text.replace("^^", "^{}^");
            }
        }
        if self.insert_newline {
            let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
            let last = lines.len().saturating_sub(1);
            for line in lines.iter_mut().take(last) {
                if line.trim_start().is_empty() {
                    line.push('~');
                }
            }
            text = lines.join("\\\\\n");
        }
        if self.literal && !self.insert_non_breaking_blanks {
            text = text.replace("  ", " ~");
        }
        text
    }

    /// Whether `encode` may replace the ASCII byte `b` in the current
    /// setting.
    fn special(&self, b: u8, ot1: bool) -> bool {
        ascii_special(b)
            || match b {
                b' ' | b'\t' => self.insert_non_breaking_blanks,
                b'_' | b'\\' => ot1 && self.literal,
                b'|' | b'<' | b'>' => ot1 && !self.literal,
                _ => false,
            }
    }

    /// The replacement of `c` in `encode`'s table, if any.
    fn map_char(&self, c: char, ot1: bool) -> Option<std::borrow::Cow<'static, str>> {
        use std::borrow::Cow;
        if !self.xetex
            && let Some(s) = char_map(tables::PIFONT, c)
        {
            return Some(Cow::Borrowed(s));
        }
        if self.insert_non_breaking_blanks {
            match c {
                ' ' => return Some(Cow::Borrowed("~")),
                // Tabs from included files, as spaces.
                '\t' => return Some(Cow::Owned("~".repeat(8))),
                _ => {}
            }
        }
        if ot1 {
            if self.literal {
                match c {
                    '_' => return Some(Cow::Borrowed("\\underline{~}")),
                    '\\' => return Some(Cow::Borrowed("\\reflectbox{/}")),
                    _ => {}
                }
            } else {
                match c {
                    '|' => return Some(Cow::Borrowed("\\textbar{}")),
                    '<' => return Some(Cow::Borrowed("\\textless{}")),
                    '>' => return Some(Cow::Borrowed("\\textgreater{}")),
                    _ => {}
                }
            }
        }
        if !self.alltt {
            if c == '_' && self.inside_citation_reference_label {
                return None;
            }
            if let Some(s) = char_map(tables::SPECIAL, c) {
                return Some(Cow::Borrowed(s));
            }
        }
        char_map(tables::ALLTT, c).map(Cow::Borrowed)
    }

    /// docutils' `attval`.
    fn attval(&mut self, text: &str) -> String {
        let cleaned: String = text
            .chars()
            .map(|c| {
                if matches!(c, '\n' | '\r' | '\t' | '\u{b}' | '\u{c}') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        self.encode(&cleaned)
    }

    // ---- labels and classes ----

    fn append_hypertargets(&mut self, id: NodeId) {
        let targets: Vec<String> = self
            .list(id, "ids")
            .iter()
            .map(|i| format!("\\raisebox{{1em}}{{\\hypertarget{{{i}}}{{}}}}"))
            .collect();
        self.push(targets.join("%\n"));
    }

    /// docutils' `ids_to_labels`.
    #[allow(clippy::fn_params_excessive_bools)]
    fn ids_to_labels(
        &self,
        id: NodeId,
        set_anchor: bool,
        protect: bool,
        newline: bool,
        pre_nl: bool,
    ) -> Vec<String> {
        let explicit: Vec<Option<String>> = self
            .list(id, "names")
            .iter()
            .filter(|name| is_explicit_name(self.doc, name))
            .map(|name| nameid(self.doc, name))
            .collect();
        let prefix = if protect { "\\protect" } else { "" };
        let mut labels: Vec<String> = self
            .list(id, "ids")
            .iter()
            .filter(|i| {
                explicit.iter().any(|e| e.as_deref() == Some(i.as_str()))
                    || self.refids.contains(*i)
            })
            .map(|i| format!("{prefix}\\label{{{i}}}"))
            .collect();
        if !labels.is_empty() {
            if set_anchor {
                labels.insert(0, "\\phantomsection".to_owned());
            }
            if newline {
                labels.push("\n".to_owned());
            }
            if pre_nl {
                labels.insert(0, "\n".to_owned());
            }
        }
        labels
    }

    /// `ids_to_labels(node, pre_nl=True)`, appended.
    fn labels_pre_nl(&mut self, id: NodeId) {
        let labels = self.ids_to_labels(id, true, false, false, true);
        self.extend(labels);
    }

    /// docutils' `set_align_from_classes`.
    fn set_align_from_classes(&mut self, id: NodeId) {
        let classes = self.node_classes(id);
        let align: Vec<&String> = classes.iter().filter(|c| c.starts_with("align-")).collect();
        if let Some(last) = align.last() {
            let value = last.trim_start_matches("align-").to_owned();
            self.aligns.insert(id, value);
            let kept: Vec<String> = classes
                .iter()
                .filter(|c| !c.starts_with("align-"))
                .cloned()
                .collect();
            self.classes.insert(id, kept);
        }
    }

    fn insert_align_declaration(&mut self, id: NodeId) {
        match self.align(id).as_deref() {
            Some("left") => self.push("\\raggedright\n"),
            Some("center") => self.push("\\centering\n"),
            Some("right") => self.push("\\raggedleft\n"),
            _ => {}
        }
    }

    fn is_table_style(&self, id: NodeId, class: &str) -> bool {
        self.kind(Some(id)) == Some(NodeKind::Table) && TABLE_STYLE_VALUES.contains(&class)
    }

    /// docutils' `duclass_open`.
    fn duclass_open(&mut self, id: NodeId) {
        if self.parent_kind(id) != Some(NodeKind::Compound) {
            self.push("\n");
        }
        for class in self.node_classes(id) {
            if let Some(code) = class.strip_prefix("language-") {
                let language = self.babel.language_name(code, Some(&mut self.diagnostics));
                if !language.is_empty() {
                    self.babel.add_other(&language);
                    self.push(format!("\\begin{{selectlanguage}}{{{language}}}\n"));
                }
            } else if self.is_table_style(id, &class) {
            } else {
                self.provide_fallback("duclass", Some("DUclass"));
                self.push(format!("\\begin{{DUclass}}{{{class}}}\n"));
            }
        }
    }

    /// docutils' `duclass_close`.
    fn duclass_close(&mut self, id: NodeId) {
        for class in self.node_classes(id).into_iter().rev() {
            if let Some(code) = class.strip_prefix("language-") {
                let language = self.babel.language_name(code, Some(&mut self.diagnostics));
                if !language.is_empty() {
                    self.push("\\end{selectlanguage}\n");
                }
            } else if self.is_table_style(id, &class) {
            } else {
                self.provide_fallback("duclass", Some("DUclass"));
                self.push("\\end{DUclass}\n");
            }
        }
    }

    /// docutils' `term_postfix`: what goes between a term or field name
    /// and the content.
    fn term_postfix(&self, id: Option<NodeId>) -> String {
        let Some(id) = id else {
            return String::new();
        };
        let child = self.doc.children(id).find(|&c| {
            !self.kind(Some(c)).is_some_and(|k| {
                is_invisible(k) || matches!(k, NodeKind::Footnote | NodeKind::Citation)
            })
        });
        let Some(child) = child else {
            return String::new();
        };
        match self.kind(Some(child)) {
            Some(NodeKind::Container | NodeKind::Compound) => self.term_postfix(Some(child)),
            Some(NodeKind::Image) => "\\leavevmode\n".to_owned(),
            Some(NodeKind::Paragraph | NodeKind::MathBlock) => String::new(),
            _ => "\\leavevmode".to_owned(),
        }
    }

    /// docutils' `to_latex_length`.
    fn latex_length(&mut self, length: &str, id: Option<NodeId>) -> String {
        let Some((value, unit)) = parse_measure(length) else {
            return length.to_owned();
        };
        let result = match unit {
            "em" | "ex" | "cm" | "mm" | "in" | "pc" | "px" | "bp" | "cc" | "dd" | "sp" | "mu" => {
                length.to_owned()
            }
            "" | "pt" => format!("{}bp", value.to_py()),
            "Q" => format!("{}mm", py_float(value.value() / 4.0)),
            "%" => format!("{}\\linewidth", format_g(value.value() / 100.0)),
            "vw" => format!("{}\\paperwidth", format_g(value.value() / 100.0)),
            "vh" => format!("{}\\paperheight", format_g(value.value() / 100.0)),
            _ => {
                if !has_preamble(unit) {
                    let msg = format!(
                        "Unit \"{unit}\" not supported by LaTeX.\n  Define lenght \"\\DU{unit}dimen\" in preamble, raw LaTeX, or custom stylesheet."
                    );
                    self.warn(id, Level::Warning, &msg);
                } else if unit == "ch" {
                    self.fallbacks
                        .insert("ch".to_owned(), preamble("ch").to_owned());
                } else {
                    self.provide_fallback("providelength", Some("_providelength"));
                    self.provide_fallback(unit, None);
                }
                format!("{}\\DU{unit}dimen", value.to_py())
            }
        };
        if self.xetex && result.ends_with("px") {
            if !self.fallback_stylesheet {
                self.fallbacks.insert(
                    "_providelength".to_owned(),
                    preamble("providelength").to_owned(),
                );
            }
            self.fallbacks.insert(
                "px".to_owned(),
                "\n\\DUprovidelength{\\pdfpxdimen}{1bp}".to_owned(),
            );
            return result.replace("px", "\\pdfpxdimen");
        }
        result
    }

    // ---- visitor ----

    #[allow(clippy::too_many_lines)]
    fn visit(&mut self, id: NodeId) -> Flow {
        use NodeKind as K;
        let Some(node) = self.node(id) else {
            return Flow::SkipNode;
        };
        let kind = node.kind();
        if let Some(name) = specific_admonition(kind) {
            // As after docutils' `Admonitions` transform: a generic
            // admonition with the name as class and the label as title.
            let mut classes = self.list(id, "classes");
            classes.push(name.to_owned());
            self.classes.insert(id, classes);
            self.visit_admonition(id);
            let classes = self.node_classes(id);
            if self.opts.legacy_class_functions {
                self.fallbacks
                    .insert("title".to_owned(), preamble("title_legacy").to_owned());
                let classes = if classes.is_empty() {
                    "admonition".to_owned()
                } else {
                    classes.join(",")
                };
                self.push(format!("\n\\DUtitle[{classes}]{{"));
            } else {
                self.provide_fallback("title", None);
                self.push("\n\\DUtitle{");
            }
            let label = self.label(name);
            let encoded = self.encode(&label);
            self.push(encoded);
            self.push("}\n");
            return Flow::Continue;
        }
        match kind {
            K::Text => {
                let text = node.text().unwrap_or_default();
                let encoded = self.encode(text);
                self.push(encoded);
            }
            K::Abbreviation | K::Acronym => {
                let mut classes = self.list(id, "classes");
                classes.insert(0, kind.name().to_owned());
                self.classes.insert(id, classes);
                self.visit_inline(id);
            }
            K::Address => {
                self.insert_newline = true;
                self.visit_docinfo_item(id);
            }
            K::Admonition => {
                let mut classes = self.list(id, "classes");
                classes.push("admonition".to_owned());
                self.classes.insert(id, classes);
                self.visit_admonition(id);
            }
            K::Author => {
                let text = self.astext(id);
                let value = self.attval(&text);
                self.pdfauthor.push(value);
                if self.parent_kind(id) == Some(K::Authors) {
                    self.push_output_collector(Part::Temp);
                } else {
                    self.visit_docinfo_item(id);
                }
            }
            K::Authors
            | K::Contact
            | K::Copyright
            | K::Date
            | K::Organization
            | K::Revision
            | K::Status
            | K::Version => self.visit_docinfo_item(id),
            K::BlockQuote => {
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.push("\\begin{quote}");
            }
            K::BulletList => {
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.push("\\begin{itemize}");
            }
            K::Superscript => {
                self.push("\\textsuperscript{");
                self.visit_inline(id);
            }
            K::Subscript => {
                self.push("\\textsubscript{");
                self.visit_inline(id);
            }
            K::Caption => {
                self.push("\\caption{");
                self.visit_inline(id);
            }
            K::TitleReference => {
                self.provide_fallback("titlereference", None);
                self.push("\\DUroletitlereference{");
                self.visit_inline(id);
            }
            K::Citation => {
                if self.use_latex_citations {
                    self.push_output_collector(Part::Temp);
                } else {
                    self.push("\\begin{figure}[b]");
                    self.append_hypertargets(id);
                }
            }
            K::CitationReference => self.visit_citation_reference(id),
            K::Classifier => self.push("(\\textbf{"),
            K::Colspec => {
                self.active_table.col_specs.push(id);
                let stub = match self.node(id).and_then(|n| n.attr("stub")) {
                    Some(AttrValue::Bool(b)) => *b,
                    Some(AttrValue::Int(n)) => *n != 0,
                    _ => false,
                };
                self.active_table.stubs.push(stub);
            }
            K::Comment => {
                if self.parent_kind(id) != Some(K::Compound) {
                    self.push("\n");
                }
                let text = self.astext(id).replace('\n', "\n% ");
                self.push(format!("% {text}\n"));
                return Flow::SkipNode;
            }
            K::Compound => {
                if self.parent_kind(id) == Some(K::Compound) {
                    self.push("\n");
                }
                self.labels_pre_nl(id);
                let mut classes = self.list(id, "classes");
                classes.insert(0, "compound".to_owned());
                self.classes.insert(id, classes);
                self.duclass_open(id);
            }
            K::Container => {
                self.labels_pre_nl(id);
                self.duclass_open(id);
            }
            K::DefinitionList => {
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.push("\\begin{description}\n");
            }
            K::DefinitionListItem | K::OptionListItem => {
                let labels = self.ids_to_labels(id, true, false, true, false);
                self.extend(labels);
            }
            K::Description => self.push(" "),
            K::Docinfo => self.push_output_collector(Part::Docinfo),
            K::DoctestBlock | K::LiteralBlock => self.visit_literal_block(id),
            K::Document => {
                if self.opts.use_latex_docinfo || self.kind(self.first_child(id)) == Some(K::Title)
                {
                    let protect = self.opts.documentclass == "memoir";
                    let labels = self.ids_to_labels(id, false, protect, false, false);
                    self.title_labels.extend(labels);
                }
            }
            K::Emphasis => {
                self.push("\\emph{");
                self.visit_inline(id);
            }
            K::Entry => self.visit_entry(id),
            K::Row => self.active_table.cell_in_row = Some(0),
            K::EnumeratedList => self.visit_enumerated_list(id),
            K::Field => self.labels_pre_nl(id),
            K::FieldBody => {
                let grandparent = self.parent(id).and_then(|p| self.parent(p));
                if self.kind(grandparent) != Some(K::Docinfo) {
                    let postfix = self.term_postfix(Some(id));
                    self.push(postfix);
                }
            }
            K::FieldList => {
                self.labels_pre_nl(id);
                self.duclass_open(id);
                if self.out_kind != Part::Docinfo {
                    self.provide_fallback("fieldlist", None);
                    self.push("\\begin{DUfieldlist}");
                }
            }
            K::FieldName => {
                if self.out_kind == Part::Docinfo {
                    self.push("\\textbf{");
                } else {
                    self.push("\n\\item[{");
                }
            }
            K::Figure => {
                self.require("float", preamble("float"));
                self.labels_pre_nl(id);
                self.duclass_open(id);
                let alignment = self.align(id).unwrap_or_else(|| "center".to_owned());
                if alignment == "center" {
                    self.push("\\begin{figure}");
                } else {
                    self.push(format!("\\begin{{figure}} % align = \"{alignment}\""));
                }
            }
            K::Footer => {
                self.push_output_collector(Part::Temp);
                self.push("\\newcommand{\\DUfooter}{");
            }
            K::Header => {
                self.push_output_collector(Part::Temp);
                self.push("\\newcommand{\\DUheader}{");
            }
            K::Footnote => {
                if !self.opts.latex_footnotes {
                    let backref = self
                        .list(id, "backrefs")
                        .first()
                        .cloned()
                        .unwrap_or_default();
                    self.provide_fallback("footnotes", None);
                    let label_text = self
                        .first_child(id)
                        .map(|c| self.astext(c))
                        .unwrap_or_default();
                    let mut label = self.encode(&label_text);
                    if self.opts.footnote_references == FootnoteReferences::Brackets {
                        label = format!("[{label}]");
                    }
                    let first_id = self.list(id, "ids").first().cloned().unwrap_or_default();
                    self.push(format!(
                        "%\n\\DUfootnotetext{{{first_id}}}{{{backref}}}{{{label}}}{{%"
                    ));
                } else if self.footnote_queue.is_empty() {
                    return Flow::SkipNode;
                }
            }
            K::FootnoteReference => return self.visit_footnote_reference(id),
            K::Label => {
                if self.parent_kind(id) == Some(K::Footnote) {
                    return Flow::SkipNode;
                }
                if !self.use_latex_citations {
                    self.push("[");
                }
            }
            K::Image => self.visit_image(id),
            K::Inline => self.visit_inline(id),
            K::Legend => {
                self.provide_fallback("legend", None);
                self.push("\\begin{DUlegend}");
            }
            K::Line => self.push("\\item[] "),
            K::LineBlock => {
                self.provide_fallback("providelength", Some("_providelength"));
                self.provide_fallback("lineblock", None);
                self.set_align_from_classes(id);
                if self.parent_kind(id) == Some(K::LineBlock) {
                    self.push("\\item[]\n\\begin{DUlineblock}{\\DUlineblockindent}\n");
                } else {
                    self.labels_pre_nl(id);
                    self.duclass_open(id);
                    self.push("\\begin{DUlineblock}{0em}\n");
                    self.insert_align_declaration(id);
                }
            }
            K::ListItem => {
                self.labels_pre_nl(id);
                self.push("\n\\item ");
            }
            K::Literal => {
                self.literal = true;
                if self.node_classes(id).iter().any(|c| c == "code")
                    && self.doc.syntax_highlight() != rstx_core::SyntaxHighlight::None
                {
                    self.require("color", preamble("color"));
                    self.provide_fallback("highlight_rules", Some("code"));
                }
                self.push("\\texttt{");
                self.visit_inline(id);
            }
            K::Meta => {
                let (Some(name), Some(content)) = (self.attr(id, "name"), self.attr(id, "content"))
                else {
                    return Flow::SkipNode;
                };
                let content = self.encode(&content);
                let entry = match name.as_str() {
                    "author" | "keywords" | "producer" | "subject" | "title" => {
                        format!("  pdf{name}={{{content}}},")
                    }
                    "creator" => format!("  addtopdfcreator={{{content}}},"),
                    _ => format!("  pdfinfo={{{name}={{{content}}}}},"),
                };
                self.pdfinfo.push(entry);
            }
            K::Math => {
                if self.refuse_math(id) {
                    let text = self.astext(id);
                    let text = self.encode(&text);
                    self.push(format!("\\texttt{{{text}}}"));
                    return Flow::SkipNode;
                }
                self.require("amsmath", "\\usepackage{amsmath}");
                self.visit_inline(id);
                let code = translate_uni2tex(&self.astext(id));
                if self.alltt {
                    self.extend(["\\(".to_owned(), code, "\\)".to_owned()]);
                } else {
                    self.extend(["$".to_owned(), code, "$".to_owned()]);
                }
                self.depart_inline(id);
                return Flow::SkipNode;
            }
            K::MathBlock => {
                self.visit_math_block(id);
                return Flow::SkipNode;
            }
            K::Option => {
                if matches!(self.context.last(), Some(Ctx::Int(n)) if *n > 0) {
                    self.push(", ");
                }
            }
            K::OptionArgument => {
                let delimiter = self.attr(id, "delimiter").unwrap_or_else(|| " ".to_owned());
                self.push(delimiter);
            }
            K::OptionGroup => {
                self.push("\\item[");
                self.context.push(Ctx::Int(0));
            }
            K::OptionList => {
                self.provide_fallback("providelength", Some("_providelength"));
                self.provide_fallback("optionlist", None);
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.push("\\begin{DUoptionlist}\n");
            }
            K::Paragraph => self.visit_paragraph(id),
            K::Problematic => {
                self.require("color", preamble("color"));
                self.push("%\n");
                self.append_hypertargets(id);
                let refid = self.attr(id, "refid").unwrap_or_default();
                self.push(format!("\\hyperlink{{{refid}}}{{\\textbf{{\\color{{red}}"));
            }
            K::Raw => {
                let format = self.attr(id, "format").unwrap_or_default();
                if !format.split_whitespace().any(|f| f == "latex") {
                    return Flow::SkipNode;
                }
                if !(self.is_inline(id) || self.parent_kind(id) == Some(K::Compound)) {
                    self.push("\n");
                }
                self.visit_inline(id);
                self.verbatim = true;
            }
            K::Reference => return self.visit_reference(id),
            K::Rubric => {
                self.provide_fallback("rubric", None);
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.push("\\DUrubric{");
            }
            K::Section => self.visit_section(),
            K::Sidebar => {
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.require("color", preamble("color"));
                self.provide_fallback("sidebar", None);
                self.push("\\DUsidebar{");
            }
            K::Attribution => {
                let (prefix, suffix) = match self.opts.attribution {
                    Attribution::Dash => ("\u{2014}", ""),
                    Attribution::Parentheses => ("(", ")"),
                    _ => ("", ""),
                };
                self.push("\\nopagebreak\n");
                self.labels_pre_nl(id);
                self.duclass_open(id);
                self.push(format!("\\raggedleft {prefix}"));
                self.context.push(Ctx::Str(suffix.to_owned()));
            }
            K::Strong => {
                self.push("\\textbf{");
                self.visit_inline(id);
            }
            K::SubstitutionDefinition | K::Pending => return Flow::SkipNode,
            K::Subtitle => match self.parent_kind(id) {
                Some(K::Document) => {
                    self.push_output_collector(Part::Subtitle);
                    self.provide_fallback("documentsubtitle", None);
                    let protect = self.opts.documentclass == "memoir";
                    let labels = self.ids_to_labels(id, false, protect, false, false);
                    self.subtitle_labels.extend(labels);
                }
                Some(K::Section) => {
                    let name = self.d_class.section(self.section_level + 1);
                    self.push(format!("\\{name}*{{"));
                }
                _ => {
                    self.provide_fallback("subtitle", None);
                    self.push("\n\\DUsubtitle{");
                }
            },
            K::SystemMessage => self.visit_system_message(id),
            K::Table => self.visit_table(id),
            K::Target => {
                // Indirect targets are left out.
                if ["refuri", "refid", "refname"]
                    .iter()
                    .any(|a| self.has_attr(id, a))
                {
                    return Flow::Continue;
                }
                if self.is_inline(id) {
                    self.push("%");
                }
                self.push("\n");
                self.visit_inline(id);
            }
            K::Tbody => {
                if !self.active_table.preamble_written {
                    self.visit_thead(id);
                    self.thead_depth = self.thead_depth.saturating_sub(1);
                }
            }
            K::Term => self.push("\\item[{"),
            K::Thead => self.visit_thead(id),
            K::Title => self.visit_title(id),
            K::Topic => return self.visit_topic(id),
            K::Transition => {
                self.provide_fallback("transition", None);
                self.push(format!("\n%{}\n", "_".repeat(75)));
                self.push("\\DUtransition\n");
            }
            // Nodes without output of their own (decoration, definitions,
            // generated text, option strings, table groups, ...), and
            // those docutils' writer does not know: their content.
            _ => {}
        }
        Flow::Continue
    }

    #[allow(clippy::too_many_lines)]
    fn depart(&mut self, id: NodeId) {
        use NodeKind as K;
        let Some(kind) = self.kind(Some(id)) else {
            return;
        };
        match kind {
            K::Abbreviation | K::Acronym | K::Inline | K::Target => self.depart_inline(id),
            K::Address => {
                self.depart_docinfo_item(id);
                self.insert_newline = false;
            }
            kind if is_admonition(kind) => self.depart_admonition(id),
            K::Author => {
                if self.parent_kind(id) == Some(K::Authors) {
                    let name = self.pop_output_collector();
                    self.push(name.concat());
                } else {
                    self.depart_docinfo_item(id);
                }
            }
            K::Authors
            | K::Contact
            | K::Copyright
            | K::Date
            | K::Organization
            | K::Revision
            | K::Status
            | K::Version => self.depart_docinfo_item(id),
            K::BlockQuote => {
                self.push("\\end{quote}\n");
                self.duclass_close(id);
            }
            K::BulletList => {
                self.push("\\end{itemize}\n");
                self.duclass_close(id);
            }
            K::Superscript | K::Subscript | K::TitleReference | K::Emphasis | K::Strong => {
                self.depart_inline(id);
                self.push("}");
            }
            K::Caption => {
                self.depart_inline(id);
                self.push("}\n");
            }
            K::Citation => {
                if self.use_latex_citations {
                    let collected = self.pop_output_collector();
                    let label = collected.first().cloned().unwrap_or_default();
                    let text = collected.get(1..).unwrap_or_default().concat();
                    self.bibitems.push(vec![label, text]);
                } else {
                    self.push("\\end{figure}\n");
                }
            }
            K::CitationReference => self.depart_citation_reference(id),
            K::Classifier => {
                self.push("})");
                let mut next = self.next_sibling(id);
                while let Some(n) = next {
                    if self.kind(Some(n)) == Some(K::Term) {
                        self.push("\n");
                        break;
                    }
                    next = self.next_sibling(n);
                }
            }
            K::Compound | K::Container => self.duclass_close(id),
            K::DefinitionList => {
                self.push("\\end{description}\n");
                self.duclass_close(id);
            }
            K::DefinitionListItem => {
                if self.next_sibling(id).is_some() {
                    self.push("\n");
                }
            }
            K::Docinfo => self.depart_docinfo(),
            K::DoctestBlock | K::LiteralBlock => self.depart_literal_block(id),
            K::Document => self.depart_document(),
            K::Entry => self.depart_entry(),
            K::Row => {
                let row = self.active_table.depart_row();
                self.extend(row);
            }
            K::EnumeratedList => {
                if self.enumeration_counters.len() <= 4 {
                    self.push("\\end{enumerate}\n");
                } else {
                    self.push("\\end{list}\n");
                }
                self.duclass_close(id);
                self.enumeration_counters.pop();
            }
            K::FieldBody => {
                if self.out_kind == Part::Docinfo {
                    self.push("\\\\\n");
                }
            }
            K::FieldList => {
                if self.out_kind != Part::Docinfo {
                    self.push("\\end{DUfieldlist}\n");
                }
                self.duclass_close(id);
            }
            K::FieldName => {
                if self.out_kind == Part::Docinfo {
                    self.push("}: &");
                } else {
                    self.push(":}]");
                }
            }
            K::Figure => {
                self.push("\\end{figure}\n");
                self.duclass_close(id);
            }
            K::Footer | K::Header => {
                self.push("}");
                let text = self.out.concat();
                let key = if kind == K::Footer {
                    "~footer"
                } else {
                    "~header"
                };
                self.require(key, text);
                self.pop_output_collector();
            }
            K::Footnote => {
                let last = self.node(id).and_then(Node::last_child);
                if self.kind(last).is_some_and(is_admonition) {
                    self.push("\\smallskip");
                }
                if !self.opts.latex_footnotes {
                    self.push("}\n");
                }
            }
            K::FootnoteReference => self.depart_footnote_reference(id),
            K::Label => {
                if !self.use_latex_citations {
                    self.push("]");
                }
            }
            K::Legend => self.push("\\end{DUlegend}\n"),
            K::Line => self.push("\n"),
            K::LineBlock => {
                self.push("\\end{DUlineblock}\n");
                self.duclass_close(id);
            }
            K::Literal => {
                self.literal = false;
                self.depart_inline(id);
                self.push("}");
            }
            K::Option => {
                if let Some(Ctx::Int(n)) = self.context.last_mut() {
                    *n += 1;
                }
            }
            K::OptionGroup => {
                self.context.pop();
                self.push("] ");
            }
            K::OptionList => {
                self.push("\\end{DUoptionlist}\n");
                self.duclass_close(id);
            }
            K::Paragraph => {
                self.depart_inline(id);
                if !self.active_table.colwidths_auto {
                    self.push("\n");
                }
            }
            K::Problematic => self.push("}}"),
            K::Raw => {
                self.verbatim = false;
                self.depart_inline(id);
                if !self.is_inline(id) {
                    self.push("\n");
                }
            }
            K::Reference => {
                self.push("}");
                if !self.is_inline(id) {
                    self.push("\n");
                }
            }
            K::Section => {
                self.section_number.pop();
                self.section_level = self.section_level.saturating_sub(1);
            }
            K::Rubric | K::Sidebar => {
                self.push("}\n");
                self.duclass_close(id);
            }
            K::Attribution => {
                let suffix = match self.context.pop() {
                    Some(Ctx::Str(s)) => s,
                    _ => String::new(),
                };
                self.push(format!("{suffix}\n"));
                self.duclass_close(id);
            }
            K::Subtitle => {
                if self.parent_kind(id) == Some(K::Document) {
                    self.pop_output_collector();
                } else {
                    self.push("}\n");
                }
            }
            K::SystemMessage => {
                if let Some(Ctx::Str(s)) = self.context.pop() {
                    self.push(s);
                }
                self.depart_admonition(id);
            }
            K::Table => self.depart_table(id),
            K::Term => {
                self.push("}] ");
                let next = self.next_sibling(id);
                match self.kind(next) {
                    Some(K::Term) => self.push("\n"),
                    Some(K::Classifier) => {}
                    _ => {
                        let postfix = self.term_postfix(next);
                        self.push(postfix);
                    }
                }
            }
            K::Thead => self.depart_thead(id),
            K::Title => {
                if let Some(Ctx::Str(s)) = self.context.pop() {
                    self.push(s);
                }
                if matches!(self.parent_kind(id), Some(K::Table | K::Document)) {
                    self.pop_output_collector();
                }
            }
            K::Topic => self.depart_topic(id),
            _ => {}
        }
    }

    fn visit_inline(&mut self, id: NodeId) {
        use NodeKind as K;
        let kind = self.kind(Some(id));
        let anchor = |k: Option<K>| matches!(k, Some(K::Caption | K::Subtitle | K::Title));
        let set_anchor = !(anchor(self.parent_kind(id)) || anchor(kind));
        let newline = kind == Some(K::Paragraph);
        let labels = self.ids_to_labels(id, set_anchor, false, newline, false);
        self.extend(labels);
        for class in self.node_classes(id) {
            if let Some(code) = class.strip_prefix("language-") {
                let language = self.babel.language_name(code, Some(&mut self.diagnostics));
                if !language.is_empty() {
                    self.babel.add_other(&language);
                    self.push(format!("\\foreignlanguage{{{language}}}{{"));
                }
            } else {
                self.provide_fallback("inline", None);
                let role = format!("inline role {class}");
                if has_preamble(&role) {
                    self.provide_fallback(&role, None);
                }
                if matches!(class.as_str(), "del" | "ins" | "mark" | "s" | "u") {
                    self.require("soul", "\\usepackage{soul}");
                }
                if class == "mark" {
                    self.require("color", preamble("color"));
                }
                self.push(format!("\\DUrole{{{class}}}{{"));
            }
        }
    }

    fn depart_inline(&mut self, id: NodeId) {
        let n = self.node_classes(id).len();
        self.push("}".repeat(n));
    }

    fn visit_admonition(&mut self, id: NodeId) {
        let classes: Vec<String> = self
            .node_classes(id)
            .into_iter()
            .filter(|c| c != "admonition")
            .collect();
        self.classes.insert(id, classes.clone());
        if self.opts.legacy_class_functions {
            self.fallbacks.insert(
                "admonition".to_owned(),
                preamble("admonition_legacy").to_owned(),
            );
            if classes.iter().any(|c| c == "error") {
                self.fallbacks
                    .insert("error".to_owned(), preamble("error_legacy").to_owned());
            }
            self.push(format!("\n\\DUadmonition[{}]{{", classes.join(",")));
            return;
        }
        self.provide_fallback("admonition", None);
        if classes.iter().any(|c| c == "error") {
            self.provide_fallback("error", None);
        }
        if self.kind(Some(id)) != Some(NodeKind::SystemMessage) {
            self.labels_pre_nl(id);
        }
        self.duclass_open(id);
        self.push("\\begin{DUadmonition}");
    }

    fn depart_admonition(&mut self, id: NodeId) {
        if self.opts.legacy_class_functions {
            self.push("}\n");
            return;
        }
        self.push("\\end{DUadmonition}\n");
        self.duclass_close(id);
    }

    fn visit_docinfo_item(&mut self, id: NodeId) {
        let kind = self.kind(Some(id));
        if self.opts.use_latex_docinfo && kind.is_some_and(is_titledata) {
            self.push_output_collector(Part::Temp);
            return;
        }
        let label = self.label(kind.map_or("", NodeKind::name));
        self.push(format!("\\textbf{{{label}}}: &"));
        if kind == Some(NodeKind::Address) {
            self.push(" {\\raggedright\n");
        } else if label.chars().count() + self.astext(id).chars().count() > 64 {
            self.push("\n  ");
        } else {
            self.push(" ");
        }
        if kind == Some(NodeKind::Authors) {
            self.push_output_collector(Part::Temp);
        }
    }

    fn depart_docinfo_item(&mut self, id: NodeId) {
        use NodeKind as K;
        let kind = self.kind(Some(id));
        if self.opts.use_latex_docinfo && kind.is_some_and(is_titledata) {
            let mut separator = "";
            if kind == Some(K::Authors) {
                separator = " \\and ";
                let mut next = self.next_sibling(id);
                while let Some(n) = next {
                    match self.kind(Some(n)) {
                        Some(K::Author | K::Authors) => break,
                        Some(K::Address | K::Contact | K::Organization) => separator = " \\quad ",
                        _ => {}
                    }
                    next = self.next_sibling(n);
                }
            }
            let text = self.pop_output_collector().join(separator);
            match kind {
                Some(K::Date) => self.date.push(text),
                Some(K::Author | K::Authors) => {
                    let has_author = self
                        .author_stack
                        .last()
                        .and_then(|a| a.first())
                        .is_some_and(|a| !a.is_empty());
                    if has_author {
                        self.author_stack.push(vec![text]);
                    } else if let Some(first) =
                        self.author_stack.last_mut().and_then(|a| a.first_mut())
                    {
                        *first = text;
                    }
                }
                _ => {
                    if let Some(info) = self.author_stack.last_mut() {
                        info.push(text);
                    }
                }
            }
            return;
        }
        if kind == Some(K::Address) {
            self.push("}");
        } else if kind == Some(K::Authors) {
            let names = self.pop_output_collector();
            let separators = author_separators(self.doc);
            let mut sep = separators.first().copied().unwrap_or(";");
            for &s in separators.iter().rev() {
                sep = s;
                if !names.iter().any(|n| n.contains(s)) {
                    break;
                }
            }
            self.push(names.join(&format!("{sep} ")));
        }
        self.push(" \\\\\n");
    }

    fn depart_docinfo(&mut self) {
        self.pop_output_collector();
        if !self.docinfo.is_empty() {
            self.require("tabularx", "\\usepackage{tabularx}");
            self.provide_fallback("providelength", Some("_providelength"));
            self.provide_fallback("docinfo", None);
            self.docinfo.insert(
                0,
                "\n% Docinfo\n\\begin{center}\n\\begin{tabularx}{\\DUdocinfowidth}{lX}\n"
                    .to_owned(),
            );
            self.docinfo
                .push("\\end{tabularx}\n\\end{center}\n".to_owned());
        }
    }

    fn visit_citation_reference(&mut self, id: NodeId) {
        if !self.opts.use_bibtex.is_empty() {
            let text = self.astext(id);
            self.bibitems.push(vec![text]);
        }
        if self.use_latex_citations {
            if self.inside_citation_reference_label {
                if self.out.last().is_some_and(|l| l == " " || l == "\n") {
                    self.out.pop();
                }
            } else {
                self.push("\\cite{");
                self.inside_citation_reference_label = true;
            }
        } else {
            let href = self.attr(id, "refid").unwrap_or_else(|| {
                self.attr(id, "refname")
                    .and_then(|name| nameid(self.doc, &name))
                    .unwrap_or_default()
            });
            self.push(format!("\\hyperlink{{{href}}}{{["));
        }
    }

    fn depart_citation_reference(&mut self, id: NodeId) {
        if self.use_latex_citations {
            let mut followup = false;
            if let Some(sibling) = self.next_sibling(id)
                && let Some(node) = self.node(sibling)
                && node.kind() == NodeKind::Text
                && matches!(node.text(), Some(" " | "\n"))
                && self.kind(self.next_sibling(sibling)) == Some(NodeKind::CitationReference)
            {
                followup = true;
            }
            if followup {
                self.push(",");
            } else {
                self.push("}");
                self.inside_citation_reference_label = false;
            }
        } else {
            self.push("]}");
        }
    }

    fn visit_entry(&mut self, id: NodeId) {
        let number = self.active_table.cell_in_row;
        if number == Some(0) {
            self.insert_additional_table_colum_delimiters();
        } else {
            self.push(" & ");
        }
        if let Some(morerows) = self.int_attr(id, "morerows") {
            self.require("multirow", "\\usepackage{multirow}");
            let mrows = morerows + 1;
            let cell = self.active_table.cell_in_row;
            self.active_table.set_rowspan(cell, mrows);
            let width = self.active_table.column_width();
            self.push(format!("\\multirow{{{mrows}}}{{{width}}}{{"));
            self.context.push(Ctx::Str("}".to_owned()));
        } else if let Some(morecols) = self.int_attr(id, "morecols") {
            let cell = self.active_table.cell_in_row.unwrap_or(0);
            let bar1 = if cell == 0 {
                self.active_table.vertical_bar()
            } else {
                ""
            };
            let mcols = usize::try_from(morecols + 1).unwrap_or(1);
            let width = self.active_table.multicolumn_width(cell, mcols);
            let bar = self.active_table.vertical_bar();
            self.push(format!("\\multicolumn{{{mcols}}}{{{bar1}{width}{bar}}}{{"));
            self.context.push(Ctx::Str("}".to_owned()));
        } else {
            self.context.push(Ctx::Str(String::new()));
        }
        let in_head = self
            .parent(id)
            .and_then(|row| self.parent(row))
            .is_some_and(|p| self.kind(Some(p)) == Some(NodeKind::Thead));
        if self.first_child(id).is_some() && (in_head || self.active_table.is_stub_column()) {
            self.push("\\textbf{");
            self.context.push(Ctx::Str("}".to_owned()));
        } else {
            self.context.push(Ctx::Str(String::new()));
        }
        if !self.active_table.colwidths_auto
            && self.out.last().is_some_and(|l| l.ends_with('{'))
            && !self.astext(id).is_empty()
        {
            self.push("%");
        }
        self.active_table.visit_entry();
    }

    fn depart_entry(&mut self) {
        for _ in 0..2 {
            if let Some(Ctx::Str(s)) = self.context.pop() {
                self.push(s);
            }
        }
        self.insert_additional_table_colum_delimiters();
    }

    /// Appends the separators of the cells that rows above span.
    fn insert_additional_table_colum_delimiters(&mut self) {
        while self.active_table.rowspan(self.active_table.cell_in_row) != 0 {
            self.push(" & ");
            self.active_table.visit_entry();
        }
    }

    fn visit_enumerated_list(&mut self, id: NodeId) {
        let mut prefix = String::new();
        if self.opts.compound_enumerators {
            if self.opts.section_prefix_for_enumerators
                && self.section_level > 0
                && self.enumeration_counters.is_empty()
            {
                let numbers: Vec<String> = self
                    .section_number
                    .iter()
                    .take(self.section_level)
                    .map(ToString::to_string)
                    .collect();
                prefix = numbers.join(".") + &self.section_enumerator_separator;
            }
            if let Some(last) = self.enumeration_counters.last() {
                prefix.push_str(last);
            }
        }
        prefix.push_str(&self.attr(id, "prefix").unwrap_or_default());
        let enumtype = match self.attr(id, "enumtype").as_deref().unwrap_or("arabic") {
            "loweralpha" => "alph",
            "upperalpha" => "Alph",
            "lowerroman" => "roman",
            "upperroman" => "Roman",
            "" => "",
            _ => "arabic",
        };
        let suffix = self.attr(id, "suffix").unwrap_or_else(|| ".".to_owned());
        let level = self.enumeration_counters.len() + 1;
        let roman = u32::try_from(level)
            .ok()
            .and_then(roman_numeral)
            .unwrap_or_default()
            .to_lowercase();
        let counter = format!("enum{roman}");
        let label = format!("{prefix}\\{enumtype}{{{counter}}}{suffix}");
        self.enumeration_counters.push(label.clone());
        self.labels_pre_nl(id);
        self.duclass_open(id);
        let defaults = [
            ("", "arabic", "."),
            ("(", "alph", ")"),
            ("", "roman", "."),
            ("", "Alph", "."),
        ];
        if level <= 4 {
            self.push("\\begin{enumerate}");
            let default = defaults.get(level - 1).copied();
            if Some((prefix.as_str(), enumtype, suffix.as_str())) != default {
                self.push(format!("\n\\renewcommand{{\\label{counter}}}{{{label}}}"));
            }
        } else {
            self.fallbacks
                .insert(counter.clone(), format!("\\newcounter{{{counter}}}"));
            self.push("\\begin{list}");
            self.push(format!("{{{label}}}"));
            self.push(format!("{{\\usecounter{{{counter}}}}}"));
        }
        if let Some(start) = self.int_attr(id, "start") {
            self.push(format!("\n\\setcounter{{{counter}}}{{{}}}", start - 1));
        }
    }

    fn visit_footnote_reference(&mut self, id: NodeId) -> Flow {
        let href = self.attr(id, "refid").unwrap_or_default();
        let in_title = self.parent_kind(id) == Some(NodeKind::Title);
        let in_section_title = in_title
            && self.kind(self.parent(id).and_then(|p| self.parent(p))) == Some(NodeKind::Section);
        if !self.opts.latex_footnotes {
            if in_title {
                if in_section_title {
                    self.push("\\texorpdfstring{");
                }
                self.push("\\protect");
            }
            let cmd = if self.opts.footnote_references == FootnoteReferences::Brackets {
                self.provide_fallback("bracket_footnoterefs", None);
                "\\DUbracketfootnotemark"
            } else {
                self.provide_fallback("footnotes", None);
                "\\DUfootnotemark"
            };
            let first_id = self.list(id, "ids").first().cloned().unwrap_or_default();
            self.push(format!("{cmd}{{{first_id}}}{{{href}}}{{"));
            return Flow::Continue;
        }
        let target = self.doc.element_with_id(&href);
        if self.kind(target) != Some(NodeKind::Footnote) {
            self.push("\\textsuperscript{");
            return self.visit_reference(id);
        }
        if self.processed_footnotes.contains(&href) {
            self.push(format!("\\footref{{{href}}}"));
            return Flow::SkipNode;
        }
        if !self.footnote_queue.is_empty() {
            // A nested footnote: its reference now, its text later.
            self.push(format!("\\footref{{{href}}}"));
            self.footnote_queue.push_back(href);
            return Flow::SkipNode;
        }
        self.footnote_queue.push_back(href);
        let mut footnote_cmd = "%\n\\footnote";
        if in_title {
            if in_section_title {
                self.push("%\n\\texorpdfstring{");
            }
            footnote_cmd = "%\n \\protect\\footnote";
        }
        let mut add_label = target.is_some_and(|t| {
            self.list(t, "names")
                .first()
                .is_some_and(|name| is_referenced_name(self.doc, name))
        });
        while let Some(footnote_id) = self.footnote_queue.front().cloned() {
            let footnote = self.doc.element_with_id(&footnote_id);
            self.processed_footnotes.insert(footnote_id.clone());
            self.extend([footnote_cmd.to_owned(), "{".to_owned()]);
            if add_label {
                self.extend(["\\label{".to_owned(), footnote_id, "}".to_owned()]);
            }
            self.push("%");
            self.push_output_collector(Part::Temp);
            if let Some(footnote) = footnote {
                self.walkabout(footnote);
            }
            let note = self.pop_output_collector().concat();
            let lines: Vec<&str> = py_splitlines(&note);
            self.push(lines.join("\n  "));
            self.push("\n}");
            self.footnote_queue.pop_front();
            footnote_cmd = "%\n\\refstepcounter{footnote}\\footnotetext";
            add_label = true;
        }
        Flow::SkipChildren
    }

    fn depart_footnote_reference(&mut self, id: NodeId) {
        if self.opts.latex_footnotes {
            let href = self.attr(id, "refid").unwrap_or_default();
            if self.kind(self.doc.element_with_id(&href)) != Some(NodeKind::Footnote) {
                self.push("}");
                if !self.is_inline(id) {
                    self.push("\n");
                }
                self.push("}");
                return;
            }
        } else {
            self.push("}");
        }
        let in_section_title = self.parent_kind(id) == Some(NodeKind::Title)
            && self.kind(self.parent(id).and_then(|p| self.parent(p))) == Some(NodeKind::Section);
        if in_section_title {
            self.push("}{}");
        }
    }

    fn visit_image(&mut self, id: NodeId) {
        use NodeKind as K;
        let graphicx = self.graphicx_package.clone();
        self.require("graphicx", graphicx);
        let uri = self.attr(id, "uri").unwrap_or_default();
        let path = uri_to_path(&uri);
        if let Some(c) = path.chars().find(|&c| {
            matches!(c, '\\' | '{' | '}' | '%' | '#' | '$' | '&' | '^' | '~') || c.is_control()
        }) {
            // docutils writes the path as it is, which lets an image
            // run LaTeX commands.
            let message = format!(
                "The image path {path:?} is left out, as LaTeX would read its {c:?} as markup."
            );
            self.warn(Some(id), Level::Warning, &message);
            return;
        }
        if !self.has_attr(id, "align") {
            let parent = self.parent_kind(id);
            let grandparent = self.kind(self.parent(id).and_then(|p| self.parent(p)));
            if parent == Some(K::Figure)
                || (parent == Some(K::Reference) && grandparent == Some(K::Figure))
            {
                self.aligns.insert(id, "center".to_owned());
            }
            self.set_align_from_classes(id);
        }
        let mut pre = Vec::new();
        let mut post = Vec::new();
        let mut options = Vec::new();
        if self.parent_kind(id) == Some(K::Reference) {
            // `\href` goes after the code of the alignment.
            pre.push(self.out.pop().unwrap_or_default());
        }
        if let Some(align) = self.align(id) {
            let codes = match align.as_str() {
                "bottom" => Some(("", "")),
                "middle" => Some(("\\raisebox{-0.5\\height}{", "}")),
                "top" => Some(("\\raisebox{-\\height}{", "}")),
                "center" => Some(("\\noindent\\makebox[\\linewidth][c]{", "}")),
                "left" => Some(("\\noindent{", "\\hfill}")),
                "right" => Some(("\\noindent{\\hfill", "}")),
                _ => None,
            };
            if let Some((a, b)) = codes {
                pre.push(a.to_owned());
                post.push(b.to_owned());
            }
        }
        if let Some(height) = self.attr(id, "height") {
            let length = self.latex_length(&height, Some(id));
            options.push(format!("height={length}"));
        }
        if let Some(scale) = self.int_attr(id, "scale") {
            #[allow(clippy::cast_precision_loss)]
            options.push(format!("scale={}", format_g(scale as f64 / 100.0)));
        }
        if let Some(width) = self.attr(id, "width") {
            let length = self.latex_length(&width, Some(id));
            options.push(format!("width={length}"));
        }
        pre.push(self.ids_to_labels(id, true, false, true, false).concat());
        if !(self.is_inline(id) || self.parent_kind(id) == Some(K::Compound)) {
            pre.push("\n".to_owned());
        }
        if !self.is_inline(id) {
            post.push("\n".to_owned());
        }
        pre.reverse();
        self.extend(pre);
        let cmd = if path_suffix(&path) == ".svg"
            && self.opts.stylesheets.iter().any(|s| s.contains("svg"))
        {
            "includesvg"
        } else {
            "includegraphics"
        };
        let options = if options.is_empty() {
            String::new()
        } else {
            format!("[{}]", options.join(","))
        };
        self.push(format!("\\{cmd}{options}{{{path}}}"));
        self.extend(post);
    }

    /// Whether the literal block has a single text child.
    fn is_plaintext(&self, id: NodeId) -> bool {
        let children = self.children(id);
        children.len() == 1 && self.kind(children.first().copied()) == Some(NodeKind::Text)
    }

    fn visit_literal_block(&mut self, id: NodeId) {
        use NodeKind as K;
        let env = self.literal_block_env.clone();
        let plaintext = self.is_plaintext(id);
        let in_table = self.active_table.open;
        let autowidth_table = in_table && self.active_table.colwidths_auto;
        let no_env = |k: Option<K>| match k {
            Some(K::Footnote | K::Sidebar) => true,
            Some(K::SystemMessage) => self.opts.legacy_class_functions,
            Some(k) if is_admonition(k) => self.opts.legacy_class_functions,
            _ => false,
        };
        let use_env = plaintext && !no_env(self.parent_kind(id));
        let use_listings = env == "lstlisting" && use_env;
        self.labels_pre_nl(id);
        self.duclass_open(id);
        if !plaintext
            && self.node_classes(id).iter().any(|c| c == "code")
            && self.doc.syntax_highlight() != rstx_core::SyntaxHighlight::None
        {
            self.require("color", preamble("color"));
            self.provide_fallback("highlight_rules", Some("code"));
        }
        if in_table && use_env && !autowidth_table {
            self.fallbacks
                .insert("ttem".to_owned(), preamble("ttem").to_owned());
            let width = self
                .astext(id)
                .split('\n')
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            self.push(format!("\\begin{{minipage}}{{{width}\\ttemwidth}}\n"));
            self.context
                .push(Ctx::Str("\n\\end{minipage}\n".to_owned()));
        } else if !in_table && !use_listings {
            self.push("\\begin{quote}\n");
            self.context.push(Ctx::Str("\n\\end{quote}\n".to_owned()));
        } else {
            self.context.push(Ctx::Str("\n".to_owned()));
        }
        // Verbatim environments end at their `\end{ENV}`, wherever it is,
        // and what follows it is LaTeX again, and in a command's argument
        // `^^5c` is a backslash: with `safe`, a block that contains either
        // is written escaped instead.
        let ends_env = !env.is_empty()
            && self.opts.safe
            && (ends_environment(&self.astext(id), &env) || self.astext(id).contains("^^"));
        if !env.is_empty() && use_env && !ends_env && (!autowidth_table || use_listings) {
            let package = match env.as_str() {
                "lstlisting" => Some("\\usepackage{listings}\n\\lstset{xleftmargin=\\leftmargin}"),
                "listing" | "verbatimtab" => Some("\\usepackage{moreverb}"),
                "Verbatim" => Some("\\usepackage{fancyvrb}"),
                _ => None,
            };
            if let Some(package) = package {
                self.require("literal_block", package);
            }
            self.verbatim = true;
            if in_table && use_listings {
                self.push("\\lstset{xleftmargin=0pt}\n");
            }
            self.push(format!("\\begin{{{env}}}{}\n", self.literal_block_options));
            self.context.push(Ctx::Str(format!("\n\\end{{{env}}}")));
        } else if use_env && !autowidth_table {
            self.alltt = true;
            self.require("alltt", "\\usepackage{alltt}");
            self.push("\\begin{alltt}\n");
            self.context.push(Ctx::Str("\n\\end{alltt}".to_owned()));
        } else {
            self.literal = true;
            self.insert_newline = true;
            self.insert_non_breaking_blanks = true;
            self.push("\\ttfamily\\raggedright\n");
            self.context.push(Ctx::Str(String::new()));
        }
    }

    fn depart_literal_block(&mut self, id: NodeId) {
        self.insert_non_breaking_blanks = false;
        self.insert_newline = false;
        self.literal = false;
        self.verbatim = false;
        self.alltt = false;
        for _ in 0..2 {
            if let Some(Ctx::Str(s)) = self.context.pop() {
                self.push(s);
            }
        }
        self.duclass_close(id);
    }

    /// Whether the math of `id` is left out, as it uses a command of TeX
    /// that reads or writes files or defines commands (with
    /// [`LatexOptions::safe`]); with a warning.
    fn refuse_math(&mut self, id: NodeId) -> bool {
        if !self.opts.safe {
            return false;
        }
        let tex = self.astext(id);
        let Some(command) = unsafe_tex(&tex) else {
            return false;
        };
        let message = format!(
            "Math with \"{command}\" is written as text, as LaTeX could read or write files with it."
        );
        self.warn(Some(id), Level::Warning, &message);
        true
    }

    fn visit_math_block(&mut self, id: NodeId) {
        if self.refuse_math(id) {
            let text = self.astext(id);
            let text = self.encode(&text);
            self.push(format!(
                "\n\\begin{{quote}}\\ttfamily\n{text}\n\\end{{quote}}\n"
            ));
            return;
        }
        self.require("amsmath", "\\usepackage{amsmath}");
        let text = self.astext(id);
        let env = pick_math_environment(&text);
        self.push("%\n");
        if !self.list(id, "ids").is_empty() && env.ends_with('*') {
            self.push("\\phantomsection\n");
        }
        let classes = self.node_classes(id);
        for class in &classes {
            self.provide_fallback("inline", None);
            self.push(format!("\\DUrole{{{class}}}{{%\n"));
        }
        let labels = self.ids_to_labels(id, false, false, true, false);
        self.push(format!("\\begin{{{env}}}\n"));
        self.push(translate_uni2tex(&text));
        self.push("\n");
        self.extend(labels);
        self.push(format!("\\end{{{env}}}"));
        if !classes.is_empty() {
            self.push(format!("\n{}", "}".repeat(classes.len())));
        }
    }

    fn visit_paragraph(&mut self, id: NodeId) {
        use NodeKind as K;
        // 0, 1, or 2 for any later one.
        let index = self.index_up_to(id, 2);
        let parent = self.parent_kind(id);
        let previous = self.node(id).and_then(rstx_core::Node::prev_sibling);
        // No blank line before the first paragraph of a list item,
        // description, compound or container, or after anything but a
        // paragraph in a compound.
        let first = index == 0
            && matches!(
                parent,
                Some(K::ListItem | K::Description | K::Compound | K::Container)
            );
        let after_other = index > 0
            && parent == Some(K::Compound)
            && !matches!(self.kind(previous), Some(K::Paragraph | K::Compound));
        if first || after_other {
        } else if self.active_table.colwidths_auto {
            if index == 1 {
                self.warn(
                    Some(id),
                    Level::Warning,
                    "LaTeX merges paragraphs in tables with auto-sized columns!",
                );
            }
            if index > 0 {
                self.push("\n");
            }
        } else {
            self.push("\n");
        }
        self.visit_inline(id);
    }

    fn visit_reference(&mut self, id: NodeId) -> Flow {
        if !self.is_inline(id) {
            self.push("\n");
        }
        if let Some(refuri) = self.attr(id, "refuri") {
            let mut href = String::with_capacity(refuri.len());
            for c in refuri.chars() {
                match c {
                    '#' => href.push_str("\\#"),
                    '%' => href.push_str("\\%"),
                    '\\' => href.push_str("\\\\"),
                    _ => href.push(c),
                }
            }
            let mut level = 0i64;
            let mut unbalanced = false;
            for c in href.chars() {
                match c {
                    '{' => level += 1,
                    '}' => level -= 1,
                    _ => {}
                }
                if level < 0 {
                    unbalanced = true;
                    break;
                }
            }
            if href.contains("^^") || unbalanced || level != 0 {
                if self.opts.safe {
                    // Outside the link's argument, or once TeX has read it
                    // (in a title or a footnote), `^^5c` is a backslash and
                    // a brace ends the argument, so that the rest of the
                    // URI becomes commands (`x}{a}^^5cinput{FILE}` reads a
                    // file). Encoded, as URIs may not hold `^`, `{` and `}`
                    // anyway, the link leads to the same place.
                    href = href
                        .replace('^', "\\%5E")
                        .replace('{', "\\%7B")
                        .replace('}', "\\%7D");
                } else {
                    let msg = format!(
                        "External link \"{href}\" not supported by LaTeX.\n (Must not contain \"^^\" or unbalanced braces.)"
                    );
                    self.warn(None, Level::Error, &msg);
                }
            }
            if refuri == self.astext(id) {
                self.push(format!("\\url{{{href}}}"));
                return Flow::SkipNode;
            }
            self.push(format!("\\href{{{href}}}{{"));
            return Flow::Continue;
        }
        let href = self.attr(id, "refid").unwrap_or_else(|| {
            self.attr(id, "refname")
                .and_then(|name| nameid(self.doc, &name))
                .unwrap_or_default()
        });
        if !self.opts.reference_label.is_empty() {
            self.push(format!(
                "\\{}{{{}}}",
                self.opts.reference_label,
                href.replace('#', "")
            ));
            return Flow::SkipNode;
        }
        self.push(format!("\\hyperref[{href}]{{"));
        Flow::Continue
    }

    fn visit_section(&mut self) {
        self.section_level += 1;
        self.section_number.push(0);
        if let Some(n) = self.section_number.get_mut(self.section_level - 1) {
            *n += 1;
        }
        if self.requirements.contains_key("sectnum") {
            return;
        }
        // Sections are numbered by docutils (`sectnum_xform`), so LaTeX
        // numbers none, unless the numbers are left to the writer.
        let mut depth = Some(0);
        if let Some((sectnum_depth, start)) = rstx_core::__private::sectnum_by_writer(self.doc) {
            depth = sectnum_depth;
            if start != 1 {
                let first = self.d_class.sections.first().copied().unwrap_or("section");
                self.require(
                    "sectnum_start",
                    format!("\\setcounter{{{first}}}{{{}}}", start - 1),
                );
            }
        }
        if let Some(depth) = depth {
            let depth = self.d_class.latex_section_depth(depth);
            self.require("sectnum", format!("\\setcounter{{secnumdepth}}{{{depth}}}"));
        }
    }

    fn visit_system_message(&mut self, id: NodeId) {
        self.require("color", preamble("color"));
        self.provide_fallback("title", None);
        if self.opts.legacy_class_functions {
            self.fallbacks
                .insert("title".to_owned(), preamble("title_legacy").to_owned());
        }
        self.classes.insert(id, vec!["system-message".to_owned()]);
        self.push("\n");
        self.append_hypertargets(id);
        self.visit_admonition(id);
        if self.opts.legacy_class_functions {
            self.push("\n\\DUtitle[system-message]{\\color{red}System Message}\n");
        } else {
            self.push("\n\\DUtitle{\\color{red}System Message}\n");
        }
        let line = self
            .attr(id, "line")
            .map_or(String::new(), |l| format!(", line~{l}"));
        let source = self.attr(id, "source").unwrap_or_default();
        let source = self.encode(&source);
        let (kind, level) = (
            self.attr(id, "type").unwrap_or_default(),
            self.attr(id, "level").unwrap_or_default(),
        );
        self.push(format!("\n{kind}/{level} in \\texttt{{{source}}}{line}\n"));
        let backrefs = self.list(id, "backrefs");
        if backrefs.len() == 1 {
            let backref = backrefs.first().cloned().unwrap_or_default();
            self.push(format!("\n\\hyperlink{{{backref}}}{{"));
            self.context.push(Ctx::Str("}\n".to_owned()));
        } else {
            let links: Vec<String> = backrefs
                .iter()
                .enumerate()
                .map(|(i, href)| format!("\\hyperlink{{{href}}}{{{}}}\n", i + 1))
                .collect();
            self.context
                .push(Ctx::Str(format!("backrefs: {}", links.join(" "))));
        }
    }

    fn visit_table(&mut self, id: NodeId) {
        self.require("table", preamble("table"));
        if !self.opts.legacy_column_widths {
            self.require("table1", preamble("table_columnwidth"));
        }
        if self.active_table.open {
            let outer = std::mem::replace(&mut self.active_table, Table::new("tabular"));
            self.table_stack.push(outer);
        }
        if self.active_table.latex_type == "longtable"
            && self.parent_kind(id) == Some(NodeKind::Section)
            && self.index_up_to(id, 2) == 1
            && self
                .d_class
                .section(self.section_level)
                .contains("paragraph")
        {
            self.push("\\leavevmode");
        }
        self.active_table.open();
        // `set_table_style`.
        self.active_table.legacy_column_widths = self.opts.legacy_column_widths;
        if let Some(align) = self.attr(id, "align") {
            self.active_table.align = Some(align);
        }
        let classes = self.node_classes(id);
        let borders = std::iter::once("standard".to_owned())
            .chain(self.opts.table_style.iter().cloned())
            .chain(classes.iter().cloned())
            .filter(|c| {
                matches!(
                    c.as_str(),
                    "standard" | "booktabs" | "borderless" | "nolines"
                )
            })
            .map(|c| c.replace("nolines", "borderless"))
            .next_back()
            .unwrap_or_else(|| "standard".to_owned());
        self.active_table.borders = borders;
        self.active_table.colwidths_auto = (classes.iter().any(|c| c == "colwidths-auto")
            || self.opts.table_style.iter().any(|c| c == "colwidths-auto"))
            && !classes.iter().any(|c| c == "colwidths-given")
            && !self.has_attr(id, "width");
        if self.active_table.borders == "booktabs" {
            self.require("booktabs", "\\usepackage{booktabs}");
        }
        self.push_output_collector(Part::Temp);
    }

    fn depart_table(&mut self, id: NodeId) {
        let content = self.pop_output_collector();
        let width = match self.attr(id, "width") {
            Some(width) => self.latex_length(&width, Some(id)),
            None => "\\linewidth".to_owned(),
        };
        if self.active_table.caption.is_empty() {
            let set_anchor = self.table_stack.len() != 1;
            let labels = self.ids_to_labels(id, set_anchor, false, false, true);
            self.extend(labels);
        }
        self.duclass_open(id);
        let opening = self.active_table.opening(&width);
        self.push(opening);
        self.extend(content);
        let closing = self.active_table.closing();
        self.push(format!("{closing}\n"));
        self.active_table.close();
        if let Some(outer) = self.table_stack.pop() {
            self.active_table = outer;
        }
        self.duclass_close(id);
    }

    /// `Table.get_colspecs`, with the table's node above `id`.
    fn colspecs(&mut self, id: NodeId) -> String {
        let table = self.parent(id).and_then(|g| self.parent(g));
        let table_classes = table.map(|t| self.node_classes(t)).unwrap_or_default();
        let table_width = table.is_some_and(|t| self.has_attr(t, "width"));
        let widths: Vec<f64> = self
            .active_table
            .col_specs
            .iter()
            .map(|&c| match self.node(c).and_then(|n| n.attr("colwidth")) {
                #[allow(clippy::cast_precision_loss)]
                Some(AttrValue::Int(n)) => *n as f64,
                Some(AttrValue::Str(s)) => s.trim_end_matches('*').parse().unwrap_or(1.0),
                _ => 1.0,
            })
            .collect();
        let t = &mut self.active_table;
        let bar = t.vertical_bar();
        t.rowspan = vec![0; t.col_specs.len()];
        let colspecs: Vec<String> = if t.colwidths_auto {
            t.colwidths.clear();
            vec!["l".to_owned(); t.col_specs.len()]
        } else if t.legacy_column_widths {
            let width = 80.0;
            let mut factor = 0.93;
            let total: f64 = widths.iter().map(|w| w + 1.0).sum();
            if total > width {
                factor *= width / total;
            }
            t.colwidths = widths
                .iter()
                .map(|w| factor * (w + 1.0) / width + 0.005)
                .collect();
            t.colwidths
                .iter()
                .map(|w| format!("p{{{w:.3}\\DUtablewidth}}"))
                .collect()
        } else {
            let allowance = if table_classes.iter().any(|c| c == "colwidths-given") {
                0.0
            } else {
                1.0
            };
            t.colwidths = widths.iter().map(|w| (w + allowance) / 40.0).collect();
            let total: f64 = t.colwidths.iter().sum();
            if total > 1.0 || table_width {
                for w in &mut t.colwidths {
                    *w /= total;
                }
            }
            t.colwidths
                .iter()
                .map(|w| format!("p{{\\DUcolumnwidth{{{w:.3}}}}}"))
                .collect()
        };
        format!("{bar}{}{bar}", colspecs.join(bar))
    }

    /// docutils' `visit_thead` (also for a `tbody` without a head).
    fn visit_thead(&mut self, id: NodeId) {
        self.thead_depth += 1;
        if self.thead_depth == 1 {
            let colspecs = self.colspecs(id);
            self.push(format!("{{{colspecs}}}\n"));
            self.active_table.preamble_written = true;
        }
        if !self.active_table.caption.is_empty() {
            let (pre, post) = if self.thead_depth == 1 {
                let table = self.parent(id).and_then(|g| self.parent(g));
                let mut post = table
                    .map(|t| self.ids_to_labels(t, false, false, false, false))
                    .unwrap_or_default();
                post.push("}\\\\".to_owned());
                (vec!["\\caption{".to_owned()], post)
            } else {
                (
                    vec!["\\caption[]{".to_owned()],
                    vec![" (... continued)}\\\\".to_owned()],
                )
            };
            let caption = self.active_table.caption.clone();
            self.extend(pre);
            self.extend(caption);
            self.extend(post);
            self.push("\n");
        }
        match self.active_table.borders.as_str() {
            "standard" => self.push("\\hline\n"),
            "booktabs" => self.push("\\toprule\n"),
            _ => {}
        }
    }

    fn depart_thead(&mut self, id: NodeId) {
        let mut a = Vec::new();
        if self.active_table.borders == "booktabs" {
            a.push("\\midrule\n".to_owned());
        }
        if self.active_table.latex_type == "longtable" {
            if self.thead_depth == 1 {
                a.push("\\endfirsthead\n".to_owned());
            } else {
                let n = self.active_table.col_specs.len();
                a.push("\\endhead\n".to_owned());
                let total: f64 = self
                    .active_table
                    .col_specs
                    .iter()
                    .map(|&c| match self.node(c).and_then(|n| n.attr("colwidth")) {
                        #[allow(clippy::cast_precision_loss)]
                        Some(AttrValue::Int(w)) => *w as f64 + 2.0,
                        _ => 3.0,
                    })
                    .sum();
                if total > 30.0 || (total > 12.0 && !self.active_table.colwidths_auto) {
                    let width = self.active_table.multicolumn_width(0, n);
                    a.push(format!(
                        "\\multicolumn{{{n}}}{{{width}}}{{\\raggedleft\\ldots continued on next page}}\\\\\n"
                    ));
                }
                a.push("\\endfoot\n\\endlastfoot\n".to_owned());
            }
        }
        self.extend(a);
        // A longtable repeats its head on each page.
        if self.active_table.latex_type == "longtable" && self.thead_depth == 1 {
            self.walkabout(id);
        }
        self.thead_depth = self.thead_depth.saturating_sub(1);
    }

    fn visit_title(&mut self, id: NodeId) {
        use NodeKind as K;
        let parent = self.parent(id);
        let parent_kind = self.kind(parent);
        match parent_kind {
            Some(K::Document) => {
                self.push_output_collector(Part::Title);
                self.context.push(Ctx::Str(String::new()));
            }
            Some(K::Topic | K::Admonition | K::Sidebar) => {
                if self.opts.legacy_class_functions {
                    self.fallbacks
                        .insert("title".to_owned(), preamble("title_legacy").to_owned());
                    let classes = parent.map(|p| self.node_classes(p)).unwrap_or_default();
                    let classes = if classes.is_empty() {
                        parent_kind.map_or("", NodeKind::name).to_owned()
                    } else {
                        classes.join(",")
                    };
                    self.push(format!("\n\\DUtitle[{classes}]{{"));
                } else {
                    self.provide_fallback("title", None);
                    self.push("\n\\DUtitle{");
                }
                self.context.push(Ctx::Str("}\n".to_owned()));
            }
            Some(K::Table) => {
                self.push_output_collector(Part::Caption);
                self.context.push(Ctx::Str(String::new()));
            }
            _ => {
                let level = self.section_level;
                let mut section_name = self.d_class.section(level).to_owned();
                self.push("\n\n");
                let unsupported = level > self.d_class.sections.len();
                if unsupported {
                    let roman = u32::try_from(level)
                        .ok()
                        .and_then(roman_numeral)
                        .unwrap_or_default();
                    if self.opts.legacy_class_functions {
                        self.fallbacks
                            .insert("title".to_owned(), preamble("title_legacy").to_owned());
                        let _ = write!(section_name, "[section{roman}]");
                    } else {
                        self.provide_fallback("title", None);
                        self.provide_fallback("duclass", Some("DUclass"));
                        self.push(format!("\\begin{{DUclass}}{{section{roman}}}\n"));
                    }
                }
                let system_messages = parent
                    .is_some_and(|p| self.node_classes(p).iter().any(|c| c == "system-messages"));
                if system_messages {
                    self.require("color", preamble("color"));
                    let text = self.astext(id);
                    let title = self.encode(&text);
                    self.push(format!("\\{section_name}[{title}]{{\\color{{red}}"));
                } else {
                    self.push(format!("\\{section_name}{{"));
                }
                let labels = parent
                    .map(|p| self.ids_to_labels(p, false, false, false, false))
                    .unwrap_or_default();
                let mut close = if labels.is_empty() {
                    "}\n".to_owned()
                } else {
                    let mut items = vec![String::new()];
                    items.extend(labels);
                    format!("{}%\n}}\n", items.join("%\n  "))
                };
                if unsupported && !self.opts.legacy_class_functions {
                    close.push_str("\\end{DUclass}\n");
                }
                self.context.push(Ctx::Str(close));
            }
        }
    }

    fn visit_contents(&mut self, id: NodeId) -> Flow {
        let classes = self.node_classes(id);
        let local = classes.iter().any(|c| c == "local");
        let mut mtc_name = "";
        if self.opts.use_latex_toc && local {
            let section_name = self.d_class.section(self.section_level);
            let chapter = self.d_class.sections.contains(&"chapter");
            mtc_name = match section_name {
                "part" => "part",
                "chapter" => "mini",
                "section" if !chapter => "sect",
                _ => {
                    let msg = format!(
                        "Skipping local ToC at \"{section_name}\" level.\n  Feature not supported with option \"use-latex-toc\""
                    );
                    self.warn(Some(id), Level::Warning, &msg);
                    return Flow::SkipNode;
                }
            };
        }
        self.push("\n");
        let labels = self.ids_to_labels(id, true, false, true, false);
        self.extend(labels);
        let first = self.first_child(id);
        let titled = self.kind(first) == Some(NodeKind::Title);
        if titled && !local && self.opts.documentclass != "memoir" {
            let title = first.map(|f| self.astext(f)).unwrap_or_default();
            let anchor = self
                .list(id, "ids")
                .first()
                .cloned()
                .unwrap_or_else(|| "contents".to_owned());
            self.push(format!(
                "\\pdfbookmark[{}]{{{title}}}{{{anchor}}}\n",
                self.section_level + 1
            ));
        }
        if !self.opts.use_latex_toc {
            self.fallbacks
                .insert("toc-list".to_owned(), preamble("toc_list").to_owned());
            self.duclass_open(id);
            return Flow::Continue;
        }
        // The options of the directive, on its pending node.
        let pending = self
            .doc
            .children(id)
            .find(|&c| self.kind(Some(c)) == Some(NodeKind::Pending));
        let details = pending.and_then(|p| self.doc.pending(p));
        if details.is_none() {
            self.warn(
                None,
                Level::Warning,
                "Setting \"use_latex_toc\" is True but \"contents\" details are missing. Directive option values may be lost.",
            );
        }
        let depth: i64 = details
            .and_then(|d| d.detail("depth"))
            .and_then(|d| d.to_string().parse().ok())
            .unwrap_or(0);
        let maxdepth = self.d_class.sections.len();
        let title = if titled {
            let text = first.map(|f| self.astext(f)).unwrap_or_default();
            self.encode(&text)
        } else {
            String::new()
        };
        if local {
            self.require("minitoc", preamble("minitoc"));
            self.require(&format!("minitoc-{mtc_name}"), format!("\\do{mtc_name}toc"));
            self.require(
                &format!("minitoc-{mtc_name}-depth"),
                format!("\\mtcsetdepth{{{mtc_name}toc}}{{{maxdepth}}}"),
            );
            let offset = match mtc_name {
                "sect" => 1,
                "part" if self.d_class.sections.contains(&"chapter") => -1,
                _ => 0,
            };
            if depth != 0 {
                self.push(format!(
                    "\\setcounter{{{mtc_name}tocdepth}}{{{}}}",
                    depth + offset
                ));
            }
            self.push(format!("\\mtcsettitle{{{mtc_name}toc}}{{{title}}}\n"));
            self.push(format!("\\{mtc_name}toc\n"));
        } else {
            if depth != 0 {
                let depth = self.d_class.latex_section_depth(depth);
                self.push(format!("\\setcounter{{tocdepth}}{{{depth}}}\n"));
            }
            if title != "Contents" {
                self.push(format!("\\renewcommand{{\\contentsname}}{{{title}}}\n"));
            }
            self.push("\\tableofcontents\n");
            self.has_latex_toc = true;
        }
        Flow::SkipNode
    }

    fn visit_topic(&mut self, id: NodeId) -> Flow {
        let classes = self.node_classes(id);
        let has = |c: &str| classes.iter().any(|x| x == c);
        if has("contents") {
            return self.visit_contents(id);
        }
        if has("abstract") && self.opts.use_latex_abstract {
            self.push_output_collector(Part::Abstract);
            self.push("\\begin{abstract}");
            if self.kind(self.first_child(id)) == Some(NodeKind::Title) {
                // LaTeX writes the title.
                self.skip_title.insert(id);
            }
            return Flow::Continue;
        }
        if has("abstract") {
            self.provide_fallback("abstract", None);
            if self.opts.legacy_class_functions {
                self.fallbacks.insert(
                    "abstract".to_owned(),
                    preamble("abstract_legacy").to_owned(),
                );
            }
            self.push_output_collector(Part::Abstract);
        } else if has("dedication") {
            self.provide_fallback("dedication", None);
            self.push_output_collector(Part::Dedication);
        } else {
            let mut classes = classes.clone();
            classes.insert(0, "topic".to_owned());
            self.classes.insert(id, classes);
        }
        self.labels_pre_nl(id);
        self.duclass_open(id);
        self.push("\\begin{quote}");
        Flow::Continue
    }

    fn depart_topic(&mut self, id: NodeId) {
        let classes = self.node_classes(id);
        let has = |c: &str| classes.iter().any(|x| x == c);
        if has("abstract") && self.opts.use_latex_abstract {
            self.push("\\end{abstract}\n");
        } else if has("contents") {
            self.duclass_close(id);
        } else {
            self.push("\\end{quote}\n");
            self.duclass_close(id);
        }
        if has("abstract") || has("dedication") {
            self.pop_output_collector();
        }
    }

    fn depart_document(&mut self) {
        if !self.babel.otherlanguages.is_empty()
            || !matches!(self.babel.language.as_str(), "" | "english")
        {
            let setup = self.babel.setup();
            self.require("babel", setup);
        }
        let linking =
            preamble("linking")
                .replace("%%", "%")
                .replacen("%s", &self.hyperref_options, 1);
        self.pdfsetup.push(linking);
        if let Some(title) = self
            .attr(self.doc.root(), "title")
            .filter(|t| !t.is_empty())
        {
            let title = self.encode(&title);
            self.pdfinfo.insert(0, format!("  pdftitle={{{title}}},"));
        }
        if !self.pdfauthor.is_empty() {
            let separator = author_separators(self.doc).first().copied().unwrap_or(";");
            let authors = self.pdfauthor.join(&format!("{separator} "));
            self.pdfinfo.push(format!("  pdfauthor={{{authors}}}"));
        }
        if !self.pdfinfo.is_empty() {
            self.pdfsetup.push("\\hypersetup{".to_owned());
            let info = std::mem::take(&mut self.pdfinfo);
            self.pdfsetup.extend(info);
            self.pdfsetup.push("}".to_owned());
        }
        if !self.title.is_empty()
            || !self.date.is_empty()
            || self.author_stack != [vec![String::new()]]
        {
            self.make_title();
        }
        if !self.bibitems.is_empty() {
            self.append_bibliography();
        }
        if self.requirements.contains_key("minitoc") && !self.has_latex_toc {
            self.push("\n\\faketableofcontents % for local ToCs\n");
        }
    }

    fn make_title(&mut self) {
        let mut title_arg = vec![self.title.concat()];
        if !self.title.is_empty() {
            title_arg.extend(self.title_labels.iter().cloned());
        }
        if !self.subtitle.is_empty() {
            title_arg.push("\\\\".to_owned());
            title_arg.push(format!(
                "\\DUdocumentsubtitle{{{}}}",
                self.subtitle.concat()
            ));
            title_arg.extend(self.subtitle_labels.iter().cloned());
        }
        self.titledata
            .push(format!("\\title{{{}}}", title_arg.join("%\n  ")));
        let authors: Vec<String> = self
            .author_stack
            .iter()
            .map(|entry| {
                entry
                    .iter()
                    .filter(|e| !e.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\\\\\n")
            })
            .collect();
        self.titledata
            .push(format!("\\author{{{}}}", authors.join(" \\and\n")));
        self.titledata
            .push(format!("\\date{{{}}}", self.date.join(", ")));
        self.body_pre_docinfo.push("\\maketitle\n".to_owned());
    }

    fn append_bibliography(&mut self) {
        if let Some((style, databases)) = self.opts.use_bibtex.split_first() {
            self.push(format!("\n\\bibliographystyle{{{style}}}\n"));
            self.push(format!("\\bibliography{{{}}}\n", databases.join(",")));
        } else if self.use_latex_citations {
            let mut widest = "";
            for item in &self.bibitems {
                let label = item.first().map_or("", String::as_str);
                if widest.chars().count() < label.chars().count() {
                    widest = label;
                }
            }
            let widest = widest.to_owned();
            self.push(format!("\n\\begin{{thebibliography}}{{{widest}}}\n"));
            for item in self.bibitems.clone() {
                let label = item.first().cloned().unwrap_or_default();
                let text = item.get(1).cloned().unwrap_or_default();
                let key = label.replace("\\_", "_");
                self.push(format!("\\bibitem[{label}]{{{key}}}{{{text}}}\n"));
            }
            self.push("\\end{thebibliography}\n");
        }
    }
}

/// `stylesheet_call` without embedding: a package (no or a `.sty`
/// extension) is used, other files are input.
fn stylesheet_call(path: &str) -> String {
    let suffix = path_suffix(path);
    if suffix.is_empty() || suffix == ".sty" {
        let stem = path.strip_suffix(".sty").unwrap_or(path);
        format!("\\usepackage{{{stem}}}")
    } else {
        format!("\\input{{{path}}}")
    }
}

/// Python's `str.splitlines()`.
fn py_splitlines(s: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let mut end = rest.len();
        let mut next = rest.len();
        for (i, c) in rest.char_indices() {
            let len = match c {
                '\r' if rest.get(i + 1..i + 2) == Some("\n") => 2,
                '\n'
                | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'..='\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}' => c.len_utf8(),
                _ => continue,
            };
            end = i;
            next = i + len;
            break;
        }
        lines.push(rest.get(..end).unwrap_or_default());
        rest = rest.get(next..).unwrap_or_default();
    }
    lines
}

/// Whether the ASCII byte `b` is replaced or needs a package in `encode`
/// by the character tables (computed once; see `Translator::special`).
fn ascii_special(b: u8) -> bool {
    static SPECIAL: std::sync::OnceLock<[bool; 128]> = std::sync::OnceLock::new();
    let table = SPECIAL.get_or_init(|| {
        let mut table = [false; 128];
        for (i, entry) in table.iter_mut().enumerate() {
            let c = char::from(u8::try_from(i).unwrap_or(0));
            *entry = [
                tables::TEXTCOMP,
                tables::PIFONT,
                tables::UNSUPPORTED_UNICODE,
                tables::SPECIAL,
                tables::ALLTT,
            ]
            .iter()
            .any(|t| char_map(t, c).is_some());
        }
        table
    });
    table.get(usize::from(b)).copied().unwrap_or(true)
}

/// TeX's commands that read or write files, run programs or define
/// commands, which math has no use for.
const UNSAFE_TEX: &[&str] = &[
    "input",
    "include",
    "InputIfFileExists",
    "IfFileExists",
    "openin",
    "openout",
    "read",
    "readline",
    "write",
    "immediate",
    "newread",
    "newwrite",
    "closein",
    "closeout",
    "catcode",
    "csname",
    "def",
    "edef",
    "gdef",
    "xdef",
    "let",
    "futurelet",
    "expandafter",
    "special",
    "directlua",
    "luaexec",
    "latelua",
    "ShellEscape",
    "usepackage",
    "RequirePackage",
    "documentclass",
    "lstinputlisting",
    "verbatiminput",
    "includegraphics",
    "includesvg",
    "newcommand",
    "renewcommand",
    "providecommand",
    "DeclareRobustCommand",
    "scantokens",
    "endinput",
    "pdffiledump",
    "pdfmdfivesum",
    "filesize",
    "pdffilesize",
    "message",
    "everyjob",
    "everypar",
    "everymath",
    "everydisplay",
    "afterassignment",
    "uppercase",
    "lowercase",
    "string",
    "detokenize",
    "unexpanded",
    "noexpand",
    "jobname",
    "url",
    "href",
    // Catcode changes, after which names the check does not see (such as
    // `\@@input` or `\file_input:n`) become commands.
    "makeatletter",
    "makeatother",
    "ExplSyntaxOn",
    "ExplSyntaxOff",
    "dospecials",
    // Commands that build other commands' names: `\ifcsname input\endcsname
    // \lastnamedcs` is `\input`.
    "ifcsname",
    "lastnamedcs",
    "begincsname",
    "scantextokens",
    // Definitions, as `\def` (recursion, or redefining what the document
    // uses later).
    "newenvironment",
    "renewenvironment",
    "NewDocumentCommand",
    "RenewDocumentCommand",
    "ProvideDocumentCommand",
    "DeclareDocumentCommand",
    "NewExpandableDocumentCommand",
    "RenewExpandableDocumentCommand",
    "ProvideExpandableDocumentCommand",
    "DeclareExpandableDocumentCommand",
    "NewDocumentEnvironment",
    "RenewDocumentEnvironment",
    "ProvideDocumentEnvironment",
    "DeclareDocumentEnvironment",
    "NewCommandCopy",
    "RenewCommandCopy",
    "DeclareCommandCopy",
    "NewEnvironmentCopy",
    "RenewEnvironmentCopy",
    "DeclareEnvironmentCopy",
    "chardef",
    "mathchardef",
    "countdef",
    "dimendef",
    "skipdef",
    "muskipdef",
    "toksdef",
    "Umathchardef",
    "Umathcharnumdef",
    "letcharcode",
    "font",
    "loop",
    // Writes to the auxiliary files, which LaTeX reads in the next run.
    "addtocontents",
    "addcontentsline",
    "bibliography",
    "bibliographystyle",
    // LuaTeX's file primitives without a prefix.
    "filemoddate",
    "filedump",
    "mdfivesum",
    // hyperref's forms and menu actions, which can carry JavaScript.
    "Acrobatmenu",
    "TextField",
    "CheckBox",
    "ChoiceMenu",
    "PushButton",
    "Submit",
    "Reset",
    "Form",
];

/// The prefixes of the primitives of pdfTeX (`\pdfobj file`, `\pdfximage`
/// embed any file in the PDF, `\pdfliteral` writes raw PDF), XeTeX
/// (`\XeTeXpicfile`) and LuaTeX, which math has no use for.
const UNSAFE_TEX_PREFIXES: &[&str] = &["pdf", "XeTeX", "lua", "Lua"];

/// Environments that write files.
const UNSAFE_ENVIRONMENTS: &[&str] = &["filecontents", "filecontents*"];

/// Whether `text` has `\end{env}` (with spaces too), which ends a verbatim
/// environment `env`.
fn ends_environment(text: &str, env: &str) -> bool {
    text.match_indices("\\end").any(|(i, end)| {
        let rest = text.get(i + end.len()..).unwrap_or_default().trim_start();
        rest.strip_prefix('{')
            .is_some_and(|rest| rest.trim_start().starts_with(env))
    })
}

/// The first command of [`UNSAFE_TEX`] in `tex`, or one with a prefix of
/// [`UNSAFE_TEX_PREFIXES`], or an environment of [`UNSAFE_ENVIRONMENTS`],
/// or `^^` (with which TeX writes any character, a backslash too).
fn unsafe_tex(tex: &str) -> Option<String> {
    if tex.contains("^^") {
        return Some("^^".to_owned());
    }
    let mut rest = tex;
    while let Some(i) = rest.find('\\') {
        let after = rest.get(i + 1..).unwrap_or_default();
        let name_len = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        let name = after.get(..name_len).unwrap_or_default();
        if UNSAFE_TEX.contains(&name) || UNSAFE_TEX_PREFIXES.iter().any(|p| name.starts_with(p)) {
            return Some(name.to_owned());
        }
        rest = after.get(name_len.max(1)..).unwrap_or_default();
        if name == "begin" || name == "end" {
            let argument = rest.trim_start();
            if let Some(braced) = argument.strip_prefix('{') {
                let environment = braced.split('}').next().unwrap_or_default().trim();
                if UNSAFE_ENVIRONMENTS.contains(&environment) {
                    return Some(format!("{name}{{{environment}}}"));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags_are_normalised_as_docutils_does() {
        assert_eq!(
            normalize_language_tag("de_AT-1901"),
            ["de-at-1901", "de-at", "de-1901", "de"]
        );
        assert_eq!(
            normalize_language_tag("de-CH-x_altquot"),
            ["de-ch-x-altquot", "de-ch", "de-x-altquot", "de"]
        );
    }

    #[test]
    fn uris_become_paths() {
        assert_eq!(uri_to_path("./images/a%20b.png?x#y"), "images/a b.png");
        assert_eq!(uri_to_path("/abs//x.svg"), "/abs/x.svg");
        assert_eq!(path_suffix("a/b.svg"), ".svg");
        assert_eq!(path_suffix("a/.svg"), "");
    }

    #[test]
    fn measures_keep_their_number() {
        let (value, unit) = parse_measure("3.").unwrap();
        assert_eq!((value.to_py(), unit), ("3.0".to_owned(), ""));
        let (value, unit) = parse_measure("12 pt").unwrap();
        assert_eq!((value.to_py(), unit), ("12".to_owned(), "pt"));
    }
}
