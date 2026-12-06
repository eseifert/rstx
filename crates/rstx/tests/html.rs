// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! HTML output where rstx deliberately differs from docutils: the safe
//! defaults for untrusted input. The conformance tests check everything
//! else against docutils.

#![allow(clippy::unwrap_used)]

use rstx::html::{HtmlOptions, parts};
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
