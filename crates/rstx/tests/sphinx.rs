// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The writers' output for the Sphinx subset's elements (the document
//! trees and HTML are checked against Sphinx in the conformance corpus).

#![allow(clippy::unwrap_used)]

use rstx::markdown::{Flavor, MarkdownOptions};

fn parse(src: &str) -> rstx::Document {
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    rstx::parse(src, &opts).unwrap()
}

fn markdown(src: &str, flavor: Flavor) -> String {
    let mut opts = MarkdownOptions::default();
    opts.flavor = flavor;
    rstx::markdown::to_string(&parse(src), &opts)
}

const SRC: &str = "\
.. versionadded:: 1.2 Some *text*.

   More.

.. versionchanged:: 2.0

.. seealso:: Other things.

.. centered:: In the *middle*
";

#[test]
fn gfm_shows_labels_and_titles() {
    assert_eq!(
        markdown(SRC, Flavor::Gfm),
        "\
Added in version 1.2: Some *text*.

More.

Changed in version 2.0.

> **See also**
>
> Other things.

**In the *middle***
"
    );
}

#[test]
fn myst_writes_sphinx_directives() {
    assert_eq!(
        markdown(SRC, Flavor::Myst),
        "\
```{versionadded} 1.2
Some *text*.

More.
```

```{versionchanged} 2.0
```

```{seealso}
Other things.
```

**In the *middle***
"
    );
}

#[test]
fn text_shows_labels_and_titles() {
    assert_eq!(
        rstx::text::to_string(&parse(SRC)),
        "\
Added in version 1.2: Some text.

More.

Changed in version 2.0.

See also

Other things.

In the middle
"
    );
}

#[test]
fn markdown_fences_have_the_language() {
    let src = "\
.. code-block:: python

   print(1)

.. code-block::

   default

.. highlight:: c

Literal::

   int x;
";
    assert_eq!(
        markdown(src, Flavor::Gfm),
        "```python\nprint(1)\n```\n\n```\ndefault\n```\n\nLiteral:\n\n```c\nint x;\n```\n"
    );
}
