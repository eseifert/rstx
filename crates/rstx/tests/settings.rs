// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parser output with settings other than the secure defaults the
//! conformance corpora use. The expected output is docutils' own (parser
//! only, `Parser.parse` then `document.pformat`) for the same settings.

#![allow(clippy::unwrap_used)]

use rstx::{
    FileError, FileRequest, FileResolver, Host, ParseOptions, TocBacklinks, parse, parse_with,
    pseudoxml,
};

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

/// Directives that read files.
const INCLUDES: &str = r".. include:: lit.txt
   :literal:
   :number-lines: 9
   :start-line: 1
   :tab-width: 4

.. include:: lit.txt
   :code:
   :name: code
   :class: x

.. include:: lit.txt
   :literal:
   :start-after: one
   :end-before: three

.. include:: lit.txt
   :literal:
   :end-before: nowhere

.. include:: latin.txt
   :literal:
   :encoding: latin-1

.. include:: latin.txt
   :literal:

.. include:: missing.txt
   :literal:

.. raw:: html
   :file: raw.html

.. csv-table:: From a file
   :file: data.csv

.. csv-table::
   :file: missing.csv
";

/// docutils' output for [`INCLUDES`], with the files of [`file_insertion`].
const INCLUDES_EXPECTED: &str = r#"<document source="<string>">
    <literal_block source="lit.txt" xml:space="preserve">
        <inline classes="ln">
             9 
            line two
        <inline classes="ln">
            10 
        line three
    <literal_block classes="code x" ids="code" names="code" source="lit.txt" xml:space="preserve">
        line one
                line two
        line three
    <literal_block source="lit.txt" xml:space="preserve">
        
                line two
        line 
    <system_message level="3" line="17" source="<string>" type="ERROR">
        <paragraph>
            Problem with "end-before" option of "include" directive:
            Text not found.
        <literal_block xml:space="preserve">
            .. include:: lit.txt
               :literal:
               :end-before: nowhere
    <literal_block source="latin.txt" xml:space="preserve">
        café
    <system_message level="3" line="25" source="<string>" type="ERROR">
        <paragraph>
            Problem with "include" directive:
            UnicodeDecodeError: 'utf-8' codec can't decode byte 0xe9 in position 3: invalid continuation byte
        <literal_block xml:space="preserve">
            .. include:: latin.txt
               :literal:
    <system_message level="3" line="28" source="<string>" type="ERROR">
        <paragraph>
            Problems with "include" directive path:
            InputError: [Errno 2] No such file or directory: 'missing.txt'.
        <literal_block xml:space="preserve">
            .. include:: missing.txt
               :literal:
    <raw format="html" source="raw.html" xml:space="preserve">
        <b>raw</b>
    <table>
        <title>
            From a file
        <tgroup cols="2">
            <colspec colwidth="50">
            <colspec colwidth="50">
            <tbody>
                <row>
                    <entry>
                        <paragraph>
                            a
                    <entry>
                        <paragraph>
                            b c
                <row>
                    <entry>
                        <paragraph>
                            1
                    <entry>
                        <paragraph>
                            2
    <system_message level="4" line="37" source="<string>" type="SEVERE">
        <paragraph>
            Problems with "csv-table" directive path:
            [Errno 2] No such file or directory: 'missing.csv'.
        <literal_block xml:space="preserve">
            .. csv-table::
               :file: missing.csv
"#;

/// Included reStructuredText, nested and circular.
const INSERTIONS: &str = r"Para.

   .. include:: part.rst

   Quote *bad after.

.. include:: bad.rst

* .. include:: circ.rst

Last *bad.
";

