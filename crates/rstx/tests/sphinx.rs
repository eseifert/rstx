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
    <generic arguments=\"graph TD\" directive=\"mermaid\" option-caption=\"A graph\" option-zoom=\"\">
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

#[test]
fn system_messages_stay_with_keep_warnings() {
    let src = "Text with `a broken\n";
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    // As Sphinx does, the subset removes the message from the tree, but
    // not the `problematic` node that refers to it.
    let removed = rstx::parse(src, &opts).unwrap();
    let tree = rstx::pseudoxml::to_string(&removed);
    assert!(tree.contains("<problematic"), "{tree}");
    assert!(!tree.contains("<system_message"), "{tree}");
    assert_eq!(removed.diagnostics().len(), 1);

    opts.keep_warnings = true;
    let kept = rstx::parse(src, &opts).unwrap();
    let tree = rstx::pseudoxml::to_string(&kept);
    assert!(tree.contains("<system_message"), "{tree}");
    assert_eq!(kept.diagnostics(), removed.diagnostics());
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

#[test]
fn objects_are_described_and_referred_to() {
    let src = "\
.. py:module:: pkg

.. py:function:: func(a, b=1) -> int
                 func2()

   Does *things*.

.. class:: Thing(x)

   .. method:: run()

See :py:func:`pkg.func`, :func:`func`, :meth:`Thing.run`, :class:`Thing`,
:c:func:`c_func` and :func:`missing`.

.. c:function:: int c_func(int a)
";
    let doc = parse(src);
    let tree = rstx::pseudoxml::to_string(&doc);
    assert!(
        tree.contains("fullname=\"Thing.run\" ids=\"pkg.Thing.run\" module=\"pkg\">"),
        "{tree}"
    );
    let html = rstx::html::parts(&doc, &rstx::html::HtmlOptions::default()).body;
    for expected in [
        "<dl class=\"py function\" id=\"module-pkg\">\n<dt class=\"sig sig-object py\" id=\"pkg.func\">\n<span class=\"sig-prename descclassname\">pkg.</span><span class=\"sig-name descname\">func</span><span class=\"sig-paren\">(</span><em class=\"sig-param\"><span class=\"n\">a</span></em>, <em class=\"sig-param\"><span class=\"n\">b</span><span class=\"o\">=</span><span class=\"default_value\">1</span></em><span class=\"sig-paren\">)</span>",
        "<a class=\"reference internal\" href=\"#pkg.func\" title=\"pkg.func\"><span class=\"xref py py-func docutils literal\">func()</span></a>",
        "href=\"#pkg.Thing.run\"",
        "href=\"#pkg.Thing\"",
        "href=\"#c.c_func\"",
    ] {
        assert!(html.contains(expected), "{expected}\n{html}");
    }
    // An unknown object is not a reference and, as in Sphinx, no warning.
    assert!(html.contains("<span class=\"xref py py-func docutils literal\">missing()</span>"));
}

#[test]
fn today_is_the_date_of_the_options() {
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    let src = "Built |today|.\n";
    let doc = rstx::parse(src, &opts).unwrap();
    // Without a date, as without the Sphinx subset, an error.
    assert!(rstx::pseudoxml::to_string(&doc).contains("<problematic"));
    opts.date = Some(1_796_601_600); // 2026-12-07
    let doc = rstx::parse(src, &opts).unwrap();
    assert!(rstx::text::to_string(&doc).contains("Built Dec 07, 2026."));
}

/// Knows the document `intro`.
struct Docs;

impl rstx::XrefResolver for Docs {
    fn resolve(&self, request: &rstx::XrefRequest<'_>) -> Option<rstx::Xref> {
        (request.domain == "std" && request.kind == "doc" && request.target == "intro")
            .then(|| rstx::Xref::with_title("intro.html", "Introduction"))
    }
}

#[test]
fn toctrees_list_the_documents_the_host_knows() {
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    let mut host = rstx::Host::default();
    host.xrefs = Some(&Docs);
    let src = ".. toctree::\n\n   intro\n   Start <intro.rst>\n   missing\n";
    let doc = rstx::parse_with(src, &opts, &host).unwrap();
    let html = rstx::html::parts(&doc, &rstx::html::HtmlOptions::default()).body;
    assert!(html.contains("<li class=\"toctree-l1\"><a class=\"reference internal\" href=\"intro.html\">Introduction</a></li>"), "{html}");
    assert!(html.contains(">Start</a>"), "{html}");
    let messages: Vec<&str> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["toctree contains reference to nonexisting document 'missing'"]
    );
}

