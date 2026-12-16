# rstx

[![CI](https://github.com/eseifert/rstx/actions/workflows/ci.yml/badge.svg)](https://github.com/eseifert/rstx/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rstx.svg)](https://crates.io/crates/rstx)
[![PyPI](https://img.shields.io/pypi/v/rstx.svg)](https://pypi.org/project/rstx/)
[![npm](https://img.shields.io/npm/v/@rstx/rstx.svg)](https://www.npmjs.com/package/@rstx/rstx)
[![Go Reference](https://pkg.go.dev/badge/github.com/eseifert/rstx/bindings/go.svg)](https://pkg.go.dev/github.com/eseifert/rstx/bindings/go)
[![docs.rs](https://img.shields.io/docsrs/rstx)](https://docs.rs/rstx)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

**A fast, embeddable reStructuredText engine with docutils' semantics.**

rstx parses [reStructuredText](https://docutils.sourceforge.io/rst.html) into the same document tree as docutils and writes HTML, Markdown, LaTeX, Typst, DocBook, OpenDocument text, manual pages, plain text, JSON and docutils' XML. It is a library first, for editors, documentation tools and applications: a Rust core with a stable C ABI, used from Rust, C, C++, Python, Go, Java, Ruby and JavaScript, plus a command-line tool and a language server.

- **docutils-compatible.** The same document tree and HTML as docutils 0.23 on docutils' own parser, directive and functional test cases, checked byte for byte in CI ([Compatibility](#compatibility)).
- **Fast.** Parsing the Linux kernel's documentation runs about 71 times as fast as docutils, converting it to HTML about 66 times ([Performance](#performance)).
- **Safe defaults for untrusted input.** No file or network access unless the host allows it, `raw` disabled, limits on input size, nesting, nodes and substitutions, no panics on any input, and fuzzing in CI.
- **Sphinx markup, per document.** Sphinx's common directives and roles and its Python, JavaScript, C, C++ and reStructuredText domains, without `conf.py` or a project model ([docs/sphinx.md](docs/sphinx.md)).
- **Embeddable everywhere.** A stable C ABI (`librstx`, `rstx.h`), a header-only C++17 API, and packages for Python (`ctypes`, no compiled extension), Go (cgo), Java (the Foreign Function and Memory API), Ruby (the ffi gem) and JavaScript (WebAssembly).

> **Status:** version 0.4. rstx parses, transforms and converts reStructuredText as docutils does, checked against docutils' own tests; the interfaces may still change before 1.0. Until then, the work goes into reviewing the interfaces, testing on real-world documents and integrations with other projects, not new features. 1.0 will make the Rust crate, the C and C++ APIs and the Python and JavaScript packages stable; the Go, Java and Ruby packages stay previews until they have users ([what is stable](docs/design.md#what-is-stable)). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## Quick start

| Interface | Install |
|---|---|
| Command line | `cargo install rstx-cli`, or a binary from the [releases](https://github.com/eseifert/rstx/releases) |
| Rust | `cargo add rstx` |
| Python 3.11+ | `pip install rstx` (wheels include the C library) |
| C and C++ | the archive for your platform from the [releases](https://github.com/eseifert/rstx/releases) (library, `rstx.h`, `rstx.hpp`, pkg-config file), or [build it](CONTRIBUTING.md#building-everything) with cargo-c |
| Go | `go get github.com/eseifert/rstx/bindings/go`, with the C library installed ([bindings/go](bindings/go/README.md)) |
| Java 22+ | `de.erichseifert.rstx:rstx` from Maven Central, with the C library bundled for Linux, macOS and Windows ([bindings/java](bindings/java/README.md)) |
| Ruby 3.3+ | `gem install rstx`, with the C library bundled for Linux, macOS and Windows ([bindings/ruby](bindings/ruby/README.md)) |
| JavaScript | `npm install @rstx/rstx` ([bindings/js](bindings/js/README.md)); browsers, Node.js 22+, Deno and bundlers |
| Editors | `cargo install rstx-lsp`, then configure the editor ([docs/editors.md](docs/editors.md)) |

Command line:

```sh
rstx convert README.rst > README.html        # an HTML page with docutils' stylesheets
rstx convert --to markdown README.rst        # GitHub Flavored Markdown; also commonmark, myst, latex, xetex, typst, docbook, odt, man, text, json, xml
rstx check docs/index.rst                    # diagnostics; exit status 1 on warnings
rstx fmt --check docs/*.rst                  # files that formatting would change (rstx fmt changes them)
rstx tree --dialect docutils README.rst      # docutils' pseudo-XML tree
```

Each example does the same: it converts `Hello, *world*!` to HTML, then parses the string `text` with the Sphinx subset's directives and roles and prints its diagnostics, each with its line (0 where there is none).

Rust:

```rust
let html = rstx::to_html("Hello, *world*!\n")?;
let mut options = rstx::ParseOptions::default();
options.dialect = rstx::Dialect::SphinxSubset;
let doc = rstx::parse(text, &options)?;
for d in doc.diagnostics() { println!("{}: {}", d.line.unwrap_or(0), d.message); }
```

Python:

```python
import rstx
html = rstx.to_html("Hello, *world*!\n")
with rstx.parse(text, dialect="sphinx") as doc:
    for d in doc.diagnostics: print(f"{d.line or 0}: {d.message}")
```

C (each call returns `RSTX_OK` or an error status):

```c
const char *hello = "Hello, *world*!\n";
rstx_buffer *html;   /* rstx_buffer_data gives its text */
rstx_convert(hello, strlen(hello), RSTX_FORMAT_HTML, &html);
rstx_options *options;
rstx_document *doc;
size_t count;
rstx_options_new(&options);
rstx_options_set_int(options, RSTX_OPT_DIALECT, RSTX_DIALECT_SPHINX);
rstx_parse(text, strlen(text), options, &doc);
rstx_document_diagnostic_count(doc, &count);
for (size_t i = 0; i < count; i++) {
    int32_t level; const char *message; size_t len, start, end, line;
    rstx_document_diagnostic(doc, i, &level, &message, &len, &start, &end, &line);
    printf("%zu: %.*s\n", line, (int)len, message);
}
rstx_document_free(doc); rstx_options_free(options); rstx_buffer_free(html);
```

C++:

```cpp
std::string html = rstx::to_html("Hello, *world*!\n");   // #include <rstx.hpp>
rstx::Document doc = rstx::parse(text, rstx::Options().set(RSTX_OPT_DIALECT, RSTX_DIALECT_SPHINX));
for (const rstx::Diagnostic &d : doc.diagnostics()) std::cout << d.line << ": " << d.message << '\n';
```

Go:

```go
html, err := rstx.ConvertString("Hello, *world*!\n", rstx.FormatHTML)
doc, err := rstx.ParseString(text, rstx.DialectSphinx)
defer doc.Close()
for _, d := range doc.Diagnostics() { fmt.Printf("%d: %s\n", d.Line, d.Message) }
```

Java:

```java
String html = Rstx.convert("Hello, *world*!\n", Format.HTML);
try (Document doc = Document.parse(text, ParseOptions.newBuilder().dialect(Dialect.SPHINX).build())) {
    for (Diagnostic d : doc.diagnostics()) System.out.println(d.line() + ": " + d.message());
}
```

Ruby:

```ruby
html = Rstx.to_html("Hello, *world*!\n")
Rstx.parse(text, dialect: :sphinx) do |doc|
  doc.diagnostics.each { |d| puts "#{d.line.to_i}: #{d.message}" }
end
```

JavaScript:

```js
import { convert, parse } from "@rstx/rstx";
const html = convert("Hello, *world*!\n");
const doc = parse(text, { dialect: "sphinx" });
for (const d of doc.diagnostics) console.log(`${d.line ?? 0}: ${d.message}`);
doc.free();
```

The [examples](examples) directory has complete C and C++ programs; each package's README shows its API in more detail.

## Use cases

| Use case | What rstx offers |
|---|---|
| Editor support | The language server [`rstx-lsp`](#language-server); for applications with their own editor, the document tree with source positions of every node and diagnostic, through any of the interfaces |
| Previews | HTML that is safe for untrusted input by default; a profile for Qt's rich text (`QTextBrowser`), for previews without a web engine; the WebAssembly package for previews in the browser |
| Python docstrings | Docstrings in plain reStructuredText or in the Google and NumPy conventions, converted as Sphinx's napoleon converts them, with positions that point into the docstring |
| Documentation migration | Markdown as GitHub Flavored Markdown, CommonMark or MyST (for Sphinx with `myst-parser`); what Markdown cannot express is reported ([docs/markdown.md](docs/markdown.md)) |
| Indexing and analysis | Plain text for search indexes; the whole tree as JSON ([docs/json.md](docs/json.md)) or as objects in each language, with docutils' node types and attributes |
| Untrusted documents | Secure defaults, resource limits and fuzzing (see the [security model](docs/design.md#security-model-a-primary-requirement) and [SECURITY.md](SECURITY.md)) |
| Existing docutils code | `rstx.docutils_compat` in the Python package: `publish_parts` and `publish_doctree` that parse with rstx, and conversion of rstx's trees into `docutils.nodes` |

## Language server

`rstx-lsp` brings reStructuredText support to editors with a Language Server Protocol client; [docs/editors.md](docs/editors.md) shows the setup for Kate, Neovim, Helix and Emacs. It offers diagnostics, the outline, folding, go to definition, references, hover, document links, completion of directives, options, roles, labels and documents, semantic tokens, renaming of labels, and formatting. In the Sphinx dialect, its default, it indexes the workspace's files so that `:ref:` and `:doc:` resolve across documents, as in a Sphinx project, without reading `conf.py`.

## Performance

Throughput on the Linux kernel's documentation (the 5,300 `.rst` and `.txt` files of `Documentation/` in version 5.15, 27.9 MB, each a document of its own), with docutils 0.23 on the same files and with the same settings: the standard transforms, no file insertion, no syntax highlighting, math as LaTeX.

| | docutils 0.23 | rstx |
|---|---|---|
| Parsing, with the standard transforms | 0.34 MB/s | 24.0 MB/s (about 71 times docutils) |
| Writing HTML from the parsed document | | 79.0 MB/s |
| Converting to HTML: parsing and writing | 0.27 MB/s | 17.7 MB/s (about 66 times docutils) |

Measured in December 2026 on an AMD Ryzen 7 4800H (Linux), with Rust 1.98.1 and Python 3.14.10; both run on one thread. rstx's figures are criterion's estimates (20 samples), docutils' the best of three runs.

To reproduce, with the documentation of any project:

```sh
RSTX_BENCH_CORPUS=path/to/Documentation cargo bench -p rstx --bench parse     # parse, html, convert, json
python3 -I scripts/bench_docutils.py path/to/Documentation                    # parse and html (= convert)
```

Each release's notes also include the release workflow's figures, measured on GitHub's runners with docutils' own documentation as the corpus.

### Compared with pandoc

rstx aims to convert at least 30 times as fast as pandoc to every output format both have. `scripts/bench_pandoc.py` measures the throughput of both, as below, for each release (the release workflow fails if the table is of another version).

<!-- pandoc benchmark: generated by scripts/bench_pandoc.py -->
rstx 0.4.1 and pandoc 3.13, converting the 20 largest `.rst` files of the Linux kernel's `Documentation/` (version 5.15), 2.14 MiB, from the command line, one process per document: the documents' size divided by the CPU time of the conversions, without that of starting the processes.

| Output format | rstx | pandoc | rstx / pandoc |
|---|---|---|---|
| HTML (body) | 21.8 MiB/s | 0.145 MiB/s | 150× |
| GitHub Flavored Markdown | 18.2 MiB/s | 0.253 MiB/s | 72× |
| CommonMark | 17.8 MiB/s | 0.255 MiB/s | 70× |
| Plain text | 19.4 MiB/s | 0.265 MiB/s | 73× |
| Manual page | 20.2 MiB/s | 0.276 MiB/s | 73× |
| LaTeX | 19.0 MiB/s | 0.147 MiB/s | 130× |
| OpenDocument text | 14.2 MiB/s | 0.142 MiB/s | 100× |
| Typst | 19.3 MiB/s | 0.277 MiB/s | 70× |
| DocBook 5 | 18.8 MiB/s | 0.291 MiB/s | 65× |
<!-- end of pandoc benchmark -->

## Compatibility

rstx is checked against docutils and Sphinx themselves: their test cases, with the output they generate, run in CI on every change.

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

The main limitations: rstx highlights code only in the languages it has lexers for (code in other languages stays plain), does not support docutils' `expose_internals`, `generator`, `datestamp` and `source_link` settings, and supports Sphinx only per document ([docs/sphinx.md](docs/sphinx.md)). Where rstx deviates from docutils on purpose, it is for security: file insertion and `raw` are off by default.

How rstx compares with docutils 0.23 and Sphinx in detail (✓ supported, — not supported):

### Input

| | docutils | Sphinx | rstx |
|---|---|---|---|
| reStructuredText syntax: all body elements and inline markup | ✓ | ✓ | ✓, the same document tree as docutils on its parser and directive test cases and its functional test of the whole syntax |
| Standard directives and roles, custom roles from the `role` directive | ✓ | ✓ | ✓ |
| Standard transforms (document title, bibliographic fields, substitutions, footnotes, references, contents, section numbers, ...) | ✓ | ✓ | ✓, but not the `expose_internals`, `generator`, `datestamp` and `source_link` settings |
| Localised directive names, labels and smart quotes of 29 languages | ✓ | ✓ | ✓ |
| Syntax highlighting of code | ✓ (Pygments) | ✓ (Pygments) | ✓ in the `code` directive and role with `syntax_highlight` `long` or `short`, and in the HTML of the Sphinx subset's code blocks and code roles as Sphinx writes it, with [rubricator](https://github.com/eseifert/rubricator)'s lexers, which give Pygments' tokens, for about 600 of Pygments' languages (C, C++, C#, Objective-C, Go, Java, JavaScript, TypeScript, Python, Rust, shell, SQL, TeX, HTML, XML, JSON, YAML, reStructuredText, templates, Haskell, Scala, Elixir, Perl, PowerShell, MATLAB, assembly, APL, Typst and [more](https://github.com/eseifert/rubricator/blob/main/docs/lexers.md)) in the CLI, the C library and the Python, Go, Java and Ruby packages, and for the 60 most used (rubricator's default set, which may grow) in the JavaScript package and in the Rust crate without its feature `all-lexers` (none without its default feature `highlighting`); code in other languages stays plain |
| New directives and roles written in code | ✓ (Python) | ✓ (extensions) | directives, roles and transforms in Rust (`rstx::extension`), directives and roles in C, C++, Python, Go, Java, Ruby and JavaScript |
| Sphinx directives and roles (`versionadded`, `glossary`, `toctree`, `:ref:`, domains, ...) | — | ✓ | a single-document subset ([docs/sphinx.md](docs/sphinx.md)): Sphinx's common directives and roles, the Python, JavaScript, C, C++ and reStructuredText domains, and cross-references within the document (others through a resolver of the host), with the same document tree as Sphinx; directives of other extensions are kept without an error |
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
| Markdown: GitHub Flavored Markdown, CommonMark, MyST ([docs/markdown.md](docs/markdown.md)) | — | — | ✓ |
| Plain text | — | ✓ | ✓ |
| The document tree | XML, pseudo-XML | XML, pseudo-XML | JSON ([docs/json.md](docs/json.md)), docutils' XML (the same as docutils' on its test cases), pseudo-XML |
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
| Editors | — | third-party language servers | the language server `rstx-lsp` ([docs/editors.md](docs/editors.md)): diagnostics, outline, folding, go to definition, references, hover, links, completion, semantic tokens, renaming of labels and formatting |

## Documentation

- [API documentation of the Rust crate](https://docs.rs/rstx) (docs.rs); the C API is documented in [`rstx.h`](crates/rstx-capi/include/rstx.h), the C++ API in [`rstx.hpp`](crates/rstx-capi/include/rstx.hpp)
- The packages: [Python](bindings/python/README.md), [Go](bindings/go/README.md), [Java](bindings/java/README.md), [Ruby](bindings/ruby/README.md), [JavaScript](bindings/js/README.md)
- [Editor setup](docs/editors.md) for the language server
- [Design](docs/design.md): architecture, security model, ABI rules, releases and roadmap
- [The Sphinx subset](docs/sphinx.md), [Markdown output](docs/markdown.md), [the JSON format](docs/json.md), [the binary tree format](docs/serialization.md)
- [Security policy](SECURITY.md) and [changelog](CHANGELOG.md)

## Contributing

Contributions are welcome, and so are reports from projects that build on rstx:

- **Compatibility reports**: a document that rstx parses or renders differently from docutils or Sphinx is a bug. A [compatibility report](https://github.com/eseifert/rstx/issues/new?template=compatibility.yml) with the input, the versions and both outputs (for example `rstx tree` next to docutils' `rst2pseudoxml`) helps most.
- **Integrations**: if you embed rstx in an editor, a documentation tool or a binding for another language, [feedback on the interfaces](https://github.com/eseifert/rstx/issues/new?template=integration.yml) is especially useful before 1.0.
- **Security issues**: please report them privately, as [SECURITY.md](SECURITY.md) describes.

[CONTRIBUTING.md](CONTRIBUTING.md) describes the repository's layout, how to build and test everything, the rules of the codebase and the conformance fixtures. Commits are signed off under the [Developer Certificate of Origin](https://developercertificate.org/); no CLA is needed.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Code ported from docutils, Sphinx and Python and tables generated from Unicode data keep their licenses besides (BSD-2-Clause, PSF-2.0, Unicode-3.0 and docutils' public domain dedication): [COPYRIGHT.md](COPYRIGHT.md) lists them, and every crate, archive and package includes it with the license texts.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
