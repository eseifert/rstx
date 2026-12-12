// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils conformance: every `NAME.rst` in a corpus below `tests/corpus` is
//! parsed and rendered as pseudo-XML, and compared byte for byte with
//! `NAME.pxml`, which docutils itself produced (`scripts/gen_expected.py`).
//!
//! * `docutils`: the full pipeline, including the standard transforms;
//! * `docutils-parser`: the parser alone (docutils' own parser test cases),
//!   with docutils' default settings, which enable `raw` and file
//!   insertion (no file exists);
//! * `docutils-directives`: the parser alone (docutils' directive test cases);
//! * `docutils-transforms`: the parser, then the transforms and with the
//!   settings that the fixture's `GROUP.meta` lists (docutils' transform
//!   test cases);
//! * `sphinx`: the Sphinx subset, compared with the document Sphinx makes
//!   of the fixture as the only document of a project, after all its
//!   transforms, and its HTML with the body of Sphinx's HTML page
//!   (`scripts/gen_sphinx_expected.py`): with `syntax_highlight` `short`,
//!   which highlights code as Sphinx does (expected failures in
//!   `EXPECTED_FAILURES.html-highlighted`), and with rstx's default
//!   `none`, which leaves it plain.
//!
//! * `docutils-functional`: docutils' functional tests with a writer rstx
//!   has, whole documents converted with the settings that `NAME.meta`
//!   lists, compared with docutils' expected output.
//!
//! The parser and directive corpora also have `NAME.publish.pxml`, the
//! output of docutils' full publisher, which the default pipeline (with the
//! standard transforms) must match, and `NAME.html`, the body of docutils'
//! HTML5 output (`publish_parts()['html_body']`), which rstx's HTML writer
//! must match.
//!
//! Fixtures listed in a corpus' `EXPECTED_FAILURES` must fail; one that starts
//! passing fails the test too, so the list has to be trimmed as the parser
//! improves.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn corpus_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(name)
}

fn fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            fixtures(&path, out);
        } else if path.extension().is_some_and(|e| e == "rst")
            && path.with_extension("pxml").exists()
        {
            out.push(path);
        }
    }
}

/// The corpora's files: none (the fixtures that read files expect errors).
struct NoFiles;

impl rstx::FileResolver for NoFiles {
    fn read(&self, _: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        Err(rstx::FileError::NotFound)
    }
}

const XFAIL_FILE: &str = "EXPECTED_FAILURES";
const XFAIL_HEADER: &str = "\
# Fixtures rstx does not pass yet, one name per line (without .rst).
# The harness fails if a listed fixture starts passing, so keep this list honest.
# `RSTX_BLESS=1 cargo test -p rstx --test conformance` rewrites it.
";

/// What a fixture's output is compared with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    /// `NAME.pxml`.
    Pxml,
    /// `NAME.publish.pxml`, the full publisher's pseudo-XML.
    Published,
    /// `NAME.html`, the full publisher's HTML body.
    Html,
    /// `NAME.html`, compared with rstx's HTML of highlighted code.
    HighlightedHtml,
    /// `NAME.xml`, the XML writer's output with indentation.
    Xml,
    /// `NAME.man`, the manpage writer's output (missing where docutils'
    /// writer fails).
    Man,
    /// `NAME.tex`, the LaTeX writer's output (missing where docutils'
    /// writer fails).
    Tex,
    /// `NAME.odt.xml`, the `content.xml` of the ODT writer's output
    /// (missing where docutils' writer fails).
    Odt,
}

impl Expect {
    /// The extension of the expected output and the expected failures.
    fn files(self) -> (&'static str, &'static str) {
        match self {
            Expect::Pxml => ("pxml", XFAIL_FILE),
            Expect::Published => ("publish.pxml", "EXPECTED_FAILURES.publish"),
            Expect::Html => ("html", "EXPECTED_FAILURES.html"),
            Expect::HighlightedHtml => ("html", "EXPECTED_FAILURES.html-highlighted"),
            Expect::Xml => ("xml", "EXPECTED_FAILURES.xml"),
            Expect::Man => ("man", "EXPECTED_FAILURES.man"),
            Expect::Tex => ("tex", "EXPECTED_FAILURES.tex"),
            Expect::Odt => ("odt.xml", "EXPECTED_FAILURES.odt"),
        }
    }
}