/// docutils' output for [`INSERTIONS`], with the files of
/// [`file_insertion`].
const INSERTIONS_EXPECTED: &str = r#"<document source="<string>">
    <paragraph>
        Para.
    <block_quote>
        <paragraph>
            Included 
            <emphasis>
                para
            .
        <bullet_list bullet="-">
            <list_item>
                <paragraph>
                    inc item
        <paragraph>
            Quote 
            <problematic ids="problematic-1" refid="system-message-1">
                *
            bad after.
        <system_message backrefs="problematic-1" ids="system-message-1" level="2" line="5" source="<string>" type="WARNING">
            <paragraph>
                Inline emphasis start-string without end-string.
    <paragraph>
        Bad 
        <problematic ids="problematic-2" refid="system-message-2">
            *
        x
    <system_message backrefs="problematic-2" ids="system-message-2" level="2" line="1" source="bad.rst" type="WARNING">
        <paragraph>
            Inline emphasis start-string without end-string.
    <bullet_list bullet="*">
        <list_item>
            <system_message level="2" line="1" source="circ.rst" type="WARNING">
                <paragraph>
                    circular inclusion in "include" directive:
                    circ.rst
                    > circ.rst
                    > <string>
                <literal_block xml:space="preserve">
                    .. include:: circ.rst
    <paragraph>
        Last 
        <problematic ids="problematic-3" refid="system-message-3">
            *
        bad.
    <system_message backrefs="problematic-3" ids="system-message-3" level="2" line="11" source="<string>" type="WARNING">
        <paragraph>
            Inline emphasis start-string without end-string.
"#;

/// A file included with the `parser` option: a document of its own.
const SEPARATE: &str = r"Main
====

Sub
---

.. include:: sep.rst
   :parser: rst

.. _tgt:

x *bad

.. include:: sep.rst
   :parser: null
";

/// docutils' output for [`SEPARATE`], with the files of [`file_insertion`].
const SEPARATE_EXPECTED: &str = r#"<document source="<string>">
    <section ids="main" names="main">
        <title>
            Main
        <section ids="sub" names="sub">
            <title>
                Sub
            <decoration>
                <header>
                    <paragraph>
                        hd
            <section ids="sec-a" names="sec\ a">
                <title>
                    Sec A
                <paragraph>
                    para 
                    <problematic ids="problematic-1" refid="system-message-1">
                        *
                    x
                <system_message backrefs="problematic-1" ids="system-message-1" level="2" line="4" source="sep.rst" type="WARNING">
                    <paragraph>
                        Inline emphasis start-string without end-string.
                <substitution_definition names="s">
                    S
                <target dupnames="tgt" ids="tgt">
                <paragraph>
                    t
                <section ids="sec-b" names="sec\ b">
                    <title>
                        Sec B
                    <paragraph>
                        <substitution_reference refname="s">
                            s
                         
                        <footnote_reference auto="1" ids="footnote-reference-1">
                         problem
                    <footnote auto="1" ids="footnote-1">
                        <paragraph>
                            fn
            <system_message level="2" line="10" source="<string>" type="WARNING">
                <paragraph>
                    Duplicate explicit target name: "tgt".
            <target dupnames="tgt" ids="tgt-1">
            <paragraph>
                x 
                <problematic ids="problematic-2" refid="system-message-2">
                    *
                bad
            <system_message backrefs="problematic-2" ids="system-message-2" level="2" line="12" source="<string>" type="WARNING">
                <paragraph>
                    Inline emphasis start-string without end-string.
"#;

/// Roles derived from `raw` with the `role` directive.
#[test]
fn raw_roles() {
    let mut opts = ParseOptions::default();
    opts.apply_transforms = false;
    opts.raw_enabled = true;
    let src = r".. role:: html(raw)
   :format: HTML
   :class: a

Some :html:`<i>x\\y</i>` and :html:`*`.

.. role:: raw-latex(raw)

No :raw-latex:`format`.
";
    let expected = r#"<document source="<string>">
    <paragraph>
        Some 
        <raw classes="a" format="HTML" xml:space="preserve">
            <i>x\\y</i>
         and 
        <raw classes="a" format="HTML" xml:space="preserve">
            *
        .
    <paragraph>
        No 
        <problematic ids="problematic-1" refid="system-message-1">
            :raw-latex:`format`
        .
    <system_message backrefs="problematic-1" ids="system-message-1" level="3" line="9" source="<string>" type="ERROR">
        <paragraph>
            No format (Writer name) is associated with this role: "raw-latex".
            The "raw" role cannot be used directly.
            Instead, use the "role" directive to create a new role with an associated format.
"#;
    assert_eq!(tree(src, &opts), expected);
}

