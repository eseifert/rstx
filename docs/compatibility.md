# Compatibility

rstx is checked against docutils and Sphinx themselves: their test cases, with the output they generate, run in CI on every change.

## Test cases

| Corpus | Cases | Result |
|---|---|---|
| docutils' parser test cases: the parser's tree, the tree after the standard transforms, the output of the HTML5, XML, man page, LaTeX and ODT writers (`content.xml`) | 498 | all identical to docutils' |
| docutils' directive test cases, checked the same way | 253 | all identical |
| docutils' transform test cases | 163 | 162 identical; one uses `expose_internals`, which rstx does not support |
| docutils' functional tests with an HTML5, XML, man page, LaTeX, XeTeX or pseudo-XML writer (whole documents), and the cases of its ODT writer's tests | 40 | all identical |
| docutils' writer test cases of the man page and LaTeX writers | 100 | all identical |
| docutils' MathML conversion of LaTeX formulas | 760 | all identical |
| Sphinx 9.2's document tree and HTML body, for single documents that use the Sphinx subset | 25 | all trees identical; all HTML bodies identical with `syntax_highlight` on (as Sphinx always highlights code) |
| Sphinx's napoleon conversion of Google and NumPy docstrings, on napoleon's own test cases | 283 | all identical |

## Limitations

rstx highlights code only in the languages it has lexers for (code in other languages stays plain), does not support docutils' `expose_internals`, `generator`, `datestamp` and `source_link` settings, and supports Sphinx only per document ([docs/sphinx.md](sphinx.md)). Where rstx deviates from docutils on purpose, it is for security: file insertion and `raw` are off by default.

## Compared with docutils and Sphinx

How rstx compares with docutils 0.23 and Sphinx 9.2, feature by feature (✓ supported, — not supported).

### Input

