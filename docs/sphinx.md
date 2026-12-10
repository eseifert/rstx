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
- **Syntax highlighting**: with `syntax_highlight` `long` or `short`, the HTML writer highlights code blocks and code roles with a language (`.. role:: py(code)` with `:language: python`) as Sphinx does with Pygments, with the lexers of rubricator, inside the same `<div class="highlight"><pre>` (inline: `<code class="... highlight-python">`), with line numbers and emphasised lines. It writes Pygments' short classes (`<span class="kn">import</span>`) for both values, as Sphinx does, so Sphinx's and Pygments' style sheets apply; `long` names would match neither. The language resolves as in Sphinx: the directive's argument, else the last `highlight` directive's, else `default` (Sphinx's `highlight_language`); `default`, `py`, `python3` and the like are Python, or a Python session if the code starts with `>>>`, and code in `default` that the lexer does not accept stays plain; `none` and `text` stay plain. Code in a language Pygments does not know stays plain, with Sphinx's warning (`Pygments lexer name 'x' is not known`), and code with a token the lexer does not accept is highlighted with that token marked (`err`), with Sphinx's warning unless the block has `:force:`. Sphinx logs these warnings when it writes the page; rstx reports them as diagnostics of the document, as the writers report nothing. Code in a language that Pygments knows but rubricator has no lexer for stays plain, without a warning, and so does `guess`. The tree stays as Sphinx's; with `none`, rstx's default, the code is written plain, as before. The docutils flavour writes code blocks the same way, and code roles as docutils' writer writes literals.

## How it is checked

The fixtures in `tests/corpus/sphinx` are documents that use the subset. For each, Sphinx 9.2.0 built a project of that one document (`scripts/gen_sphinx_expected.py`), and rstx must produce the same document tree and the same HTML body. All 25 trees match Sphinx's, and so do all 25 HTML bodies with `syntax_highlight` `short`, as Sphinx always highlights code. Without highlighting, 22 HTML bodies match; the other three (`code`, `highlight`, `literalinclude-diff`) differ only in the highlighting markup.

## What is not supported

- Projects of several documents: `conf.py`, the global table of contents, numbering across documents, intersphinx and the search index. This is a design decision: the host knows its project and answers through the resolver.
- autodoc, autosummary and anything that imports Python; Python docstrings are supported separately (see the docstring mode in [design.md](design.md)), with Sphinx's napoleon conversion of the Google and NumPy conventions.
- Full C and C++ signature parsing: signatures are kept as text.
- Sphinx's other builders (LaTeX, EPUB, man pages, ...) and themes' templates.
- Lines that `emphasize-lines` repeats many times: Sphinx lists a line in the tree's `hl_lines` once for each item of the spec that covers it (`1-,1-` lists every line twice), so many items over a long block make the list quadratic. Past four numbers per line and byte of the spec, far more than real specs list, rstx lists each line once. The HTML is the same.
