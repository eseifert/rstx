// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Renders arbitrary documents with the XML, man page, LaTeX, ODT, Typst and
//! DocBook writers, with their settings and the parse options they rely on
//! taken from the first bytes of the input, and checks what no document may
//! make them write: XML that is not well-formed (docutils' XML, DocBook, the
//! ODT `content.xml`), roff requests other than the man page writer's own,
//! and, with `safe`, LaTeX's commands that read or write files or define
//! commands outside the writer's own markup. Any panic, hang, excessive
//! allocation or failed check is a bug.

#![no_main]

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use rstx::Document;
use rstx::hash::HashSet;

/// The bytes at the start of the input that hold the settings.
const SETTINGS: usize = 4;

fuzz_target!(|data: &[u8]| {
    let settings = data.get(..SETTINGS).unwrap_or_default();
    let byte = |i: usize| settings.get(i).copied().unwrap_or(0);
    let text = data.get(SETTINGS..).unwrap_or_default();

    let mut opts = rstx::ParseOptions::default();
    opts.lossy_utf8 = true;
    opts.toc_by_writer = byte(0) & 1 != 0;
    opts.sectnum_by_writer = byte(0) & 2 != 0;
    opts.citations_by_writer = byte(0) & 4 != 0;
    opts.trim_footnote_reference_space = byte(0) & 8 != 0;
    if byte(0) & 16 != 0 {
        opts.dialect = rstx::Dialect::SphinxSubset;
    }
    let Ok(doc) = rstx::parse_bytes(text, &opts) else {
        return;
    };

    let mut xml = rstx::xml::XmlOptions::default();
    xml.indents = byte(1) & 1 != 0;
    xml.newlines = byte(1) & 2 != 0;
    well_formed("XML", &rstx::xml::to_string(&doc, &xml), true);
    well_formed(
        "DocBook",
        &rstx::docbook::convert(&doc, &rstx::docbook::DocBookOptions::default()).text,
        false,
    );

    let mut man = rstx::man::ManOptions::default();
    man.macro_references = byte(1) & 4 != 0;
    check_man(&rstx::man::convert(&doc, &man).text);

    let mut odt = rstx::odt::OdtOptions::default();
    odt.create_links = byte(1) & 8 != 0;
    odt.create_sections = byte(1) & 16 != 0;
    odt.endnotes_end_doc = byte(1) & 32 != 0;
    odt.generate_oowriter_toc = byte(1) & 64 != 0;
    well_formed("ODT", &rstx::odt::parts(&doc, &odt, None).content, true);

    let mut typst = rstx::typst::TypstOptions::default();
    typst.preamble = byte(1) & 128 != 0;
    let _ = rstx::typst::convert(&doc, &typst);

    let mut latex = rstx::latex::LatexOptions::default();
    if byte(2) & 1 != 0 {
        latex.engine = rstx::latex::Engine::XeTex;
    }
    latex.use_latex_toc = opts.toc_by_writer;
    latex.use_latex_docinfo = byte(2) & 2 != 0;
    latex.use_latex_abstract = byte(2) & 4 != 0;
    latex.use_latex_citations = byte(2) & 8 != 0;
    latex.latex_footnotes = byte(2) & 16 != 0;
    latex.compound_enumerators = byte(2) & 32 != 0;
    latex.use_part_section = byte(2) & 64 != 0;
    latex.legacy_column_widths = byte(2) & 128 != 0;
    latex.table_style = match byte(3) % 4 {
        0 => vec!["standard".to_owned()],
        1 => vec!["booktabs".to_owned()],
        2 => vec!["borderless".to_owned(), "colwidths-auto".to_owned()],
        _ => vec!["nolines".to_owned(), "align-center".to_owned()],
    };
    if opts.citations_by_writer {
        latex.use_bibtex = vec!["alpha".to_owned(), "refs".to_owned()];
    }
    let parts = rstx::latex::parts(&doc, &latex);
    for (name, part, own) in [
        ("body", &parts.body, &[][..]),
        ("title", &parts.title, &[]),
        ("subtitle", &parts.subtitle, &[]),
        ("titledata", &parts.titledata, &[]),
        ("docinfo", &parts.docinfo, &[]),
        ("dedication", &parts.dedication, &[]),
        ("abstract", &parts.abstract_, &[]),
        ("body_pre_docinfo", &parts.body_pre_docinfo, &[]),
        // The setup of hyperref, which it loads unless the preamble did.
        ("pdfsetup", &parts.pdfsetup, &["usepackage"]),
    ] {
        check_latex(name, part, own, &doc);
    }
});

/// Fails unless `text` is a well-formed XML document. The writers of
/// docutils (`docutils`) write the document's control characters as they
/// are, as docutils does, though XML does not allow them; they are left out
/// of the check.
fn well_formed(writer: &str, text: &str, docutils: bool) {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::MAX,
        ..Default::default()
    };
    let allowed;
    let text = if docutils {
        let not_xml = |c: char| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
        // The Sphinx subset's unknown directives keep their options as
        // attributes `option:NAME`, whose prefix no namespace declares (and
        // NAME may hold colons too).
        allowed = without_namespaces(&text.replace(not_xml, ""));
        &allowed
    } else {
        text
    };
    if let Err(error) = roxmltree::Document::parse_with_options(text, options) {
        panic!("{writer} is not well-formed XML ({error}):\n{text}");
    }
}