#[test]
fn c_objects_are_in_their_namespaces() {
    let doc = parse(
        "\
.. c:function:: int f(void)

.. c:namespace:: ns

.. c:function:: int g(void)

.. c:namespace-push:: inner

.. c:struct:: s

.. c:namespace-pop::

.. c:var:: int v

.. c:namespace-pop::

.. c:namespace-pop::

.. c:macro:: M

.. c:namespace:: ns2

.. c:namespace:: NULL

.. c:macro:: N

See :c:func:`f`, :c:func:`ns.g`, :c:struct:`ns.inner.s`, :c:expr:`a + b` and :c:texpr:`int *`.
",
    );
    let tree = rstx::pseudoxml::to_string(&doc);
    for id in ["c.f", "c.ns.g", "c.ns.inner.s", "c.ns.v", "c.M", "c.N"] {
        assert!(tree.contains(&format!("ids=\"{id}\"")), "{id}: {tree}");
    }
    for refid in ["c.f", "c.ns.g", "c.ns.inner.s"] {
        assert!(
            tree.contains(&format!("refid=\"{refid}\"")),
            "{refid}: {tree}"
        );
    }
    assert!(
        tree.contains(
            "<desc_inline classes=\"c-expr sig sig-inline c\" domain=\"c\">\n            a + b"
        ),
        "{tree}"
    );
    assert!(
        tree.contains("<desc_inline classes=\"c-texpr sig sig-inline c\" domain=\"c\">"),
        "{tree}"
    );
    let warnings: Vec<_> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        warnings,
        ["C namespace pop on empty stack. Defaulting to global scope."]
    );
    let html = rstx::html::to_string(&doc, &rstx::html::HtmlOptions::default());
    assert!(
        html.contains("<span class=\"c-expr sig sig-inline c\">a + b</span>"),
        "{html}"
    );
}

/// C objects: index entries, members nested in structures and
/// enumerations (an enumerator is a name of the enumeration's scope too),
/// entries of tables of contents and doc fields, as Sphinx's.
#[test]
fn c_objects_have_members_and_fields() {
    let doc = parse(
        "\
.. c:function:: int c_func(int a)

   :param a: The value.
   :type a: int
   :retval 0: Success.
   :returns: The result.

.. c:struct:: s

   .. c:member:: int m

.. c:enum:: color

   .. c:enumerator:: RED

.. c:macro:: MAX(a, b)

See :c:member:`s.m`, :c:enumerator:`color.RED` and :c:enumerator:`RED`.
",
    );
    let tree = rstx::pseudoxml::to_string(&doc);
    for expected in [
        "<index entries=\"['single',\\ 'c_func\\ (C\\ function)',\\ 'c.c_func',\\ '',\\ None]\">",
        "<desc_signature _toc_name=\"c_func()\" _toc_parts=\"c_func\" classes=\"sig sig-object c\" ids=\"c.c_func\">",
        "<index entries=\"['single',\\ 's.m\\ (C\\ member)',\\ 'c.s.m',\\ '',\\ None]\">",
        "<desc_signature _toc_name=\"m\" _toc_parts=\"s m\" classes=\"sig sig-object c\" ids=\"c.s.m\">",
        "_toc_name=\"MAX()\"",
        "<inline>\n                                        <desc_inline classes=\"c-expr sig sig-inline c\" domain=\"c\">\n                                            int",
        "Return values",
        "<reference internal=\"1\" refid=\"c.s.m\" reftitle=\"s.m\">",
        "<reference internal=\"1\" refid=\"c.color.RED\" reftitle=\"color.RED\">",
        "<reference internal=\"1\" refid=\"c.color.RED\" reftitle=\"RED\">",
    ] {
        assert!(tree.contains(expected), "{expected}: {tree}");
    }
}