/// A resolver serving files from memory.
struct Files(&'static [(&'static str, &'static [u8])]);

impl FileResolver for Files {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        self.0
            .iter()
            .find(|(path, _)| *path == request.path)
            .map(|(_, data)| data.to_vec())
            .ok_or(FileError::NotFound)
    }
}

#[test]
fn file_insertion() {
    let mut opts = ParseOptions::default();
    opts.apply_transforms = false;
    opts.raw_enabled = true;
    opts.file_insertion_enabled = true;
    let files = Files(&[
        ("lit.txt", b"line one\n\tline two\nline three\n"),
        ("data.csv", b"a, \"b c\"\n1, 2\n"),
        ("raw.html", b"<b>raw</b>\n"),
        ("latin.txt", b"caf\xe9\n"),
        ("part.rst", b"Included *para*.\n\n- inc item\n"),
        ("bad.rst", b"Bad *x\n"),
        ("circ.rst", b".. include:: circ.rst\n"),
        ("sep.rst", b"Sec A\n=====\n\npara *x\n\n.. |s| replace:: S\n\n.. _tgt:\n\nt\n\n.. header:: hd\n\nSec B\n-----\n\n|s| [#]_ problem\n\n.. [#] fn\n"),
    ]);
    let mut host = Host::default();
    host.files = Some(&files);
    let doc = parse_with(INCLUDES, &opts, &host).unwrap();
    assert_eq!(pseudoxml::to_string(&doc), INCLUDES_EXPECTED);
    let doc = parse_with(SEPARATE, &opts, &host).unwrap();
    assert_eq!(pseudoxml::to_string(&doc), SEPARATE_EXPECTED);
    let doc = parse_with(INSERTIONS, &opts, &host).unwrap();
    assert_eq!(pseudoxml::to_string(&doc), INSERTIONS_EXPECTED);
    let sources: Vec<_> = doc
        .diagnostics()
        .iter()
        .map(|d| (d.source.as_deref(), d.line))
        .collect();
    assert_eq!(
        sources,
        [
            (None, Some(5)),
            (Some("bad.rst"), Some(1)),
            (Some("circ.rst"), Some(1)),
            (None, Some(11))
        ]
    );
}

/// The lines of messages about nodes from included files. docutils gives
/// targets (and parsed literals and doctest blocks) a line number without a
/// source: one in a list item is taken for a line of the whole input; one
/// attached to the document at once gets the included file as its source,
/// but keeps the number. The expected output is docutils' full publisher's.
#[test]
fn included_lines() {
    let mut opts = ParseOptions::default();
    opts.file_insertion_enabled = true;
    opts.legacy_ids = false;
    opts.report_level = 1;
    "main.rst".clone_into(&mut opts.source_name);
    let files = Files(&[(
        "a.rst",
        b"Para.\n\n.. _top:\n\n- Item.\n\n  .. _nested:\n\n.. parsed-literal::\n\n   See ref_.\n\n>>> 1\n",
    )]);
    let mut host = Host::default();
    host.files = Some(&files);
    let src = "Intro.\n\n.. include:: a.rst\n\n.. _after:\n\nEnd.\n";
    let doc = parse_with(src, &opts, &host).unwrap();
    let expected = r#"<document source="main.rst">
    <paragraph>
        Intro.
    <paragraph>
        Para.
    <target refid="top">
    <bullet_list bullet="-" ids="top" names="top">
        <list_item>
            <paragraph>
                Item.
            <target refid="nested">
    <literal_block ids="nested" names="nested" xml:space="preserve">
        See 
        <problematic ids="problematic-1" refid="system-message-1">
            ref_
        .
    <doctest_block xml:space="preserve">
        >>> 1
    <target refid="after">
    <paragraph ids="after" names="after">
        End.
    <section classes="system-messages">
        <title>
            Docutils System Messages
        <system_message backrefs="problematic-1" ids="system-message-1" level="3" line="16" source="a.rst" type="ERROR">
            <paragraph>
                Unknown target name: "ref".
        <system_message level="1" line="8" source="a.rst" type="INFO">
            <paragraph>
                Hyperlink target "top" is not referenced.
        <system_message level="1" line="7" source="a.rst" type="INFO">
            <paragraph>
                Hyperlink target "nested" is not referenced.
        <system_message level="1" line="22" source="main.rst" type="INFO">
            <paragraph>
                Hyperlink target "after" is not referenced.
"#;
    assert_eq!(pseudoxml::to_string(&doc), expected);
}

