// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parses arbitrary bytes and renders the result in every format. Any panic, hang or excessive
//! allocation is a bug.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut opts = rstx::ParseOptions::default();
    opts.lossy_utf8 = true;
    // Smart quotes only change text, so the rest of the pipeline is
    // exercised all the same.
    opts.smart_quotes = rstx::SmartQuotes::On;
    // The Sphinx subset for inputs whose first byte is odd.
    if data.first().is_some_and(|b| b & 1 == 1) {
        opts.dialect = rstx::Dialect::SphinxSubset;
    }
    if let Ok(doc) = rstx::parse_bytes(data, &opts) {
        let _ = rstx::pseudoxml::to_string(&doc);
        let _ = rstx::html::parts(&doc, &rstx::html::HtmlOptions::default());
        let _ = rstx::json::to_string(&doc);
        let _ = rstx::markdown::convert(&doc, &rstx::markdown::MarkdownOptions::default());
        let _ = rstx::text::to_string(&doc);
        let _ = rstx::xml::to_string(&doc, &rstx::xml::XmlOptions::default());
        let _ = rstx::man::convert(&doc, &rstx::man::ManOptions::default());
        let _ = rstx::latex::parts(&doc, &rstx::latex::LatexOptions::default());
        let _ = rstx::odt::parts(&doc, &rstx::odt::OdtOptions::default(), None);
        let _ = rstx::typst::convert(&doc, &rstx::typst::TypstOptions::default());
        let _ = rstx::docbook::convert(&doc, &rstx::docbook::DocBookOptions::default());
        for d in doc.diagnostics() {
            let _ = doc.line_col(d.span.start);
        }
    }
});
