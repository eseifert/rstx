// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parses arbitrary bytes and renders the result as pseudo-XML and HTML. Any panic, hang or excessive
//! allocation is a bug.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut opts = rstx::ParseOptions::default();
    opts.lossy_utf8 = true;
    // Smart quotes only change text, so the rest of the pipeline is
    // exercised all the same.
    opts.smart_quotes = rstx::SmartQuotes::On;
    if let Ok(doc) = rstx::parse_bytes(data, &opts) {
        let _ = rstx::pseudoxml::to_string(&doc);
        let _ = rstx::html::parts(&doc, &rstx::html::HtmlOptions::default());
        for d in doc.diagnostics() {
            let _ = doc.line_col(d.span.start);
        }
    }
});
