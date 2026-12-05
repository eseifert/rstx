# rstx

**Fast, safe reStructuredText parsing and conversion: a Rust core with a stable C ABI.**

rstx parses [reStructuredText](https://docutils.sourceforge.io/rst.html) into a docutils-compatible document tree. It converts that tree to HTML, Markdown and other formats. It is built to be embedded: editors, viewers and tools in any language can use it through the C ABI, the C++ header or the Python package.

> **Status: pre-alpha.** The repository skeleton, the C library build, CI and the docutils conformance harness are in place. The block parser, a port of docutils' state machine, handles paragraphs, section titles, transitions, block quotes, literal and doctest blocks, line blocks, grid and simple tables, comments, footnotes, citations, hyperlink targets, substitution definitions, bullet, enumerated, definition, field and option lists, and directives (the framework, admonitions, the body directives such as `topic`, `sidebar`, `code`, `math` and `container`, `table`, `list-table`, `image`, `figure`, `rubric`, `replace`, `unicode`, `date`, `class`, `role`, `default-role`, `contents`, `sectnum`, `header`, `footer`, `target-notes`, `meta`, `raw`, `title`, `restructuredtext-test-directive` and `include` (which reports that file insertion is disabled)) so far. The inline parser handles all inline markup: emphasis, literals, interpreted text with the standard roles, internal targets, references of every kind (with embedded URIs and aliases) and standalone hyperlinks. Most directives and the transforms are in progress. Nothing is usable for real documents yet.

## Goals

- **Complete docutils coverage**: every standard directive, role and transform. The output is checked against docutils itself, byte for byte, in its pseudo-XML test format.
- **A reasonable Sphinx subset, strictly per document**: `code-block`, version directives, `glossary`, `toctree` (as a list), domain directives and the common roles. rstx never reads `conf.py` and has no multi-document project model. Cross-references to other files go through an optional resolver callback.
- **Safe on hostile input**: no `unsafe` in the parser, no panics, bounded resources, and no file or network access unless the host allows it. Fuzzed continuously.
- **Fast**: a single pass over the lines, an arena-allocated tree, zero-copy text where possible.
- **Many outputs**: HTML5 (docutils-compatible classes), Markdown (CommonMark/GFM/MyST), JSON, plain text, a reST formatter, and pseudo-XML.
- **Stable interfaces**: the Rust crate `rstx`, the C library `librstx` with `rstx.h`, the header-only `rstx.hpp`, a pure-Python `rstx` package using `ctypes`, and any language that can call C.
- **Editor integration**: a language server (`rstx-lsp`); a preview KPart for KDE's Kate is developed separately in [rstx-kpart](https://github.com/eseifert/rstx-kpart).

See [docs/design.md](docs/design.md) for the architecture, security model, API stability rules and roadmap.

## Repository layout

| Path | Contents |
|---|---|
| `crates/rstx` | The public Rust crate (re-exports the crates below) |
| `crates/rstx-core` | Parser, document tree, transforms (`#![forbid(unsafe_code)]`, no I/O) |
| `crates/rstx-render` | Output writers |
| `crates/rstx-sphinx` | Single-document Sphinx subset |
| `crates/rstx-capi` | C ABI: `librstx`, `rstx.h` (built with cargo-c) |
| `crates/rstx-cli` | `rstx` command-line tool |
| `crates/rstx-lsp` | `rstx-lsp` language server |
| `tests/corpus/docutils` | Conformance fixtures; expected output comes from docutils |
| `tests/corpus/docutils-parser` | docutils' parser test cases, checked against docutils' parser output |
| `fuzz` | cargo-fuzz targets |
| `examples/c` | C examples, built against the installed library in CI |

## Building

```sh
cargo build --workspace
cargo test --workspace

# Command-line tool
cargo run -p rstx-cli -- tree README.rst

# C library, header and pkg-config file (needs cargo-c)
cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local
cc example.c $(pkg-config --cflags --libs rstx)
```

The minimum supported Rust version is 1.94.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
