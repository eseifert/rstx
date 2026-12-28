# rstx design

The architecture, scope, security model, API stability rules and roadmap of rstx. This document is the reference for design decisions; propose changes to it in a pull request.

## Motivation

reStructuredText tooling today means docutils and Sphinx, which are Python, slow (well under 1 MB/s), and not embeddable in C/C++ apps such as Kate. The goal is a permissively licensed FOSS project on GitHub that:
- parses reST quickly and safely, even when the input is hostile;
- fully covers docutils (all standard directives, roles and transforms), builds a docutils-compatible document tree, and supports a reasonable single-document subset of Sphinx;
- converts to HTML, Markdown and other formats;
- has a stable C ABI, a C++ wrapper, Python bindings, and a route to other languages through C;
- works in editors such as Kate through an **LSP server**.

Key decisions:
- **Name**: **`rstx`**. It is free on crates.io and PyPI, and it avoids confusion with REST, the web-API style.
- **Core and license**: a **Rust** core under **MIT OR Apache-2.0**.
- **Coverage**: **full docutils plus a Sphinx subset**. The library never reads conf.py and has no model of a multi-document project.
- **Python**: a **ctypes binding over the C ABI**, so no PyO3, maturin or cffi.
- **Editors**: integration through an **LSP server** in this repository. Applications that embed rstx, such as editor plugins, live in their own repositories and use the installed C library like any other application.


