// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Deterministic stress tests that run with every `cargo test`, as a cheap
//! complement to the cargo-fuzz targets in `fuzz/`.

use std::fmt::Write as _;

use rstx::{ParseOptions, parse, parse_bytes, pseudoxml};

/// Small deterministic PRNG (xorshift64*), so failures are reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

/// Fragments chosen to hit markup and line-handling edge cases.
const PIECES: &[&[u8]] = &[
    b"\n",
    b"\r\n",
    b"\r",
    b" ",
    b"\t",
    b"\x0b",
    b"\x0c",
    b"\x1c",
    b"\xc2\x85",
    b"\xe2\x80\xa8",
    b"\xef\xbb\xbf",
    b"\xff",
    b"\xc3",
    b"text",
    b"*",
    b"**",
    b"`",
    b"``",
    b"_",
    b"|",
    b"[#]_",
    b".. ",
    b"::",
    b":role:",
    b"- ",
    b"1. ",
    b"===",
    b"---",
    b"+--+",
    b"\\",
    b"<",
    b"&",
    b"\"",
    b"'",
    b"...",
    b"\x00",
    // The Sphinx subset.
    b"versionadded:: ",
    b"code-block:: ",
    b"highlight:: ",
    b"seealso::",
    b"centered:: ",
    b"productionlist:: ",
    b"py:function:: f(a=[1, *b), x: int | None = {",
    b"py:class:: C[T](",
    b"literalinclude:: ",
    b"   :lines: ",
    b": `",
    b":token:`~",
    b"unknown:: ",
    b"   :linenos:",
    b"   :emphasize-lines: ",
    b"   :caption: ",
    b"   :dedent:",
    b":kbd:`",
    b":samp:`",
    b":manpage:`",
    b":abbr:`",
    b":guilabel:`",
    b"{",
    b"}",
    b"(",
    b")",
    b"-",
    b"+",
];

#[test]
fn random_inputs_never_panic() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut opts = ParseOptions::default();
    opts.lossy_utf8 = true;
    for i in 0..6000 {
        opts.smart_quotes = if i % 2 == 0 {
            rstx::SmartQuotes::Off
        } else {
            rstx::SmartQuotes::On
        };
        opts.dialect = if i % 4 < 2 {
            rstx::Dialect::Docutils
        } else {
            rstx::Dialect::SphinxSubset
        };
        let len = (rng.next() % 64) as usize;
        let mut input = Vec::new();
        for _ in 0..len {
            input.extend_from_slice(PIECES[(rng.next() % PIECES.len() as u64) as usize]);
        }
        let doc = parse_bytes(&input, &opts).unwrap();
        let out = pseudoxml::to_string(&doc);
        assert!(out.starts_with("<document"));
        // Every span is a range of the source.
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let span = doc.get(id).unwrap().span();
            assert!(
                span.start <= span.end && span.end <= doc.source().len(),
                "{span:?}"
            );
            stack.extend(doc.children(id));
        }
        let html = rstx::html::to_string(&doc, &rstx::html::HtmlOptions::default());
        assert!(html.contains("<main"));
        for flavor in [
            rstx::markdown::Flavor::Gfm,
            rstx::markdown::Flavor::CommonMark,
            rstx::markdown::Flavor::Myst,
        ] {
            let mut opts = rstx::markdown::MarkdownOptions::default();
            opts.flavor = flavor;
            let _ = rstx::markdown::to_string(&doc, &opts);
        }
        let _ = rstx::text::to_string(&doc);
        let _ = rstx::xml::to_string(&doc, &rstx::xml::XmlOptions::default());
        let _ = rstx::man::to_string(&doc, &rstx::man::ManOptions::default());
        let _ = rstx::latex::to_string(&doc, &rstx::latex::LatexOptions::default());
        let _ = rstx::odt::parts(&doc, &rstx::odt::OdtOptions::default());
        let _ = rstx::typst::to_string(&doc, &rstx::typst::TypstOptions::default());
        let _ = rstx::docbook::to_string(&doc, &rstx::docbook::DocBookOptions::default());
    }
}

#[test]
fn odt_of_deeply_nested_raw_content_is_refused() {
    let mut opts = rstx::ParseOptions::default();
    opts.raw_enabled = true;
    let content = "\n   <text:span>".repeat(50_000) + &"\n   </text:span>".repeat(50_000);
    let src = format!(".. raw:: odt\n\n   <text:p>{content}</text:p>\n");
    let doc = rstx::parse(&src, &opts).unwrap();
    let parts = rstx::odt::parts(&doc, &rstx::odt::OdtOptions::default());
    assert!(
        parts.diagnostics[0].message.contains("nested too deeply"),
        "{:?}",
        parts.diagnostics
    );
}

