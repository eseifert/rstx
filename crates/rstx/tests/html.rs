// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! HTML output with options the conformance tests do not use, compared
//! with docutils' output, and where rstx deliberately differs from
//! docutils: the safe defaults for untrusted input.

#![allow(clippy::unwrap_used)]

use rstx::html::{HtmlOptions, MathOutput, parts, parts_with};
use rstx::{FileError, FileRequest, FileResolver, ParseOptions, parse};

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

/// Images in memory, by path.
struct Images;

impl FileResolver for Images {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        assert_eq!(request.directive, "image");
        let data: &[u8] = match request.path {
            "a.png" => b"\x89PNG\r\n\x1a\nxyz",
            "b.svg" => b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 2 2\" class=\"c\">\n  <script>alert(1)</script>\n  <rect width=\"1\" height=\"1\"/>\n</svg>\n",
            "t.svg" => b"<svg xmlns=\"http://www.w3.org/2000/svg\"><title>Own</title></svg>",
            "bad.svg" => b"<svg><g></svg>",
            "v.mp4" => b"vid",
            "sq.png" => b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0",
            _ => return Err(FileError::NotFound),
        };
        Ok(data.to_vec())
    }
}

const EMBEDDED: &str = r".. image:: a.png
   :loading: embed

.. image:: b.svg
   :loading: embed
   :width: 20
   :height: 2em
   :scale: 50
   :align: left
   :class: x
   :alt: B & C

.. image:: t.svg
   :loading: embed
   :alt: Other

.. image:: bad.svg
   :loading: embed

.. image:: missing.png
   :loading: embed

.. image:: v.mp4
   :loading: embed

.. image:: v.mp4

.. image:: http://example.org/x.png
   :loading: embed

An |inline| image.

.. |inline| image:: a.png
   :loading: embed
";

/// Images with the `loading` option `embed`; the expected output is
/// docutils' (the body of its HTML5 page).
#[test]
fn embedded_images() {
    let doc = parse(EMBEDDED, &ParseOptions::default()).unwrap();
    let mut opts = HtmlOptions::default();
    opts.safe = false;
    let expected = r#"<main>
<img alt="a.png" src="data:image/png;base64,iVBORw0KGgp4eXo=" />
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 2" class="c x align-left" style="height: 1em;" width="10">
  <title>B &amp; C</title><script>alert(1)</script>
  <rect width="1" height="1" />
</svg>
<svg xmlns="http://www.w3.org/2000/svg"><title>Own</title></svg>
<svg><g></svg>
<aside class="system-message">
<p class="system-message-title">System Message: ERROR/3 (<span class="docutils literal">&lt;string&gt;</span>, line 17)</p>
<p>Cannot parse SVG image &quot;bad.svg&quot;:
  mismatched tag: line 1, column 10</p>
</aside>
<img alt="missing.png" src="missing.png" />
<aside class="system-message">
<p class="system-message-title">System Message: ERROR/3 (<span class="docutils literal">&lt;string&gt;</span>, line 20)</p>
<p>Cannot embed image &quot;missing.png&quot;:
  [Errno 2] No such file or directory: 'missing.png'</p>
</aside>
<video src="data:video/mp4;base64,dmlk" title="v.mp4">
<a href="v.mp4">v.mp4</a>
</video>
<video src="v.mp4" title="v.mp4">
<a href="v.mp4">v.mp4</a>
</video>
<img alt="http://example.org/x.png" src="http://example.org/x.png" />
<aside class="system-message">
<p class="system-message-title">System Message: ERROR/3 (<span class="docutils literal">&lt;string&gt;</span>, line 28)</p>
<p>Cannot embed image &quot;http://example.org/x.png&quot;:
  Cannot get file path corresponding to http://example.org/x.png.</p>
</aside>
<p>An <img alt="inline" src="data:image/png;base64,iVBORw0KGgp4eXo=" /> image.</p>
</main>
"#;
    assert_eq!(parts_with(&doc, &opts, Some(&Images)).html_body, expected);

    // Without a resolver, nothing is read.
    let html = parts(&doc, &opts).html_body;
    assert!(
        html.contains("<img alt=\"a.png\" src=\"a.png\" />"),
        "{html}"
    );
    assert!(html.contains("Cannot embed image &quot;a.png&quot;:\n  Access not allowed: 'a.png'"));

    // Safe output embeds SVG images as data URLs of `<img>` elements,
    // which keeps their scripts from running.
    opts.safe = true;
    let html = parts_with(&doc, &opts, Some(&Images)).html_body;
    assert!(!html.contains("<script>"), "{html}");
    assert!(html.contains(
        "<img alt=\"B &amp; C\" class=\"align-left x\" src=\"data:image/svg+xml;base64,"
    ));
}