/// The requests the man page writer writes (`.TH`, `.SH`, ...), besides the
/// lines of the definitions it starts every page with.
const MAN_REQUESTS: &[&str] = &[
    "B", "BI", "ce", "EE", "EX", "fi", "in", "INDENT", "IP", "ME", "MT", "nf", "PP", "RE", "RS",
    "SH", "sp", "SS", "TE", "TH", "TP", "TQ", "TS", "UE", "UNINDENT", "UR",
];

/// The lines of the page of an empty document: the writer's definitions.
static MAN_PREAMBLE: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let doc = rstx::parse("", &rstx::ParseOptions::default()).unwrap_or_else(|_| unreachable!());
    rstx::man::to_string(&doc, &rstx::man::ManOptions::default())
        .lines()
        .map(str::to_owned)
        .collect()
});

/// Fails if the page has a control line (a request, or a macro call) that
/// is neither the writer's own request nor a line of its definitions: one
/// that the document's text made, such as `.so FILE`, which roff runs.
fn check_man(page: &str) {
    for line in page.lines() {
        let Some(rest) = line.strip_prefix(['.', '\'']) else {
            continue;
        };
        let name = rest
            .trim_start_matches([' ', '\t'])
            .split([' ', '\t'])
            .next()
            .unwrap_or_default();
        // Comments (`.\\"`), which the document's comments become, end
        // at the end of the line.
        let comment = name.starts_with("\\\"");
        if name.is_empty() || comment || MAN_REQUESTS.contains(&name) || MAN_PREAMBLE.contains(line)
        {
            continue;
        }
        panic!("the man page has the control line {line:?}:\n{page}");
    }
}

/// The commands of the LaTeX writer's `safe` list and prefixes that the
/// writer writes itself in the parts checked (links, images, its own
/// definitions); the others may only come from the document's math, which
/// `safe` refuses.
const LATEX_OWN: &[&str] = &[
    "href",
    "url",
    "includegraphics",
    "includesvg",
    "newcommand",
    "renewcommand",
    "newenvironment",
    "renewenvironment",
    "makeatletter",
    "makeatother",
    "bibliography",
    "bibliographystyle",
    "pdfbookmark",
    "pdfpxdimen",
];

/// Commands that read or write files, run programs or define commands, as
/// the LaTeX writer's `safe` refuses them, by name and by prefix.
const LATEX_UNSAFE: &[&str] = &[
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
    "ShellEscape",
    "usepackage",
    "RequirePackage",
    "documentclass",
    "lstinputlisting",
    "verbatiminput",
    "providecommand",
    "DeclareRobustCommand",
    "scantokens",
    "endinput",
    "ExplSyntaxOn",
    "ifcsname",
    "lastnamedcs",
    "NewDocumentCommand",
    "chardef",
    "font",
    "addtocontents",
    "filedump",
    "TextField",
    "PushButton",
];
const LATEX_UNSAFE_PREFIXES: &[&str] = &["pdf", "XeTeX", "lua", "Lua"];

/// Fails if a part has a command of [`LATEX_UNSAFE`] that the writer does not
/// write itself (in any part, [`LATEX_OWN`], or in this one, `own`), or
/// `^^`.
fn check_latex(name: &str, part: &str, own: &[&str], doc: &Document) {
    // TeX skips the rest of a line after `%` (unless escaped as `\\%`)
    // before it would read `^^` or commands there.
    let uncommented: String = part
        .lines()
        .map(|line| {
            let mut escaped = false;
            let end = line
                .char_indices()
                .find(|&(_, c)| {
                    let comment = c == '%' && !escaped;
                    escaped = c == '\\' && !escaped;
                    comment
                })
                .map_or(line.len(), |(i, _)| i);
            line.get(..end).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let part = uncommented.as_str();
    if part.contains("^^") {
        panic!(
            "LaTeX's {name} has \"^^\":\n{part}\n{}",
            rstx::pseudoxml::to_string(doc)
        );
    }
    let mut rest = part;
    while let Some(i) = rest.find('\\') {
        let after = rest.get(i + 1..).unwrap_or_default();
        let len = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        let command = after.get(..len).unwrap_or_default();
        let unsafe_command = LATEX_UNSAFE.contains(&command)
            || LATEX_UNSAFE_PREFIXES.iter().any(|p| command.starts_with(p));
        if unsafe_command && !LATEX_OWN.contains(&command) && !own.contains(&command) {
            panic!(
                "LaTeX's {name} has \\{command}:\n{part}\n{}",
                rstx::pseudoxml::to_string(doc)
            );
        }
        // An escaped backslash (`\\`) is no command.
        rest = after.get(len.max(1)..).unwrap_or_default();
    }
}

/// `xml` with the colons of attribute names other than `xml:` and `xmlns:`
/// ones as `_`, for a namespace-aware parser.
fn without_namespaces(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let (mut in_tag, mut quote, mut name_start) = (false, None, None::<usize>);
    for c in xml.chars() {
        match (in_tag, quote, c) {
            (false, _, '<') => {
                in_tag = true;
                name_start = None;
            }
            (true, None, '>') => in_tag = false,
            (true, None, '"' | '\'') => quote = Some(c),
            (true, Some(q), _) if c == q => quote = None,
            (true, None, ' ' | '\t' | '\n') => name_start = Some(out.len() + 1),
            (true, None, ':') => {
                let name = name_start
                    .and_then(|start| out.get(start..))
                    .unwrap_or_default();
                if !name.is_empty() && name != "xml" && name != "xmlns" {
                    out.push('_');
                    continue;
                }
            }
            _ => {}
        }
        out.push(c);
    }
    out
}
