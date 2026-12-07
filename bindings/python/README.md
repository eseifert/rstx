# rstx for Python

Fast, safe reStructuredText parsing and conversion: Python bindings of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown, plain text and JSON.

```python
import rstx

html = rstx.to_html("Hello, *world*!\n")
markdown = rstx.to_markdown("Hello, *world*!\n")

doc = rstx.parse(text, language_code="de", smart_quotes=True)
for diagnostic in doc.diagnostics:
    print(diagnostic.line, diagnostic.message)
for node in doc.root.children:
    print(node.kind_name, node.get("ids"))
words = sum(len(n.text.split()) for n in doc.root.walk() if n.is_text)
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

The defaults are safe for untrusted input: no files are read (pass `files=` or `file_root=` to `parse` for `include`), `raw` is disabled, resources are limited, and HTML only links to harmless URLs.

The package is pure Python and calls the C library `librstx` through `ctypes`. Wheels bundle the library; otherwise it is loaded from the path in `RSTX_LIBRARY` or from the system.
