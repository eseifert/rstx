// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! HTML output with options the conformance tests do not use, compared
//! with docutils' output, and where rstx deliberately differs from
//! docutils: the safe defaults for untrusted input.

#![allow(clippy::unwrap_used)]

use rstx::html::{HtmlOptions, MathOutput, parts};
use rstx::{ParseOptions, parse};

fn body(src: &str, opts: &HtmlOptions) -> String {
    parts(&parse(src, &ParseOptions::default()).unwrap(), opts).html_body
}

#[test]
fn unsafe_urls_become_empty() {
    let src = "\
`a <javascript:alert(1)>`_, `b <https://example.org>`_, `c <rel/page.html>`_

.. image:: javascript:alert(2)
";
    let safe = body(src, &HtmlOptions::default());
    assert!(!safe.contains("href=\"javascript"), "{safe}");
    assert!(!safe.contains("src=\"javascript"), "{safe}");
    assert!(safe.contains("<a class=\"reference external\" href=\"\">a</a>"));
    assert!(safe.contains("href=\"https://example.org\""));
    assert!(safe.contains("href=\"rel/page.html\""));
    assert!(safe.contains("<img alt=\"javascript:alert(2)\" src=\"\" />"));

    let mut opts = HtmlOptions::default();
    opts.safe = false;
    assert!(body(src, &opts).contains("href=\"javascript:alert(1)\""));
}

#[test]
fn redirecting_meta_elements_are_left_out() {
    let src = "\
.. meta::
   :http-equiv=refresh: 0; url=https://example.org
   :keywords: a, b
";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let meta = parts(&doc, &HtmlOptions::default()).meta;
    assert!(!meta.contains("refresh"), "{meta}");
    assert!(meta.contains("<meta content=\"a, b\" name=\"keywords\" />"));
    let mut opts = HtmlOptions::default();
    opts.safe = false;
    assert!(parts(&doc, &opts).meta.contains("http-equiv=\"refresh\""));
}

#[test]
fn video_fallback_links_are_escaped() {
    // docutils writes the URI and alternative text of the fallback link as
    // they are.
    let src = ".. image:: clip.mp4\n   :alt: <script>x</script>\n";
    let mut opts = HtmlOptions::default();
    opts.safe = false;
    let html = body(src, &opts);
    assert!(!html.contains("<script>"), "{html}");
    assert!(html.contains("<a href=\"clip.mp4\">&lt;script&gt;x&lt;/script&gt;</a>"));
}

/// Math as LaTeX and for `MathJax`; the expected output is docutils'.
#[test]
fn math_output() {
    let src = r"Inline :math:`α ≤ x_1` math.

.. math::

   a &= b \\
   c &= d

.. math:: \begin{cases} x \\ y \end{cases} < ∞
";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let latex = "\
<main>
<p>Inline <tt class=\"math\">\\alpha  \\leq  x_1</tt> math.</p>
<pre class=\"math\">
a &amp;= b \\\\
c &amp;= d
</pre>
<pre class=\"math\">
\\begin{cases} x \\\\ y \\end{cases} &lt; \\infty 
</pre>
</main>
";
    assert_eq!(parts(&doc, &HtmlOptions::default()).html_body, latex);
    let mut opts = HtmlOptions::default();
    opts.math_output = MathOutput::MathJax {
        url: "https://cdn.example.org/MathJax.js".into(),
    };
    let mathjax = "\
<main>
<p>Inline <span class=\"math\">\\(\\alpha  \\leq  x_1\\)</span> math.</p>
<div class=\"math\">
\\begin{align*}
a &amp;= b \\\\
c &amp;= d
\\end{align*}
</div>
<div class=\"math\">
\\begin{equation*}
\\begin{cases} x \\\\ y \\end{cases} &lt; \\infty 
\\end{equation*}
</div>
</main>
";
    let html = parts(&doc, &opts);
    assert_eq!(html.html_body, mathjax);
    assert!(html.head.ends_with("</title>\n<script type=\"text/javascript\" src=\"https://cdn.example.org/MathJax.js?config=TeX-AMS_CHTML\"></script>\n"));
}

/// The `.rst` files below `dir`.
fn rst_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rst_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rst") {
            out.push(path);
        }
    }
}

#[test]
fn qt_profile_uses_html_qt_knows() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut files = Vec::new();
    rst_files(&root, &mut files);
    for flavor in [
        rstx::html::HtmlFlavor::Docutils,
        rstx::html::HtmlFlavor::Sphinx,
    ] {
        let mut opts = HtmlOptions::default();
        opts.profile = rstx::html::HtmlProfile::QtRichText;
        opts.flavor = flavor;
        for path in &files {
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            let mut parse_opts = ParseOptions::default();
            parse_opts.dialect = rstx::Dialect::SphinxSubset;
            let doc = parse(&text, &parse_opts).unwrap();
            let html = parts(&doc, &opts);
            for part in [&html.whole, &html.html_body, &html.body] {
                for tag in [
                    "<main", "<section", "<aside", "<nav", "<figure", "<header", "<footer",
                ] {
                    assert!(!part.contains(tag), "{}: {tag} in\n{part}", path.display());
                }
                let open = part.matches("<table").count();
                let close = part.matches("</table>").count();
                assert_eq!(open, close, "{}:\n{part}", path.display());
            }
            assert!(html.whole.contains("table.admonition"));
        }
    }
}

#[test]
fn qt_profile_boxes_admonitions() {
    let mut opts = HtmlOptions::default();
    opts.profile = rstx::html::HtmlProfile::QtRichText;
    let html = body(".. note:: A note.\n\n:Field: value\n", &opts);
    assert_eq!(
        html,
        "<div>\n<table class=\"admonition note\" border=\"1\" cellspacing=\"0\" cellpadding=\"8\" width=\"100%\"><tr><td>\n<p class=\"admonition-title\">Note</p>\n<p>A note.</p>\n</td></tr></table>\n<table class=\"field-list simple\" border=\"0\" cellspacing=\"0\" cellpadding=\"2\">\n<tr><th align=\"left\" valign=\"top\">Field<span class=\"colon\">:</span></th>\n<td valign=\"top\"><p>value</p>\n</td></tr>\n</table>\n</div>\n"
    );
}

#[test]
fn mathml_matches_docutils() {
    // `NAME.html` is the body of docutils' page for `NAME.rst` with
    // `math_output` MathML (`scripts/gen_mathml_cases.py`).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/mathml");
    let mut opts = HtmlOptions::default();
    opts.math_output = MathOutput::MathMl;
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rst") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let expected = std::fs::read_to_string(path.with_extension("html")).unwrap();
        let mut parse_opts = ParseOptions::default();
        parse_opts.dialect = rstx::Dialect::Docutils;
        let doc = parse(&text, &parse_opts).unwrap();
        let actual = parts(&doc, &opts).html_body;
        assert_eq!(actual, expected, "{}", path.display());
        checked += 1;
    }
    assert!(checked >= 2);
}
