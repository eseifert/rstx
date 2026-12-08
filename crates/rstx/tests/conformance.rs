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
//!   (`scripts/gen_sphinx_expected.py`).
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
}

impl Expect {
    /// The extension of the expected output and the expected failures.
    fn files(self) -> (&'static str, &'static str) {
        match self {
            Expect::Pxml => ("pxml", XFAIL_FILE),
            Expect::Published => ("publish.pxml", "EXPECTED_FAILURES.publish"),
            Expect::Html => ("html", "EXPECTED_FAILURES.html"),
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
    let mut host = rstx::Host::default();
    host.files = Some(&SphinxFiles);
    rstx::parse_bytes_with(input, &sphinx_options(), &host)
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
/// templates place in the page).
#[test]
fn sphinx_html() {
    let mut html_opts = rstx::html::HtmlOptions::default();
    html_opts.safe = false;
    html_opts.flavor = rstx::html::HtmlFlavor::Sphinx;
    html_opts.initial_header_level = 1;
    check_corpus_with("sphinx", Expect::Html, |_, input| {
        sphinx_parse(input).map_or_else(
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
    let xfail = expected_failures(&dir, xfail_file);
    let bless = std::env::var_os("RSTX_BLESS").is_some_and(|v| v == "1");

    let (mut failing, mut problems) = (BTreeSet::new(), String::new());
    for path in &paths {
        let name = path.strip_prefix(&dir).unwrap().with_extension("");
        let name = name.to_string_lossy().replace('\\', "/");
        let input = fs::read(path).unwrap();
        let expected =
            String::from_utf8(fs::read(path.with_extension(extension)).unwrap()).unwrap();
        let mut actual = run(path, &input);
        let mut expected = expected;
        if expect == Expect::Html {
            // The generator differs, of course.
            let generator = |html: &str| -> String {
                let mut out = String::new();
                for line in html.lines() {
                    if !line.starts_with("<meta name=\"generator\"") {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                out
            };
            expected = generator(&expected);
            actual = generator(&actual);
        }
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
            failing.insert(name);
        }
    }
    for stale in xfail
        .iter()
        .filter(|n| !dir.join(format!("{n}.rst")).exists())
    {
        let _ = writeln!(
            problems,
            "{stale}: listed in {xfail_file} but no such fixture"
        );
    }
    let label = match expect {
        Expect::Pxml => "",
        Expect::Published => " published",
        Expect::Html => " HTML",
    };
    eprintln!(
        "conformance ({corpus}{label}): {}/{} fixtures pass ({} expected failures)",
        paths.len() - failing.len(),
        paths.len(),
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