fn expected_failures(dir: &Path, file: &str) -> BTreeSet<String> {
    fs::read_to_string(dir.join(file))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

#[test]
fn docutils_pseudoxml() {
    check_corpus("docutils", &docutils_options());
}

/// Whole HTML pages with links to docutils' stylesheets.
#[test]
fn docutils_html() {
    let mut html_opts = rstx::html::HtmlOptions::default();
    html_opts.safe = false;
    html_opts.stylesheets = ["minimal.css", "plain.css"]
        .map(|s| rstx::html::Stylesheet::Link(s.to_owned()))
        .to_vec();
    check_corpus_with("docutils", Expect::Html, |_, input| {
        rstx::parse_bytes(input, &docutils_options()).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::html::to_string(&doc, &html_opts),
        )
    });
}

/// docutils' default settings, which generated the corpora: unlike
/// rstx, docutils (without Pygments) warns about code in a language.
fn docutils_options() -> rstx::ParseOptions {
    let mut opts = rstx::ParseOptions::default();
    opts.syntax_highlight = rstx::SyntaxHighlight::Long;
    opts
}

#[test]
fn docutils_parser_pseudoxml() {
    let mut opts = docutils_options();
    opts.apply_transforms = false;
    // docutils' default settings, which generated this corpus.
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_corpus("docutils-parser", &opts);
}

#[test]
fn docutils_directives_pseudoxml() {
    let mut opts = docutils_options();
    opts.apply_transforms = false;
    check_corpus("docutils-directives", &opts);
}

#[test]
fn docutils_transforms_pseudoxml() {
    // docutils' default settings, which generated this corpus. The tests
    // have only the parser's settings, so `SectionSubTitle` defaults to on.
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    opts.sectsubtitle_xform = true;
    check_corpus_with("docutils-transforms", Expect::Pxml, |path, input| {
        let group = path.file_stem().unwrap().to_str().unwrap();
        let group = group.rsplit_once('-').map_or(group, |(g, _)| g);
        let meta = fs::read_to_string(path.with_file_name(format!("{group}.meta"))).unwrap();
        let (mut names, mut settings) = (Vec::new(), Vec::new());
        for line in meta.lines() {
            let mut parts = line.splitn(3, ' ');
            let (kind, name, rest) = (parts.next(), parts.next().unwrap(), parts.next());
            if kind == Some("setting") {
                settings.push((name, rest.unwrap_or_default()));
            } else {
                names.push((name, rest.map(|p| p.parse().unwrap())));
            }
        }
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::__testing::parse_with_transforms(input, &opts, &host, &names, &settings).map_or_else(
            |e| format!("<not supported: {e}>\n"),
            |doc| rstx::pseudoxml::to_string(&doc),
        )
    });
}

/// The Sphinx subset with Sphinx's settings that differ from rstx's.
fn sphinx_options() -> rstx::ParseOptions {
    let mut opts = rstx::ParseOptions::default();
    // Sphinx's default.
    opts.file_insertion_enabled = true;
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts.doctitle_xform = false;
    "id".clone_into(&mut opts.auto_id_prefix);
    // The tag the fixtures' `conf.py` sets.
    opts.tags = Some(vec!["mytag".to_owned()]);
    opts
}

/// The files of the Sphinx corpus, below `tests/corpus/sphinx`, which the
/// generator copies into its project.
struct SphinxFiles;

impl rstx::FileResolver for SphinxFiles {
    fn read(&self, request: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        if request.path.starts_with('/') || request.path.split('/').any(|p| p == "..") {
            return Err(rstx::FileError::NotAllowed);
        }
        let path = corpus_dir("sphinx").join(request.path);
        fs::read(path).map_err(|_| rstx::FileError::NotFound)
    }
}