/// Scaled images without a width or height, whose size docutils reads
/// from the file; the expected output is docutils' (with Pillow).
#[test]
fn scaled_images() {
    let src = r".. image:: sq.png
   :scale: 200

.. image:: sq.png
   :scale: 50
   :height: 4em

.. image:: b.svg
   :scale: 50

.. image:: gone.png
   :scale: 50

.. image:: v.mp4
   :scale: 50

.. image:: http://example.org/x.png
   :scale: 50
";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let mut opts = HtmlOptions::default();
    opts.safe = false;
    let expected = r#"<main>
<img alt="sq.png" height="4" src="sq.png" width="6" />
<img alt="sq.png" src="sq.png" style="height: 2em;" width="2" />
<img alt="b.svg" src="b.svg" />
<aside class="system-message">
<p class="system-message-title">System Message: WARNING/2 (<span class="docutils literal">&lt;string&gt;</span>, line 8)</p>
<p>Cannot scale image!
  Could not get size from &quot;b.svg&quot;:
  cannot identify image file 'b.svg'</p>
</aside>
<img alt="gone.png" src="gone.png" />
<aside class="system-message">
<p class="system-message-title">System Message: WARNING/2 (<span class="docutils literal">&lt;string&gt;</span>, line 11)</p>
<p>Cannot scale image!
  Could not get size from &quot;gone.png&quot;:
  [Errno 2] No such file or directory: 'gone.png'</p>
</aside>
<video src="v.mp4" title="v.mp4">
<a href="v.mp4">v.mp4</a>
</video>
<aside class="system-message">
<p class="system-message-title">System Message: WARNING/2 (<span class="docutils literal">&lt;string&gt;</span>, line 14)</p>
<p>Cannot scale image!
  Could not get size from &quot;v.mp4&quot;:
  PIL cannot read video images.</p>
</aside>
<img alt="http://example.org/x.png" src="http://example.org/x.png" />
<aside class="system-message">
<p class="system-message-title">System Message: WARNING/2 (<span class="docutils literal">&lt;string&gt;</span>, line 17)</p>
<p>Cannot scale image!
  Could not get size from &quot;http://example.org/x.png&quot;:
  Cannot get file path corresponding to http://example.org/x.png.</p>
</aside>
</main>
"#;
    assert_eq!(parts_with(&doc, &opts, Some(&Images)).html_body, expected);

    // Without a resolver, nothing is read (as docutils without file
    // insertion).
    let doc = parse(
        ".. image:: sq.png\n   :scale: 50\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let html = parts(&doc, &opts).html_body;
    assert!(html.contains("<p>Cannot scale image!\n  Could not get size from &quot;sq.png&quot;:\n  Reading external files disabled.</p>"), "{html}");
}

/// `embed_images` embeds every image but videos.
#[test]
fn embed_images_option() {
    let doc = parse(
        ".. image:: a.png\n\n.. image:: v.mp4\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let mut opts = HtmlOptions::default();
    opts.embed_images = true;
    let html = parts_with(&doc, &opts, Some(&Images)).html_body;
    assert!(html.contains("<img alt=\"a.png\" src=\"data:image/png;base64,iVBORw0KGgp4eXo=\" />"));
    assert!(html.contains("<video src=\"v.mp4\""), "{html}");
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