/// C++ objects, with their signatures as text: the index entries, ids
/// (Sphinx's for names; functions with parameters differ), entries of
/// tables of contents and references are Sphinx's.
#[test]
fn cpp_objects_are_in_their_scopes() {
    let doc = parse(
        "\
.. cpp:namespace:: ns

.. cpp:class:: template<typename T> Foo : public Base<T>

   .. cpp:function:: void run(int a) const

   .. cpp:member:: int size

.. cpp:function:: int f()

.. cpp:enum-class:: Color

   .. cpp:enumerator:: Red

.. cpp:namespace-push:: inner

.. cpp:type:: using Id = int

.. cpp:namespace-pop::

.. cpp:class:: Foo

See :cpp:class:`Foo`, :cpp:func:`Foo::run`, :cpp:func:`~ns::f`, :cpp:enumerator:`Color::Red`,
:cpp:type:`inner::Id`, :cpp:any:`Foo`, :cpp:func:`missing` and :cpp:expr:`a + b`.
",
    );
    let tree = rstx::pseudoxml::to_string(&doc);
    for expected in [
        "<index entries=\"['single',\\ 'ns::Foo\\ (C++\\ class)',\\ '_CPPv4N2ns3FooE',\\ '',\\ None]\">",
        "_toc_name=\"Foo::run()\" _toc_parts=\"ns Foo run\" classes=\"sig sig-object cpp\" ids=\"_CPPv4N2ns3Foo3runE\"",
        "ids=\"_CPPv4N2ns1fEv\"",
        "'ns::Color::Red\\ (C++\\ enumerator)'",
        "ids=\"_CPPv4N2ns5inner2IdE\"",
        "<reference internal=\"1\" refid=\"_CPPv4N2ns3FooE\" reftitle=\"ns::Foo\">",
        "<reference internal=\"1\" refid=\"_CPPv4N2ns3Foo3runE\" reftitle=\"ns::Foo::run\">",
        "<reference internal=\"1\" refid=\"_CPPv4N2ns1fEv\" reftitle=\"ns::f\">\n            <literal classes=\"xref cpp cpp-func\">\n                f()",
        "refid=\"_CPPv4N2ns5Color3RedE\"",
        "refid=\"_CPPv4N2ns5inner2IdE\"",
        "<literal classes=\"xref cpp cpp-func\">\n            missing()",
        "<desc_inline classes=\"cpp-expr sig sig-inline cpp\" domain=\"cpp\">",
    ] {
        assert!(tree.contains(expected), "{expected}: {tree}");
    }
    let warnings: Vec<_> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        warnings,
        [
            "Duplicate C++ declaration, also defined in this document.\nDeclaration is '.. \
             cpp:class:: Foo'."
        ]
    );
}

#[test]
fn module_content_follows_its_target() {
    let tree = rstx::pseudoxml::to_string(&parse(".. py:module:: m\n\n   About *m*.\n\nAfter.\n"));
    let target = tree.find("<target ismod=\"1\"").unwrap();
    let about = tree.find("About").unwrap();
    let after = tree.find("After.").unwrap();
    assert!(target < about && about < after, "{tree}");
    // The paragraph is in the document itself.
    assert!(
        tree.contains("\n    <paragraph ids=\"module-m\">\n        About "),
        "{tree}"
    );
}

#[test]
fn the_default_role_can_be_set() {
    let parse_with = |role: &str, src: &str| {
        let mut opts = rstx::ParseOptions::default();
        opts.dialect = rstx::Dialect::SphinxSubset;
        opts.default_role = Some(role.to_owned());
        rstx::parse(src, &opts).unwrap()
    };
    let tree = |doc: &rstx::Document| rstx::pseudoxml::to_string(doc);
    let doc = parse_with("literal", "A `b`.\n\n.. default-role::\n\nA `c`.\n");
    let out = tree(&doc);
    assert!(out.contains("<literal>\n            b"), "{out}");
    // The directive restores docutils' default.
    assert!(out.contains("<title_reference>\n            c"), "{out}");
    // Roles of the Sphinx subset, in English.
    let out = tree(&parse_with("py:obj", "See `os.path`.\n"));
    assert!(
        out.contains("<literal classes=\"xref py py-obj\">"),
        "{out}"
    );
    let doc = parse_with("nonsense", "A `b`.\n");
    let messages: Vec<_> = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(messages, ["default role nonsense not found"]);
    assert!(tree(&doc).contains("<title_reference>"));
}