#[test]
fn latex_of_many_paragraphs_is_linear() {
    let time = |n: usize| {
        let src = "..\n\n".repeat(n) + &"para\n\n".repeat(n);
        let doc = rstx::parse(&src, &rstx::ParseOptions::default()).unwrap();
        let start = std::time::Instant::now();
        let latex = rstx::latex::to_string(&doc, &rstx::latex::LatexOptions::default());
        assert!(latex.contains("para"));
        start.elapsed()
    };
    let (small, large) = (time(2_000), time(16_000));
    assert!(
        large < small * 40 + std::time::Duration::from_millis(50),
        "{small:?} {large:?}"
    );
}

#[test]
fn man_pages_of_many_paragraphs_after_comments_are_linear() {
    let time = |n: usize| {
        let src = "..\n\n".repeat(n) + &"para\n\n".repeat(n);
        let doc = rstx::parse(&src, &rstx::ParseOptions::default()).unwrap();
        let start = std::time::Instant::now();
        let page = rstx::man::to_string(&doc, &rstx::man::ManOptions::default());
        assert!(page.contains("para"));
        start.elapsed()
    };
    let (small, large) = (time(2_000), time(16_000));
    assert!(
        large < small * 40 + std::time::Duration::from_millis(50),
        "{small:?} {large:?}"
    );
}

#[test]
fn node_limit_is_enforced() {
    let mut opts = ParseOptions::default();
    opts.limits.max_nodes = 10;
    let doc = parse(&"para\n\n".repeat(1000), &opts).unwrap();
    assert!(doc.len() <= 10);
    assert_eq!(doc.diagnostics().len(), 1);
    assert_eq!(doc.diagnostics()[0].level, rstx::Level::Severe);
}

#[test]
fn large_input_is_linear_enough() {
    // 4 MiB of paragraphs must parse quickly even in debug builds.
    let src = "Some words in a paragraph,\nspread over two lines.\n\n".repeat(80_000);
    let start = std::time::Instant::now();
    let doc = parse(&src, &ParseOptions::default()).unwrap();
    assert_eq!(doc.children(doc.root()).count(), 80_000);
    assert!(start.elapsed().as_secs() < 20, "took {:?}", start.elapsed());
}

#[test]
fn hostile_inline_markup_is_linear() {
    // Start-strings without end-strings and long chains of names make
    // docutils' regular expressions search the rest of the text again and
    // again. Four times the input must take about four times as long, not
    // sixteen.
    let time = |src: &str| {
        let start = std::time::Instant::now();
        parse(src, &ParseOptions::default()).unwrap();
        start.elapsed()
    };
    let units = [
        "*a ", "**a ", "``a ", "`a ", "|a ", "_`a ", "a-", "[#a-", ":a:`b ", "a:a(", "-a", "a@a(",
    ];
    for unit in units {
        let small = time(&unit.repeat(2_000));
        let large = time(&unit.repeat(8_000));
        let bound = small * 10 + std::time::Duration::from_millis(100);
        assert!(
            large < bound,
            "{unit:?}: {small:?} for 2000, {large:?} for 8000"
        );
    }
}

#[test]
fn long_lines_with_many_inline_nodes_are_linear() {
    // The span of each inline node is found by counting characters in its
    // line, which took time quadratic in the length of lines that are not
    // ASCII. Each unmatched `*` makes a problematic node and a message.
    let time = |n: usize| {
        let src = "ä *".repeat(n);
        let start = std::time::Instant::now();
        parse(&src, &ParseOptions::default()).unwrap();
        start.elapsed()
    };
    let small = time(800);
    let large = time(3_200);
    let bound = small * 10 + std::time::Duration::from_millis(100);
    assert!(large < bound, "{small:?} for 800, {large:?} for 3200");
}

#[test]
fn text_not_in_the_source_is_linear() {
    // The spans of inline nodes come from looking up each line of a text
    // block in the source. Lines whose tabs were expanded are not there,
    // which must not make the lookups search the rest of the block for
    // each line.
    let time = |src: &str| {
        let start = std::time::Instant::now();
        parse(src, &ParseOptions::default()).unwrap();
        start.elapsed()
    };
    let blocks: [(&str, &str); 5] = [
        ("", "a\tb *c*\n"),
        (".. parsed-literal::\n\n", "   a\tb *c*\n"),
        ("", "| a\tb *c*\n"),
        (".. csv-table::\n\n", "   a\tb, *c*\n"),
        (".. csv-table::\n\n", "   a, *c*\n"),
    ];
    for (head, line) in blocks {
        let small = time(&format!("{head}{}", line.repeat(4_000)));
        let large = time(&format!("{head}{}", line.repeat(16_000)));
        let bound = small * 10 + std::time::Duration::from_millis(100);
        assert!(
            large < bound,
            "{line:?}: {small:?} for 4000, {large:?} for 16000"
        );
    }
}

