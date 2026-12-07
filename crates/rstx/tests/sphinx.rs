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

#[test]
fn unknown_directives_are_kept() {
    let src = "\
.. mermaid:: graph TD
   :caption: A graph
   :zoom:

   A --> B

Text.
";
    let doc = parse(src);
    assert_eq!(
        rstx::pseudoxml::to_string(&doc),
        "\
<document source=\"<string>\">
    <generic arguments=\"graph TD\" directive=\"mermaid\" option:caption=\"A graph\" option:zoom=\"\">
        <literal_block language=\"none\" linenos=\"0\" xml:space=\"preserve\">
            A --> B
    <paragraph>
        Text.
"
    );
    let levels: Vec<_> = doc.diagnostics().iter().map(|d| d.level).collect();
    // docutils' message about the lookup, and the subset's.
    assert_eq!(levels, [rstx::Level::Info, rstx::Level::Info]);
    assert_eq!(
        doc.diagnostics()[1].message,
        "Unknown directive type \"mermaid\"; kept as it is."
    );
    assert_eq!(
        markdown(src, Flavor::Myst),
        "```{mermaid} graph TD\n:caption: A graph\n:zoom:\n\nA --> B\n```\n\nText.\n"
    );
}

/// Knows a label and a function of another document.
struct Project;

impl rstx::XrefResolver for Project {
    fn resolve(&self, request: &rstx::XrefRequest<'_>) -> Option<rstx::Xref> {
        match (request.domain, request.kind, request.target) {
            ("std", "ref", "elsewhere") => {
                Some(rstx::Xref::with_title("other.html#elsewhere", "Elsewhere"))
            }
            ("py", "func", "pkg.f") => Some(rstx::Xref::new("api.html#pkg.f")),
            _ => None,
        }
    }
}

#[test]
fn the_host_resolves_references_to_elsewhere() {
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    let mut host = rstx::Host::default();
    host.xrefs = Some(&Project);
    let src = ":ref:`elsewhere`, :ref:`Mine <elsewhere>`, :func:`pkg.f` and :ref:`missing`.\n";
    let doc = rstx::parse_with(src, &opts, &host).unwrap();
    assert_eq!(
        rstx::pseudoxml::to_string(&doc),
        "\
<document source=\"<string>\">
    <paragraph>
        <reference internal=\"0\" refuri=\"other.html#elsewhere\">
            <inline classes=\"xref std std-ref\">
                Elsewhere
        , \n        <reference internal=\"0\" refuri=\"other.html#elsewhere\">
            <inline classes=\"xref std std-ref\">
                Mine
        , \n        <reference internal=\"0\" refuri=\"api.html#pkg.f\">
            <literal classes=\"xref py py-func\">
                pkg.f()
         and \n        <inline classes=\"xref std std-ref\">
            missing
        .
"
    );
    let messages: Vec<&str> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(messages, ["undefined label: 'missing'"]);
    let html = rstx::html::to_string(&doc, &rstx::html::HtmlOptions::default());
    assert!(html.contains("<a class=\"reference external\" href=\"api.html#pkg.f\">"));
}

#[test]
fn unknown_roles_are_kept() {
    let doc = parse("See :issue:`12` and :gh:`34`.\n");
    assert_eq!(
        rstx::pseudoxml::to_string(&doc),
        "\
<document source=\"<string>\">
    <paragraph>
        See \n        <inline role=\"issue\">
            12
         and \n        <inline role=\"gh\">
            34
        .
"
    );
    let messages: Vec<&str> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(messages.len(), 4, "{messages:?}");
    assert_eq!(
        messages[1],
        "Unknown interpreted text role \"issue\"; kept as it is."
    );
    assert_eq!(
        markdown("See :issue:`12`.\n", Flavor::Myst),
        "See {issue}`12`.\n"
    );
}
