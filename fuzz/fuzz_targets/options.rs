// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parses and renders with options taken from the input: `raw` and file
//! insertion enabled or not, small resource limits, other languages, tab
//! widths, highlighted code and writer settings. With file insertion, `include`, `raw` and
//! `csv-table` read files cut from the input, so included text is fuzzed
//! too. Any panic, hang or excessive allocation is a bug.
//!
//! The input is a header of option bytes, the document, and files, all
//! separated by NUL bytes: `HEADER \0 DOCUMENT \0 FILE0 \0 FILE1 ...`. The
//! document can include `f0`, `f1`, ... (any directory).

#![no_main]

use libfuzzer_sys::fuzz_target;
use rstx::{FileError, FileRequest, FileResolver, Host, ParseOptions, SmartQuotes};

const LANGUAGES: &[&str] = &["en", "de", "fr", "ja", "zh_cn", "he", "fa", "xx", ""];

/// Files cut from the input, named `f0`, `f1`, ... in any directory.
struct Files<'a>(Vec<&'a [u8]>);

impl FileResolver for Files<'_> {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        let name = request.path.rsplit('/').next().unwrap_or_default();
        name.strip_prefix('f')
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| self.0.get(n))
            .map(|data| data.to_vec())
            .ok_or(FileError::NotFound)
    }
}

fuzz_target!(|data: &[u8]| {
    let mut parts = data.split(|&b| b == 0);
    let header = parts.next().unwrap_or_default();
    let doc = parts.next().unwrap_or_default();
    let files = Files(parts.collect());
    let byte = |i: usize| header.get(i).copied().unwrap_or(0);
    let flags = byte(0);

    let mut opts = ParseOptions::default();
    opts.lossy_utf8 = true;
    opts.raw_enabled = flags & 1 != 0;
    opts.file_insertion_enabled = flags & 2 != 0;
    opts.strip_bom = flags & 4 != 0;
    opts.smart_quotes = if flags & 8 != 0 {
        SmartQuotes::On
    } else {
        SmartQuotes::Off
    };
    opts.apply_transforms = flags & 16 == 0;
    if flags & 32 != 0 {
        // Small limits, to reach the code that enforces them.
        opts.limits.max_nodes = 50 + u32::from(byte(1)) * 4;
        opts.limits.max_nesting_depth = 2 + u32::from(byte(2) % 16);
        opts.limits.max_include_depth = u32::from(byte(3) % 4);
        opts.limits.max_substitution_depth = u32::from(byte(3) / 64);
        opts.limits.max_substitution_bytes = usize::from(byte(4)) * 16;
        opts.limits.max_table_cells = u32::from(byte(5)) * 2;
        opts.limits.max_input_bytes = 64 + usize::from(byte(6)) * 64;
        opts.limits.max_nodes_per_input_byte = u32::from(byte(6) % 8);
    }
    opts.tab_width = 1 + u32::from(byte(7) % 12);
    opts.language_code = LANGUAGES[usize::from(byte(8)) % LANGUAGES.len()].to_owned();
    opts.date = Some(i64::from(i32::from_le_bytes([byte(9), byte(10), byte(11), byte(12)])));
    if flags & 64 != 0 {
        opts.source_name = "dir/sub/doc.rst".to_owned();
    }
    if byte(14) & 8 != 0 {
        opts.dialect = rstx::Dialect::SphinxSubset;
    }
    if byte(14) & 16 != 0 {
        "id".clone_into(&mut opts.auto_id_prefix);
    }
    opts.syntax_highlight = match byte(15) % 3 {
        0 => rstx::SyntaxHighlight::None,
        1 => rstx::SyntaxHighlight::Long,
        _ => rstx::SyntaxHighlight::Short,
    };

    let mut host = Host::default();
    host.files = Some(&files);
    let Ok(document) = rstx::parse_bytes_with(doc, &opts, &host) else {
        return;
    };

    let mut html = rstx::html::HtmlOptions::default();
    html.safe = flags & 128 == 0;
    let writer = byte(13);
    html.initial_header_level = 1 + writer % 6;
    html.compact_lists = writer & 8 != 0;
    html.cloak_email_addresses = writer & 16 != 0;
    html.section_self_link = writer & 32 != 0;
    html.footnote_backlinks = writer & 64 != 0;
    html.contents_title_backlink = writer & 128 != 0;
    if byte(14) & 4 != 0 {
        html.math_output = rstx::html::MathOutput::MathJax {
            url: "MathJax.js".to_owned(),
        };
    } else if byte(14) & 32 != 0 {
        html.math_output = rstx::html::MathOutput::MathMl;
    }
    if byte(14) & 64 != 0 {
        html.profile = rstx::html::HtmlProfile::QtRichText;
    }
    let _ = rstx::html::to_string(&document, &html);

    let mut markdown = rstx::markdown::MarkdownOptions::default();
    markdown.flavor = match byte(14) % 3 {
        0 => rstx::markdown::Flavor::CommonMark,
        1 => rstx::markdown::Flavor::Gfm,
        _ => rstx::markdown::Flavor::Myst,
    };
    let _ = rstx::markdown::convert(&document, &markdown);
    let _ = rstx::pseudoxml::to_string(&document);
    let _ = rstx::json::to_string(&document);
    let _ = rstx::text::to_string(&document);
    for d in document.diagnostics() {
        let _ = document.line_col(d.span.start);
        let _ = document.line_col(d.span.end);
    }
});
