// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Markdown writer on a document with most kinds of elements, in both
//! flavors. `scripts/check_markdown.py` checks the escaping on the
//! conformance corpora with `cmark`.

#![allow(clippy::unwrap_used)]

use rstx::markdown::{Flavor, MarkdownOptions, convert};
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
fn gfm() {
    let doc = parse(SRC, &ParseOptions::default()).unwrap();
    let markdown = convert(&doc, &MarkdownOptions::default());
    let expected = "\
# Title

**Author:** Me

**Version:** 1.0

Intro with *emphasis*, **strong**, `code`, a [link](https://example.org),
<https://example.org>, and a footnote [^n] plus 1. at a line start
\\- or a dash.

## Section

- item one
- item two
  - nested

1. first
2. second

**term**

definition

**field:** value

> [!NOTE]
> Be careful.

```python
print(\"hi\")
```

```pycon
>>> 1 + 1
2
```

line one\\
line two

| A | B |
| --- | --- |
| 1 | 2 |

[^n]: The footnote.

### Sub

![A picture](pic.png)

Text with $`x^2`$ and *a|b*.
";
    assert_eq!(markdown.text, expected);
    assert!(markdown.losses.is_empty(), "{:?}", markdown.losses);
}

#[test]
fn commonmark() {
    let doc = parse(SRC, &ParseOptions::default()).unwrap();
    let mut opts = MarkdownOptions::default();
    opts.flavor = Flavor::CommonMark;
    let markdown = convert(&doc, &opts);
    let expected = "\
# Title

**Author:** Me

**Version:** 1.0

Intro with *emphasis*, **strong**, `code`, a [link](https://example.org),
<https://example.org>, and a footnote [\\[1\\]](#n) plus 1. at a line start
\\- or a dash.

## Section

- item one
- item two
  - nested

1. first
2. second

**term**

definition

**field:** value

> **Note**
>
> Be careful.

```python
print(\"hi\")
```

```pycon
>>> 1 + 1
2
```

line one\\
line two

<table>
<thead>
<tr><th class=\"head\"><p>A</p></th>
<th class=\"head\"><p>B</p></th>
</tr>
</thead>
<tbody>
<tr><td><p>1</p></td>
<td><p>2</p></td>
</tr>
</tbody>
</table>

<a id=\"n\"></a>\\[1\\] The footnote.

### Sub

![A picture](pic.png)

Text with `x^2` and *a|b*.
";
    assert_eq!(markdown.text, expected);
    let losses: Vec<&str> = markdown.losses.iter().map(|l| l.message.as_str()).collect();
    assert_eq!(
        losses,
        [
            "table written as HTML",
            "footnote written as a paragraph",
            "inline math has no CommonMark syntax"
        ]
    );
}

#[test]
fn losses_become_warnings() {
    let converted = rstx::convert(
        ".. image:: x.png\n   :width: 10px\n",
        rstx::Format::Markdown,
        &ParseOptions::default(),
    )
    .unwrap();
    assert_eq!(converted.output, "![](x.png)\n");
    assert_eq!(converted.diagnostics.len(), 1);
    assert_eq!(converted.diagnostics[0].level, rstx::Level::Warning);
}

const MYST_SRC: &str = "\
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

.. _ref-target:

See `the target`_ and ref-target_ and :sub:`low`.

.. _the target:

.. figure:: fig.png
   :width: 200px
   :alt: Fig

   The caption.

.. topic:: A topic

   Topic text.

.. epigraph::

   Words.

   -- Someone

.. list-table:: Things
   :header-rows: 1

   * - A
     - B
   * - - x
       - y
     - text

.. math::
   :name: eq1

   a + b

.. container:: box

   Boxed.

.. admonition:: Custom

   Custom text.

.. comment here
";

#[test]
fn myst() {
    let doc = parse(MYST_SRC, &ParseOptions::default()).unwrap();
    let mut opts = MarkdownOptions::default();
    opts.flavor = Flavor::Myst;
    let markdown = convert(&doc, &opts);
    let expected = "\
# Title

**Author:** Me

**Version:** 1.0

Intro with *emphasis*, **strong**, `code`, a [link](https://example.org),
<https://example.org>, and a footnote [^n] plus 1. at a line start
\\- or a dash.

## Section

- item one
- item two
  - nested

1. first
2. second

term
: definition

:field: value

```{note}
Be careful.
```

```python
print(\"hi\")
```

```pycon
>>> 1 + 1
2
```

```{line-block}
line one
line two
```

| A | B |
| --- | --- |
| 1 | 2 |

[^n]: The footnote.

### Sub

```{image} pic.png
:alt: A picture
```

Text with {math}`x^2` and *a|b*.

(ref-target)=

See [the target](#the-target) and [ref-target](#ref-target) and {sub}`low`.

(the-target)=

```{figure} fig.png
:alt: Fig
:width: 200px

The caption.
```

```{topic} A topic
Topic text.
```

```{epigraph}
Words.

-- Someone
```

```{list-table} Things
:header-rows: 1

* - A
  - B
* - - x
    - y
  - text
```

```{math}
:label: eq1

a + b
```

```{container} box
Boxed.
```

```{admonition} Custom
Custom text.
```

% comment here
";
    assert_eq!(markdown.text, expected);
    assert!(markdown.losses.is_empty(), "{:?}", markdown.losses);
}

/// A table with spanning cells keeps its source in MyST, dedented.
#[test]
fn myst_eval_rst() {
    let src = "\
- item

  +---+---+
  | spans |
  +---+---+
  | a | b |
  +---+---+
";
    let doc = parse(src, &ParseOptions::default()).unwrap();
    let mut opts = MarkdownOptions::default();
    opts.flavor = Flavor::Myst;
    let expected = "\
- item

  ```{eval-rst}
  +---+---+
  | spans |
  +---+---+
  | a | b |
  +---+---+
  ```
";
    assert_eq!(convert(&doc, &opts).text, expected);
}
