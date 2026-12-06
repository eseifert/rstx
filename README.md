# rstx

**Fast, safe reStructuredText parsing and conversion: a Rust core with a stable C ABI.**

rstx parses [reStructuredText](https://docutils.sourceforge.io/rst.html) into a docutils-compatible document tree. It converts that tree to HTML, Markdown and other formats. It is built to be embedded: editors, viewers and tools in any language can use it through the C ABI, the C++ header or the Python package.

> **Status: pre-alpha.** The repository skeleton, the C library build, CI and the docutils conformance harness are in place. The block parser, a port of docutils' state machine, handles paragraphs, section titles, transitions, block quotes, literal and doctest blocks, line blocks, grid and simple tables, comments, footnotes, citations, hyperlink targets, substitution definitions, bullet, enumerated, definition, field and option lists, and all of docutils' standard directives, which read files only through a resolver the host supplies. The inline parser handles all inline markup: emphasis, literals, interpreted text with the standard roles, internal targets, references of every kind (with embedded URIs and aliases) and standalone hyperlinks. docutils' standard transforms (document title, bibliographic fields, substitutions, footnotes, hyperlinks, tables of contents, section numbers and the rest) are in place: on all of docutils' parser and directive test cases, rstx's output matches docutils' full publisher. The localised directive and role names, bibliographic fields and labels of docutils' 29 languages are supported, as are docutils' smart quotes. The HTML5 writer, a port of docutils' `html5_polyglot` writer, produces the same body as docutils on all of these test cases except two that embed image files (the writer reads no files); the JSON writer gives the document tree to programs in any language ([docs/json.md](docs/json.md)), the Markdown writer writes GitHub Flavored Markdown, CommonMark or MyST ([docs/markdown.md](docs/markdown.md)), the text writer plain text for search indexes and previews, and docutils' pseudo-XML is the fifth output format. The C library `librstx` (`rstx.h`) parses, navigates and renders documents and lets the host supply files; the header-only C++17 API `rstx.hpp` and the Python package `rstx` (pure Python with `ctypes`) build on it. The language server `rstx-lsp` gives editors such as Kate diagnostics, an outline, folding, go to definition, find references, hovers and links ([docs/editors.md](docs/editors.md)).

## Goals

- **Complete docutils coverage**: every standard directive, role and transform. The output is checked against docutils itself, byte for byte, in its pseudo-XML test format.
- **A reasonable Sphinx subset, strictly per document**: `code-block`, version directives, `glossary`, `toctree` (as a list), domain directives and the common roles. rstx never reads `conf.py` and has no multi-document project model. Cross-references to other files go through an optional resolver callback.
- **Safe on hostile input**: no `unsafe` in the parser, no panics, bounded resources, and no file or network access unless the host allows it. Fuzzed continuously.
- **Fast**: a single pass over the lines, an arena-allocated tree, zero-copy text where possible.
- **Many outputs**: HTML5 (docutils-compatible classes), Markdown (CommonMark/GFM/MyST), JSON, plain text, a reST formatter, and pseudo-XML.
- **Stable interfaces**: the Rust crate `rstx`, the C library `librstx` with `rstx.h`, the header-only `rstx.hpp`, a pure-Python `rstx` package using `ctypes`, and any language that can call C.
- **Editor integration**: a language server (`rstx-lsp`) for Kate, VS Code, Neovim and other editors.
- **Python docstrings**: an opt-in docstring mode that also understands the Google and NumPy styles.

See [docs/design.md](docs/design.md) for the architecture, security model, API stability rules and roadmap.

## Installation

| What | How |
|---|---|
| Rust library | `cargo add rstx` |
| Command-line tool `rstx` | `cargo install rstx-cli`, or the binary from a [release](https://github.com/eseifert/rstx/releases) |
| Language server `rstx-lsp` | `cargo install rstx-lsp`, or the binary from a release; see [docs/editors.md](docs/editors.md) |
| Python package | `pip install rstx` (wheels include the C library) |
| C library and C++ header | the archive for your platform from a release (library, `rstx.h`, `rstx.hpp`, pkg-config file), or build it with cargo-c as below |

```rust
let html = rstx::to_html("Hello, *world*!\n")?;
```

```python
import rstx
html = rstx.to_html("Hello, *world*!\n")
```

## Repository layout

| Path | Contents |
|---|---|
| `crates/rstx` | The public Rust crate (re-exports the crates below) |
| `crates/rstx-core` | Parser, document tree, transforms (`#![forbid(unsafe_code)]`, no I/O) |
| `crates/rstx-render` | Output writers |
| `crates/rstx-sphinx` | Single-document Sphinx subset |
| `crates/rstx-capi` | C ABI: `librstx`, `include/rstx.h` and the header-only C++17 API `include/rstx.hpp` (built and installed with cargo-c) |
| `crates/rstx-cli` | `rstx` command-line tool |
| `bindings/python` | The Python package `rstx`: pure Python over `librstx` with `ctypes` |
| `crates/rstx-lsp` | `rstx-lsp` language server (see [docs/editors.md](docs/editors.md)) |
| `tests/corpus/docutils` | Conformance fixtures; expected output comes from docutils |
| `tests/corpus/docutils-parser` | docutils' parser test cases, checked against docutils' parser output, its full publisher's output and its HTML |
| `tests/corpus/docutils-directives` | docutils' directive test cases, checked the same way |
| `tests/corpus/docutils-transforms` | docutils' transform test cases, checked against docutils' output after the same transforms |
| `fuzz` | cargo-fuzz targets |
| `examples/c`, `examples/cpp` | C and C++ examples, built against the installed library and run with sanitizers in CI |

## Building

```sh
cargo build --workspace
cargo test --workspace

# Command-line tool: an HTML page, the page's body, or the document tree
cargo run -p rstx-cli -- convert README.rst > README.html
cargo run -p rstx-cli -- convert --to html-body README.rst
cargo run -p rstx-cli -- convert --to json README.rst
cargo run -p rstx-cli -- convert --to markdown README.rst
cargo run -p rstx-cli -- tree README.rst
# ... letting include and other directives read files below the current directory
cargo run -p rstx-cli -- tree --root . README.rst

# C library, the headers rstx.h and rstx.hpp (C++17) and the pkg-config file (needs cargo-c)
cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local
cc example.c $(pkg-config --cflags --libs rstx)
c++ -std=c++17 example.cpp $(pkg-config --cflags --libs rstx)

# Python package: tests against the library, then a wheel that bundles it
RSTX_LIBRARY=/usr/local/lib/librstx.so PYTHONPATH=bindings/python/src python3 -m unittest discover -s bindings/python/tests
RSTX_LIBRARY=/usr/local/lib/librstx.so python3 -m build --wheel bindings/python
```

The minimum supported Rust version is 1.94.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Code ported from docutils and tables generated from Unicode data keep their licenses besides (BSD-2-Clause, Unicode-3.0 and docutils' public domain dedication): [COPYRIGHT.md](COPYRIGHT.md) lists them, and every crate, archive and Python package includes it with the license texts.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
