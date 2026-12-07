# rstx for Python

Fast, safe reStructuredText parsing and conversion: Python bindings of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown, plain text and JSON.

```python
import rstx

html = rstx.to_html("Hello, *world*!\n")
markdown = rstx.to_markdown("Hello, *world*!\n")

doc = rstx.parse(text, language_code="de", smart_quotes=True)
for diagnostic in doc.diagnostics:
    print(diagnostic.line, diagnostic.message)
for node in doc.root:
    print(node.kind_name, node.get("ids"))
links = [ref["refuri"] for ref in doc.root.iter("reference") if "refuri" in ref]
words = len(doc.root.astext().split())
page = doc.render("html-page", initial_header_level=2)
```

Directives and roles can be written in Python:

```python
ext = rstx.Extensions()

@ext.role("shout")
def shout(cx):
    node = cx.new_element("literal")
    cx.append_text(node, cx.text.upper())
    return [node]

doc = rstx.parse("Say :shout:`hello`.\n", extensions=ext)
```

With docutils installed (`pip install rstx[docutils]`), `rstx.docutils_compat` puts rstx into docutils' pipelines. Its `publish_parts` and `publish_doctree` stand in for docutils' functions of the same names: rstx parses, writes HTML5 and pseudo-XML itself where it writes as docutils would with the settings given, and leaves the other writers to docutils. `to_docutils` turns an rstx document into a docutils tree:

```python
from rstx.docutils_compat import publish_parts, to_docutils

parts = publish_parts(text, writer_name="html5", settings_overrides={"initial_header_level": 2})
latex = publish_parts(text, writer_name="latex")["whole"]
tree = to_docutils(rstx.parse(text))      # a docutils.nodes.document
```

Unlike docutils, they keep rstx's secure defaults unless the settings say otherwise (`raw` and file insertion off).

The defaults are safe for untrusted input: no files are read (pass `files=` or `file_root=` to `parse` for `include`), `raw` is disabled, resources are limited, and HTML only links to harmless URLs.

The package is pure Python and calls the C library `librstx` through `ctypes`. Wheels bundle the library; otherwise it is loaded from the path in `RSTX_LIBRARY` or from the system.