/// docutils' `toc_backlinks`: where section titles link back to from a
/// table of contents, unless the `contents` directive's `backlinks` option
/// says. The expected titles are those of docutils' full publisher.
#[test]
fn toc_backlinks() {
    let titles = |src: &str, backlinks| {
        let mut opts = ParseOptions::default();
        opts.toc_backlinks = backlinks;
        let tree = pseudoxml::to_string(&parse(src, &opts).unwrap());
        tree.lines()
            .filter(|l| l.trim_start().starts_with("<title"))
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let src = ".. contents::\n\nA\n=\n\nB\n-\n";
    let to = |target| format!("<title> <title refid=\"{target}\"> <title refid=\"{target}\">");
    assert_eq!(titles(src, TocBacklinks::Top), to("contents"));
    assert_eq!(titles(src, TocBacklinks::None), "<title> <title> <title>");
    let src = ".. contents::\n   :backlinks: entry\n\nA\n=\n\nB\n-\n";
    assert_eq!(
        titles(src, TocBacklinks::Top),
        "<title> <title refid=\"toc-entry-1\"> <title refid=\"toc-entry-2\">"
    );
}

/// The localised names and labels of `language_code`; the expected output
/// is docutils' full publisher's for the same settings.
#[test]
fn language_code() {
    let mut opts = ParseOptions::default();
    opts.language_code = "de".into();
    let src = "\
:Autor: Ich
:Autoren: A; B, C
:Datum: heute
:Zusammenfassung: Kurz.

.. contents::

Abschnitt
=========

.. notiz:: Eine *Notiz* mit :sub:`tief` und :hochgestellt:`hoch`.

.. warning:: x
";
    let expected = "\
<document source=\"<string>\">
    <docinfo>
        <author>
            Ich
        <authors>
            <author>
                A
            <author>
                B, C
        <date>
            heute
    <topic classes=\"abstract\">
        <title>
            Zusammenfassung
        <paragraph>
            Kurz.
    <topic classes=\"contents\" ids=\"inhalt\" names=\"inhalt\">
        <title>
            Inhalt
        <bullet_list>
            <list_item>
                <paragraph>
                    <reference ids=\"toc-entry-1\" refid=\"abschnitt\">
                        Abschnitt
    <section ids=\"abschnitt\" names=\"abschnitt\">
        <title refid=\"toc-entry-1\">
            Abschnitt
        <note>
            <paragraph>
                Eine 
                <emphasis>
                    Notiz
                 mit 
                <subscript>
                    tief
                 und 
                <superscript>
                    hoch
                .
        <warning>
            <paragraph>
                x
";
    assert_eq!(tree(src, &opts), expected);

    // An unsupported language: English, with warnings.
    opts.language_code = "xx".into();
    let src = "\
:Author: Me

.. note:: x

.. contents::

Section
=======

:sub:`x`
";
    let expected = "\
<document source=\"<string>\">
    <docinfo>
        <author>
            Me
    <note>
        <paragraph>
            x
    <topic classes=\"contents\" ids=\"contents\" names=\"contents\">
        <title>
            Contents
        <bullet_list>
            <list_item>
                <paragraph>
                    <reference ids=\"toc-entry-1\" refid=\"section\">
                        Section
    <section ids=\"section\" names=\"section\">
        <title refid=\"toc-entry-1\">
            Section
        <paragraph>
            <subscript>
                x
    <section classes=\"system-messages\">
        <title>
            Docutils System Messages
        <system_message level=\"2\" source=\"<string>\" type=\"WARNING\">
            <paragraph>
                rST localisation for language \"xx\" not found.
        <system_message level=\"2\" line=\"4\" source=\"<string>\" type=\"WARNING\">
            <paragraph>
                Language \"xx\" not supported: Docutils-generated text will be in English.
";
    assert_eq!(tree(src, &opts), expected);
}

/// `syntax_highlight` `none` leaves code plain; with `short` (or `long`),
/// code in a language with a lexer is split into tokens, code in a language
/// Pygments does not know is reported (by the role only if the language was
/// given explicitly), and code in a language Pygments knows but rstx has no
/// lexer for stays plain. The expected tree is docutils' with Pygments.
#[test]
fn syntax_highlight() {
    let src = "\
.. code:: python

   print(\"hi\")

.. role:: py(code)
   :language: python

.. role:: xyz(code)
   :language: nolang

:code:`x` :py:`y` :xyz:`z`

.. code:: bash

   ls

.. code:: nolang

   z
";
    let mut opts = ParseOptions::default();
    opts.syntax_highlight = rstx::SyntaxHighlight::None;
    let plain = tree(src, &opts);
    assert!(!plain.contains("<inline") && !plain.contains("system_message"));

    opts.syntax_highlight = rstx::SyntaxHighlight::Short;
    let expected = "\
<document source=\"<string>\">
    <literal_block classes=\"code python\" xml:space=\"preserve\">
        <inline classes=\"nb\">
            print
        <inline classes=\"p\">
            (
        <inline classes=\"s2\">
            \"hi\"
        <inline classes=\"p\">
            )
    <paragraph>
        <literal classes=\"code\">
            x
         
        <literal classes=\"code py python\">
            <inline classes=\"n\">
                y
         
        <problematic ids=\"problematic-1\" refid=\"system-message-1\">
            :xyz:`z`
    <system_message backrefs=\"problematic-1\" ids=\"system-message-1\" level=\"2\" line=\"12\" source=\"<string>\" type=\"WARNING\">
        <paragraph>
            Cannot analyze code. No Pygments lexer found for \"nolang\".
    <literal_block classes=\"code bash\" xml:space=\"preserve\">
        ls
    <system_message level=\"2\" line=\"17\" source=\"<string>\" type=\"WARNING\">
        <paragraph>
            Cannot analyze code. No Pygments lexer found for \"nolang\".
        <literal_block xml:space=\"preserve\">
            .. code:: nolang
            
               z
";
    assert_eq!(tree(src, &opts), expected);
}

#[test]
fn trim_footnote_reference_space() {
    let src = "Text [1]_ and   [#]_, [CIT]_ and *e* [*]_.\n";
    let mut opts = ParseOptions::default();
    opts.apply_transforms = false;
    opts.trim_footnote_reference_space = true;
    // Only the space before footnote references goes, not that before
    // citation references.
    let expected = "\
<document source=\"<string>\">
    <paragraph>
        Text
        <footnote_reference ids=\"footnote-reference-1\" refname=\"1\">
            1
         and
        <footnote_reference auto=\"1\" ids=\"footnote-reference-2\">
        , 
        <citation_reference ids=\"citation-reference-1\" refname=\"cit\">
            CIT
         and 
        <emphasis>
            e
        <footnote_reference auto=\"*\" ids=\"footnote-reference-3\">
        .
";
    assert_eq!(tree(src, &opts), expected);
}

/// Inline nodes have the spans of their source.
#[test]
fn inline_spans() {
    let src = "- An *item* with ``code``\n  and a link_.\n\n.. _link: https://example.org\n";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let mut spans = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        let node = doc.get(id).unwrap();
        if matches!(
            node.kind(),
            rstx::NodeKind::Emphasis | rstx::NodeKind::Literal | rstx::NodeKind::Reference
        ) {
            let span = node.span();
            spans.push(&src[span.start..span.end]);
        }
        stack.extend(doc.children(id));
    }
    spans.sort_unstable();
    assert_eq!(spans, ["*item*", "``code``", "link_"]);
}

/// The paragraphs of table cells have the spans of their columns, also
/// after wide characters.
#[test]
fn table_cell_spans() {
    let src = "\
+-----+--------+
| 0   | 0      |
| *a* | \u{4e00} *b* |
+-----+--------+

===  ===
0    0
===  ===
";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let mut spans = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        let node = doc.get(id).unwrap();
        if matches!(
            node.kind(),
            rstx::NodeKind::Paragraph | rstx::NodeKind::Emphasis
        ) {
            spans.push((node.span().start, node.span().end));
        }
        stack.extend(doc.children(id));
    }
    spans.sort_unstable();
    let at = |line: usize, byte: usize| {
        src.split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>()
            + byte
    };
    assert_eq!(
        spans,
        [
            (at(1, 2), at(2, 5)),
            (at(1, 8), at(2, 15)),
            (at(2, 2), at(2, 5)),
            (at(2, 12), at(2, 15)),
            (at(6, 0), at(6, 1)),
            (at(6, 5), at(6, 6)),
        ]
    );
}

