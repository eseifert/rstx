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

CI also runs on macOS and Windows, checks the MSRV (1.94), builds the C library with sanitizers, runs `cargo-deny` and `reuse lint`, and fuzzes briefly.

## Rules of the codebase

- **No `unsafe`** outside `crates/rstx-capi`. Every `unsafe` block there needs a `// SAFETY:` comment.
- **No panics on any input.** Library code must not `unwrap`, `expect`, index out of bounds or recurse without a bound. Report problems as diagnostics.
- **No I/O in `rstx-core`.** File access goes through host-supplied resolvers.
- **The C ABI is append-only** once released: no removed or changed functions, no reordered enum values, no structs passed by value.
<!-- REUSE-IgnoreStart -->
- **Every file carries SPDX headers** (`SPDX-FileCopyrightText` and `SPDX-License-Identifier: MIT OR Apache-2.0`), or is covered by `REUSE.toml`.
<!-- REUSE-IgnoreEnd -->

## Conformance fixtures

In each corpus below `tests/corpus`, `NAME.rst` is an input and `NAME.pxml` the expected output, which **docutils** generates:

- `tests/corpus/docutils`: rstx's own fixtures, run through the full pipeline including transforms (like `rst2pseudoxml`).
- `tests/corpus/docutils-parser`: the test cases of docutils' parser test suite, run through the parser alone (rstx with `apply_transforms` off). Most are public domain (`LICENSES/LicenseRef-Docutils-Public-Domain.txt`); the few from test modules under the 2-Clause BSD license are annotated as such in `REUSE.toml`. The import script warns about every module that is not public domain, so a new one gets its annotation.
- `tests/corpus/docutils-directives`: the test cases of docutils' directive test suite, run through the parser alone like the previous corpus, but with file insertion and the `raw` directive disabled on both sides, which are rstx's secure defaults.

Never edit `.pxml` files by hand:

```sh
python3 -m pip install docutils==0.23   # the version CI uses
python3 -I scripts/gen_expected.py
```

To re-import docutils' parser test cases (for example after a docutils update), unpack a docutils source distribution and run `python3 -I scripts/import_docutils_tests.py DOCUTILS_SRC`, then regenerate the expected output.

A fixture rstx does not pass yet goes into the corpus' `EXPECTED_FAILURES`. The test fails as soon as a listed fixture passes, so remove it then. `RSTX_BLESS=1 cargo test -p rstx --test conformance` rewrites both lists from the current results; review the diff.

## Fuzzing

```sh
cargo install cargo-fuzz
cd fuzz && cargo +nightly fuzz run parse
```

Please report crashes that might have security impact privately (see [SECURITY.md](SECURITY.md)). Other crashes can be ordinary issues; attach the input from `fuzz/artifacts/`.