### Naming scheme (used everywhere below)
| Artifact | Name |
|---|---|
| Facade crate (what Rust users depend on) | `rstx` (re-exports core, render, sphinx and docstring behind features, plus the convenience API; code highlighting with rubricator's lexers behind the feature `highlighting`) |
| Internal crates | `rstx-core`, `rstx-render`, `rstx-sphinx`, `rstx-docstring`, `rstx-capi`, `rstx-cli`, `rstx-lsp` |
| Binaries | `rstx` (CLI), `rstx-lsp` (language server) |
| C library | `librstx.so.<soversion>` / `librstx.a` / `rstx.dll`, header `rstx.h`, pkg-config `rstx.pc` |
| C symbol/macro prefix | `rstx_` / `RSTX_` |
| C++ | `rstx.hpp`, namespace `rstx::` |
| Python | distribution and import package `rstx`, env var `RSTX_LIBRARY` |
| Go | module `github.com/eseifert/rstx/bindings/go`, package `rstx` |
| Java | Maven artifact `de.erichseifert.rstx:rstx`, module and package `de.erichseifert.rstx` |
| JavaScript | npm package `@rstx/rstx` (npm refuses the unscoped `rstx` as too similar to other names) |

The names are registered: `rstx`, `rstx-core`, `rstx-render`, `rstx-sphinx`, `rstx-docstring`, `rstx-capi`, `rstx-cli` and `rstx-lsp` on crates.io, `rstx` on PyPI and `@rstx/rstx` on npm (in the npm organization `rstx`), each with a placeholder 0.0.0 release; `rstx` on RubyGems has a pending trusted publisher, which creates the gem with its first release. Versions cannot be reused, so the first real release is 0.1.0.

---

## Architecture

One Cargo workspace. Applications that embed rstx are not part of it; they build against the installed C library.

```
rstx/
  crates/
    rstx/           # facade crate: pub use of core/render/sphinx, feature-gated
    rstx-core/      # lexer, block + inline parser, doctree arena, transforms. #![forbid(unsafe_code)], no I/O
    rstx-render/    # writers: html5, markdown (CommonMark/GFM/MyST), json, pseudoxml, text
    rstx-sphinx/    # optional Sphinx-subset directives/roles plugged into the core registry (single document, no conf.py)
    rstx-docstring/ # optional docstring mode: dedent, Google/NumPy sections to reST (napoleon-style), line map
    rstx-capi/      # extern "C" ABI -> librstx.so / .a / rstx.h, and the header-only rstx.hpp (C++17) over it (the only crate allowed `unsafe`)
    rstx-cli/       # `rstx` binary: convert, check, tree dump
    rstx-lsp/       # `rstx-lsp` language server (uses the Rust crates directly, not the C ABI)
  bindings/
    python/         # pure-Python ctypes package `rstx` over librstx; hatchling build hook bundles the lib; docutils-compat shim
    go/             # Go package over librstx with cgo
    java/           # Java package over librstx with the Foreign Function and Memory API (Maven)
    js/             # npm package around the WebAssembly module of crates/rstx-wasm
  fuzz/             # cargo-fuzz targets
  tests/corpus/     # docutils functional tests, Sphinx-subset cases, real-world corpora
```

### Processing pipeline (mirrors docutils so behaviour can be compared directly)
1. **Input**: `&[u8]` → checked as UTF-8 (lossy mode optional), lines split and normalised exactly like docutils' `string2lines` (tabs to 8 columns, vertical tab/form feed to spaces, trailing whitespace stripped). A leading BOM is kept as text, like docutils 0.23 (default encoding `utf-8`); `strip_bom` removes it.
2. **Block parser**: a line-based state machine with an **explicit stack, no recursion**, so deep nesting cannot overflow the stack; a depth limit applies. It handles indentation and all body elements: sections, lists, field/option lists, literal/line/doctest blocks, block quotes, grid/simple tables, explicit markup (directives, footnotes, citations, targets, substitution defs, comments).
3. **Inline parser**: a single pass per text block with docutils' inline-markup recognition rules (start-string/end-string context rules, escapes, roles, references, interpreted text).
4. **Doctree**: an arena (`Vec<Node>` indexed by `NodeId(u32)`). Node kinds match docutils node classes one-to-one, plus a `Generic` kind for directives of unknown extensions, with Sphinx's node classes appended after it. Every node keeps a **source span** (byte range; line and column are computed from it), which the LSP and diagnostics need. Text nodes own their text.
5. **Transforms** (ordered, like docutils): section title levels, docinfo, substitutions, footnote auto-numbering/symbols, hyperlink target resolution, anonymous refs, `contents`/`sectnum`, then (in the Sphinx-subset dialect) the in-document xref and glossary transforms.
6. **Writers** walk the finished tree (with explicit stacks, not recursion) and never mutate it.

### Key design choices (with the alternative considered)
| Topic | Choice | Alternative and why it lost |
|---|---|---|
| Tree | AST arena plus spans | Lossless CST (rowan): roughly twice the complexity. The spans cover formatting needs: the LSP formats by editing the source. |
| Errors | Never panic. Problems become `system_message` nodes with docutils levels 0–4 and are also returned as a diagnostics list | `Result`-only: loses partial trees, which editors need |
| Extensibility | `Directive`/`Role`/`DocumentTransform` traits in a registry (`rstx::extension::Extensions`, passed in the `Host`). A directive gets its parsed arguments, options and content and builds its nodes through a context that only lets it combine nodes it made (no cycles, no changes to the rest of the tree, bounded depth); its content is parsed after it returns, on the parser's explicit stack. Registration is also possible over C (callbacks) and Python (callables) | Hard-coded set: can't support third-party directives |
| Incremental | v1 reparses the whole file (a 1 MB file should take ~10 ms). Later, top-level blocks are reused | Incremental from the start: premature |
| Concurrency | A document is immutable after transforms, so it is `Send + Sync`. Hosts may parse many files in parallel; the library keeps no global state | — |

---

## Security model (a primary requirement)
- `rstx-core` declares `#![forbid(unsafe_code)]`. `unsafe` lives only in `rstx-capi`; there every `extern "C"` function is wrapped in `catch_unwind`, which turns a panic (a bug) into `RSTX_ERROR_INTERNAL`, so that a bug does not end the host's process; the library is built to unwind for that, and a panic that escaped an `extern "C"` function would abort as a backstop.
- **Resource limits** in `ParseOptions`, with safe defaults: maximum input size (of the document and the files its directives read, together), nesting depth, node count, substitution expansion depth and total size (stops "billion laughs" through nested substitutions), include depth, and table cell count. The node count is limited absolutely (2 million by default) and per byte of input (the document and the files directives read; 2 by default): documents of 25 KB or more in the documentation of CPython, Linux, Sphinx and docutils need at most 0.2 nodes per byte and 17,000 nodes in all, but transforms can multiply them (each of many `contents` directives lists all sections), and a node takes 250 to 450 bytes of memory, so the defaults allow 0.5 to 0.9 GB. Every 256 bytes of the text and attribute values of the nodes count as a node too: transforms copy strings that docutils shares, such as the URL of a target into each reference to it, and a few hundred kilobytes of references to a long URL took gigabytes. Extensions see how many more bytes the document can store (`Document::remaining_bytes`; in C `rstx_context_remaining_bytes`, and the same in each binding's extension context), so that one that repeats its input stops building text that could not be stored: the Sphinx subset's `literalinclude` stops taking lines that a spec such as `1-,1-,…` lists over and over. The nesting depth limit applies to every construct that nests, including line blocks and documents that `include` parses separately, so it also bounds the depth of the tree (to a few times the limit) for consumers that walk it recursively, such as `serde` serialization or a Python program.
- **No ambient I/O.** `include`, `literalinclude`, `csv-table :file:` and `raw :file:` go through a host-supplied `FileResolver` trait/callback, which decides what may be read (typically only files below a root directory). Rust hosts pass it in a `Host` to `parse_with`, separate from the plain-data `ParseOptions`. The HTML writer reads the images it embeds (`HtmlOptions::embed_images`, or an image's `loading` option `embed`) and the sizes of scaled images through a resolver too, passed to `html::parts_with`, and so does the ODT writer with the images it packs (`odt::parts_with`); without one, nothing is read. The default is "file insertion disabled", like docutils' `file_insertion_enabled=False`. **There is never network access** (`:url:` options are refused). The parser reads no clock either: the `date` directive formats a time the host supplies (`ParseOptions::date`, in UTC), which keeps output reproducible; the CLI passes `SOURCE_DATE_EPOCH` or the current time.
- `raw` is disabled by default (`raw_enabled`). The HTML writer escapes all text and attribute values, also where docutils does not (the fallback link of a video). Its `safe` option, on by default, allows only relative URLs and a list of harmless schemes (`SAFE_URL_SCHEMES`; for images also `data:` URLs of raster images) in links and images, and leaves out `<meta http-equiv>` elements, which can redirect a page. Embedded SVG images, which docutils writes into the page as `<svg>` elements with any scripts they have, become `data:` URLs of `<img>` elements instead, whose scripts browsers do not run. Turned off, the writer's output is docutils'.
- The other writers keep the document's text from becoming markup of their formats too, also where docutils' writers do not. LaTeX's `safe` option, on by default, writes math that uses TeX's commands for files, programs or definitions as text (a list of commands and prefixes, with the catcode changes that would hide others), percent-encodes `^`, `{` and `}` in link targets that could end their argument, breaks up `^^` in literal blocks (where TeX reads them in a command's argument, `^^5c` is a backslash) and escapes literal blocks that would end a verbatim environment; images are read by the compiler from any path, so untrusted documents should be compiled with TeX Live's `openin_any=p`. The man page writer escapes dots and apostrophes at the start of every line and backslashes in the titles and bibliographic fields docutils writes as they are, so that no document makes roff run `.so FILE` or interpolate `\V[NAME]`. The XML writer writes attribute names as XML names (the Sphinx subset keeps the options of unknown directives as attributes), and DocBook comments cannot end early. The `writers` fuzz target checks these properties.
- Hash maps keyed by the document's names (targets, references, substitutions, ids) have seeds attackers cannot predict, so that no document can be crafted to make their hashes collide. `std`'s `RandomState` seeds them from the operating system, but on `wasm32-unknown-unknown`, which has no source of randomness, its seeds are the same in every run; rstx's crates therefore use the maps of `rstx::hash`, which are `std`'s everywhere else and there use keyed SipHash with a seed the host sets with `rstx::set_hash_seed` (the JavaScript package seeds them from `crypto.getRandomValues`). clippy's `disallowed-types` keeps `std`'s maps out of the code.
- Algorithms run in linear time. No backtracking regex is used (the Rust `regex` crate is linear, and hand-written scanners are preferred anyway). Where docutils' own algorithms are quadratic (passing names along a chain of targets, finding the element a `class` directive applies to, or searching all siblings of a node), rstx gets the same result another way. The robustness tests check that many repetitions of constructs that have been quadratic take time proportional to their number; output that docutils' semantics make quadratic, such as a table of contents for each of many sections, is bounded by the node limit. Where the text itself would grow quadratically, rstx deviates from docutils past what real documents use: the labels of symbol footnotes, which docutils makes one symbol longer for every ten footnotes, stop growing after the 100th, and in the Sphinx subset, `emphasize-lines` lists each line once past four numbers per line and byte of the spec, where Sphinx lists it once for each item of the spec that covers it.
- Assurance: cargo-fuzz targets (parsing and rendering in every format, parse options, the docstring front end, the LaTeX to `MathML` converter, image files, and the writers with properties of their output checked), with an application to **OSS-Fuzz** to come; Miri on `rstx-capi` tests; ASan/UBSan on the C/C++ tests; `cargo-deny` (advisories and licenses); a SECURITY.md disclosure policy.

---

## Performance plan
- Target at least 50–100× docutils throughput on real corpora. On the Linux kernel's `Documentation/` (version 5.15: 5,300 `.rst` and `.txt` files, 27.9 MB), parsing with the standard transforms runs at 34.8 MB/s, about 78× docutils 0.23 on the same files (0.449 MB/s), the HTML writer at 110 MB/s, and conversion to HTML (parsing and writing) at 25.7 MB/s, about 72× docutils (0.355 MB/s); measured on a laptop with an AMD Ryzen 7 4800H with Rust 1.100.1 and Python 3.14.10, on one thread (the README also gives the figures of a server with an Intel Xeon E5-2640 v4: 67× and 61×).
- Long-term goal: 100 MiB/s for parsing and 200 MiB/s for writing HTML on one thread, on the same corpus.
- At least 30× pandoc's conversion throughput for every output format both have; `scripts/bench_pandoc.py` measures it on large documents, without the start of the processes, for the README, and the release workflow fails when the README's figures are of another version than the release's.
- Techniques: `memchr` scanning for line splits and markup characters, an arena with no per-node `Box`, small-string or span text, interned names (labels, ids), no intermediate string building during block parsing, and writers that stream into a `fmt::Write`/`io::Write` sink.
- Benchmarks: `criterion` plus a corpus of CPython `Doc/`, Linux `Documentation/`, and the docutils and Sphinx docs. The release workflow measures each release against docutils and publishes the numbers with it.

---

## Coverage: full docutils, plus a single-document Sphinx subset

### docutils: complete (the conformance target)
Everything in the reST spec and docutils' standard directives, roles and transforms:
- **Directives**:
  - admonitions (attention, caution, danger, error, hint, important, note, tip, warning, admonition);
  - images: image, figure;
  - body elements: topic, sidebar, line-block, parsed-literal, code, math, rubric, epigraph, highlights, pull-quote, compound, container;
  - tables: table, csv-table, list-table;
  - document parts: contents, sectnum, header, footer, target-notes, meta, title;
  - substitution directives: replace, unicode, date;
  - others: include, raw, class, role, default-role, restructuredtext-test-directive.
- **Roles**: emphasis, strong, literal, code, math, subscript, superscript, title-reference, pep-reference, rfc-reference, raw, plus custom roles created through the `role` directive.
- **Transforms**: everything in docutils' standard reader and parser chain.
- **Settings**: the relevant docutils settings, exposed as `ParseOptions` (e.g. `file_insertion_enabled`, `raw_enabled`, `syntax_highlight`, `language_code`, `doctitle_xform`, `sectsubtitle_xform`).

**Exit bar**: docutils' parser and functional test suites pass, after porting. Documented deviations are allowed only for security defaults.

Default settings that differ from docutils' (the conformance tests set docutils' values):
- `file_insertion_enabled` and `raw_enabled` are off (security).
- `syntax_highlight` is `none`: code stays plain unless the host asks for highlighting (docutils' default is `long`). In the Sphinx subset, code blocks and code roles stay plain in the tree, as in Sphinx, and the document keeps the setting (`Document::syntax_highlight`), so that the HTML writer highlights them as Sphinx writes them (always with Pygments' short classes, which Sphinx's style sheets use) without an option of its own.

### Sphinx: a reasonable subset, strictly per document
Constraints:
- the library **never reads `conf.py`** or any other project/config file;
- it has **no multi-document environment**;
- everything is configured through explicit `ParseOptions` set by the host (API, CLI flags, or LSP settings).

`rstx-sphinx` is an optional plugin crate that registers these with the core registry. It is enabled by a `dialect = Docutils | SphinxSubset` option, which defaults to `SphinxSubset` for the CLI and LSP, since most real-world .rst is Sphinx-flavoured.
- **Directives, fully handled**:
  - code-block/sourcecode, highlight (highlighted by the HTML writer as Sphinx highlights them, with `syntax_highlight` on);
  - versionadded/versionchanged/deprecated/versionremoved, seealso;
  - centered, hlist, glossary, productionlist;
  - `only`: tags are passed in through options; by default unknown expressions keep the content and emit an info diagnostic;
  - tabularcolumns: parsed and ignored for HTML;
  - literalinclude: through the same sandboxed `FileResolver` as `include`, and off by default.
- **Directives parsed into nodes but not resolved across documents**:
  - `toctree`: rendered as a list of entries/links, with no global tree;
  - `index`: index entries kept on the node and not rendered;
  - domain object directives: those of the Python domain (`py:function`, `py:class`, …) with Sphinx's parsing of signatures and its doc fields (`:param:`, `:rtype:`, …); those of the JavaScript domain (`js:function`, `js:class`, …) with Sphinx's signatures and doc fields; those of the C and C++ domains (`c:function`, `cpp:class`, …) with the signature kept as text in a `desc_signature` (and, for C, Sphinx's doc fields), as rstx has no C or C++ parser (C++ objects get the ids of Sphinx's newest scheme for their names, which for functions with parameters differ from Sphinx's); those of the standard and reStructuredText domains (`option`, `envvar`, `confval`, `rst:directive`, …). Other domains are kept as directives of unknown extensions.
- **Text roles**: abbr, kbd, guilabel, menuselection, file, samp, command, dfn, mimetype, envvar, option, program, makevar, regexp, plus the docutils roles.
- **Cross-reference roles** (`:ref:`, `:doc:`, `:numref:`, `:term:`, `:any:`, `:download:`, domain roles such as `:py:func:`) become `pending_xref` nodes that keep the target and explicit title. A per-document transform resolves what it can **within the same document** (labels, glossary terms, options, environment variables, objects, equations, grammar tokens). Everything else goes to an optional **host-supplied `XrefResolver` callback** (Rust trait, C callback, Python callable). With no resolver, the reference is shown as text, with Sphinx's warning for the roles that warn. This keeps project-wide knowledge out of the library: the LSP or an app can build an index and answer through the callback.
- **Explicitly out of scope**:
  - conf.py and any project configuration file;
  - multi-document builds, the global toctree, intersphinx, and the search index;
  - autodoc/autosummary and anything that imports Python;
  - Jinja themes and other Sphinx builders.
- **Unknown directives and roles** (third-party extensions) are kept with an info diagnostic, never a hard error: directives as `generic` nodes with their name, arguments, options and raw content (in a literal block), roles as `inline` elements with their name and text. The MyST writer writes them back as they were.

### Docstring mode (opt-in)
Python docstrings are the most common reST that is not a whole document: they are indented, often mix reST with the Google or NumPy conventions, and carry Markdown habits such as ```` ``` ```` fences and single backquotes meant as code. rstx supports it **without making the core parser lenient**: a front end turns the docstring into standard reST, which the unchanged, docutils-exact parser then parses.

- **Where**: the optional crate `rstx-docstring` (facade feature `docstring`, on by default), which depends on `rstx-core`; the facade's `rstx::docstring` combines it with the parser and, in the Sphinx dialect, with `rstx-sphinx`, whose `rstx-docstring` directive treats the docstring's fields as autodoc's descriptions do. It is a pure text-to-text transformation plus a map of positions; it does no I/O and imports no Python.
- **Pipeline**:
  1. **Dedent** like Python's `inspect.cleandoc`: the first line is kept apart, the common indentation of the others is removed, and leading and trailing blank lines are dropped.
  2. **Style**: `DocstringStyle::{Auto, Rest, Google, Numpy}`. `Auto` looks for Google section headers (`Args:`, `Returns:`, `Raises:`, `Yields:`, `Examples:`, `Note:`, `Attributes:`, …) and NumPy headers (`Parameters` underlined with `-`); with neither, the text is plain reST (Sphinx info fields such as `:param x:` included).
  3. **Google and NumPy sections become reST**, following Sphinx's **napoleon** extension (BSD-2-Clause, so behaviour and test cases can be ported): parameter sections become `:param name:`/`:type name:` fields, returns become `:returns:`/`:rtype:`, raises become `:raises Type:`, note/warning/see-also sections become admonitions, examples become doctest or literal blocks, and the other sections become rubrics. The same `napoleon_*` options that matter for single docstrings are offered (`use_param`, `use_rtype`, `use_admonition_for_examples`, `custom_sections`, …) as `DocstringOptions` fields.
  4. **Optional Markdown leniency** (`DocstringOptions::markdown_fences`, off by default): ```` ```lang ```` fences become `code-block` directives. Single backquotes are handled by a new `ParseOptions::default_role` (Sphinx's `default_role`, for example `literal` or `py:obj`), which is useful outside docstrings too.
- **Positions stay right**: the front end keeps a map from the generated reST back to the docstring (exact for text it copied, else the start of the line it came from), and the `Document`'s spans and diagnostics are mapped through it (`Document::map_source`), so they point into the docstring as the host passed it; the host adds the docstring's position in its file to underline the right place in the Python file.
- **Dialect**: the Python, Go, Java and JavaScript packages, the CLI and the LSP parse docstrings with `Dialect::SphinxSubset` by default (Rust and C callers choose the dialect in the parse options), so info fields, `:class:`/`:func:` cross-references (through the `XrefResolver`) and `versionadded` work as in Sphinx.
- **API**: `rstx::docstring::parse(src, &DocstringOptions, &ParseOptions) -> Result<Document, InputError>` and `parse_with` (with a `Host`); C ABI `rstx_parse_docstring(...)` with a `rstx_docstring_options` handle; Python `rstx.parse_docstring(text, style="auto")`; CLI `rstx tree --docstring [auto|google|numpy|rest]`; the LSP uses it for hover over Python symbols when a client asks for it.
- **Out of scope**: extracting docstrings from Python source (the host or the LSP does that), merging type annotations from signatures, and anything autodoc does.
- **Security**: the front end is linear in the input, bounded by the same `Limits`, and never panics; its output goes through the normal parser and its limits.


---

## Output formats
| Writer | Notes |
|---|---|
| **HTML5** | Class names and structure follow docutils' `html5_polyglot`, so existing CSS works. Math is written as LaTeX, as `MathML` (converted as docutils converts it, no script needed) or for `MathJax`. Has a fragment mode (body only) and a "Qt rich-text" profile (the HTML subset that Qt's `QTextBrowser` renders) for previews in Qt applications without a web engine. |
| **Markdown** | CommonMark, GFM (tables, footnotes), and **MyST** (directives kept as ```` ```{directive} ```` fences, so the conversion is lossless for Sphinx users). Anything lost in conversion is reported as a warning. |
| **JSON** | A versioned schema of the doctree. This is the universal interchange for languages without bindings. |
| **pseudo-XML** | Byte-for-byte docutils `pseudoxml` format, used by the conformance tests. |
| **Man pages** | roff with the `man` macros, byte for byte as docutils' `manpage` writer (`rst2man`) writes it apart from the generator comment, with references as text or with the macros `UR` and `MT`. Where docutils' writer fails on nodes it does not know (`header`, `meta`, Sphinx's nodes), rstx leaves out the header, `meta` and `pending` elements and writes the content of the others. |
| **LaTeX** | LaTeX for pdfTeX, or for XeTeX and LuaTeX, byte for byte as docutils' `latex` and `xetex` writers (`rst2latex`, `rst2xetex`) write it apart from the generator comment, with docutils' settings and templates (the preamble snippets, `docutils.sty`, the character maps and the templates are generated from docutils). Stylesheets are referred to, never embedded, and templates other than docutils' are given as text, so the writer reads no files. docutils' LaTeX writer changes three settings of the transforms, which are `ParseOptions` in rstx: `toc_by_writer` (`use_latex_toc`, tables of contents by `\tableofcontents`), `sectnum_by_writer` (`sectnum_xform` off, section numbers by LaTeX) and `citations_by_writer` (`use_bibtex`, citations from BibTeX databases); `convert` sets the first, and the trimming of the space before footnote references, as docutils does. |
| **ODT** | OpenDocument text as docutils' `odf_odt` writer (`rst2odt`) writes it: the same `content.xml`, built as an element tree and written as Python's `ElementTree` writes it (with a port of the parts of `ElementTree` the writer uses, which also parses raw ODT content and other stylesheets). docutils' default stylesheet is compiled in: `scripts/import_odt_data.py` generates its `styles.xml`, `settings.xml` and table styles as Rust constants from `styles.odt`, which nothing else needs. Packages are zip archives of stored files. Images are read through the file resolver, relative to the document's source; the creator and the date are options, as the writer reads neither the environment nor a clock. Its output is binary, so it has `Parser::to_odt` rather than a `Format`, and the bindings return bytes. |
| **Typst** | A document that compiles with Typst's built-in functions alone. Sections become headings, footnotes Typst's footnotes, tables of contents outlines, and the ids of elements labels that internal references link to; code is written as strings of `raw`, so that no indentation changes it. A preamble defines `rst-*` functions for what Typst has no counterpart of (title, admonitions, topics, sidebars, rubrics, citations, system messages), which templates can redefine. Math is converted from LaTeX through the `MathML` tree of the HTML writer's converter, to Typst's functions (`frac`, `attach`, `sqrt`, `mat`, `cases`, accents). There is no reference implementation to compare with; `scripts/check_typst.py` compiles the output of every fixture of the docutils corpora, and every formula of the MathML corpus, with Typst. |
| **DocBook** | A DocBook 5 article: the title, subtitle, bibliographic fields and abstract in its `info`, sections, footnotes at their first reference (`footnoteref` at the others), citations as `bibliolist`s, CALS tables with spans, math as `MathML` from the HTML writer's converter, ids as `xml:id`s and anchors. Admonitions without a DocBook element keep their kind as the `role` of the closest one; blocks after a section go into an untitled section. `scripts/check_docbook.py` validates the output of every fixture, and every formula, against DocBook 5.2's RELAX NG schema with lxml. |
| **XML** | docutils' XML (its `docutils_xml` writer, of the Docutils Generic DTD), byte for byte apart from the generator comment, with docutils' settings `newlines`, `indents`, `xml_declaration` and `doctype_declaration`; docutils reads it back. Raw XML is not checked for well-formedness. |
| Plain text | For search indexing and LSP hover. |
| Later | A normalising reStructuredText writer (for conversion; the LSP formats by editing the source instead, see "Editor integration"). |

---

## Public APIs and stability

### What is stable
From 1.0 on, semver covers these interfaces, which change incompatibly only in a major release:
- the Rust facade crate `rstx` (not the `rstx-*` crates under it, which are implementation details, see "Rust");
- the C ABI (`rstx.h`) and the C++ header `rstx.hpp`;
- the Python package and the JavaScript package.

The Go, Java and Ruby packages are **previews**: they are tested, released with the shared version and published like the others, but their APIs may still change in a minor release, also after 1.0, until each has a user outside the project. Their READMEs say so.

**Following docutils and Sphinx**: rstx 1.x follows the current releases of docutils and Sphinx, its references. When a newer docutils or Sphinx changes the document tree or the output (an attribute, the markup of a construct, a message), rstx follows it in a minor release, and the changelog names the versions of docutils and Sphinx it matches; hosts that depend on output byte for byte pin a minor version. Changes that break the API or the ABI come only in major releases.

**The document tree** is docutils' (and, in the Sphinx dialect, Sphinx's), so it changes as they change it, docutils 1.0 included (footnotes with a mandatory `label`, targets with content deprecated, ...):
- *Node kinds* (`NodeKind`, the `RSTX_NODE_*` values, the bindings' kinds) are only appended, in any release; a kind's number never changes, and none is ever reused. A kind that docutils or Sphinx removes stays, though the parser no longer makes it. `NodeKind` is `#[non_exhaustive]`, and every reader (C callers, the bindings, readers of the JSON and binary formats) must accept kinds it does not know.
- *Attributes and structure* follow the reference: which attributes a node has, their values, and which children it has may change in a minor release that follows a newer docutils or Sphinx, as the output does.
- *The formats* that carry the tree, JSON ([json.md](json.md)) and the binary format ([serialization.md](serialization.md)), are stable in their own right: rstx 1.x writes version 1 of each, with only the additions their documents allow, and a new version of either comes only with a major release.

### Rust
`rstx::parse(src, &ParseOptions) -> Document`, `rstx::parse_with(src, &ParseOptions, &Host)` for what the host supplies (file resolver, xref resolver, and the `Extensions` registry of its own directives, roles and transforms), `Document::root()` and node navigation, `rstx::html::to_string(&doc, &HtmlOptions)` and `rstx::html::parts` (and the other writers' modules), and `rstx::catalog::{directives, roles}(&ParseOptions, &Host)`, the directives (with their options) and roles a document can use in its dialect and language, for editors. The facade crate `rstx` is the semver-stable surface, and the `rstx-*` crates are implementation details: the workspace requires them at exactly its version (`=X.Y.Z`), so the facade always uses the crates released with it, and their docs say so. The release workflow runs `cargo-semver-checks` against the previous release, on the facade and the crates whose items it re-exports (`rstx-core`, `rstx-render`, `rstx-docstring`), as the tool does not follow re-exports from other crates.

**Convenience API** (in the facade crate; the common cases in one call, the full API stays underneath):
- **One-call conversion** with the secure defaults, returning only `InputError` (input too large): `rstx::to_html(src) -> Result<String, InputError>` (an HTML fragment with the safe profile), `rstx::to_markdown(src)` (GFM), `rstx::to_text(src)` and `rstx::to_json(src)`. System messages appear in the output as docutils shows them (report level 2 and up).
- **Conversion with diagnostics**: `rstx::convert(src, Format, &ParseOptions) -> Result<Converted, InputError>`, where `Converted` holds the output and the diagnostics, for callers who want to report problems.
- **A builder** that combines options and host, because `#[non_exhaustive]` structs can't be written as literals outside the crate: `rstx::Parser::new().dialect(Dialect::SphinxSubset).raw(true).files(&resolver).date(ts).parse(src)`, with `.to_html(src)` and friends on it too, and `.format(src, &FormatOptions)` for the formatter.
- **serde** (optional feature `serde`, off by default): `Document` implements `Serialize` with exactly the nested, versioned schema of the JSON writer, so `serde_json`, YAML and other serde formats work and agree with `rstx::to_json`. `Diagnostic`, `Span`, `Level` and `NodeKind` serialize as well. `Deserialize` of a `Document` (building an arena from the schema) comes later if a host needs it.
- The same shortcuts exist where the bindings are: the CLI's `rstx convert`, C's one-shot `rstx_convert(src, len, RSTX_FORMAT_HTML, &out)` (no document handle), C++'s `rstx::to_html(std::string_view)` and Python's `rstx.to_html(text)`.

### C ABI (`rstx.h`, prefix `rstx_`)
- **Opaque handles only**: `rstx_options`, `rstx_render_options`, `rstx_docstring_options`, `rstx_extensions`, `rstx_document` and `rstx_buffer`. Options are set through setters (`rstx_options_set_int(opts, RSTX_OPT_MAX_NESTING_DEPTH, 64)`), so new options never break the ABI. There are no public structs (see the FFI rules below).
- Nodes are addressed by `(doc, uint32_t id)`. Navigation: `rstx_node_kind(doc, id)`, `rstx_node_first_child`, `next_sibling`, `parent`, `rstx_node_attr`, `rstx_node_text(doc, id, const char** ptr, size_t* len)`, `rstx_node_span(doc, id, &start, &end, &line, &col)`. Borrowed strings stay valid while the document lives.
- Bulk export `rstx_document_serialize(doc, RSTX_SERIAL_BINARY, &buf)` hands the whole tree over in one call (used by Python and by other high-overhead FFIs), in the versioned binary format of `docs/serialization.md` or as JSON.
- Every call returns an `rstx_status`, and `rstx_last_error()` is thread-local. Diagnostics are read by index (`rstx_document_diagnostic_count`, `rstx_document_diagnostic`).
- `rstx_render(doc, RSTX_FORMAT_HTML, opts, rstx_buffer** out)`. There are callbacks for directives, roles, file resolution and xref resolution.
- **Stability rules**: enum values are only ever appended, and callers must handle unknown node kinds. The SONAME follows semver as cargo-c sets it: `librstx.so.0.<minor>` before 1.0 (each 0.x release may break the ABI), `librstx.so.<major>` from 1.0 on. `rstx_version()`, `rstx_abi_version()` and the `RSTX_ABI_VERSION` macro (a revision that changes with every incompatible change) are provided. The release workflow runs **libabigail `abidiff`** against the previous release and fails on an incompatible change unless `RSTX_ABI_VERSION` changed too. The header is generated by cbindgen but **committed and reviewed** as the contract.
- **Ownership, lifetimes and threads** are stated once, in the preamble of `rstx.h`: out-pointers are read only after `RSTX_OK`; the caller owns and frees every handle the library returns; borrowed strings live as long as the handle they come from; functions that take a `const` handle may share it between threads.
- **From 1.0 on**: the SONAME is `librstx.so.1` (`librstx.1.dylib` on macOS, which cargo-c derives from the major version; `rstx.dll` has none), and a minor release only adds functions and constants. `RSTX_ABI_VERSION` stays a revision of incompatible changes, so it does not change within 1.x; bindings check it and, within a revision, that the library has every function they use, as the Python and Ruby packages do now.
- **Symbol versions** (ELF only, from 1.0.0-rc.1 on): a linker version script gives each function the version node of the release that added it, `RSTX_1.0` for the functions of 1.0 and `RSTX_1.N` for those a minor release 1.N adds, each node depending on the one before; everything that is not an `rstx_*` function stays local. A function never moves to another node, and none is removed within 1.x. Packaging tools (`dpkg-shlibdeps`, rpm's dependency generator) then derive the oldest library a program works with from the functions it calls, and the dynamic loader refuses a library that is too old when the program starts instead of failing at the first call of a missing function. Before 1.0 there is no version script, as each minor release has a SONAME of its own.
- Building and installing uses **cargo-c**, which produces `.so`/`.a`, `rstx.pc` (pkg-config) and the headers. Distros, Gentoo included, can package it like any C library.

### C ABI rules that keep it friendly to ctypes and other FFIs
- **No structs passed or returned by value.** All data goes through out-pointers and plain scalars (`int32_t`, `uint32_t`, `size_t`, pointers), because by-value structs are fragile in ctypes, older cgo, JNA and others. Nodes are addressed as `(const rstx_document*, uint32_t node_id)` argument pairs.
- Fixed-width integer types only. No `bool` (use `int`), no C enums in signatures (use `int32_t` with `#define`/`enum` constants), and no varargs.
- Every string is returned as `(const char* ptr, size_t len)`, UTF-8, and not necessarily NUL-terminated. Inputs take an explicit length.
- Every callback type takes a `void* user_data` as its first argument.

### C++ (`rstx.hpp`, header-only, C++17)
RAII wrappers (`rstx::Document`, `rstx::Options`), `std::string_view` text, range-for over children, errors thrown as `rstx::Error`, and callbacks written as C++ functions for directives, roles, file reading and xref resolution. It wraps the C ABI only, so the C++ side has no ABI of its own to maintain.

### Python: pure-Python package `rstx` over the C ABI using `ctypes` (no PyO3, maturin or cffi)
- The package (`bindings/python/src/rstx/`) contains only Python code.
  - `_ffi.py` declares `argtypes`/`restype` for every `rstx_*` function, mirroring `rstx.h`. A CI script checks it against the header so the two cannot drift.
  - Above it sits a Pythonic layer: `parse()`, `Document` (with `render()`), `Node`, and `Diagnostic` as a dataclass; options are keyword arguments, typed as the `TypedDict`s `ParseOptions` and `RenderOptions`.
- **Library loading**, in this order:
  1. the `RSTX_LIBRARY` environment variable;
  2. the copy bundled inside the wheel (`rstx/_lib/librstx.so.*` / `.dylib` / `rstx.dll`);
  3. the system library through `ctypes.util.find_library("rstx")`.

  The third option lets distros (Gentoo included) package the Python module against the system `librstx`. At load time the module checks `rstx_abi_version()` and refuses a library with another ABI revision, or an older release of the same revision that lacks a function the module declares, naming the function.
- **Memory and lifetime**:
  - Handles are owned by Python objects and released with `weakref.finalize`. `Document` is also a context manager.
  - Threads: ctypes releases the GIL during each call, and free-threaded Python has none, so a `Document` counts the calls that use its handle under a lock; `close()` frees it at once if none runs, or else the last of them frees it (without waiting, so a callback may close the document it runs for). Caches shared between threads are filled before they are shared.
  - `Node` objects hold a strong reference to their `Document`, so a borrowed string can never outlive its document.
  - Strings are copied out with `ctypes.string_at(ptr, len).decode()`.
- **Performance caveat and mitigation**: each ctypes call costs about 0.5–1 µs, so walking a large tree node by node from Python would be slow. The C ABI therefore gets **bulk entry points** that Python prefers:
  - `rstx_render(...)`: the whole conversion happens in one call.
  - `rstx_document_serialize(doc, RSTX_SERIAL_BINARY, &buf)` (or `RSTX_SERIAL_JSON`): one call exports the whole tree, which Python decodes once. The binary format (`docs/serialization.md`) is flat arrays of node records (`id, kind, parent, first_child, next_sibling, text, attributes, span, line, column`), attribute records and a table of distinct strings, read with `struct`, so it builds the full tree with no per-node FFI calls.
  - Per-node navigation calls remain available for lazy or small use.
- **Callbacks** (custom directives, roles, file and xref resolvers) use `ctypes.CFUNCTYPE`. The wrapper keeps callback objects alive for as long as the registry exists and catches every Python exception inside the trampoline, as none may unwind across C: an `Exception` of an extension becomes a system message and one of a file reader the document's message about the file, while exceptions of xref resolvers and those that are no `Exception` (`KeyboardInterrupt`, `SystemExit`) are kept, per thread and library call, and raised once the call returns; until then the other callbacks of the call fail at once. The GIL is held during the callback; ctypes does this automatically.
- **Packaging without maturin or cffi**:
  - `pyproject.toml` uses `hatchling` with a small custom build hook. The hook runs `cargo cbuild -p rstx-capi --profile release-capi --library-type cdylib` (cargo-c) in a checkout of the repository, or takes the library `RSTX_LIBRARY` names, copies it into `rstx/_lib/`, and tags the wheel **`py3-none-<platform>`**.
  - Because ctypes needs no compiled extension module, **one wheel per platform serves every CPython version and PyPy** (no abi3 matrix), free-threaded builds included.
- **Supported Pythons**: every CPython that has not reached its end of life, their free-threaded builds (from 3.14 on, where free threading is supported) and PyPy; `requires-python` names the oldest, and CI tests each of them, as `scripts/check_python_versions.py` checks against the package's classifiers, and CPython 3.14 and 3.15 also with their JIT on (uv's builds, `PYTHON_JIT=1`; a test fails if it is off). A CPython may be dropped once it has reached its end of life.
  - `cibuildwheel` builds manylinux, musllinux, macOS (arm64 and x86_64) and Windows wheels, one per platform (`py3-none-<platform>`, as the package is pure Python), and `auditwheel`/`delocate` repair them.
  - There is also an sdist. It has no Rust sources, so a wheel built from it bundles the library `RSTX_LIBRARY` names, or none: the package then loads the system's `librstx`.
- **Typing**: inline type hints plus `py.typed`. `mypy --strict` runs in CI.
- **Bonus**: the Python test suite exercises the real C ABI end to end, so it doubles as a C ABI conformance suite.
- Extras:
  - `rstx.docutils_compat.publish_parts(...)`, a drop-in that speeds up existing tools;
  - `rstx.docutils_compat.to_docutils(doc)`, which builds a real `docutils.nodes` tree from the bulk serialization so that docutils pipelines can use the fast parser.

### Go: package `rstx` over the C ABI with cgo (`bindings/go`)
- The module `github.com/eseifert/rstx/bindings/go` finds `librstx` with pkg-config (`#cgo pkg-config: rstx`), so it builds against the installed library like a C program; it has no other dependencies.
- **API in the style of Go's standard library**: `Parse([]byte, ...ParseOption)` and `ParseString`, `Convert([]byte, Format)` and `ConvertString` (as `regexp` names the variants for strings), `Document.Render(Format, ...RenderOption)` and `Document.HTMLParts`. Options are values in the manner of `encoding/json/v2`: functions such as `RawEnabled(true)` and `MaxNodes(n)`, and the enumerations (`DialectSphinx`, `SmartQuotesOn`, `HTMLFlavorSphinx`, `MathOutputMathML`, ...) are options themselves; initialisms keep their case (`LaTeXPreamble`, `TOCByWriter`), and options of one writer only carry its name (`HTMLProfile`, `ODTLinks`, `LaTeXBibtex`). Failures are `*Error`s shaped as `os.PathError`: the sentinel error of the failure (`ErrTooLarge`, `ErrInvalidUTF8`, ...) in `Err`, which `Unwrap` returns for `errors.Is`, and the library's message; a closed document returns `ErrClosed` itself.
- **The tree as Go values**: `Document.Root` copies the tree once from the bulk serialization (`RSTX_SERIAL_BINARY`) into `*Node`s linked as `golang.org/x/net/html` links its nodes, with the iterators `ChildNodes`, `Descendants` and `Ancestors`; attribute values are `Value`s with a kind, like `log/slog`'s (`Int64Value`, `Value.Int64`). The strings are slices of one copy of the string data. The node kinds are constants generated from `rstx.h` (`scripts/gen_go_kinds.py`, checked in CI).
- **Cross-references** the document cannot resolve go to an `XrefResolver`, an interface with a function adapter (`XrefResolverFunc`), as `net/http` pairs `Handler` and `HandlerFunc`.
- **Directives and roles** are `ExtensionFunc`s registered on an `Extensions` value with `AddDirective` and `AddRole` (itself a parse option, as `http.ServeMux` registers handlers): a function builds nodes through its `*ExtensionContext` (not `Context`, which would read as `context.Context`) and returns the ids of those that take its place, or an error, which becomes a system message (`*ExtensionError` sets the level). The context's building methods keep the first error, as `bufio.Writer` does, instead of returning one each, and the context stops working after its call.
- **Docstrings**: `ParseDocstring` parses in the Sphinx dialect unless an option says otherwise, as the Python package does. napoleon's settings are parse options too, which `Parse` ignores, as `encoding/json/v2` ignores the options that do not apply to an operation.
- **Files** come from an `fs.FS` (`Files(fsys)`, for parsing and rendering alike), read in pieces into the library's sink so that its size limit stops large files early; paths that `fs.FS` cannot express (with `..`, or absolute) are refused, and `(*os.Root).FS` also refuses symbolic links that lead out. `FileRoot(dir)` lets the library read below a directory itself. The callbacks are exported Go functions whose user data is a `cgo.Handle`, deleted when the call is done. They recover panics instead of unwinding into the library, which gets a failure, and the panic continues on the calling goroutine once the library returns.
- **Memory**: the library's document is freed by `Document.Close`, or by a cleanup (`runtime.AddCleanup`) when the `Document` is collected; nodes copied before stay valid. A read-write lock keeps `Close` from freeing a document another goroutine renders.
- `rstx_last_error` is per thread, so each call into the library and the read of its message run with the goroutine locked to its thread.

### Java: package `de.erichseifert.rstx` over the C ABI with the Foreign Function and Memory API (`bindings/java`)
- Java 22 or later, whose `java.lang.foreign` calls C without JNI or generated glue: `Native` declares a downcall handle for each function of `rstx.h` it uses and wraps it in a typed static method; `scripts/check_java_ffi.py` checks their layouts against `rstx.h` in CI, as a wrong one can crash the process. There is no other dependency. The library is the file that the system property `rstx.library` or `RSTX_LIBRARY` names, or the jar's copy for the platform, or `rstx` from `java.library.path` (`System.loadLibrary`), or from the operating system's search; its ABI revision is checked when it is loaded, as the Python package checks it. As the module calls restricted methods, applications run it with `--enable-native-access`.
- **The library is bundled** in the jar for the platforms of the Python wheels (Linux x86_64 and aarch64 with glibc and with musl, macOS x86_64 and arm64, Windows x86_64), at `de/erichseifert/rstx/native/PLATFORM/`, with the libraries they depend on that the wheels carry (`libgcc_s` in the musllinux wheels, which auditwheel puts into `rstx.libs/`), at their paths in the wheel, as the library finds them relative to itself, and an `index` of the files: one jar works everywhere, as sqlite-jdbc's does, at the cost of its size (about 4 MB per platform before compression). The libraries are those of the wheels (`scripts/java_natives.py` takes them out), which are built for old glibc versions in manylinux containers and as shared libraries for musl, unlike the C archives' static musl libraries. At first use, the package copies the platform's files into a new temporary directory (`Files.createTempDirectory`, only for the user on POSIX systems), loads the library and deletes them, which POSIX systems allow for a loaded library; on Windows the copy stays. The platform's C library is recognised by musl's loader in `/proc/self/maps`.
- **API in the style of Java's standard library**: `Document.parse(String|byte[], ParseOptions)`, `Document.render(Format, RenderOptions)`, `Document.htmlParts`, and `Rstx.convert` for one call. Options are immutable objects made with builders (`ParseOptions.newBuilder()...build()`, `toBuilder()`), as `java.net.http` makes its requests; enumerations are Java enums. Values out of range throw `IllegalArgumentException` from the builders, where they are set, input the parser refuses an unchecked `RstxException` with a `Code`, and a closed document `IllegalStateException`. `AttributeValue.None` is an enum of one value, as Python's `None` is one object.
- **The tree as Java objects**: `Document.root()` copies the tree once from the bulk serialization (`RSTX_SERIAL_BINARY`) into immutable `Node`s with `children()` (a `List`), `descendants()` and `ancestors()` (`Stream`s) and `Optional` links; attribute values are records of the sealed interface `AttributeValue`, for `switch` patterns. Spans and diagnostics are converted to offsets in UTF-16 code units, which index Java's string of the source, as the JavaScript package does. `NodeKind` is an enum generated from `rstx.h` (`scripts/gen_java_kinds.py`, checked in CI), with `UNKNOWN` for kinds of newer libraries.
- **Files** come from a `FileResolver`, a functional interface that opens a file as an `InputStream` (copied into the library's sink in pieces, so that its size limit stops large files early) and reports why it cannot with the JDK's exceptions (`NoSuchFileException`, `AccessDeniedException`, `SecurityException` for files the host does not allow); `FileResolver.below(root)` reads below a directory of any `java.nio.file` file system, refusing paths that lead out, also through symbolic links. `fileRoot(dir)` lets the library read below a directory itself. The callback is one upcall stub; its user data is the id of an entry in a registry that holds the resolver for the duration of the call. An exception must not leave an upcall (the JVM would end), so the callback catches unexpected ones and the parse or render throws them again once the library returns.
- **Cross-references** the document cannot resolve go to an `XrefResolver`, a functional interface from an `Xref` record to an `Optional<XrefTarget>`; its exceptions are thrown again once the parse returns.
- **Directives and roles** are `Extension`s, functional interfaces registered in an immutable `Extensions` registry (a `Directive`, made with a builder, describes a directive's arguments and content with docutils' names). An extension builds `ExtensionContext.Element`s, handles whose methods (`appendText`, `appendChild`, `parseInline`, `parseContent`, ...) return the element so that calls chain, and returns those that take its place. A checked `ExtensionException` becomes a system message of its level; other exceptions, bugs such as building what the library refuses (`IllegalArgumentException`) or using a context after its call (`IllegalStateException`), are thrown again once the parse returns.
- **Docstrings**: `Document.parseDocstring(String, DocstringOptions, ParseOptions)`, with napoleon's settings in their own immutable options, parses in the Sphinx dialect unless the parse options set a dialect.
- **Memory**: `Document` is `AutoCloseable`; a `Cleaner` frees the library's document when it is collected without `close()`, and a reachability fence keeps that from happening during a call. A read-write lock keeps `close()` from freeing a document another thread renders. Temporary memory is a confined `Arena` per call.
- `rstx_last_error` is per thread. Each failing call reads it right after the call; a virtual thread cannot move to another carrier thread in between, as nothing there blocks.

### Ruby: gem `rstx` over the C ABI with the ffi gem (`bindings/ruby`)
- Every maintained Ruby (3.3 or later; CI tests each series, as `scripts/check_ruby_versions.py` checks against their end-of-life dates, and the newest release, also with YJIT and, from 4.0 on, ZJIT, compiling every method at its first call; a test fails if the JIT expected is off) and the [ffi](https://github.com/ffi/ffi) gem, the usual way for Ruby to call C without a compiled extension, as ctypes is Python's: `Rstx::ABI` lists every function of `rstx.h` with its C types as the header writes them (`scripts/check_ruby_ffi.py` compares them in CI, as a wrong one can crash the process), and `Rstx::Native` attaches them; these and the gem's other glue are private constants, and `Rstx.library_path` and `Rstx.library_version` say which library was loaded. The library is the file `RSTX_LIBRARY` names, or the copy in a platform gem (`lib/rstx/native/`, its files listed in an `index`, the library first), or `rstx` from the system's search; its ABI revision is checked when it is loaded, and a library of the same revision that lacks a function the gem declares is refused with a `LoadError` that names it, as in the Python package.
- **Platform gems** (`x86_64-linux-gnu`, `aarch64-linux-gnu`, `x86_64-linux-musl`, `aarch64-linux-musl`, `x86_64-darwin`, `arm64-darwin`, `x64-mingw-ucrt`) bundle the libraries of the Python wheels, as the Java package's jar does, and the gem without a platform loads the system's `librstx`, as the Python sdist does; RubyGems picks the gem of the platform.
- **API in Ruby's manner**: `Rstx.parse(text, **options)` returns a `Document`, and with a block closes it when the block returns, as `File.open` does; `Rstx.convert`, `Rstx.to_html` and the others convert in one call. Options are keyword arguments with symbols for their choices (`dialect: :sphinx`, `render(:html_page)`); an unknown one raises `ArgumentError` (`unknown keyword: :name`, Ruby's own message), a value of the wrong type `TypeError`, a value the library refuses `ArgumentError`, input it refuses `Rstx::InputError`, and a closed document `Rstx::ClosedError`; the gem's errors are `Rstx::Error`s (`FileNotAllowedError` and `ExtensionError` too), whose `status` names the library's refusal as a symbol (`:too_large`, ...). Levels are numbers or their names (`level: :warning`, `report_level: :none`). Value objects (`Diagnostic`, `TargetName`) are `Data` classes; levels are integer constants with names, as `Logger`'s are. Strings that are not UTF-8 or binary are converted to UTF-8; output is UTF-8, ODT binary.
- **The tree**: `Document#root` reads the tree once from the bulk serialization (`RSTX_SERIAL_BINARY`, decoded with `String#unpack`) into nodes that are `Enumerable` over their children and read attributes with `[]`, `fetch` and `key?`, as Nokogiri's nodes and `Hash` do; `each_node`, `each_descendant` and `each_ancestor` take kinds, as rubocop-ast's nodes do, and return `Enumerator`s without a block. Spans are `Range`s of byte offsets, which `String#byteslice` takes. Kinds are docutils' names (`node.name`), from `rstx_node_kind_name`, so kinds of newer libraries need no update of the gem.
- **Callbacks** (`files:`, `xrefs:`, and the blocks of `Extensions#directive` and `#role`) are callables or blocks that the library calls through `FFI::Function`s, which the options or the registry keep alive. Nothing may unwind through the library's frames, and the ffi gem neither catches a `return`, `break` or `throw` of a block nor raises a callback's exception: each callback runs the user's code in a fiber of its own (`Fiber.new(blocking: true)`), where such jumps become `LocalJumpError` and `UncaughtThrowError`, and rescues every exception. File readers return a `String`, an `IO` (read in pieces, so that the size limit stops large files early) or `nil`, and refuse files with `Errno::ENOENT`, `Errno::EACCES` and `Rstx::FileNotAllowedError`, as Ruby's file methods would; other errors become the document's message. `Rstx::ExtensionError` and other `StandardError`s of extensions become system messages, as in the Python package, while exceptions of cross-reference resolvers, and every exception that is not a `StandardError` (`Interrupt`, `SystemExit`), are raised again once the library returns; until then the callbacks fail at once. An extension context raises `Rstx::ClosedError` once its call is over, instead of using the library's freed context.
- **Memory**: strings go to the library in memory of its own (`FFI::MemoryPointer`), never as pointers into Ruby strings, which the garbage collector can move (compaction) while the library runs Ruby code or runs without the GVL. A document is freed by `close` or by an `FFI::AutoPointer` when it is collected; a lock and a count of running calls keep `close` from freeing a document that another thread renders, and nodes keep their document alive.
- **Threads**: parsing, rendering, converting and serializing release the GVL (the ffi gem's `blocking: true`), so other threads run meanwhile; callbacks take it again. `rstx_last_error` is per thread, and CRuby's threads keep their native thread.

### JavaScript: WebAssembly with wasm-bindgen (`crates/rstx-wasm`, `bindings/js`)
- The crate `rstx-wasm` (not published to crates.io) compiles the facade crate for `wasm32-unknown-unknown` and exports its API with wasm-bindgen; `bindings/js` is the npm package `@rstx/rstx` around the generated bindings (`--target web`). It runs in browsers, Node.js, Deno and bundlers without native code, which also suits web previews and playgrounds. It does not go through the C ABI: in WebAssembly the Rust API is cheaper to reach directly.
- **API in JavaScript's manner**: `parse(source, options)` (a string or UTF-8 bytes), `parseDocstring(source, options)` (with napoleon's settings among the options, in the Sphinx dialect unless they say otherwise), `convert(source, format)`, and `Document` with `render(format, options)`, `htmlParts(options)`, `source`, `root` and `diagnostics`. Options are objects with camelCase keys, typed as the TypeScript interfaces `ParseOptions` and `RenderOptions`; unknown keys and values of the wrong type throw `TypeError`s and values out of range `RangeError`s, so typos do not go unnoticed. Input the parser refuses throws a `RangeError` (`code` `ERR_INPUT_TOO_LARGE`) or a `TypeError` (`ERR_ENCODING_INVALID_ENCODED_DATA`, as a fatal `TextDecoder` throws), with codes as Node.js's errors carry them. `version` is a constant, as `process.version` and the versions of other packages are; `htmlParts` returns the typed `HtmlParts`, with camelCase names.
- **The tree as plain objects** in the shape of unist (the syntax trees of the unified ecosystem): `type` (docutils' names, and `"text"` for text, as in every unist tree, so that `unist-util-visit(tree, "text")` finds it; typed as `Text | Element`), `children`, `value`, `attributes`, and `position` with 1-based lines and columns and offsets in UTF-16 code units, so that they index the JavaScript string of the source; the tree is built once, without recursion, and outlives the document. Diagnostics have docutils' `level`, its lower-case name as `severity`, and the included `file` their line is in, as vfile's messages name it; `source` (the text) is copied out of the module once.
- **Callbacks** are JavaScript functions in the options, called synchronously during the parse or render: `files(path, directive)` returns a file's text or bytes (or `null`), and its exceptions are mapped by the `code` Node.js's `fs` gives them (`ENOENT`, `EACCES`, `ERR_ACCESS_DENIED`), so that `readFileSync` works as it is; other exceptions become the document's message. `xrefs(ref)` returns a URI or `{uri, title}`; its exceptions are thrown again once the parse returns.
- **Directives and roles** are functions in an `extensions` option (`{directives: {name: {run, requiredArguments, hasContent, ...}}, roles: {name: run}}`). The parser's context is borrowed and cannot be handed to JavaScript, so a function gets a `Context` that records what it builds (`createElement` returns ids that count the elements it made; its TypeScript type is an interface, without the `free` of wasm-bindgen's class, and it throws `ERR_INVALID_STATE` once its call is over); once it returns, the recording is replayed on the parser's context (so nothing it builds is stored during the call, and its `remainingBytes` stays the same). As the parser's `Directive` and `Role` must be `Send + Sync`, which JavaScript functions are not, they hold indexes into a registry of the thread, filled for the duration of each parse (parses inside a function nest). An exception becomes a system message, of the exception's `level` if it has one, as the Python package's `ExtensionError` chooses it.
- **Memory**: documents live in the module's memory; `free()` and `Symbol.dispose` (for `using`) free them, and a `FinalizationRegistry` frees the others when they are collected.
- **Loading**: the package's `node` export condition reads the module with `fs` and instantiates it synchronously; the default entry (browsers, bundlers, Deno) fetches it from next to the JavaScript file with top-level `await`. Both export the same functions.
- **Hash seeds**: a start function, which runs when the module is instantiated, seeds the parser's hash maps from `crypto.getRandomValues` (`rstx::set_hash_seed`), as WebAssembly has no randomness of its own; where `crypto` is missing, from `Math.random` and the time.
- `js-sys` is used without its default features, which would add `futures-util` and code that needs `eval`, which strict content security policies refuse.

### Other languages
Through the C ABI, whose rules above suit their FFIs: .NET (P/Invoke), Lua, Zig. The repository has examples for C and C++ only.

---

## Editor integration

### LSP server (`rstx-lsp`)
- Built with `lsp-server` (rust-analyzer's synchronous crate) in a single-threaded loop, which skips changes superseded by the next message; `tower-lsp-server` was the alternative and is not needed.
- Features, in order:
  1. diagnostics (system messages);
  2. document symbols (section outline);
  3. folding ranges;
  4. go-to-definition, references and hover for targets, labels, substitutions, footnotes, citations and in-document `:ref:`/`:term:`;
  5. completion of directives and their options, roles, and labels;
  6. semantic tokens;
  7. document links;
  8. rename for labels;
  9. formatting: edits of the source (section adornments as long as their titles, no trailing whitespace, one line end at the end), kept only if the result parses to the same tree apart from system messages, by the facade's public `rstx::formatter` (`edits`, `apply`, `same_tree`, and `format` for all of them at once), which `rstx fmt` uses too. Writing the tree anew (with the reST writer) would lose what leaves no node, such as `include`, `role` and `default-role`, and rewrite every line;
  10. a lightweight **workspace label index** built by the LSP itself (in the Sphinx dialect, on by default). It scans the `.rst` files in the editor workspace using the same single-document parser and answers `:ref:`/`:doc:` through the `XrefResolver` hook. The LSP never reads conf.py, and the library stays single-document.
- LSP settings (from the client) supply `languageCode`, `dialect`, `tags` (for `only`), `defaultRole`, `workspaceIndex` and `maxDiagnostics`; files are read below the first workspace folder.
- Kate: document the `lspclient` user-settings snippet, then upstream an `rstx` server to the `"rst"` entry of Kate's `lspclient/settings.json` (since Kate 26.12, a language lists alternative servers with priorities, and the entry offers esbonio). The server also works in VS Code, Neovim, Helix and Emacs at no extra cost.

---

## License and governance
- **MIT OR Apache-2.0**: `LICENSE-MIT`, `LICENSE-APACHE`, and SPDX `MIT OR Apache-2.0` in every file; files ported or generated from third-party material add its license to the expression. The repo is REUSE-compliant (`reuse lint` in CI).
  - The MIT option makes it GPL-2.0-compatible for KDE. Apache-2.0 adds a patent grant.
- Third-party material:
  - docutils is mostly public domain with some BSD-2 parts, and Sphinx is BSD-2-Clause. Both allow porting behaviour and test fixtures.
  - Keep a `LICENSES/` attribution for any copied fixtures or data (docutils' footnote symbols, language/label tables, and similar data).
  - Check each fixture's file header before importing it.
  - `COPYRIGHT.md` lists the third-party code and data that is shipped, with its holders and licenses. Every package carries it with the license texts (`LICENSE-*`, `LICENSES/`), and the `license` fields of `rstx-core`, `rstx-render`, `rstx-sphinx`, `rstx-docstring` and the Python package name the additional licenses.
- Contributions: **DCO** (`Signed-off-by`), not a CLA. Also CONTRIBUTING.md, CODE_OF_CONDUCT.md, SECURITY.md, issue/PR templates, and Dependabot/Renovate.
- Supply chain: `cargo-deny` (with an allowed-licenses list), releases only from signed tags through the release workflow (see "Releases"), with build provenance and an SBOM (`cargo-cyclonedx`), and the OpenSSF Scorecard.
- MSRV: latest stable minus about 6 months, declared in `rust-version`.

---

## Releases

Releases are made from tags: pushing a signed tag starts a workflow that checks, builds and publishes everything. Nothing is published by hand, except the placeholder 0.0.0 releases that reserve the names (on crates.io, PyPI and npm; npm's trusted publishing can only be set up for a package that exists). RubyGems' pending trusted publishers need no placeholder: the first release creates the gem, with the id of the account that will own it in the `release` environment's variable `RUBYGEMS_OWNER_ID`. Maven Central reserves no names: its namespace (the group `de.erichseifert`) is verified for the publishing account in the Central Portal.

- **One version** for everything: the crates, the C library, the C++ header, the Python package, the Java package, the Ruby gem, the JavaScript package and the Go module share the workspace version (`workspace.package.version`), following semver (before 1.0, a minor version may break compatibility); the Go, Java and Ruby packages are previews, which may break compatibility in a minor version also after 1.0, see "What is stable". A minor version may change the output to follow a newer docutils or Sphinx; the changelog names the versions it matches. Tags are `vX.Y.Z`, or `vX.Y.Z-rc.N` for release candidates.
- **Preparing a release**: a pull request bumps the version (`Cargo.toml`, `bindings/python/pyproject.toml`, `bindings/java/pom.xml`, `bindings/ruby/lib/rstx/version.rb` and `bindings/js/package.json`) and moves the "Unreleased" entries of `CHANGELOG.md` (Keep a Changelog format) under the new version. Once it is merged and CI passed on `main`, a maintainer tags that commit with a signed, annotated tag and pushes it. A repository ruleset lets only maintainers create `v*` tags.
- **The release workflow** (`.github/workflows/release.yml`, run on `push` of `v*` tags):
  1. *Verify*: the tag is signed by a maintainer (GitHub must have verified the signature with a key of the account whose verified email is the tagger's; the maintainers are listed in the workflow), it is on `main`, its version is the workspace version, the Python package's, the Java package's and the JavaScript package's, `CHANGELOG.md` has its section, and CI passed on the tagged commit. `scripts/release_check.py VERSION` runs the version and changelog checks locally.
  2. *Compare with the previous release tag*: `cargo-semver-checks` for the Rust API (the facade and the crates it re-exports from) and `abidiff` for the C ABI. A break needs the matching version bump, or the workflow stops.
  3. *Build*: the C library with headers, pkg-config file and CMake configuration (cargo-c) for Linux (x86_64 and aarch64, glibc and musl), macOS (arm64 and x86_64) and Windows (x86_64); the `rstx` and `rstx-lsp` binaries; the Python wheels (cibuildwheel) and sdist; the npm package (built, tested and packed); the Java package's jars with sources and API documentation, unsigned (`mvn -P release`), with the libraries of the Python wheels bundled and tested on each of their platforms (in a container for Alpine Linux); the Ruby gems, a platform gem with the library of each wheel, tested on its platform (Alpine Linux in a container too), and the gem without a platform; the crate packages (`cargo package`).
  4. *Check the binaries*: [Crossbin](https://github.com/eseifert/crossbin) reads the archives, wheels and gems without running them. The workflow stops if a binary needs something that other computers lack: a library that only the runner has, a newer macOS than 11.0, or a newer glibc than 2.34 (for wheels, than their names promise).
  5. *Benchmark* the tagged commit against docutils on the benchmark corpus and keep the numbers for the release notes.
  6. *Attest*: `SHA256SUMS`, an SBOM (`cargo-cyclonedx`) and GitHub artifact attestations (build provenance).
  7. *Publish*, in a job that starts only after everything else succeeded, in the `release` environment, which only `v*` tags may deploy to: the crates to crates.io in dependency order, the Python package to PyPI, the JavaScript package to npm (release candidates with the dist-tag `next`) and the Ruby gems to RubyGems, all through trusted publishing (OIDC, no stored tokens; npm also attests the package's provenance), the Java package to Maven Central, which has no trusted publishing (the Central Portal's plugin uploads the jars, signed with the release key, with a token of the Portal; the environment's secrets `MAVEN_CENTRAL_USERNAME` and `MAVEN_CENTRAL_PASSWORD` hold the token, `MAVEN_GPG_KEY` and `MAVEN_GPG_PASSPHRASE` the armored private key of a key that signs only rstx's releases, listed in `SECURITY.md`, and its passphrase), the tag `bindings/go/vX.Y.Z` on the same commit, by which Go finds the module's version, then the GitHub Release with the changelog section as notes, the artifacts, checksums, SBOM and benchmark numbers. Release candidates become pre-releases everywhere.
- **If publishing fails halfway**: re-running the publish job finishes it, as it skips the crates, files and packages that are already published. crates.io, PyPI, npm, RubyGems and Maven Central do not allow replacing a version, so a broken release is fixed forward with a new patch version (and yanked if it is harmful), never by moving a tag.

---

## Roadmap

The stages in order; each builds on the ones before it.

Until 1.0, the scope is fixed: no new writers, bindings or dialects. The work toward 1.0 is consolidation (reviews of the Rust API, the C ABI and the bindings' APIs before they are frozen), validation (comparisons with docutils and Sphinx on large real-world corpora, and integrations with first outside users, whose requests come before the freeze) and release candidates, besides fixes.

| Scope | Done when |
|---|---|
| Repo, workspace skeleton, CI (fmt, clippy, test, deny, reuse, MSRV), licenses, governance files, fuzz scaffolding; reserve the crates.io and PyPI names | Green CI on Linux, macOS and Windows |
| Core parser, doctree, all docutils directives/roles/transforms, pseudo-XML writer, `rstx tree` CLI command | 100% of the ported docutils parser/functional tests pass, apart from documented security-default deviations; fuzzers run 24 h without findings |
| HTML5, Markdown/GFM/MyST, JSON, text writers; `rstx convert`; the convenience API (`to_html` and friends, `convert`, the `Parser` builder) and the optional `serde` support; benchmarks | HTML matches docutils on the corpus (normalised diff); `serde_json` output equals the JSON writer's; benchmarks published |
| C ABI + `rstx.h` (with bulk serialization), `rstx.hpp`, ctypes Python package + platform wheels, cargo-c install; the release workflow (see "Releases"); **0.1 release** | C/C++ example programs and Python tests pass under ASan; abidiff baseline set; 0.1 published from its tag by the release workflow |
| `rstx-lsp`, single-file features; Kate config docs | Usable in Kate: diagnostics, outline, folding, go-to |
| `rstx-sphinx` subset (see "Sphinx: a reasonable subset" above), `XrefResolver` hook across Rust, C and Python; optional LSP workspace label index | Every file in the CPython `Doc/` and Linux `Documentation/` trees parses without crashing or errors (warnings for unknown extension directives are fine); subset directives render the same as Sphinx single-page HTML on golden samples |
| Upstream Kate LSP default | Kate starts `rstx-lsp` for `.rst` files without any user configuration |
| Docstring mode (see "Docstring mode" above): `rstx-docstring` with dedent, style detection and the napoleon-style Google/NumPy conversion, line mapping, `ParseOptions::default_role`; C, Python, CLI and LSP entry points | Google and NumPy docstrings convert to the same reST as napoleon on its ported test cases; spans of diagnostics point into the original docstring; the docstrings of the CPython standard library parse without crashing |
| **1.0 release**: API and ABI freeze after the reviews and release candidates, validation on real-world corpora and with outside users, a documentation site built with rstx, OSS-Fuzz onboarding, a support policy (MSRV, reference versions, platforms, security response) | — |

---

## Open questions
- None at the moment. (Math in HTML was settled as follows: the writer writes LaTeX by default, `MathML` converted from LaTeX by a port of docutils' `latex2mathml` (checked against docutils on every formula of its tests and several hundred more), or LaTeX for `MathJax`. Qt's rich text has no `MathML`, so its profile is best used with LaTeX.)

---

## Testing strategy
- `cargo test --workspace`: unit tests, the docutils conformance suite (pseudo-XML golden files), and writer golden tests.
- **Differential testing**:
  - docutils (from pip, in CI) runs over the corpus, and its pseudo-XML and normalised HTML are diffed against `rstx`. This is the primary bar.
  - For the Sphinx subset, there is a small golden set of single-file samples, each rendered once with Sphinx and checked in. Sphinx does not run in the regular CI.
- `cargo fuzz run parse` (and the other targets) for a fixed time in CI, plus longer local runs; Miri on `rstx-capi`.
- C/C++: compile `examples/c/*.c` and `examples/cpp/*.cpp` against the installed `rstx.pc` with `-fsanitize=address,undefined` and run them; `abidiff` against the previous release (in the release workflow).
- Python: `cargo cinstall` into a prefix → `RSTX_LIBRARY=PREFIX/lib/librstx.so python -m unittest` over `bindings/python/tests`, with `mypy --strict`; a header/`_ffi.py` signature-drift check; one wheel built through `cibuildwheel`, installed into a clean venv on the oldest supported CPython (3.11), the newest and on PyPy, then smoke-tested.
- LSP: integration tests that drive `rstx-lsp` over stdio with scripted JSON-RPC sessions, plus a manual check in Kate: open an `.rst`, confirm diagnostics, outline and go-to-definition.
- Benchmarks: `cargo bench` against docutils timing on the same corpus.
- Convenience API: doctests for every one-call function; a test that `serde_json::to_string(&doc)` equals the JSON writer's output for the whole corpus.
- Docstring mode: napoleon's test cases (from Sphinx's `tests/test_ext_napoleon_docstring.py`) ported as golden files, with the expected reST generated by running napoleon's `GoogleDocstring`/`NumpyDocstring` standalone (no Sphinx build), the same way the docutils fixtures are generated; line-map tests that check diagnostic positions in indented docstrings; a fuzz target for the front end.