/// The body of the Sphinx-flavoured HTML of `src`, parsed with
/// `syntax_highlight` `highlight`, and the messages of the diagnostics.
fn highlighted(src: &str, highlight: rstx::SyntaxHighlight) -> (String, Vec<String>) {
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts.syntax_highlight = highlight;
    let doc = rstx::parse(src, &opts).unwrap();
    let mut html_opts = rstx::html::HtmlOptions::default();
    html_opts.flavor = rstx::html::HtmlFlavor::Sphinx;
    let body = rstx::html::parts(&doc, &html_opts).body;
    let messages = doc
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    (body, messages)
}

/// Checks the HTML of `src` with `syntax_highlight` `short` (and `long`,
/// which writes the same short classes, as Sphinx does) and `none`, and
/// that only highlighting reports `warnings`. The expected highlighted HTML
/// is Sphinx's (`tests/corpus/sphinx/highlight.html` has more), the plain
/// HTML what rstx wrote before it highlighted Sphinx's code.
fn check_highlighting(src: &str, short: &str, none: &str, warnings: &[&str]) {
    let (html, messages) = highlighted(src, rstx::SyntaxHighlight::Short);
    assert_eq!(html, short, "short: {src}");
    assert_eq!(messages, warnings, "short: {src}");
    let (html, messages) = highlighted(src, rstx::SyntaxHighlight::Long);
    assert_eq!(html, short, "long: {src}");
    assert_eq!(messages, warnings, "long: {src}");
    let (html, messages) = highlighted(src, rstx::SyntaxHighlight::None);
    assert_eq!(html, none, "none: {src}");
    assert_eq!(messages, Vec::<String>::new(), "none: {src}");
}

#[test]
fn code_blocks_are_highlighted_as_sphinx_highlights_them() {
    check_highlighting(
        ".. code-block:: python\n\n   import os\n   x = \"<a>\"\n",
        "\
<div class=\"highlight-python notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"kn\">import</span><span class=\"w\"> </span><span class=\"nn\">os</span>
<span class=\"n\">x</span> <span class=\"o\">=</span> <span class=\"s2\">\"&lt;a&gt;\"</span>
</pre></div>
</div>
",
        "\
<div class=\"highlight-python notranslate\"><div class=\"highlight\"><pre><span></span>import os
x = \"&lt;a&gt;\"
</pre></div>
</div>
",
        &[],
    );
    // Sphinx's `code` directive; a string over lines is closed at the end
    // of each line and opened again.
    check_highlighting(
        ".. code:: rust\n\n   let s = \"a\n   b\";\n",
        "\
<div class=\"highlight-rust notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"kd\">let</span><span class=\"w\"> </span><span class=\"n\">s</span><span class=\"w\"> </span><span class=\"o\">=</span><span class=\"w\"> </span><span class=\"s\">\"a</span>
<span class=\"s\">b\"</span><span class=\"p\">;</span>
</pre></div>
</div>
",
        "\
<div class=\"highlight-rust notranslate\"><div class=\"highlight\"><pre><span></span>let s = \"a
b\";
</pre></div>
</div>
",
        &[],
    );
    // Line numbers and emphasised lines, with a comment over lines.
    check_highlighting(
        ".. sourcecode:: c\n   :linenos:\n   :emphasize-lines: 2-3\n\n   /* a comment\n      over lines */\n   int x = 1;\n",
        "\
<div class=\"highlight-c notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"linenos\">1</span><span class=\"cm\">/* a comment</span>
<span class=\"hll\"><span class=\"linenos\">2</span><span class=\"cm\">   over lines */</span>
</span><span class=\"hll\"><span class=\"linenos\">3</span><span class=\"kt\">int</span><span class=\"w\"> </span><span class=\"n\">x</span><span class=\"w\"> </span><span class=\"o\">=</span><span class=\"w\"> </span><span class=\"mi\">1</span><span class=\"p\">;</span>
</span></pre></div>
</div>
",
        "\
<div class=\"highlight-c notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"linenos\">1</span>/* a comment
<span class=\"hll\"><span class=\"linenos\">2</span>   over lines */
</span><span class=\"hll\"><span class=\"linenos\">3</span>int x = 1;
</span></pre></div>
</div>
",
        &[],
    );
}

