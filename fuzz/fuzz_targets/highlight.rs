// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Highlights arbitrary text with each lexer and checks that the tokens,
//! put together, are the text as the lexers prepare it (line ends turned
//! into `\n`, without blank lines at the start and the end). Any panic,
//! hang or excessive allocation is a bug.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rstx::highlight::Lexer;

const LANGUAGES: &[&str] = &["python", "latex", "text"];

fuzz_target!(|data: &[u8]| {
    let Some((&first, rest)) = data.split_first() else {
        return;
    };
    let Ok(code) = std::str::from_utf8(rest) else {
        return;
    };
    let language = LANGUAGES[usize::from(first) % LANGUAGES.len()];
    let Some(lexer) = Lexer::by_name(language) else {
        return;
    };
    let highlighted = lexer.highlight(code);
    let mut joined = String::new();
    for (_, text) in highlighted.iter() {
        assert!(!text.is_empty());
        joined.push_str(text);
    }
    let code = code.strip_prefix('\u{feff}').unwrap_or(code);
    let prepared = code.replace("\r\n", "\n").replace('\r', "\n");
    assert_eq!(joined, prepared.trim_matches('\n'));
});
