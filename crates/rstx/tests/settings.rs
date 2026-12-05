// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parser output with settings other than the secure defaults the
//! conformance corpora use. The expected output is docutils' own (parser
//! only, `Parser.parse` then `document.pformat`) for the same settings.

#![allow(clippy::unwrap_used)]

use rstx::{ParseOptions, parse, pseudoxml};

fn tree(src: &str, opts: &ParseOptions) -> String {
    pseudoxml::to_string(&parse(src, opts).unwrap())
}

#[test]
fn raw_enabled() {
    let mut opts = ParseOptions::default();
    opts.apply_transforms = false;
    opts.raw_enabled = true;
    let src = "\
.. raw:: HTML  LaTeX
   :class: a b

   <b>x</b>

     y

.. raw:: html
   :encoding: bogus

.. raw:: html

.. raw:: html
   :file: x.html

.. title:: The *title*
   continued
";
    let expected = "\
<document source=\"<string>\" title=\"The *title*
continued\">
    <raw classes=\"a b\" format=\"html latex\" xml:space=\"preserve\">
        <b>x</b>
        
          y
    <system_message level=\"3\" line=\"8\" source=\"<string>\" type=\"ERROR\">
        <paragraph>
            Error in \"raw\" directive:
            invalid option value: (option: \"encoding\"; value: 'bogus')
            unknown encoding: \"bogus\".
        <literal_block xml:space=\"preserve\">
            .. raw:: html
               :encoding: bogus
    <system_message level=\"3\" line=\"11\" source=\"<string>\" type=\"ERROR\">
        <paragraph>
            Content block expected for the \"raw\" directive; none found.
        <literal_block xml:space=\"preserve\">
            .. raw:: html
    <system_message level=\"2\" line=\"13\" source=\"<string>\" type=\"WARNING\">
        <paragraph>
            \"raw\" directive disabled.
        <literal_block xml:space=\"preserve\">
            .. raw:: html
               :file: x.html
";
    assert_eq!(tree(src, &opts), expected);
}