#[test]
fn wide_tables_are_parsed_completely() {
    // Every cell is parsed on its own, so a table has many more parser
    // steps than lines.
    let columns = 2_000;
    let border = vec!["==="; columns].join(" ");
    let row = vec!["abc"; columns].join(" ");
    let mut src = border.clone();
    for _ in 0..50 {
        src.push('\n');
        src.push_str(&row);
    }
    src.push('\n');
    src.push_str(&border);
    let doc = parse(&src, &ParseOptions::default()).unwrap();
    assert_eq!(doc.diagnostics(), []);
    let mut paragraphs = 0;
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if doc.get(id).unwrap().kind() == rstx::NodeKind::Paragraph {
            paragraphs += 1;
        }
        stack.extend(doc.children(id));
    }
    assert_eq!(paragraphs, 50 * columns);
}

#[test]
fn many_substitutions_are_linear() {
    // A paragraph that uses a substitution whose definition uses another
    // one, many times: replacing each reference must not look at all of
    // the paragraph, or at all the expansions before it.
    let time = |n: usize| {
        let src = format!(
            "{}\n\n.. |s| replace:: *s* |t|\n.. |t| replace:: t\n",
            vec!["|s|"; n].join("\n")
        );
        let start = std::time::Instant::now();
        let doc = parse(&src, &ParseOptions::default()).unwrap();
        assert_eq!(doc.diagnostics(), []);
        start.elapsed()
    };
    let small = time(2_000);
    let large = time(8_000);
    let bound = small * 10 + std::time::Duration::from_millis(100);
    assert!(large < bound, "{small:?} for 2000, {large:?} for 8000");
}

#[test]
fn substitution_nesting_is_bounded() {
    // Definitions that refer to each other, given twice in nested blocks:
    // docutils' check for circular definitions does not see the cycle,
    // which expanded until the node limit was reached.
    let src = "   .. |t| replace:: |s|\n\n    .. |t| replace:: |s|\n\
               .. |s| replace:: *sub* |t|\n.. table:: T\n\n    .. |s| replace:: *sub* |t|\n";
    let start = std::time::Instant::now();
    let doc = parse(src, &ParseOptions::default()).unwrap();
    assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
    assert!(doc.len() < 1_000, "{} nodes", doc.len());
    let nested = |d: &rstx::Diagnostic| d.message.contains("nested too deeply (the limit is 16)");
    assert!(doc.diagnostics().iter().any(nested));

    // The limit applies to any nesting: the reference in the copy of `c`
    // is nested one level deep.
    let src = "|c|\n\n.. |c| replace:: |b|\n.. |b| replace:: x\n";
    let mut opts = ParseOptions::default();
    opts.limits.max_substitution_depth = 0;
    let doc = parse(src, &opts).unwrap();
    let messages: Vec<&str> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["Substitution \"b\" is nested too deeply (the limit is 0)."]
    );
    opts.limits.max_substitution_depth = 1;
    assert_eq!(parse(src, &opts).unwrap().diagnostics(), []);
}

#[test]
fn many_pending_transforms_are_linear() {
    // Transitions, `meta` directives, which move their elements to the
    // start, and directives that leave a pending node for a transform,
    // many times: each must not look at all of the document.
    let time = |unit: &str, n: usize| {
        let src = format!("{}\n\npara\n", vec![unit; n].join("\n\n"));
        let start = std::time::Instant::now();
        parse(&src, &ParseOptions::default()).unwrap();
        start.elapsed()
    };
    for unit in [
        "----",
        ".. meta::\n   :keywords: k",
        ".. class:: c",
        ".. class:: c\n\npara\n\n.. comment",
        ".. contents::",
        ".. sectnum::",
        ".. target-notes::",
    ] {
        let small = time(unit, 2_000);
        let large = time(unit, 8_000);
        let bound = small * 10 + std::time::Duration::from_millis(100);
        assert!(
            large < bound,
            "{unit:?}: {small:?} for 2000, {large:?} for 8000"
        );
    }
}