/// The document Sphinx makes of `input`, with the corpus' files.
fn sphinx_parse(input: &[u8]) -> Result<rstx::Document, rstx::InputError> {
    sphinx_parse_with(input, &sphinx_options())
}

/// The document Sphinx makes of `input` with `opts`, with the corpus'
/// files.
fn sphinx_parse_with(
    input: &[u8],
    opts: &rstx::ParseOptions,
) -> Result<rstx::Document, rstx::InputError> {
    let mut host = rstx::Host::default();
    host.files = Some(&SphinxFiles);
    rstx::parse_bytes_with(input, opts, &host)
}

#[test]
fn sphinx_pseudoxml() {
    check_corpus_with("sphinx", Expect::Pxml, |_, input| {
        sphinx_parse(input).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::pseudoxml::to_string(&doc),
        )
    });
}

/// The body of the HTML page (docutils' `body` part, which Sphinx's
/// templates place in the page), without highlighting: Sphinx's code
/// blocks are written plain, as before rstx highlighted them.
#[test]
fn sphinx_html() {
    check_sphinx_html(Expect::Html, &sphinx_options());
}

/// The body of the HTML page with code highlighted, as Sphinx always
/// highlights it.
#[test]
fn sphinx_html_highlighted() {
    let mut opts = sphinx_options();
    opts.syntax_highlight = rstx::SyntaxHighlight::Short;
    check_sphinx_html(Expect::HighlightedHtml, &opts);
}

/// Compares the body of the HTML page of the Sphinx corpus with Sphinx's.
fn check_sphinx_html(expect: Expect, opts: &rstx::ParseOptions) {
    let mut html_opts = rstx::html::HtmlOptions::default();
    html_opts.safe = false;
    html_opts.flavor = rstx::html::HtmlFlavor::Sphinx;
    html_opts.initial_header_level = 1;
    check_corpus_with("sphinx", expect, |_, input| {
        sphinx_parse_with(input, opts).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::html::parts(&doc, &html_opts).body,
        )
    });
}

#[test]
fn docutils_parser_published_pseudoxml() {
    // docutils' default settings, with the full pipeline.
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_published("docutils-parser", &opts);
}

#[test]
fn docutils_directives_published_pseudoxml() {
    check_published("docutils-directives", &docutils_options());
}

#[test]
fn docutils_parser_html() {
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_html("docutils-parser", &opts);
}

#[test]
fn docutils_directives_html() {
    check_html("docutils-directives", &docutils_options());
}

#[test]
fn docutils_xml() {
    check_xml("docutils", &docutils_options());
}

#[test]
fn docutils_parser_xml() {
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_xml("docutils-parser", &opts);
}

#[test]
fn docutils_directives_xml() {
    check_xml("docutils-directives", &docutils_options());
}

#[test]
fn docutils_man() {
    check_man("docutils", &docutils_options());
}

#[test]
fn docutils_parser_man() {
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_man("docutils-parser", &opts);
}

#[test]
fn docutils_directives_man() {
    check_man("docutils-directives", &docutils_options());
}

