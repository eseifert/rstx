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

CI also runs on macOS and Windows, checks the MSRV (1.94), builds the C library and runs the C and C++ examples with sanitizers, runs the C ABI's tests under Miri, tests the Python, Go and JavaScript packages, runs `cargo-deny` and `reuse lint`, and fuzzes briefly.

User-visible changes get an entry in the "Unreleased" section of [CHANGELOG.md](CHANGELOG.md).

## Rules of the codebase

- **No `unsafe`** outside `crates/rstx-capi`. Every `unsafe` block there needs a `// SAFETY:` comment.
- **Hash maps come from `rstx_core::hash`** (`rstx::hash` outside the core crates), not `std::collections`, so that their seeds are random on every target, WebAssembly included; clippy refuses `std`'s.
- **No panics on any input.** Library code must not `unwrap`, `expect`, index out of bounds or recurse without a bound. Report problems as diagnostics.
- **No I/O in `rstx-core`.** File access goes through host-supplied resolvers.
- **The C ABI is append-only** once released: no removed or changed functions, no reordered enum values, no structs passed by value. After changing it, regenerate the committed header with `cbindgen --config crates/rstx-capi/cbindgen.toml --crate rstx-capi --output crates/rstx-capi/include/rstx.h`, update `include/rstx.hpp` if the C++ API should offer the change, and declare new functions in `bindings/python/src/rstx/_ffi.py` (`python3 -I scripts/check_python_ffi.py` checks it). New node kinds need `python3 -I scripts/gen_go_kinds.py`, which regenerates the Go package's constants (CI checks them).
<!-- REUSE-IgnoreStart -->
- **Every file carries SPDX headers** (`SPDX-FileCopyrightText` and `SPDX-License-Identifier: MIT OR Apache-2.0`), or is covered by `REUSE.toml`.
<!-- REUSE-IgnoreEnd -->

## Conformance fixtures

In the docutils corpora below `tests/corpus`, `NAME.rst` is an input and `NAME.pxml` the expected output, which **docutils** generates:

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
python3 -m pip install docutils==0.23   # the version CI uses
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

The targets are `parse`, which parses with the default options and renders every format, and `options`, which takes options from the start of the input (`raw`, file insertion, small resource limits, languages, writer settings) and lets `include`, `raw` and `csv-table` read files cut from the input (its documentation describes the input format), `docstring`, which parses the input as a Python docstring in each convention and checks that the positions stay in it, and `mathml`, which writes the input, as the content of a `math` directive, as `MathML`.

Please report crashes that might have security impact privately (see [SECURITY.md](SECURITY.md)). Other crashes can be ordinary issues; attach the input from `fuzz/artifacts/`.
