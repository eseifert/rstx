// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Converts arbitrary text as LaTeX to MathML: the text is the content of
//! a `math` directive, written as HTML with math as MathML (and the Qt
//! profile, if the first byte asks for it). Any panic, hang or excessive
//! allocation is a bug.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    let Ok(latex) = std::str::from_utf8(rest) else {
        return;
    };
    let mut src = String::from(".. math::\n\n");
    for line in latex.lines() {
        src.push_str("   ");
        src.push_str(line);
        src.push('\n');
    }
    // Inline math too, if the text has no backquote that would end it.
    if !latex.contains('`') {
        src.push_str("\n:math:`");
        src.push_str(&latex.replace('\n', " "));
        src.push_str("`\n");
    }
    let Ok(document) = rstx::parse(&src, &rstx::ParseOptions::default()) else {
        return;
    };
    let mut html = rstx::html::HtmlOptions::default();
    html.math_output = rstx::html::MathOutput::MathMl;
    if first & 1 != 0 {
        html.profile = rstx::html::HtmlProfile::QtRichText;
    }
    let _ = rstx::html::to_string(&document, &html);
});