/// docutils' writer tests (`test/test_writers`): each group's
/// `GROUP.meta` names the writer and the settings that differ from
/// docutils' defaults.
#[test]
fn docutils_writers() {
    let dir = corpus_dir("docutils-writers");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .flat_map(|d| fs::read_dir(d).unwrap().map(|e| e.unwrap().path()))
        .filter(|p| p.extension().is_some_and(|e| e == "rst"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no tests found in {}", dir.display());
    let mut outcomes = Vec::new();
    for path in paths {
        let name = path.strip_prefix(&dir).unwrap().with_extension("");
        let name = name.to_string_lossy().replace('\\', "/");
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let group = stem.rsplit_once('-').map_or(stem, |(g, _)| g);
        let meta = fs::read_to_string(path.with_file_name(format!("{group}.meta"))).unwrap();
        let (mut writer, mut settings) = ("", Vec::new());
        for line in meta.lines() {
            let mut parts = line.splitn(3, ' ');
            match (parts.next(), parts.next(), parts.next()) {
                (Some("writer"), Some(w), _) => writer = w,
                (Some("setting"), Some(n), Some(v)) => settings.push((n, v)),
                _ => panic!("bad line in {group}.meta: {line}"),
            }
        }
        // docutils' defaults.
        let mut opts = rstx::ParseOptions::default();
        opts.raw_enabled = true;
        opts.file_insertion_enabled = true;
        let input = fs::read(&path).unwrap();
        let (extension, actual) = match writer {
            "latex" => {
                let mut latex = rstx::latex::LatexOptions::default();
                // docutils writes what `safe` refuses or encodes.
                latex.safe = false;
                opts.syntax_highlight = rstx::SyntaxHighlight::Long;
                opts.toc_by_writer = true;
                opts.trim_footnote_reference_space = true;
                for &(name, value) in &settings {
                    assert!(
                        latex_setting(&mut opts, &mut latex, name, value),
                        "unknown setting {name} in {group}.meta"
                    );
                }
                let doc = rstx::parse_bytes(&input, &opts).unwrap();
                ("tex", rstx::latex::to_string(&doc, &latex))
            }
            "manpage" => {
                let doc = rstx::parse_bytes(&input, &opts).unwrap();
                let mut man = rstx::man::ManOptions::default();
                for &(name, value) in &settings {
                    match (name, value) {
                        ("text_references", "False") => man.macro_references = true,
                        _ => panic!("unknown setting {name} in {group}.meta"),
                    }
                }
                ("man", rstx::man::to_string(&doc, &man))
            }
            _ => panic!("unknown writer {writer} in {group}.meta"),
        };
        let expected =
            String::from_utf8(fs::read(path.with_extension(extension)).unwrap()).unwrap();
        outcomes.push((
            name,
            without_generator(&expected),
            without_generator(&actual),
        ));
    }
    check_outcomes("docutils-writers", "", XFAIL_FILE, outcomes);
}

#[test]
fn docutils_latex() {
    check_latex("docutils", &docutils_options());
}

#[test]
fn docutils_parser_latex() {
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_latex("docutils-parser", &opts);
}

#[test]
fn docutils_directives_latex() {
    check_latex("docutils-directives", &docutils_options());
}

#[test]
fn docutils_odt() {
    check_odt("docutils", &docutils_options());
}

#[test]
fn docutils_parser_odt() {
    let mut opts = docutils_options();
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    check_odt("docutils-parser", &opts);
}

#[test]
fn docutils_directives_odt() {
    check_odt("docutils-directives", &docutils_options());
}

/// The `content.xml` of docutils' ODT writer, with its default settings.
fn check_odt(corpus: &str, opts: &rstx::ParseOptions) {
    let odt_opts = rstx::odt::OdtOptions::default();
    check_corpus_with(corpus, Expect::Odt, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::odt::parts(&doc, &odt_opts, None).content,
        )
    });
}

/// docutils' LaTeX, with its writer's default settings, which change
/// the parser's: tables of contents are left to the writer, and the space
/// before footnote references (superscripts) is trimmed.
fn check_latex(corpus: &str, opts: &rstx::ParseOptions) {
    let mut opts = opts.clone();
    opts.toc_by_writer = true;
    opts.trim_footnote_reference_space = true;
    let mut latex_opts = rstx::latex::LatexOptions::default();
    // docutils writes what `safe` refuses or encodes.
    latex_opts.safe = false;
    check_corpus_with(corpus, Expect::Tex, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, &opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::latex::to_string(&doc, &latex_opts),
        )
    });
}

/// docutils' man pages.
fn check_man(corpus: &str, opts: &rstx::ParseOptions) {
    let man_opts = rstx::man::ManOptions::default();
    check_corpus_with(corpus, Expect::Man, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::man::to_string(&doc, &man_opts),
        )
    });
}

