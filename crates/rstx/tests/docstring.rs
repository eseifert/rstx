// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Python docstrings (`rstx::docstring`).

#![allow(clippy::unwrap_used)]

use rstx::docstring::{DocstringOptions, DocstringStyle};

fn sphinx() -> rstx::ParseOptions {
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts
}

const GOOGLE: &str = "Fetch rows.

    Args:
        table (Table): The *table*, with **bad markup.

    Returns:
        dict: The rows.
";

#[test]
fn positions_point_into_the_docstring() {
    let doc = rstx::docstring::parse(GOOGLE, &DocstringOptions::default(), &sphinx()).unwrap();
    assert_eq!(doc.source(), GOOGLE);
    let warning = &doc.diagnostics()[0];
    assert_eq!(warning.line, Some(4), "{warning:?}");
    // The emphasis is where it is in the docstring.
    let mut stack = vec![doc.root()];
    let mut found = false;
    while let Some(id) = stack.pop() {
        let node = doc.get(id).unwrap();
        if node.kind() == rstx::NodeKind::Emphasis {
            let span = node.span();
            assert_eq!(&GOOGLE[span.start..span.end], "*table*");
            found = true;
        }
        stack.extend(doc.children(id));
    }
    assert!(found);
}

#[test]
fn fields_are_grouped_as_in_sphinx() {
    let doc = rstx::docstring::parse(GOOGLE, &DocstringOptions::default(), &sphinx()).unwrap();
    let html = rstx::html::to_string(&doc, &rstx::html::HtmlOptions::default());
    for expected in ["Parameters", "Return type", "<strong>table</strong>"] {
        assert!(html.contains(expected), "{expected}\n{html}");
    }
    // In docutils' dialect, the fields stay fields.
    let doc = rstx::docstring::parse(
        GOOGLE,
        &DocstringOptions::default(),
        &rstx::ParseOptions::default(),
    )
    .unwrap();
    let tree = rstx::pseudoxml::to_string(&doc);
    assert!(tree.contains("param table"), "{tree}");
}

#[test]
fn styles_and_fences() {
    let mut options = DocstringOptions::default();
    options.style = DocstringStyle::Numpy;
    options.markdown_fences = true;
    let src = "Sum.\n\nParameters\n----------\nx : int\n    The x.\n\n```python\nx = 1\n```\n";
    let converted = rstx::docstring::convert(src, &options);
    assert!(
        converted.text().contains(":param x: The x."),
        "{}",
        converted.text()
    );
    assert!(
        converted.text().contains(".. code-block:: python"),
        "{}",
        converted.text()
    );
    options.style = DocstringStyle::Rest;
    let converted = rstx::docstring::convert(src, &options);
    assert!(converted.text().contains("Parameters\n----------"));
}