#[test]
fn chained_targets_are_linear() {
    // Each target gives the names and ids it has to the next one, so the
    // last of a chain of targets passes on all of them.
    let time = |n: usize| {
        use std::fmt::Write as _;
        let mut src = String::new();
        for i in 0..n {
            writeln!(src, ".. _t{i}:").unwrap();
        }
        writeln!(src, "\npara t0_ t{}_", n - 1).unwrap();
        let start = std::time::Instant::now();
        parse(&src, &ParseOptions::default()).unwrap();
        start.elapsed()
    };
    let small = time(1_000);
    let large = time(4_000);
    let bound = small * 10 + std::time::Duration::from_millis(100);
    assert!(large < bound, "{small:?} for 1000, {large:?} for 4000");
}

#[test]
fn many_tables_are_linear() {
    let time = |unit: &str, n: usize| {
        let src = unit.repeat(n);
        let start = std::time::Instant::now();
        parse(&src, &ParseOptions::default()).unwrap();
        start.elapsed()
    };
    for unit in [
        "===  ===\na    b\n===  ===\n\n",
        "===  ===\na    b\n===  ===\nc    d\n===  ===\n",
        "=== ===\na\tb\n=== ===\n\n",
        "+---+\n| a |\n+---+\n\n",
    ] {
        let small = time(unit, 1_000);
        let large = time(unit, 4_000);
        let bound = small * 10 + std::time::Duration::from_millis(100);
        assert!(
            large < bound,
            "{unit:?}: {small:?} for 1000, {large:?} for 4000"
        );
    }
}

#[test]
fn highlighted_sphinx_code_is_linear() {
    // A long code block with all its lines emphasised, and many code
    // roles, parsed (which lexes them for Sphinx's warnings) and written.
    let time = |n: usize| {
        let mut src = format!(
            ".. role:: py(code)\n   :language: python\n\n.. code-block:: python\n   :linenos:\n   :emphasize-lines: 1-{n}\n\n"
        );
        src.push_str(&"   x = \"<a>\" + $b  # \"\"\"\n".repeat(n));
        src.push('\n');
        src.push_str(&":py:`f(x, $)`\n".repeat(n));
        src.push('\n');
        let mut opts = ParseOptions::default();
        opts.dialect = rstx::Dialect::SphinxSubset;
        opts.syntax_highlight = rstx::SyntaxHighlight::Short;
        let mut html_opts = rstx::html::HtmlOptions::default();
        html_opts.flavor = rstx::html::HtmlFlavor::Sphinx;
        let start = std::time::Instant::now();
        let doc = parse(&src, &opts).unwrap();
        let html = rstx::html::parts(&doc, &html_opts).body;
        assert!(html.contains("<span class=\"hll\">") && html.contains("highlight-python\">"));
        start.elapsed()
    };
    let small = time(1_000);
    let large = time(8_000);
    // Eight times the input; quadratic time would be 64 times.
    let bound = small * 20 + std::time::Duration::from_millis(100);
    assert!(large < bound, "{small:?} for 1000, {large:?} for 8000");
}

#[test]
fn many_emphasized_ranges_are_linear() {
    // As many ranges over the whole block as it has lines: Sphinx lists
    // every line once per range, quadratic in the input.
    let time = |n: usize| {
        // Lines of 1000 ranges, below docutils' line length limit.
        let spec = vec![vec!["1-"; 1000].join(","); n / 1000].join(",\n      ");
        let mut src = format!(".. code-block:: text\n   :emphasize-lines: {spec}\n\n");
        src.push_str(&"   x\n".repeat(n));
        let mut opts = ParseOptions::default();
        opts.dialect = rstx::Dialect::SphinxSubset;
        let mut html_opts = rstx::html::HtmlOptions::default();
        html_opts.flavor = rstx::html::HtmlFlavor::Sphinx;
        let start = std::time::Instant::now();
        let doc = parse(&src, &opts).unwrap();
        let html = rstx::html::parts(&doc, &html_opts).body;
        assert_eq!(html.matches("<span class=\"hll\">").count(), n);
        start.elapsed()
    };
    let small = time(2_000);
    let large = time(16_000);
    // Eight times the input; quadratic time would be 64 times.
    let bound = small * 20 + std::time::Duration::from_millis(100);
    assert!(large < bound, "{small:?} for 2000, {large:?} for 16000");
}

