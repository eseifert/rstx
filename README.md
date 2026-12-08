# rstx

**Fast, safe reStructuredText parsing and conversion: a Rust core with a stable C ABI.**

rstx parses [reStructuredText](https://docutils.sourceforge.io/rst.html) into a docutils-compatible document tree. It converts that tree to HTML, Markdown and other formats. It is built to be embedded: editors, viewers and tools in any language can use it through the C ABI, the C++ header, the Python package, the Go package or WebAssembly.

> **Status: early.** Version 0.2 parses, transforms and converts reStructuredText as docutils does, checked against docutils' own tests, and supports a single-document subset of Sphinx and Python docstrings. The interfaces may change before 1.0. See [Compatibility](#compatibility) for what is supported.

## Goals

- **Complete docutils coverage**: every standard directive, role and transform. The output is checked against docutils itself, byte for byte, in its pseudo-XML test format.
- **A reasonable Sphinx subset, strictly per document**: `code-block`, version directives, `glossary`, `toctree` (as a list), domain directives and the common roles. rstx never reads `conf.py` and has no multi-document project model. Cross-references to other files go through an optional resolver callback.
- **Safe on hostile input**: no `unsafe` in the parser, no panics, bounded resources, and no file or network access unless the host allows it. Fuzzed continuously.
- **Fast**: a single pass over the lines, an arena-allocated tree, zero-copy text where possible.
- **Many outputs**: HTML5 (docutils-compatible classes), Markdown (CommonMark/GFM/MyST), JSON, plain text and pseudo-XML; the language server formats reStructuredText by editing the source.
- **Stable interfaces**: the Rust crate `rstx`, the C library `librstx` with `rstx.h`, the header-only `rstx.hpp`, a pure-Python `rstx` package using `ctypes`, a Go package using cgo, a JavaScript package in WebAssembly, and any language that can call C.
- **Editor integration**: a language server (`rstx-lsp`) for Kate, VS Code, Neovim and other editors.
- **Python docstrings**: an opt-in docstring mode that also understands the Google and NumPy styles.

See [docs/design.md](docs/design.md) for the architecture, security model, API stability rules and roadmap.

## Compatibility

How rstx compares with docutils 0.23 and Sphinx, which builds on docutils. ✓ means supported, — not supported.

### Input

| | docutils | Sphinx | rstx |
|---|---|---|---|
| reStructuredText syntax: all body elements and inline markup | ✓ | ✓ | ✓, the same document tree as docutils on its parser and directive test cases and its functional test of the whole syntax |
| Standard directives and roles, custom roles from the `role` directive | ✓ | ✓ | ✓ |
| Standard transforms (document title, bibliographic fields, substitutions, footnotes, references, contents, section numbers, ...) | ✓ | ✓ | ✓, but not the `expose_internals`, `generator`, `datestamp` and `source_link` settings |
| Localised directive names, labels and smart quotes of 29 languages | ✓ | ✓ | ✓ |
| Syntax highlighting of code | ✓ (Pygments) | ✓ (Pygments) | —; the language is kept as a class |
| New directives and roles written in code | ✓ (Python) | ✓ (extensions) | directives, roles and transforms in Rust (`rstx::extension`), directives and roles in C, C++, Python, Go and JavaScript |
| Sphinx directives and roles (`versionadded`, `glossary`, `toctree`, `:ref:`, domains, ...) | — | ✓ | a single-document subset: the version directives, `seealso`, `centered`, `code-block`, `highlight`, the text roles such as `kbd`, `samp` and `abbr`, the `pep`, `rfc`, `cve` and `cwe` roles, `glossary`, `index`, `only`, `toctree` (as a list; other documents through a resolver of the host), `hlist`, `acks`, `tabularcolumns`, `productionlist`, `literalinclude`, `sectionauthor`, `rst-class`, `option`, `envvar`, `confval`, `program`, `describe`, the reStructuredText domain, Sphinx's versions of `math` (numbered equations, `:eq:`), `figure`, `rubric` and `code`, Python object descriptions with Sphinx's signatures (parameters, defaults and annotations) and doc fields (`:param:`, `:rtype:`, ...), `module` and `currentmodule`, JavaScript object descriptions with Sphinx's signatures and doc fields, C and C++ object descriptions (signatures kept as text, C's doc fields), and cross-references (labels, terms, options, objects and equations within the document, others through a resolver of the host), with the same document tree as Sphinx; directives of other extensions are kept without an error |
| Projects of several documents, `conf.py`, a global `toctree`, intersphinx | — | ✓ | — by design; references to other documents go through a callback of the host |
| Python docstrings in the Google and NumPy styles | — | ✓ (napoleon) | ✓ (`rstx::docstring`, C `rstx_parse_docstring`, Python `parse_docstring`, Go `ParseDocstring`, JavaScript `parseDocstring`, CLI `--docstring`): napoleon's conversion, ported and checked against its tests, with positions in the docstring |
| Configuration | `docutils.conf` files | `conf.py` | options set through the API; no files are read |