/// docutils' XML, indented.
fn check_xml(corpus: &str, opts: &rstx::ParseOptions) {
    let mut xml_opts = rstx::xml::XmlOptions::default();
    xml_opts.indents = true;
    check_corpus_with(corpus, Expect::Xml, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::xml::to_string(&doc, &xml_opts),
        )
    });
}

fn check_published(corpus: &str, opts: &rstx::ParseOptions) {
    check_corpus_with(corpus, Expect::Published, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::pseudoxml::to_string(&doc),
        )
    });
}

/// The HTML body with docutils' default settings, except that math is
/// written as LaTeX (`math_output: latex`). Unlike docutils, rstx checks
/// URLs by default. Images to embed are not found.
fn check_html(corpus: &str, opts: &rstx::ParseOptions) {
    let mut html_opts = rstx::html::HtmlOptions::default();
    html_opts.safe = false;
    check_corpus_with(corpus, Expect::Html, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::html::parts_with(&doc, &html_opts, Some(&NoFiles)).html_body,
        )
    });
}

fn check_corpus(corpus: &str, opts: &rstx::ParseOptions) {
    check_corpus_with(corpus, Expect::Pxml, |_, input| {
        let mut host = rstx::Host::default();
        host.files = Some(&NoFiles);
        rstx::parse_bytes_with(input, opts, &host).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::pseudoxml::to_string(&doc),
        )
    });
}

/// Compares the output of `run` for each fixture of `corpus` with the
/// expected output that `expect` names.
fn check_corpus_with(corpus: &str, expect: Expect, run: impl Fn(&Path, &[u8]) -> String) {
    let (extension, xfail_file) = expect.files();
    let dir = corpus_dir(corpus);
    let mut paths = Vec::new();
    fixtures(&dir, &mut paths);
    assert!(!paths.is_empty(), "no fixtures found in {}", dir.display());
    let mut outcomes = Vec::new();
    for path in &paths {
        let name = path.strip_prefix(&dir).unwrap().with_extension("");
        let name = name.to_string_lossy().replace('\\', "/");
        let input = fs::read(path).unwrap();
        let Ok(expected) = fs::read(path.with_extension(extension)) else {
            assert!(
                matches!(expect, Expect::Man | Expect::Tex | Expect::Odt),
                "{} has no .{extension}",
                path.display()
            );
            continue;
        };
        let expected = String::from_utf8(expected).unwrap();
        let mut actual = run(path, &input);
        let mut expected = expected;
        if matches!(
            expect,
            Expect::Html | Expect::HighlightedHtml | Expect::Xml | Expect::Man | Expect::Tex
        ) {
            // The generator differs, of course.
            expected = without_generator(&expected);
            actual = without_generator(&actual);
        }
        outcomes.push((name, expected, actual));
    }
    let label = match expect {
        Expect::Pxml => "",
        Expect::Published => " published",
        Expect::Html => " HTML",
        Expect::HighlightedHtml => " highlighted HTML",
        Expect::Xml => " XML",
        Expect::Man => " man page",
        Expect::Tex => " LaTeX",
        Expect::Odt => " ODT",
    };
    check_outcomes(corpus, label, xfail_file, outcomes);
}