#[test]
fn many_footnotes_render_linearly() {
    // The HTML writer groups consecutive footnotes, which needs the
    // previous sibling of each.
    let time = |unit: &str, n: usize| {
        let doc = parse(&unit.repeat(n), &ParseOptions::default()).unwrap();
        let start = std::time::Instant::now();
        let _ = rstx::html::parts(&doc, &rstx::html::HtmlOptions::default());
        start.elapsed()
    };
    for unit in [".. [#] note\n", ".. [CIT] cite\n"] {
        let small = time(unit, 1_000);
        let large = time(unit, 8_000);
        // Eight times the input; quadratic time would be 64 times.
        let bound = small * 20 + std::time::Duration::from_millis(100);
        assert!(
            large < bound,
            "{unit:?}: {small:?} for 1000, {large:?} for 8000"
        );
    }
}

#[test]
fn nodes_are_bounded_by_the_input() {
    // 2,000 tables of contents of 2,000 sections would be millions of
    // nodes, gigabytes of memory, from 50 KB.
    use std::fmt::Write as _;
    let mut src = String::new();
    for i in 0..2_000 {
        writeln!(src, "S{i}\n========\n\n.. contents::\n").unwrap();
    }
    let start = std::time::Instant::now();
    let doc = parse(&src, &ParseOptions::default()).unwrap();
    assert!(start.elapsed().as_secs() < 10, "took {:?}", start.elapsed());
    // Two nodes per byte of input, as that is more than the minimum of
    // 100,000 nodes; the text of the nodes counts toward the limit too.
    let limit = 2 * src.len();
    assert!(limit > 100_000);
    assert!(
        doc.len() <= limit && doc.len() > limit * 9 / 10,
        "{}",
        doc.len()
    );
    let last = doc.diagnostics().last().unwrap();
    assert_eq!(last.level, rstx::Level::Severe);
    assert_eq!(
        last.message,
        format!("node limit of {limit} reached; rest of the document ignored")
    );

    // Without the relative limit, the absolute one applies.
    let mut opts = ParseOptions::default();
    opts.limits.max_nodes_per_input_byte = 0;
    opts.limits.max_nodes = 300_000;
    let doc = parse(&src, &opts).unwrap();
    assert!(doc.len() <= 300_000 && doc.len() > 270_000, "{}", doc.len());
}

#[test]
fn copied_text_counts_toward_the_node_limit() {
    // Each reference gets a copy of the target's URL: 100,000 references
    // to a URL of 9,000 bytes would be 900 MB of copies, from 300 KB.
    let url = format!("http://example.org/{}", "x".repeat(9_000));
    let src = format!(
        "{}\n.. _a: {url}\n",
        "a_ a_ a_ a_ a_ a_ a_ a_ a_ a_\n".repeat(10_000)
    );
    let doc = parse(&src, &ParseOptions::default()).unwrap();
    let mut copied = 0;
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        if let Some(rstx::AttrValue::Str(uri)) = doc.get(id).unwrap().attr("refuri") {
            copied += uri.len();
        }
        stack.extend(doc.children(id));
    }
    // Two nodes per byte of input, where 256 bytes of text count as a node.
    let limit = 2 * src.len();
    assert!(copied < limit * 256, "{copied} bytes");
    let last = doc.diagnostics().last().unwrap();
    let message = format!("node limit of {limit} reached; rest of the document ignored");
    assert_eq!(last.message, message);
}

/// One large file, which `doc.rst` includes.
struct LargeFile;

impl rstx::FileResolver for LargeFile {
    fn read(&self, _: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        Ok("a\n\n".repeat(60_000).into_bytes())
    }
}

#[test]
fn included_files_count_as_input() {
    // The file makes 120,000 nodes, more than the limit of a document of
    // a few bytes would allow.
    let mut opts = ParseOptions::default();
    opts.file_insertion_enabled = true;
    let mut host = rstx::Host::default();
    host.files = Some(&LargeFile);
    let doc = rstx::parse_with(".. include:: large.rst\n", &opts, &host).unwrap();
    assert_eq!(doc.diagnostics(), []);
    assert!(doc.len() > 120_000);
}

/// A file of 1000 lines of 20 bytes.
struct LinesFile;

impl rstx::FileResolver for LinesFile {
    fn read(&self, _: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        Ok("0123456789abcdefghi\n".repeat(1000).into_bytes())
    }
}

