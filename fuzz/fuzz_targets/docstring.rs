// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parses arbitrary text as a Python docstring, in each convention, and
//! checks that the positions stay in it. Any panic, hang or excessive
//! allocation is a bug.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rstx::docstring::{DocstringOptions, DocstringStyle};

fuzz_target!(|data: &[u8]| {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(rest) else {
        return;
    };
    let mut options = DocstringOptions::default();
    options.style = match first % 4 {
        0 => DocstringStyle::Auto,
        1 => DocstringStyle::Google,
        2 => DocstringStyle::Numpy,
        _ => DocstringStyle::Rest,
    };
    options.preprocess_types = first & 4 != 0;
    options.use_param = first & 8 == 0;
    options.markdown_fences = first & 16 != 0;
    let mut opts = rstx::ParseOptions::default();
    if first & 32 == 0 {
        opts.dialect = rstx::Dialect::SphinxSubset;
    }
    if let Ok(doc) = rstx::docstring::parse(text, &options, &opts) {
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            if let Some(node) = doc.get(id) {
                assert!(node.span().end <= text.len());
            }
            stack.extend(doc.children(id));
        }
        let _ = rstx::html::parts(&doc, &rstx::html::HtmlOptions::default());
    }
});