### Output

| | docutils | Sphinx | rstx |
|---|---|---|---|
| HTML5 | ✓ | ✓ (themes) | ✓, the same body as docutils' `html5` writer on its test cases, and the same pages on its functional tests; a Sphinx flavour with the markup of Sphinx's writer, for its themes; a profile for Qt's rich text (`QTextBrowser`) |
| Math in HTML | HTML and CSS, MathML, MathJax, LaTeX | MathJax, images | LaTeX, MathML (docutils' converter, ported), MathJax |
| Images embedded in HTML | ✓ | — | ✓ (`HtmlOptions::embed_images` or an image's `loading` option; C `RSTX_RENDER_EMBED_IMAGES`, Python `embed_images=True`, Go `rstx.EmbedImages(true)`, JavaScript `embedImages: true`, CLI `--embed-images`): raster images as `data:` URLs, SVG images as `<svg>` elements as docutils writes them, read only through a resolver the host supplies; safe output embeds SVG images as `data:` URLs, which keeps their scripts from running |
| Image sizes read from the files (for `scale`) | ✓ (Pillow) | ✓ | ✓, from the headers of PNG, GIF, JPEG, BMP, WebP, TIFF, portable anymap and ICO files, read through the same resolver |
| Markdown: GitHub Flavored Markdown, CommonMark, MyST ([docs/markdown.md](docs/markdown.md)) | — | — | ✓ |
| Plain text | — | ✓ | ✓ |
| The document tree | XML, pseudo-XML | XML, pseudo-XML | JSON ([docs/json.md](docs/json.md)), pseudo-XML |
| Other formats | LaTeX, manual pages, ODT, S5 slides | LaTeX, manual pages, EPUB, Texinfo | — |

### Safety and integration

| | docutils | Sphinx | rstx |
|---|---|---|---|
| Directives that read files (`include`, `raw`, `csv-table`) | enabled by default | enabled | disabled by default; files come only from a resolver the host supplies, within the input size limit |
| `raw` | enabled by default | enabled | disabled by default |
| Network access (`url` options) | ✓ | ✓ | never |
| Resource limits | line length | line length | also input size, nesting depth, nodes, substitutions, includes and table cells |
| Throughput (parsing the Linux kernel's documentation) | 0.33 MB/s | — | 19 MiB/s, about 60 times docutils |
| Interfaces | Python | Python | Rust, C, C++, Python (`ctypes`), Go (cgo) and JavaScript (WebAssembly, for browsers, Node.js and Deno), other languages through C |
| Editors | — | third-party language servers | the language server `rstx-lsp` ([docs/editors.md](docs/editors.md)): diagnostics, outline, folding, go to definition, references, hover, links, completion, semantic tokens, renaming of labels and formatting |

## Installation

| What | How |
|---|---|
| Rust library | `cargo add rstx` |
| Command-line tool `rstx` | `cargo install rstx-cli`, or the binary from a [release](https://github.com/eseifert/rstx/releases) |
| Language server `rstx-lsp` | `cargo install rstx-lsp`, or the binary from a release; see [docs/editors.md](docs/editors.md) |
| Python package | `pip install rstx` (wheels include the C library) |
| Go package | `go get github.com/eseifert/rstx/bindings/go`, with the C library installed (see [bindings/go](bindings/go/README.md)) |
| JavaScript package | `npm install @rstx/rstx` from the release after 0.2.0 on (the WebAssembly module is included), or built from the sources with `npm run build` in `bindings/js` (see [bindings/js](bindings/js/README.md)) |
| C library and C++ header | the archive for your platform from a release (library, `rstx.h`, `rstx.hpp`, pkg-config file), or build it with cargo-c as below |

```rust
let html = rstx::to_html("Hello, *world*!\n")?;
```

```python
import rstx
html = rstx.to_html("Hello, *world*!\n")
```

```go
html, err := rstx.Convert("Hello, *world*!\n", rstx.FormatHTML)
```

```js
import { convert } from "@rstx/rstx";
const html = convert("Hello, *world*!\n");
```

## Repository layout

| Path | Contents |
|---|---|
| `crates/rstx` | The public Rust crate (re-exports the crates below) |
| `crates/rstx-core` | Parser, document tree, transforms (`#![forbid(unsafe_code)]`, no I/O) |
| `crates/rstx-render` | Output writers |
| `crates/rstx-sphinx` | Single-document Sphinx subset |
| `crates/rstx-docstring` | Python docstrings: the Google and NumPy conventions as reStructuredText, as Sphinx's napoleon converts them |
| `crates/rstx-capi` | C ABI: `librstx`, `include/rstx.h` and the header-only C++17 API `include/rstx.hpp` (built and installed with cargo-c) |
| `crates/rstx-cli` | `rstx` command-line tool |
| `bindings/python` | The Python package `rstx`: pure Python over `librstx` with `ctypes` |
| `bindings/go` | The Go package `rstx`: Go over `librstx` with cgo |
| `crates/rstx-wasm`, `bindings/js` | The JavaScript package `@rstx/rstx`: rstx compiled to WebAssembly, with bindings made by wasm-bindgen |
| `crates/rstx-lsp` | `rstx-lsp` language server (see [docs/editors.md](docs/editors.md)) |
| `tests/corpus/docutils` | Conformance fixtures; expected output comes from docutils |
| `tests/corpus/docutils-parser` | docutils' parser test cases, checked against docutils' parser output, its full publisher's output and its HTML |
| `tests/corpus/docutils-directives` | docutils' directive test cases, checked the same way |
| `tests/corpus/docutils-transforms` | docutils' transform test cases, checked against docutils' output after the same transforms |
| `tests/corpus/docutils-functional` | docutils' functional tests with an HTML5 or pseudo-XML writer (whole documents with the files they read), checked against docutils' expected output |
| `tests/corpus/sphinx` | Fixtures of the Sphinx subset, checked against the document tree and HTML Sphinx makes of them |
| `tests/corpus/mathml` | docutils' `MathML` of LaTeX formulas, and documents with math with docutils' HTML |
| `tests/corpus/napoleon` | The docstrings of napoleon's tests and napoleon's reStructuredText for them |
| `fuzz` | cargo-fuzz targets |
| `examples/c`, `examples/cpp` | C and C++ examples, built against the installed library and run with sanitizers in CI |

## Building

```sh
cargo build --workspace
cargo test --workspace

# Command-line tool: an HTML page, the page's body, or the document tree
cargo run -p rstx-cli -- convert README.rst > README.html
cargo run -p rstx-cli -- convert --to html-body README.rst
# ... in Sphinx's HTML, for its themes
cargo run -p rstx-cli -- convert --to html-body --flavor sphinx README.rst
cargo run -p rstx-cli -- convert --to json README.rst
cargo run -p rstx-cli -- convert --to markdown README.rst
cargo run -p rstx-cli -- tree README.rst
# ... with docutils' directives and roles only (the default adds the Sphinx subset)
cargo run -p rstx-cli -- tree --dialect docutils README.rst
# ... letting include and other directives read files below the current directory
cargo run -p rstx-cli -- tree --root . README.rst
# ... and embedding the images in the page, read from there too
cargo run -p rstx-cli -- convert --root . --embed-images README.rst > README.html

# C library, the headers rstx.h and rstx.hpp (C++17) and the pkg-config file (needs cargo-c)
cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local
cc example.c $(pkg-config --cflags --libs rstx)
c++ -std=c++17 example.cpp $(pkg-config --cflags --libs rstx)

# Python package: tests against the library, then a wheel that bundles it
RSTX_LIBRARY=/usr/local/lib/librstx.so PYTHONPATH=bindings/python/src python3 -m unittest discover -s bindings/python/tests
RSTX_LIBRARY=/usr/local/lib/librstx.so python3 -m build --wheel bindings/python

# Go package: tests against the library
(cd bindings/go && PKG_CONFIG_PATH=/usr/local/lib/pkgconfig go test ./...)

# JavaScript package (needs the target wasm32-unknown-unknown and wasm-bindgen-cli of the version in Cargo.lock)
(cd bindings/js && npm run build && npm test)
```

The minimum supported Rust version is 1.94.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Code ported from docutils, Sphinx and Python and tables generated from Unicode data keep their licenses besides (BSD-2-Clause, PSF-2.0, Unicode-3.0 and docutils' public domain dedication): [COPYRIGHT.md](COPYRIGHT.md) lists them, and every crate, archive and Python package includes it with the license texts.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