#[test]
fn literalinclude_stops_repeating_lines_at_the_node_limit() {
    let mut opts = ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts.file_insertion_enabled = true;
    opts.limits.max_nodes = 20_000;
    let mut host = rstx::Host::default();
    host.files = Some(&LinesFile);
    let parse = |spec: &str| {
        let src = format!(".. literalinclude:: f.txt\n   :lines: {spec}\n");
        rstx::parse_with(&src, &opts, &host).unwrap()
    };
    // The file twice fits.
    let doc = parse("1-, 1-");
    assert_eq!(doc.diagnostics(), []);
    let tree = pseudoxml::to_string(&doc);
    assert_eq!(tree.matches("0123456789abcdefghi").count(), 2_000);
    // 100,000 times the file, two gigabytes, would not fit into the 20,000
    // nodes (5 megabytes); the lines are taken only up to the limit.
    let spec = vec![vec!["1-"; 1000].join(","); 100].join(",\n      ");
    let start = std::time::Instant::now();
    let doc = parse(&spec);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
    let messages: Vec<&str> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["node limit of 20000 reached; rest of the document ignored"]
    );
}

/// Files of 600 bytes.
struct MediumFiles;

impl rstx::FileResolver for MediumFiles {
    fn read(&self, _: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        Ok("a,b\n".repeat(150).into_bytes())
    }
}

#[test]
fn files_count_against_the_input_limit() {
    let mut opts = ParseOptions::default();
    opts.file_insertion_enabled = true;
    opts.raw_enabled = true;
    opts.limits.max_input_bytes = 1_000;
    let mut host = rstx::Host::default();
    host.files = Some(&MediumFiles);
    let too_large = |src: &str, opts: &ParseOptions| {
        let doc = rstx::parse_with(src, opts, &host).unwrap();
        doc.diagnostics()
            .iter()
            .filter(|d| d.message.contains("exceeds the input size limit"))
            .count()
    };
    // One file fits, but not two: the document and its files share the
    // limit.
    for directive in [
        ".. raw:: html\n   :file: f.html\n",
        ".. csv-table::\n   :file: f.csv\n",
        ".. include:: f.txt\n   :literal:\n",
        ".. include:: f.txt\n",
    ] {
        assert_eq!(too_large(directive, &opts), 0, "{directive:?}");
        assert_eq!(
            too_large(&format!("{directive}\n{directive}"), &opts),
            1,
            "{directive:?}"
        );
    }
    // The standard include files count too.
    opts.limits.max_input_bytes = 100;
    assert_eq!(too_large(".. include:: <isonum.txt>\n", &opts), 1);
}

/// Files that include the next one many times over: `f0.rst` includes
/// `f1.rst` 50 times, and so on, which would be 50^8 inclusions.
struct IncludeBomb;

impl rstx::FileResolver for IncludeBomb {
    fn read(&self, request: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        let n: u32 = request
            .path
            .trim_start_matches('f')
            .trim_end_matches(".rst")
            .parse()
            .map_err(|_| rstx::FileError::NotFound)?;
        Ok(format!(".. include:: f{}.rst\n\n", n + 1)
            .repeat(50)
            .into_bytes())
    }
}

#[test]
fn include_bombs_are_bounded() {
    let mut opts = ParseOptions::default();
    opts.file_insertion_enabled = true;
    // The work allowed scales with the input size limit; a smaller one keeps
    // the test fast.
    opts.limits.max_input_bytes = 4 << 20;
    let mut host = rstx::Host::default();
    host.files = Some(&IncludeBomb);
    let start = std::time::Instant::now();
    let doc = rstx::parse_with(".. include:: f0.rst\n", &opts, &host).unwrap();
    assert!(start.elapsed().as_secs() < 10, "took {:?}", start.elapsed());
    assert!(
        doc.diagnostics()
            .iter()
            .any(|d| d.message.contains("exceed the resource limits"))
    );
}

/// Files nested in block quotes, each of which includes the next as a
/// separate document (`:parser: rst`).
struct NestedInclude;

impl rstx::FileResolver for NestedInclude {
    fn read(&self, request: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        let n: u32 = request.path.trim_end_matches(".rst").parse().unwrap_or(0);
        let mut text = String::from("x\n\n x\n\n  x\n\n   x\n\n    x\n\n");
        text.push_str("     .. include:: ");
        text.push_str(&(n + 1).to_string());
        text.push_str(".rst\n        :parser: rst\n");
        Ok(text.into_bytes())
    }
}

#[test]
fn nesting_is_bounded_across_separate_includes() {
    let mut opts = ParseOptions::default();
    opts.file_insertion_enabled = true;
    opts.limits.max_nesting_depth = 12;
    let mut host = rstx::Host::default();
    host.files = Some(&NestedInclude);
    let doc = rstx::parse_with(".. include:: 0.rst\n   :parser: rst\n", &opts, &host).unwrap();
    // Without the limit, each of the eight includes would nest five block
    // quotes deeper.
    assert!(tree_depth(&doc) < 20, "depth {}", tree_depth(&doc));
    assert!(
        doc.diagnostics()
            .iter()
            .any(|d| d.message.starts_with("Nesting depth limit (12) exceeded"))
    );
}

