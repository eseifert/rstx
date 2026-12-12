// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Manual pages from untrusted documents. The conformance corpora check the
//! writer against docutils' manpage writer.

#![allow(clippy::unwrap_used)]

use rstx::{Format, ParseOptions, convert};

/// The control lines of `page` that start a request named `name`.
fn requests<'a>(page: &'a str, name: &str) -> Vec<&'a str> {
    page.lines()
        .filter(|line| {
            line.strip_prefix(['.', '\''])
                .is_some_and(|rest| rest.split_whitespace().next() == Some(name))
        })
        .collect()
}

#[test]
fn text_never_becomes_requests_or_escapes() {
    // Where docutils' writer writes text as it is: the title (in `.TH` and
    // the Name line), bibliographic fields, section titles, and the lines
    // of text outside paragraphs. `.so FILE` there made man-db's `man`
    // read the file into the page.
    let src = "\
.so /etc/passwd
===============

:Version: 1
  .so /etc/passwd
:Copyright: x
  .so /etc/passwd
:Address: x
  .so /etc/passwd
:Author: x
  .so /etc/passwd
:Custom: x
  .so /etc/passwd
:.so /etc/passwd: x

Home \\\\V[HOME]
---------------

.. rubric:: x
  .so /etc/passwd
";
    let page = convert(src, Format::Man, &ParseOptions::default())
        .unwrap()
        .output;
    assert_eq!(requests(&page, "so"), Vec::<&str>::new(), "{page}");
    assert!(page.contains(".SH Home \\eV[HOME]\n"), "{page}");
    assert!(page.contains(".SH Name\n\\&.so /etc/passwd \\- "), "{page}");
    assert!(!page.contains("\\V"), "{page}");
}
