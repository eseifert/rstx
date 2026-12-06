// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The plain text writer on a document with most kinds of elements.

#![allow(clippy::unwrap_used)]

use rstx::{ParseOptions, parse};

const SRC: &str = "\
=======
 Title
=======

:Author: Me
:Version: 1.0

Intro with *emphasis*, **strong**, ``code``, a `link <https://example.org>`_,
https://example.org, and a footnote [#n]_ plus 1. at a line start
- or a dash.

Section
=======

- item one
- item two

  - nested

1. first
2. second

term
   definition

:field: value

.. note:: Be careful.

.. code:: python

   print(\"hi\")

>>> 1 + 1
2

| line one
| line two

====  ====
A     B
====  ====
1     2
====  ====

.. [#n] The footnote.

Sub
---

.. image:: pic.png
   :alt: A picture

Text with :math:`x^2` and *a|b*.
";

#[test]
fn plain_text() {
    let doc = parse(SRC, &ParseOptions::default()).unwrap();
    let expected = "\
Title

Author: Me
Version: 1.0

Intro with emphasis, strong, code, a link,
https://example.org, and a footnote 1 plus 1. at a line start
- or a dash.

Section

- item one
- item two
  - nested

1. first
2. second

term
    definition

field:
    value

Note:
    Be careful.

    print(\"hi\")

    >>> 1 + 1
    2

line one
line two

A | B
1 | 2

[1] The footnote.

Sub

A picture

Text with x^2 and a|b.
";
    assert_eq!(rstx::text::to_string(&doc), expected);
}
