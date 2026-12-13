# rstx for Python

Fast, safe reStructuredText parsing and conversion: Python bindings of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown (GitHub Flavored Markdown, CommonMark or MyST), LaTeX, Typst, DocBook, OpenDocument text, manual pages, plain text, JSON, docutils' XML and pseudo-XML. It also reads a single-document subset of Sphinx and Python docstrings.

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

In the Sphinx dialect, rstx knows Sphinx's directives and roles (`code-block`, `versionadded`, `glossary`, `only`, Python object descriptions, `:ref:`, ...). It never reads `conf.py`: tags are an option, and references to other documents go to a function of yours:

```python
def resolve(domain, kind, target, title):
    if kind == "doc":
        return f"{target}.html"  # or a (uri, title) pair
    return None                  # shown as text

doc = rstx.parse(text, dialect="sphinx", tags=["html"], xrefs=resolve)
```

Python docstrings in reStructuredText or in the Google and NumPy conventions are converted as Sphinx's napoleon converts them:

```python
doc = rstx.parse_docstring(function.__doc__, style="google")
html = doc.render("html")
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

The defaults are safe for untrusted input: no files are read (pass `files=` or `file_root=` to `parse` for `include`, and to `render` for the images it embeds with `embed_images=True` and the sizes of scaled images), `raw` is disabled, resources are limited, and HTML only links to harmless URLs.

The package is pure Python and calls the C library `librstx` through `ctypes`. It loads the library `RSTX_LIBRARY` names, else the copy bundled in the wheel, else the system's `librstx`. It supports every CPython that has not reached its end of life, their free-threaded builds, CPython's JIT and PyPy, with one wheel per platform for all of them.

Threads can parse and render at once, also the same document (the library releases the GIL while it works, and free-threaded Python runs them in parallel). `with rstx.parse(text) as doc:` frees a document when the block ends; one that another thread still renders is freed when that call returns. Functions given as `files`, `xrefs` or extensions run on the threads that parse, so a function that several threads use at once must be safe for that.