| | docutils | Sphinx | rstx |
|---|---|---|---|
| reStructuredText syntax: all body elements and inline markup | ✓ | ✓ | ✓, the same document tree as docutils on its parser and directive test cases and its functional test of the whole syntax |
| Standard directives and roles, custom roles from the `role` directive | ✓ | ✓ | ✓ |
| Standard transforms (document title, bibliographic fields, substitutions, footnotes, references, contents, section numbers, ...) | ✓ | ✓ | ✓, but not the `expose_internals`, `generator`, `datestamp` and `source_link` settings |
| Localised directive names, labels and smart quotes of 29 languages | ✓ | ✓ | ✓ |
| Syntax highlighting of code | ✓ (Pygments) | ✓ (Pygments) | ✓ in the `code` directive and role with `syntax_highlight` `long` or `short`, and in the HTML of the Sphinx subset's code blocks and code roles as Sphinx writes it, with [rubricator](https://github.com/eseifert/rubricator)'s lexers, which give Pygments' tokens, for about 600 of Pygments' languages (C, C++, C#, Objective-C, Go, Java, JavaScript, TypeScript, Python, Rust, shell, SQL, TeX, HTML, XML, JSON, YAML, reStructuredText, templates, Haskell, Scala, Elixir, Perl, PowerShell, MATLAB, assembly, APL, Typst and [more](https://github.com/eseifert/rubricator/blob/main/docs/lexers.md)) in the CLI, the C library and the Python, Go, Java and Ruby packages, and for the 60 most used (rubricator's default set, which may grow) in the JavaScript package and in the Rust crate without its feature `all-lexers` (none without its default feature `highlighting`); code in other languages stays plain |
| New directives and roles written in code | ✓ (Python) | ✓ (extensions) | directives, roles and transforms in Rust (`rstx::extension`), directives and roles in C, C++, Python, Go, Java, Ruby and JavaScript |
| Sphinx directives and roles (`versionadded`, `glossary`, `toctree`, `:ref:`, domains, ...) | — | ✓ | a single-document subset ([docs/sphinx.md](sphinx.md)): Sphinx's common directives and roles, the Python, JavaScript, C, C++ and reStructuredText domains, and cross-references within the document (others through a resolver of the host), with the same document tree as Sphinx; directives of other extensions are kept without an error |
| Projects of several documents, `conf.py`, a global `toctree`, intersphinx | — | ✓ | — by design; references to other documents go through a callback of the host |
| Python docstrings in the Google and NumPy styles | — | ✓ (napoleon) | ✓ (`rstx::docstring`, C `rstx_parse_docstring`, Python `parse_docstring`, Go `ParseDocstring`, Java `Document.parseDocstring`, Ruby `Rstx.parse_docstring`, JavaScript `parseDocstring`, CLI `--docstring`): napoleon's conversion, ported and checked against its tests, with positions in the docstring |
| Configuration | `docutils.conf` files | `conf.py` | options set through the API; no files are read |

### Output

| | docutils | Sphinx | rstx |
|---|---|---|---|
| HTML5 | ✓ | ✓ (themes) | ✓, the same body as docutils' `html5` writer on its test cases, and the same pages on its functional tests; a Sphinx flavour with the markup of Sphinx's writer, for its themes; a profile for Qt's rich text (`QTextBrowser`) |
| Math in HTML | HTML and CSS, MathML, MathJax, LaTeX | MathJax, images | LaTeX, MathML (docutils' converter, ported), MathJax |
| Images embedded in HTML | ✓ | — | ✓ (`HtmlOptions::embed_images` or an image's `loading` option; C `RSTX_RENDER_EMBED_IMAGES`, Python `embed_images=True`, Go `rstx.EmbedImages(true)`, Java `embedImages(true)`, Ruby `embed_images: true`, JavaScript `embedImages: true`, CLI `--embed-images`): raster images as `data:` URLs, SVG images as `<svg>` elements as docutils writes them, read only through a resolver the host supplies; safe output embeds SVG images as `data:` URLs, which keeps their scripts from running |
| Image sizes read from the files (for `scale`) | ✓ (Pillow) | ✓ | ✓, from the headers of PNG, GIF, JPEG, BMP, WebP, TIFF, portable anymap and ICO files, read through the same resolver |
| Markdown: GitHub Flavored Markdown, CommonMark, MyST ([docs/markdown.md](markdown.md)) | — | — | ✓ |
| Plain text | — | ✓ | ✓ |
| The document tree | XML, pseudo-XML | XML, pseudo-XML | JSON ([docs/json.md](json.md)), docutils' XML (the same as docutils' on its test cases), pseudo-XML |
| Manual pages | ✓ | ✓ | ✓, the same as docutils' manpage writer on its test cases; references as text or with the macros `UR` and `MT` |
| LaTeX | ✓ (pdfTeX, XeTeX and LuaTeX) | ✓ (its own writer) | ✓, the same as docutils' `latex` and `xetex` writers on their test cases and functional tests, with docutils' settings: document class, preamble, templates, stylesheets, table styles, tables of contents and section numbers by LaTeX, BibTeX |
| OpenDocument text (ODT) | ✓ | — | ✓, the same `content.xml` as docutils' `odf_odt` writer on its test cases, with its default stylesheet compiled in and its settings: another stylesheet, links, sections, endnotes, custom headers and footers |
| Typst | — | — | ✓, a document that compiles with Typst's built-in functions alone (every fixture of the docutils corpora compiles); math converted from LaTeX to Typst math; a preamble of `rst-*` functions that templates can redefine |
| DocBook | — | — | ✓, DocBook 5 articles, valid against DocBook 5.2's schema on every fixture of the docutils corpora; math as MathML |
| Other formats | S5 slides | EPUB, Texinfo | — |

### Safety and integration

| | docutils | Sphinx | rstx |
|---|---|---|---|
| Directives that read files (`include`, `raw`, `csv-table`) | enabled by default | enabled | disabled by default; files come only from a resolver the host supplies, within the input size limit |
| `raw` | enabled by default | enabled | disabled by default |
| Network access (`url` options) | ✓ | ✓ | never |
| Resource limits | line length | line length | also input size, nesting depth, nodes, substitutions, includes and table cells |
| Interfaces | Python | Python | Rust, C, C++, Python (`ctypes`), Go (cgo), Java (the Foreign Function and Memory API), Ruby (the ffi gem) and JavaScript (WebAssembly, for browsers, Node.js and Deno), other languages through C |
| Editors | — | third-party language servers | the language server `rstx-lsp` ([docs/editors.md](editors.md)): diagnostics, outline, folding, go to definition, references, hover, links, completion, semantic tokens, renaming of labels and formatting |
