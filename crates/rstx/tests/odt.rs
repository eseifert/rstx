// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `OpenDocument` text through the builder. The conformance corpora check
//! the writer's `content.xml` against docutils.

#![allow(clippy::unwrap_used)]

use rstx::Parser;
use rstx::odt::OdtOptions;

#[test]
fn converts_with_options_and_reports_problems() {
    let mut opts = OdtOptions::default();
    opts.date = Some(0);
    let package = Parser::new()
        .odt_options(opts)
        .to_odt("Hi *there\n\n.. image:: missing.png\n")
        .unwrap();
    assert!(package.bytes.starts_with(b"PK\x03\x04"));
    let messages: Vec<&str> = package
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Inline emphasis start-string without end-string.",
            "Cannot find image file \"missing.png\"."
        ]
    );
}