/// The cells of CSV tables have the spans of their fields, also those of
/// the `header` option.
#[test]
fn csv_cell_spans() {
    let src = "\
.. csv-table::
   :header: \"One\", Two

   \"a, b\", c
   d, *e*
";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let mut texts = Vec::new();
    let mut stack = vec![doc.root()];
    while let Some(id) = stack.pop() {
        let node = doc.get(id).unwrap();
        if let Some(text) = node.text() {
            texts.push((
                node.span().start,
                text,
                &src[node.span().start..node.span().end],
            ));
        }
        stack.extend(doc.children(id));
    }
    texts.sort_unstable();
    let texts: Vec<(&str, &str)> = texts.into_iter().map(|(_, t, s)| (t, s)).collect();
    assert_eq!(
        texts,
        [
            ("One", "One"),
            ("Two", "Two"),
            ("a, b", "a, b"),
            ("c", "c"),
            ("d", "d"),
            // The text of an inline element has its span.
            ("e", "*e*"),
        ]
    );
}

#[test]
fn auto_id_prefix() {
    // The full pipeline, as docutils' publisher.
    let src = "\
Title
=====

A
-

Text [#]_ and [*]_.

A
-

.. [#] One.
.. [*] Two.
";
    let mut opts = ParseOptions::default();
    "id".clone_into(&mut opts.auto_id_prefix);
    assert_eq!(
        tree(src, &opts),
        "\
<document ids=\"title\" names=\"title\" source=\"<string>\" title=\"Title\">
    <title>
        Title
    <section dupnames=\"a\" ids=\"a\">
        <title>
            A
        <paragraph>
            Text \n            <footnote_reference auto=\"1\" ids=\"id1\" refid=\"id4\">
                1
             and \n            <footnote_reference auto=\"*\" ids=\"id2\" refid=\"id5\">
                *
            .
    <section dupnames=\"a\" ids=\"id3\">
        <title>
            A
        <footnote auto=\"1\" backrefs=\"id1\" ids=\"id4\" names=\"1\">
            <label>
                1
            <paragraph>
                One.
        <footnote auto=\"*\" backrefs=\"id2\" ids=\"id5\">
            <label>
                *
            <paragraph>
                Two.
"
    );
    "x%".clone_into(&mut opts.auto_id_prefix);
    let out = tree(src, &opts);
    assert!(out.contains(
        "<footnote_reference auto=\"1\" ids=\"xfootnote-reference-1\" refid=\"xfootnote-1\">"
    ));
    assert!(out.contains("<section dupnames=\"a\" ids=\"a-1\">"));
}
