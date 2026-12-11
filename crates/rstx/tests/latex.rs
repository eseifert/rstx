// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! LaTeX through `convert`, which parses as docutils does for its LaTeX
//! writers. The conformance corpora check the writer against docutils.

#![allow(clippy::unwrap_used)]

use rstx::latex::LatexOptions;
use rstx::{Format, ParseOptions, Parser, convert};

const SRC: &str = "\
Title
=====

.. contents::
.. sectnum::

Section
-------

Text [#]_ and [Knuth84]_.

.. [#] A note.
";

#[test]
fn converts_as_docutils_does() {
    let converted = convert(SRC, Format::Latex, &ParseOptions::default()).unwrap();
    let latex = converted.output;
    assert!(
        latex.starts_with("\\documentclass[a4paper]{article}\n"),
        "{latex}"
    );
    // The table of contents is LaTeX's, and the space before the footnote
    // reference is gone.
    assert!(latex.contains("\n\\tableofcontents\n"), "{latex}");
    assert!(latex.contains("Text\\DUfootnotemark{"), "{latex}");
    // docutils numbers the sections; the unknown citation is an error.
    assert!(
        latex.contains("\\section{1\u{a0}\u{a0}\u{a0}Section"),
        "{latex}"
    );
    assert!(
        converted
            .diagnostics
            .iter()
            .any(|d| d.message == "Unknown target name: \"knuth84\"."),
        "{:?}",
        converted.diagnostics
    );
    let xetex = convert(SRC, Format::XeTex, &ParseOptions::default()).unwrap();
    assert!(
        xetex.output.contains("\\usepackage{fontspec}"),
        "{}",
        xetex.output
    );
}

#[test]
fn leaves_numbers_and_citations_to_latex() {
    let mut opts = ParseOptions::default();
    opts.sectnum_by_writer = true;
    let mut latex_opts = LatexOptions::default();
    latex_opts.use_bibtex = vec!["alpha".to_owned(), "refs".to_owned()];
    let converted = Parser::with_options(opts)
        .latex_options(latex_opts)
        .convert(SRC, Format::Latex)
        .unwrap();
    let latex = converted.output;
    // LaTeX numbers all levels it numbers by default, as the directive has
    // no depth.
    assert!(!latex.contains("secnumdepth"), "{latex}");
    assert!(latex.contains("\\section{Section"), "{latex}");
    assert!(latex.contains("\\cite{Knuth84}"), "{latex}");
    assert!(
        latex.contains("\\bibliographystyle{alpha}\n\\bibliography{refs}"),
        "{latex}"
    );
    assert!(
        converted.diagnostics.is_empty(),
        "{:?}",
        converted.diagnostics
    );
}

#[test]
fn refuses_what_could_make_latex_read_files() {
    let src = ":math:`x \\input{/etc/passwd}`\n\n.. math:: \\def\\x{y} ^^5cinput\n\n.. image:: a}\\\\input{b}.png\n";
    let converted = convert(src, Format::Latex, &ParseOptions::default()).unwrap();
    let latex = converted.output;
    assert!(!latex.contains("\\input{"), "{latex}");
    assert!(!latex.contains("\\def\\x"), "{latex}");
    assert!(
        latex.contains("\\texttt{x \\textbackslash{}input"),
        "{latex}"
    );
    let messages: Vec<&str> = converted
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("\"input\"")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("\"^^\"")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("image path")),
        "{messages:?}"
    );
    // Without `safe`, math is written as docutils writes it.
    let mut opts = LatexOptions::default();
    opts.safe = false;
    let latex = Parser::new()
        .latex_options(opts)
        .convert(":math:`\\def\\x{y}`\n", Format::Latex)
        .unwrap()
        .output;
    assert!(latex.contains("$\\def\\x{y}$"), "{latex}");
}