#[test]
fn substitution_bombs_are_bounded() {
    // The "billion laughs": each definition refers to the previous one ten
    // times, so expanding `|j|` fully would take 10^9 copies of "lol".
    let mut src = String::from("|j|\n\n.. |a| replace:: lol\n");
    for (prev, cur) in "abcdefghi".chars().zip("bcdefghij".chars()) {
        let refs = vec![format!("|{prev}|"); 10].join(" ");
        src += &[".. |", &cur.to_string(), "| replace:: ", &refs, "\n"].concat();
    }
    let start = std::time::Instant::now();
    let doc = parse(&src, &ParseOptions::default()).unwrap();
    assert!(start.elapsed().as_secs() < 10, "took {:?}", start.elapsed());
    assert!(
        doc.diagnostics()
            .iter()
            .any(|d| d.message.contains("exceeds the line-length-limit"))
    );
}

/// The depth of the tree of `doc` (1 for the root alone), walked without
/// recursion.
fn tree_depth(doc: &rstx::Document) -> usize {
    let mut deepest = 0;
    let mut stack = vec![(doc.root(), 1)];
    while let Some((id, depth)) = stack.pop() {
        deepest = deepest.max(depth);
        stack.extend(doc.children(id).map(|c| (c, depth + 1)));
    }
    deepest
}

#[test]
fn line_block_nesting_is_bounded() {
    // Each line is indented further, which docutils nests one line block
    // deeper each time: a tree as deep as the input has lines.
    let mut src = String::new();
    for i in 0..2_000 {
        src.push_str("| ");
        src.push_str(&" ".repeat(i));
        src.push_str("x\n");
    }
    let doc = parse(&src, &ParseOptions::default()).unwrap();
    assert!(tree_depth(&doc) < 140, "depth {}", tree_depth(&doc));
    let limited =
        |d: &rstx::Diagnostic| d.message.starts_with("Nesting depth limit (128) exceeded");
    assert_eq!(doc.diagnostics().iter().filter(|d| limited(d)).count(), 1);

    // Lines beyond the limit stay in the deepest block, in their order.
    let mut opts = ParseOptions::default();
    opts.limits.max_nesting_depth = 3;
    for src in [
        "| a\n|  b\n|   c\n|    d\n",
        ".. line-block::\n\n   a\n    b\n     c\n      d\n",
    ] {
        let doc = parse(src, &opts).unwrap();
        let tree = pseudoxml::to_string(&doc);
        let expected = "    <line_block>\n        <line>\n            a\n        <line_block>\n            <line>\n                b\n            <line_block>\n                <line>\n                    c\n                <line>\n                    d\n";
        assert!(tree.contains(expected), "{tree}");
        assert!(
            tree.contains("more deeply indented lines of the line block are not nested"),
            "{tree}"
        );
    }
}

#[test]
fn symbol_footnote_labels_are_bounded() {
    // docutils repeats the symbol once more for each round through the ten
    // symbols, which made the labels' text grow with the square of the
    // number of footnotes.
    let doc = parse(
        &"[*]_\n\n.. [*] x\n\n".repeat(150),
        &ParseOptions::default(),
    )
    .unwrap();
    let mut labels = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        let node = doc.get(id).unwrap();
        if node.kind() == rstx::NodeKind::Label {
            let text = doc
                .children(id)
                .filter_map(|c| doc.get(c)?.text())
                .collect::<String>();
            labels.push(text);
        }
        stack.extend(doc.children(id).collect::<Vec<_>>().into_iter().rev());
    }
    assert_eq!(labels.len(), 150);
    // As docutils makes them for the first 100 footnotes.
    assert_eq!(labels[0], "*");
    assert_eq!(labels[11], "\u{2020}\u{2020}");
    assert_eq!(labels[99], "\u{2663}".repeat(10));
    assert!(labels.iter().all(|l| l.chars().count() <= 10));
}

/// Fragments of docstrings in the Google and NumPy conventions.
const DOCSTRING_PIECES: &[&str] = &[
    "\n",
    "    ",
    "\t",
    "Args:\n",
    "Returns:\n",
    "Raises:\n",
    "Parameters\n----------\n",
    "Returns\n-------\n",
    "See Also\n--------\n",
    "x (int): ",
    "x : int, optional\n",
    "`a`_",
    ":class:`B`",
    "{1, 2",
    "'a",
    "Example:\n",
    ">>> x\n",
    ".. note::",
    "Note:\n",
    "*",
    "**",
    "```py\n",
    "```\n",
    "a or b",
    "default: 1",
    "Yields:\n",
    ":meta x:",
    "Attributes:\n",
    "Methods:\n",
    "Other Parameters:\n",
    "Keyword Args:\n",
    "é",
    "\u{2028}",
];