#[test]
fn languages_resolve_as_in_sphinx() {
    // The language of the `highlight` directive.
    check_highlighting(
        ".. highlight:: bash\n\n::\n\n   echo \"$HOME\"\n",
        "\
<div class=\"highlight-bash notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"nb\">echo</span><span class=\"w\"> </span><span class=\"s2\">\"</span><span class=\"nv\">$HOME</span><span class=\"s2\">\"</span>
</pre></div>
</div>
",
        "\
<div class=\"highlight-bash notranslate\"><div class=\"highlight\"><pre><span></span>echo \"$HOME\"
</pre></div>
</div>
",
        &[],
    );
    // `default` (Sphinx's `highlight_language`) is Python, or a Python
    // session; code that is not Python stays plain, without a warning.
    check_highlighting(
        "::\n\n   >>> print(1)\n   1\n\n::\n\n   $ ls\n",
        "\
<div class=\"highlight-default notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"gp\">&gt;&gt;&gt; </span><span class=\"nb\">print</span><span class=\"p\">(</span><span class=\"mi\">1</span><span class=\"p\">)</span>
<span class=\"go\">1</span>
</pre></div>
</div>
<div class=\"highlight-default notranslate\"><div class=\"highlight\"><pre><span></span>$ ls
</pre></div>
</div>
",
        "\
<div class=\"highlight-default notranslate\"><div class=\"highlight\"><pre><span></span>&gt;&gt;&gt; print(1)
1
</pre></div>
</div>
<div class=\"highlight-default notranslate\"><div class=\"highlight\"><pre><span></span>$ ls
</pre></div>
</div>
",
        &[],
    );
    // `none` and unknown languages stay plain; Sphinx warns about the
    // latter.
    let plain = "\
<div class=\"highlight-none notranslate\"><div class=\"highlight\"><pre><span></span>import &lt;os&gt;
</pre></div>
</div>
<div class=\"highlight-nolang notranslate\"><div class=\"highlight\"><pre><span></span>import &lt;os&gt;
</pre></div>
</div>
";
    check_highlighting(
        ".. code-block:: none\n\n   import <os>\n\n.. code-block:: nolang\n\n   import <os>\n",
        plain,
        plain,
        &["Pygments lexer name 'nolang' is not known"],
    );
}

