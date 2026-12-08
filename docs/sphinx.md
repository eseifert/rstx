# The Sphinx subset

Most reStructuredText in the wild is written for Sphinx. With the Sphinx dialect (Rust `Dialect::SphinxSubset`, C `RSTX_DIALECT_SPHINX`, Python and JavaScript `dialect="sphinx"`, Go `rstx.DialectSphinx`; the default of the command-line tool and the language server), rstx also knows a subset of Sphinx's directives and roles, **strictly per document**: it reads one document at a time, never reads `conf.py` or any other project file, and has no model of a project of several documents.

## What is supported

- **Directives**: the version directives (`versionadded`, `versionchanged`, `deprecated`, `versionremoved`), `seealso`, `centered`, `code-block` (and `sourcecode`), `highlight`, `glossary`, `index`, `only` (with tags the host passes), `toctree` (as a list of entries), `hlist`, `acks`, `tabularcolumns`, `productionlist`, `literalinclude` (including `diff` and `pyobject`, through the host's file reader), `sectionauthor`, `rst-class`, `option`, `envvar`, `confval`, `program`, `describe`, `module` and `currentmodule`, and Sphinx's versions of `math` (numbered equations), `figure`, `rubric` and `code`.
- **Roles**: the text roles such as `kbd`, `samp`, `abbr`, `file`, `guilabel` and `menuselection`; `pep`, `rfc`, `cve` and `cwe`; `:eq:`; and the cross-reference roles (`:ref:`, `:numref:`, `:doc:`, `:term:`, `:option:`, `:envvar:`, `:any:` and the domain roles).
- **Domains**:
  - the reStructuredText domain;
  - Python object descriptions with Sphinx's signatures (parameters, defaults and annotations) and doc fields (`:param:`, `:type:`, `:raises:`, `:returns:`, `:rtype:`, ...);
  - JavaScript object descriptions with Sphinx's signatures and doc fields;
  - C and C++ object descriptions, with index entries, nesting and references as Sphinx makes them, but signatures kept as text, and C's doc fields.
- **Cross-references** resolve within the document (labels, terms, options, objects and equations). References to other documents go to a resolver the host supplies (Rust `XrefResolver`, C `rstx_options_set_xref_resolver`, Python `xrefs=`, Go `rstx.Xrefs`, JavaScript `xrefs`); without one, they are shown as text. The language server builds such a resolver from the labels and titles of the workspace's files.
- **Directives of other extensions** are kept in the tree as `generic` nodes with their name, arguments, options and content, without an error.
- **HTML**: the HTML writer's Sphinx flavour (`--flavor sphinx`, `RSTX_HTML_FLAVOR_SPHINX`, ...) writes the markup of Sphinx's HTML writer, so Sphinx themes' stylesheets apply.

## How it is checked

The fixtures in `tests/corpus/sphinx` are documents that use the subset. For each, Sphinx 9.2.0 built a project of that one document (`scripts/gen_sphinx_expected.py`), and rstx must produce the same document tree and the same HTML body. All 24 trees match Sphinx's. Of the HTML bodies, 22 match; the other two (`code`, `literalinclude-diff`) differ only in the highlighting markup that Sphinx adds with Pygments.

## What is not supported

- Projects of several documents: `conf.py`, the global table of contents, numbering across documents, intersphinx and the search index. This is a design decision: the host knows its project and answers through the resolver.
- autodoc, autosummary and anything that imports Python; Python docstrings are supported separately (see the docstring mode in [design.md](design.md)), with Sphinx's napoleon conversion of the Google and NumPy conventions.
- Syntax highlighting: code blocks keep their language as a class.
- Full C and C++ signature parsing: signatures are kept as text.
- Sphinx's other builders (LaTeX, EPUB, man pages, ...) and themes' templates.