/// `output` without the generator's `<meta>` element (HTML) or comment
/// (XML).
fn without_generator(output: &str) -> String {
    let mut out = String::new();
    for line in output.lines() {
        if !line.starts_with("<meta name=\"generator\"")
            && !line.starts_with("<!-- Generated by ")
            && !line.starts_with(".\\\" by the ")
            && !line.starts_with("% generated by ")
        {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Checks the outcomes of the fixtures of `corpus` (name, expected and
/// actual output) against its expected failures in `xfail_file`.
fn check_outcomes(
    corpus: &str,
    label: &str,
    xfail_file: &str,
    outcomes: Vec<(String, String, String)>,
) {
    let dir = corpus_dir(corpus);
    let xfail = expected_failures(&dir, xfail_file);
    let bless = std::env::var_os("RSTX_BLESS").is_some_and(|v| v == "1");
    let (mut failing, mut problems) = (BTreeSet::new(), String::new());
    let total = outcomes.len();
    let mut names = BTreeSet::new();
    for (name, expected, actual) in outcomes {
        let ok = actual == expected;
        match (ok, xfail.contains(&name)) {
            (true, false) | (false, true) => {}
            (true, true) => {
                let _ = writeln!(problems, "{name}: passes now; remove it from {xfail_file}");
            }
            (false, false) => {
                let _ = writeln!(
                    problems,
                    "{name}: output differs\n--- expected\n{expected}--- actual\n{actual}"
                );
            }
        }
        if !ok {
            failing.insert(name.clone());
            // `RSTX_DUMP_DIR=DIR` writes the outputs of failing fixtures
            // to DIR, for diffs.
            if let Some(dump) = std::env::var_os("RSTX_DUMP_DIR") {
                let base = Path::new(&dump).join(corpus).join(&name);
                let _ = fs::create_dir_all(base.parent().unwrap());
                let _ = fs::write(base.with_extension("expected"), &expected);
                let _ = fs::write(base.with_extension("actual"), &actual);
            }
        }
        names.insert(name);
    }
    for stale in xfail.iter().filter(|n| !names.contains(*n)) {
        let _ = writeln!(
            problems,
            "{stale}: listed in {xfail_file} but no such fixture"
        );
    }
    eprintln!(
        "conformance ({corpus}{label}): {}/{total} fixtures pass ({} expected failures)",
        total - failing.len(),
        xfail.len()
    );
    if bless {
        let mut list = String::from(XFAIL_HEADER);
        for name in &failing {
            list.push_str(name);
            list.push('\n');
        }
        fs::write(dir.join(xfail_file), list).unwrap();
        return;
    }
    assert_eq!(problems, "", "\n{problems}");
}

/// The files of the functional corpus, which has the paths of docutils'
/// sources: `path` relative to `base` (a directory of the corpus, which
/// need not exist), and only within the corpus.
struct FunctionalFiles {
    base: PathBuf,
}

impl rstx::FileResolver for FunctionalFiles {
    fn read(&self, request: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        let root = corpus_dir("docutils-functional");
        let mut path = self.base.clone();
        for part in request.path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if !path.pop() || !path.starts_with(&root) {
                        return Err(rstx::FileError::NotAllowed);
                    }
                }
                part => path.push(part),
            }
        }
        if request.path.starts_with('/') || !path.starts_with(&root) {
            return Err(rstx::FileError::NotAllowed);
        }
        fs::read(path).map_err(|_| rstx::FileError::NotFound)
    }
}

/// docutils' functional tests (`test/functional` of its sources) with a
/// writer rstx has: each `NAME.meta` names the source, the expected output
/// and the writer, and lists the settings, which the test maps to rstx's
/// options (a setting rstx lacks makes the test fail).
#[test]
fn docutils_functional() {
    let dir = corpus_dir("docutils-functional");
    let mut metas: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "meta"))
        .collect();
    metas.sort();
    assert!(!metas.is_empty(), "no tests found in {}", dir.display());
    let mut outcomes = Vec::new();
    for meta in metas {
        let name = meta.file_stem().unwrap().to_string_lossy().into_owned();
        let meta = fs::read_to_string(&meta).unwrap();
        let (mut source, mut expected, mut writer) = ("", "", "");
        let mut settings = Vec::new();
        for line in meta.lines() {
            let (key, value) = line.split_once(' ').unwrap();
            match key {
                "source" => source = value,
                "expected" => expected = value,
                "writer" => writer = value,
                _ => settings.push(value.split_once(' ').unwrap()),
            }
        }
        let test = dir.join("test");
        let expected = String::from_utf8(fs::read(test.join(expected)).unwrap()).unwrap();
        let actual = functional_options(writer, &settings).map_or_else(
            |setting| format!("<not supported: setting {setting}>\n"),
            |(mut opts, html, latex)| {
                source.clone_into(&mut opts.source_name);
                let mut host = rstx::Host::default();
                let files = FunctionalFiles { base: test.clone() };
                host.files = Some(&files);
                let input = fs::read(test.join(source)).unwrap();
                let doc = rstx::parse_bytes_with(&input, &opts, &host).unwrap();
                if writer == "pseudoxml" {
                    return rstx::pseudoxml::to_string(&doc);
                }
                if writer == "manpage" {
                    return rstx::man::to_string(&doc, &rstx::man::ManOptions::default());
                }
                if matches!(writer, "latex" | "xetex") {
                    return rstx::latex::to_string(&doc, &latex);
                }
                if writer == "odt" {
                    let mut odt = rstx::odt::OdtOptions::default();
                    for &(name, value) in &settings {
                        match name {
                            "custom_header" => odt.custom_header = python_string(value),
                            "custom_footer" => odt.custom_footer = python_string(value),
                            _ => {}
                        }
                    }
                    return rstx::odt::parts(&doc, &odt, Some(&files)).content;
                }
                if writer == "docutils_xml" {
                    let mut xml = rstx::xml::XmlOptions::default();
                    xml.indents = settings.contains(&("indents", "True"));
                    return rstx::xml::to_string(&doc, &xml);
                }
                // Relative URIs of images refer to the output's directory.
                let images = FunctionalFiles {
                    base: test.join("functional/output"),
                };
                rstx::html::to_string_with(&doc, &html, Some(&images))
            },
        );
        outcomes.push((
            name,
            without_generator(&expected),
            without_generator(&actual),
        ));
    }
    check_outcomes("docutils-functional", "", XFAIL_FILE, outcomes);
}