#[test]
fn error_tokens_are_highlighted_with_a_warning() {
    // Error tokens are highlighted (Sphinx's relaxed mode), with a warning
    // unless the block is forced.
    let errors = "\
<div class=\"highlight-python notranslate\"><div class=\"highlight\"><pre><span></span><span class=\"n\">x</span> <span class=\"o\">=</span> <span class=\"err\">$</span><span class=\"n\">y</span>
</pre></div>
</div>
";
    check_highlighting(
        ".. code-block:: python\n\n   x = $y\n",
        errors,
        "\
<div class=\"highlight-python notranslate\"><div class=\"highlight\"><pre><span></span>x = $y
</pre></div>
</div>
",
        &[
            "Lexing literal_block 'x = $y' as \"python\" resulted in an error at token: '$'. \
             Retrying in relaxed mode.",
        ],
    );
    let (html, messages) = highlighted(
        ".. code-block:: python\n   :force:\n\n   x = $y\n",
        rstx::SyntaxHighlight::Short,
    );
    assert_eq!(html, errors);
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn code_blocks_stay_escaped() {
    let src = ".. code-block:: html\n\n   <script>alert('&')</script>\n\n.. code-block:: python\n\n   \"</pre><script>\"  # <b>\n";
    let (html, _) = highlighted(src, rstx::SyntaxHighlight::Short);
    assert!(!html.contains("<script") && !html.contains("<b>"), "{html}");
    assert!(html.contains("&lt;/pre&gt;&lt;script&gt;"));
}

#[test]
fn code_roles_with_a_language_are_highlighted() {
    let src = "\
.. role:: py(code)
   :language: python

.. role:: plain(code)

:py:`import os` :code:`x < 1` :plain:`y`
";
    let others = "<code class=\"code docutils literal notranslate\"><span class=\"pre\">x</span> <span class=\"pre\">&lt;</span> <span class=\"pre\">1</span></code> <code class=\"code plain docutils literal notranslate\"><span class=\"pre\">y</span></code></p>\n";
    check_highlighting(
        src,
        &format!(
            "<p><code class=\"code highlight py python docutils literal highlight-python\"><span class=\"kn\">import</span><span class=\"w\"> </span><span class=\"nn\">os</span></code> {others}"
        ),
        &format!(
            "<p><code class=\"code highlight py python docutils literal notranslate\"><span class=\"pre\">import</span> <span class=\"pre\">os</span></code> {others}"
        ),
        &[],
    );
    // A language Pygments does not know.
    check_highlighting(
        ".. role:: weird(code)\n   :language: nolang\n   :class: extra\n\n:weird:`z & w`\n",
        "<p><code class=\"code highlight extra nolang docutils literal highlight-nolang\">z &amp; w</code></p>\n",
        "<p><code class=\"code highlight extra nolang docutils literal notranslate\"><span class=\"pre\">z</span> <span class=\"pre\">&amp;</span> <span class=\"pre\">w</span></code></p>\n",
        &["Pygments lexer name 'nolang' is not known"],
    );
    // A role based on the custom role keeps its language.
    let (html, _) = highlighted(
        ".. role:: py(code)\n   :language: python\n\n.. role:: py2(py)\n\n:py2:`None`\n",
        rstx::SyntaxHighlight::Short,
    );
    assert!(
        html.contains("highlight-python\"><span class=\"kc\">None</span></code>"),
        "{html}"
    );
}

/// The warnings of `tests/corpus/sphinx/highlight.rst`, with their lines, are
/// those Sphinx 9.2 logs when it writes the page.
#[test]
fn highlighting_warns_as_sphinx_does() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/sphinx/highlight.rst");
    let src = &std::fs::read_to_string(path).unwrap();
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts.syntax_highlight = rstx::SyntaxHighlight::Short;
    let doc = rstx::parse(src, &opts).unwrap();
    let warnings: Vec<(Option<usize>, &str)> = doc
        .diagnostics()
        .iter()
        .map(|d| (d.line, d.message.as_str()))
        .collect();
    assert_eq!(
        warnings,
        [
            (Some(49), "Pygments lexer name 'nolang' is not known"),
            (
                Some(53),
                "Lexing literal_block 'x = $y' as \"python\" resulted in an error at token: \
                 '$'. Retrying in relaxed mode."
            ),
            (Some(111), "Pygments lexer name 'nolang' is not known"),
            (
                Some(111),
                "Lexing literal_block 'a = $b' as \"python\" resulted in an error at token: \
                 '$'. Retrying in relaxed mode."
            ),
        ]
    );
    opts.syntax_highlight = rstx::SyntaxHighlight::None;
    assert_eq!(rstx::parse(src, &opts).unwrap().diagnostics(), []);
}

/// Sphinx's `code` role takes the `language` of a role based on it, which
/// gives the literal the classes `highlight` and the language, as Sphinx's
/// tree has them (`tests/corpus/sphinx/highlight.pxml` has more).
#[test]
fn code_roles_take_a_language() {
    let src = "\
.. role:: py(code)
   :language: python

.. role:: py2(py)
   :class: extra

:py:`import os` :py2:`x`
";
    let doc = parse(src);
    assert_eq!(doc.diagnostics(), []);
    let out = rstx::pseudoxml::to_string(&doc);
    assert!(
        out.contains("<literal classes=\"code highlight py python\" language=\"python\">"),
        "{out}"
    );
    assert!(
        out.contains("<literal classes=\"code highlight extra python\" language=\"python\">"),
        "{out}"
    );
}
