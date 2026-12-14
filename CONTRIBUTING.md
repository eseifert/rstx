# Contributing to rstx

Thank you for helping! Please read this short guide before opening a pull request.

## Developer Certificate of Origin

Every commit must be signed off to certify the [Developer Certificate of Origin](https://developercertificate.org/):

```sh
git commit -s
```

This adds a `Signed-off-by: Your Name <you@example.org>` line. No CLA is needed. Contributions are licensed under `MIT OR Apache-2.0` (see [README.md](README.md)).

## Before you push

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

CI also runs on macOS and Windows, checks the MSRV (1.94), builds the C library and runs the C and C++ examples with sanitizers, runs the C ABI's tests under Miri, tests the Python package (also built from the checkout on Windows and macOS), the Go, Java, Ruby and JavaScript packages (the Ruby gem also on Windows and macOS), runs `cargo-deny` and `reuse lint`, audits the workflows with [zizmor](https://docs.zizmor.sh/) (`zizmor .github` locally), and fuzzes briefly.

User-visible changes get an entry in the "Unreleased" section of [CHANGELOG.md](CHANGELOG.md).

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
| `bindings/java` | The Java package `de.erichseifert.rstx`: Java over `librstx` with the Foreign Function and Memory API (Maven) |
| `bindings/ruby` | The Ruby gem `rstx`: Ruby over `librstx` with the ffi gem |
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

## Building everything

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
# ... on each supported Python (uv provides them), free-threaded builds included, and with CPython's JIT
for v in 3.11 3.12 3.13 3.14 3.15 3.14t 3.15t; do RSTX_LIBRARY=/usr/local/lib/librstx.so PYTHONPATH=bindings/python/src uv run --no-project --python $v python -m unittest discover -s bindings/python/tests; done
for v in 3.14 3.15; do PYTHON_JIT=1 RSTX_EXPECT_JIT=1 RSTX_LIBRARY=/usr/local/lib/librstx.so PYTHONPATH=bindings/python/src uv run --no-project --managed-python --python $v python -m unittest discover -s bindings/python/tests; done
# CI tests every Python the package's classifiers declare; add a new CPython's classifier when it is released
python3 -I scripts/check_python_versions.py

# Go package: tests against the library
(cd bindings/go && PKG_CONFIG_PATH=/usr/local/lib/pkgconfig go test ./...)

# Java package (Java 22+): tests against the library
(cd bindings/java && RSTX_LIBRARY=/usr/local/lib/librstx.so mvn test)

# Ruby gem (Ruby 3.3+, with bundler): tests against the library, RuboCop, and the gem, or one for a platform that bundles lib/rstx/native
(cd bindings/ruby && bundle install && RSTX_LIBRARY=/usr/local/lib/librstx.so bundle exec rake test && bundle exec rubocop)
(cd bindings/ruby && bundle exec rake build && bundle exec rake "platform_gem[x86_64-linux-gnu]")
# ... with YJIT, and ZJIT from Ruby 4.0 on (the official ruby images have both); CI also tests every maintained Ruby, which this checks
(cd bindings/ruby && RUBYOPT="--yjit --yjit-call-threshold=1" RSTX_EXPECT_JIT=yjit RSTX_LIBRARY=/usr/local/lib/librstx.so bundle exec rake test)
python3 -I scripts/check_ruby_versions.py

# JavaScript package (needs the target wasm32-unknown-unknown and wasm-bindgen-cli of the version in Cargo.lock)
(cd bindings/js && npm run build && npm test && npm run typecheck)   # typecheck: the TypeScript declarations against typecheck/api.ts
```

The minimum supported Rust version is 1.94. The JavaScript package needs rustup's `wasm32-unknown-unknown` target and `wasm-bindgen-cli` of the version in `Cargo.lock` (`cargo install wasm-bindgen-cli --version VERSION`).

## Rules of the codebase

- **No `unsafe`** outside `crates/rstx-capi`. Every `unsafe` block there needs a `// SAFETY:` comment.
- **Hash maps come from `rstx_core::hash`** (`rstx::hash` outside the core crates), not `std::collections`, so that their seeds are random on every target, WebAssembly included; clippy refuses `std`'s.
- **No panics on any input.** Library code must not `unwrap`, `expect`, index out of bounds or recurse without a bound. Report problems as diagnostics.
- **No I/O in `rstx-core`.** File access goes through host-supplied resolvers.
- **The C ABI is append-only** once released: no removed or changed functions, no reordered enum values, no structs passed by value. After changing it, regenerate the committed header with `cbindgen --config crates/rstx-capi/cbindgen.toml --crate rstx-capi --output crates/rstx-capi/include/rstx.h`, update `include/rstx.hpp` if the C++ API should offer the change, and declare new functions in `bindings/python/src/rstx/_ffi.py` (`python3 -I scripts/check_python_ffi.py` checks it). `python3 -I scripts/check_java_ffi.py` checks the functions the Java package calls; declare them in `bindings/ruby/lib/rstx/abi.rb` too (`python3 -I scripts/check_ruby_ffi.py`). New node kinds need `python3 -I scripts/gen_go_kinds.py` and `python3 -I scripts/gen_java_kinds.py`, which regenerate the Go package's constants and the Java package's `NodeKind` (CI checks them).
<!-- REUSE-IgnoreStart -->
- **Every file carries SPDX headers** (`SPDX-FileCopyrightText` and `SPDX-License-Identifier: MIT OR Apache-2.0`), or is covered by `REUSE.toml`.
<!-- REUSE-IgnoreEnd -->

## Conformance fixtures

In the docutils corpora below `tests/corpus`, `NAME.rst` is an input and `NAME.pxml` the expected output, which **docutils** generates (highlighting code with Pygments 2.21.0, which the lexers of rubricator, the highlighter rstx uses, are checked against):

- `tests/corpus/docutils`: rstx's own fixtures, run through the full pipeline including transforms (like `rst2pseudoxml`).
- `tests/corpus/docutils-parser`: the test cases of docutils' parser test suite, run through the parser alone (rstx with `apply_transforms` off). Most are public domain (`LICENSES/LicenseRef-Docutils-Public-Domain.txt`); the few from test modules under the 2-Clause BSD license are annotated as such in `REUSE.toml`. The import script warns about every module that is not public domain, so a new one gets its annotation.
- `tests/corpus/docutils-directives`: the test cases of docutils' directive test suite, run through the parser alone like the previous corpus, but with file insertion and the `raw` directive disabled on both sides, which are rstx's secure defaults.
- `tests/corpus/docutils-transforms`: the test cases of docutils' transform test suite, run through the parser and the transforms and settings that `GROUP.meta` lists.
- `tests/corpus/docutils-functional`: docutils' functional tests whose writer rstx has (HTML5 and pseudo-XML): whole documents, converted with the settings that `NAME.meta` lists, and compared with docutils' own expected output below `test/functional/expected`. The sources and the files they read keep their paths in the docutils sources.

The parser and directive corpora also have `NAME.publish.pxml` (docutils' full publisher, which rstx's default pipeline must match) and `NAME.html` (the body of docutils' HTML5 output, which rstx's HTML writer must match); `tests/corpus/docutils` has `NAME.html` with docutils' whole HTML page.

Three more corpora come from other programs:

- `tests/corpus/sphinx`: fixtures of the Sphinx subset, parsed in the Sphinx dialect. `NAME.pxml` is the document Sphinx 9.2.0 makes of `NAME.rst` as the only document of a project, and `NAME.html` the body of its HTML page; `scripts/gen_sphinx_expected.py` generates them (CI does not run Sphinx).
- `tests/corpus/mathml`: docutils' `MathML` of LaTeX formulas (`cases.json`) and the HTML of documents with math, from `scripts/gen_mathml_cases.py DOCUTILS_SRC`.
- `tests/corpus/napoleon`: the docstrings of the tests of Sphinx's napoleon and its output for them (`cases.json`), from `scripts/gen_napoleon_cases.py SPHINX_SRC`.

Never edit `.pxml`, `.html` or `cases.json` fixtures by hand:

```sh
python3 -m pip install docutils==0.23 pygments==2.21.0   # the versions CI uses
python3 -I scripts/gen_expected.py
python3 -m pip install sphinx==9.2.0    # for the Sphinx subset
python3 -I scripts/gen_sphinx_expected.py
```

To re-import docutils' test cases (for example after a docutils update), unpack a docutils source distribution and run `python3 -I scripts/import_docutils_tests.py DOCUTILS_SRC` (with docutils installed, which it runs to find the files the functional tests read), then regenerate the expected output.

A fixture rstx does not pass yet goes into the corpus' `EXPECTED_FAILURES`. The test fails as soon as a listed fixture passes, so remove it then. Corpora with HTML or publisher output have separate lists for them (`EXPECTED_FAILURES.html`, `EXPECTED_FAILURES.publish`). `RSTX_BLESS=1 cargo test -p rstx --test conformance` rewrites all lists from the current results; review the diff.

## Fuzzing

```sh
cargo install cargo-fuzz
cd fuzz && cargo +nightly fuzz run parse
# with a prebuilt cargo-fuzz, name the target: cargo +nightly fuzz run --target x86_64-unknown-linux-gnu parse
```

The targets are `parse`, which parses with the default options and renders every format, and `options`, which takes options from the start of the input (`raw`, file insertion, small resource limits, languages, writer settings) and lets `include`, `raw` and `csv-table` read files cut from the input (its documentation describes the input format), `docstring`, which parses the input as a Python docstring in each convention and checks that the positions stay in it, `mathml`, which writes the input, as the content of a `math` directive, as `MathML`, `images`, which reads the input as image files in HTML, and `writers`, which renders the input with the XML, man page, LaTeX, ODT, Typst and DocBook writers with settings from its first bytes, and checks that the XML is well-formed, that the man page has no requests but the writer's own, and that LaTeX has none of the commands its `safe` option keeps out.

Please report crashes that might have security impact privately (see [SECURITY.md](SECURITY.md)). Other crashes can be ordinary issues; attach the input from `fuzz/artifacts/`.