/// Applies docutils' LaTeX writer setting `name` (a Python literal) to
/// rstx's options, or returns false for settings it does not know.
fn latex_setting(
    opts: &mut rstx::ParseOptions,
    latex: &mut rstx::latex::LatexOptions,
    name: &str,
    value: &str,
) -> bool {
    let flag = value == "True";
    let text = |value: &str| value.trim_matches('\'').to_owned();
    let list = |value: &str| -> Vec<String> {
        value
            .trim_matches(['[', ']'])
            .split(',')
            .map(|s| s.trim().trim_matches('\'').to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    };
    match (name, value) {
        ("use_latex_toc", _) => {
            latex.use_latex_toc = flag;
            opts.toc_by_writer = flag;
        }
        ("use_latex_docinfo", _) => latex.use_latex_docinfo = value != "0",
        ("documentclass", _) => latex.documentclass = text(value),
        ("documentoptions", _) => latex.documentoptions = text(value),
        ("template", "'titlingpage.tex'") => {
            latex.template = rstx::latex::Template::TitlingPage;
        }
        ("legacy_class_functions", _) => latex.legacy_class_functions = flag,
        ("legacy_column_widths", _) => latex.legacy_column_widths = flag,
        ("use_latex_citations", _) => latex.use_latex_citations = flag,
        ("latex_footnotes", _) => latex.latex_footnotes = flag,
        ("font_encoding", _) => latex.font_encoding = text(value),
        ("stylesheet", _) => {
            latex.stylesheets = text(value).split(',').map(str::to_owned).collect();
        }
        ("literal_block_env", _) => latex.literal_block_env = text(value),
        ("latex_preamble", _) => {
            latex.latex_preamble = Some(python_string(value));
        }
        ("footnote_references", "'brackets'") => {
            latex.footnote_references = rstx::html::FootnoteReferences::Brackets;
            opts.trim_footnote_reference_space = false;
        }
        ("table_style", _) => latex.table_style = list(value),
        ("use_bibtex", _) => {
            latex.use_bibtex = list(value);
            opts.citations_by_writer = !latex.use_bibtex.is_empty();
        }
        ("sectnum_xform", _) => opts.sectnum_by_writer = !flag,
        // Ignored by docutils' writer as strings (from configuration
        // files); the transform sets them.
        ("sectnum_depth" | "sectnum_start", _) if value.starts_with('\'') => {}
        ("strict_visitor", _) => {}
        _ => return false,
    }
    true
}

/// The value of a Python string literal in single quotes, as `repr()`
/// writes it.
fn python_string(literal: &str) -> String {
    let mut out = String::new();
    let mut chars = literal.trim_matches('\'').chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// rstx's options for docutils' `settings` (name and Python literal) of a
/// functional test with `writer`, or the setting rstx does not support.
#[allow(clippy::too_many_lines)]
fn functional_options(
    writer: &str,
    settings: &[(&str, &str)],
) -> Result<
    (
        rstx::ParseOptions,
        rstx::html::HtmlOptions,
        rstx::latex::LatexOptions,
    ),
    String,
> {
    // docutils' defaults.
    let mut opts = rstx::ParseOptions::default();
    opts.file_insertion_enabled = true;
    opts.raw_enabled = true;
    let is_latex = matches!(writer, "latex" | "xetex");
    let mut latex = rstx::latex::LatexOptions::for_engine(if writer == "xetex" {
        rstx::latex::Engine::XeTex
    } else {
        rstx::latex::Engine::PdfTex
    });
    // docutils writes what `safe` refuses or encodes.
    latex.safe = false;
    if is_latex {
        // The LaTeX writers' defaults for the parser.
        opts.toc_by_writer = true;
        opts.trim_footnote_reference_space = true;
    }
    let mut html = rstx::html::HtmlOptions::default();
    html.safe = false;
    html.math_output = rstx::html::MathOutput::MathMl;
    let (mut stylesheets, mut dirs) = ("minimal.css,plain.css".to_owned(), false);
    let text = |value: &str| value.trim_matches('\'').to_owned();
    for &(name, value) in settings {
        let flag = value == "True";
        match (name, value) {
            ("_disable_config" | "halt_level" | "warning_stream" | "input_encoding", _)
            | ("embed_stylesheet", "False")
            | ("syntax_highlight", "'none'") => {}
            ("sectsubtitle_xform", _) => opts.sectsubtitle_xform = flag,
            // The XML writer's settings: `indents` is read above, and
            // `validate` checks the output against docutils' DTD.
            ("indents" | "validate", _) if writer == "docutils_xml" => {}
            // The ODT writer's settings, read above.
            ("custom_header" | "custom_footer", _) if writer == "odt" => {}
            ("legacy_ids", _) => opts.legacy_ids = flag,
            ("report_level", _) => opts.report_level = value.parse().unwrap(),
            ("smart_quotes", "'yes'" | "True") => opts.smart_quotes = rstx::SmartQuotes::On,
            ("language_code", _) => opts.language_code = text(value),
            _ if is_latex && latex_setting(&mut opts, &mut latex, name, value) => {}
            ("section_self_link", _) => html.section_self_link = flag,
            ("toc_backlinks", "'top'") => opts.toc_backlinks = rstx::TocBacklinks::Top,
            ("image_loading", "'embed'") => html.embed_images = true,
            ("math_output", "'MathML'") => html.math_output = rstx::html::MathOutput::MathMl,
            ("footnote_references", "'superscript'") => {
                html.footnote_references = rstx::html::FootnoteReferences::Superscript;
                // docutils' default with superscript references.
                opts.trim_footnote_reference_space = true;
            }
            ("table_style", _) => {
                html.table_style = text(value)
                    .split(',')
                    .map(|c| c.trim().to_owned())
                    .collect();
            }
            ("stylesheet_path", _) => stylesheets = text(value),
            ("stylesheet_dirs", "('functional/input/data',)") => dirs = true,
            _ => return Err(format!("{name} {value}")),
        }
    }
    if writer == "html5" {
        // Linked relative to the output, in the directory of
        // `stylesheet_dirs`.
        let dir = if dirs { "../input/data/" } else { "" };
        html.stylesheets = stylesheets
            .split(',')
            .map(|s| rstx::html::Stylesheet::Link(format!("{dir}{}", s.trim())))
            .collect();
    }
    Ok((opts, html, latex))
}