#[test]
fn random_docstrings_never_panic() {
    use rstx::docstring::{DocstringOptions, DocstringStyle};
    let mut rng = Rng(0x5851_f42d_4c95_7f2d);
    let mut opts = ParseOptions::default();
    let mut options = DocstringOptions::default();
    let styles = [
        DocstringStyle::Auto,
        DocstringStyle::Google,
        DocstringStyle::Numpy,
        DocstringStyle::Rest,
    ];
    for i in 0..4000 {
        options.style = styles[i % styles.len()];
        options.preprocess_types = i % 3 == 0;
        options.use_param = i % 5 != 0;
        options.markdown_fences = i % 2 == 0;
        opts.dialect = if i % 7 == 0 {
            rstx::Dialect::Docutils
        } else {
            rstx::Dialect::SphinxSubset
        };
        let len = (rng.next() % 48) as usize;
        let mut input = String::new();
        for _ in 0..len {
            input.push_str(DOCSTRING_PIECES[(rng.next() % DOCSTRING_PIECES.len() as u64) as usize]);
        }
        let doc = rstx::docstring::parse(&input, &options, &opts).unwrap();
        // The positions are in the docstring.
        assert_eq!(doc.source(), input);
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let span = doc.get(id).unwrap().span();
            assert!(
                span.start <= span.end && span.end <= input.len(),
                "{span:?}"
            );
            stack.extend(doc.children(id));
        }
        for d in doc.diagnostics() {
            assert!(d.span.end <= input.len());
        }
        let _ = rstx::html::to_string(&doc, &rstx::html::HtmlOptions::default());
    }
}

/// Serves the same bytes as every file.
struct OneFile(Vec<u8>);

impl rstx::FileResolver for OneFile {
    fn read(&self, _: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        Ok(self.0.clone())
    }
}

#[test]
fn embedded_svg_images_are_linear() {
    // Hostile SVG images: many attributes on one element, deep nesting
    // with namespace declarations, many namespaces, and a long chain of
    // entities.
    let images: [fn(usize) -> String; 4] = [
        |n| {
            let mut svg = String::from("<svg");
            for i in 0..n {
                let _ = write!(svg, " a{i}=\"{i}\"");
            }
            svg + "/>"
        },
        |n| {
            let mut svg = String::from("<svg>");
            for i in 0..n {
                let _ = write!(svg, "<g xmlns:p{i}=\"urn:{i}\" p{i}:a=\"x\">");
            }
            svg + &"</g>".repeat(n) + "</svg>"
        },
        |n| {
            let mut svg = String::from("<svg>");
            for i in 0..n {
                let _ = write!(svg, "<p{i}:g xmlns:p{i}=\"urn:{i}\"/>");
            }
            svg + "</svg>"
        },
        |n| {
            let mut svg = String::from("<!DOCTYPE svg [<!ENTITY e0 \"x\">");
            for i in 1..n {
                let _ = write!(svg, "<!ENTITY e{i} \"&e{};\">", i - 1);
            }
            let _ = write!(svg, "]><svg>&e{};</svg>", n - 1);
            svg
        },
    ];
    let doc = parse(
        ".. image:: x.svg\n   :loading: embed\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let mut opts = rstx::html::HtmlOptions::default();
    opts.safe = false;
    for image in images {
        let time = |n: usize| {
            let files = OneFile(image(n).into_bytes());
            let start = std::time::Instant::now();
            let html = rstx::html::parts_with(&doc, &opts, Some(&files)).html_body;
            assert_ne!(html, "");
            start.elapsed()
        };
        let small = time(5_000);
        let large = time(20_000);
        let bound = small * 10 + std::time::Duration::from_millis(100);
        assert!(large < bound, "{small:?} for 5000, {large:?} for 20000");
    }
}

/// Hosts parse and render on several threads at once and share documents
/// and options between them (the C API documents that too), which needs
/// these types to stay `Send` and `Sync`.
#[test]
fn documents_and_options_can_be_shared_between_threads() {
    fn shareable<T: Send + Sync>() {}
    shareable::<rstx::Document>();
    shareable::<ParseOptions>();
    shareable::<rstx::Extensions>();
    shareable::<rstx::html::HtmlOptions>();
}
