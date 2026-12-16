# Copyright and licenses

rstx is Copyright 2026 Erich Seifert and licensed under either the Apache License, Version 2.0 (`LICENSE-APACHE`) or the MIT license (`LICENSE-MIT`), at your option.

Some of its code and data are ported or generated from docutils, Sphinx, Python and the Unicode Character Database, and keep their licenses besides. Each source file names its licenses in its SPDX header (or in `REUSE.toml`), and the license texts are in `LICENSES/`. The C library, the binaries, the Python package's wheels, the Java package's jar and the JavaScript package's WebAssembly module contain all of the code below.

| Files | Derived from | Copyright | License |
|---|---|---|---|
| `crates/rstx-core/src/smartquotes.rs` | docutils' `utils/smartquotes.py` | 2010-2023 Günter Milde; 2003 John Gruber; 2004, 2007 Chad Miller | BSD-2-Clause |
| `crates/rstx-core/src/inline/chars.rs` | docutils' `utils/punctuation_chars.py` | 2011, 2017 Günter Milde | BSD-2-Clause |
| `crates/rstx-core/data/include/html-roles.txt` | docutils' standard include files | 2025 Günter Milde | BSD-2-Clause |
| `crates/rstx-render/src/html/mathml.rs`, `math_tables.rs`, `tests/corpus/mathml/cases.json` | docutils' `utils/math/latex2mathml.py`, `utils/math/mathml_elements.py` and `utils/math/mathalphabet2unichar.py` (and the public-domain `utils/math/tex2unichar.py`) | 2005 Jens Jørgen Mortensen; 2010-2025 Günter Milde | BSD-2-Clause |
| `crates/rstx-render/src/html/mod.rs`, `translator.rs`, `svg.rs` | docutils' `writers/_html_base.py` and `writers/html5_polyglot` | 2016 David Goodger, Günter Milde | BSD-2-Clause |
| `crates/rstx-core/src/highlight/sphinx.rs` | Sphinx's `highlighting.py` (`PygmentsBridge`), and Pygments' preparation of a lexer's input and the CSS classes of its HTML formatter | 2007-2026 the Sphinx team; 2006-2025 the Pygments team | BSD-2-Clause |
| `crates/rstx-render/src/latex/translator.rs`, `tables.rs` | docutils' `writers/xetex` and `writers/latex2e/docutils.sty` (and the public-domain `writers/latex2e`) | 2010, 2020, 2024 Günter Milde | BSD-2-Clause |
| `crates/rstx-render/src/classes.rs` | the classes of Sphinx's `addnodes.py` (and of docutils' public-domain `nodes.py`) | 2007-2026 the Sphinx team | BSD-2-Clause |
| `crates/rstx-render/src/html/pygments.rs` | Pygments' `formatters/html.py` (`HtmlFormatter`: lines, inline line numbers, emphasised lines) | 2006-2025 the Pygments team | BSD-2-Clause |
| `crates/rstx-sphinx/src/*.rs` | Sphinx's `domains/changeset.py`, `directives/other.py`, `directives/admonitions.py`, `directives/code.py`, `roles.py`, `domains/index.py`, `util/nodes.py`, `domains/std`, `domains/python`, `domains/c`, `domains/cpp`, `domains/javascript.py`, `util/docutils.py`, `transforms/__init__.py`, `transforms/post_transforms/__init__.py`, `environment/adapters/toctree.py`, `transforms/post_transforms/code.py`, `pycode/__init__.py` and `pycode/parser.py` | 2007-2026 the Sphinx team | BSD-2-Clause |
| `crates/rstx-docstring/src/**/*.rs`, `crates/rstx-sphinx/src/pyexpr.rs` | Sphinx's `ext/napoleon/docstring.py` and `pycode/ast.py` | 2007-2026 the Sphinx team | BSD-2-Clause |
| `crates/rstx-docstring/src/napoleon/see_also.rs` | numpydoc's parser of "See Also" sections, as napoleon's `docstring.py` takes it | 2008 Stefan van der Walt, Pauli Virtanen | BSD-2-Clause |
| `tests/corpus/napoleon/cases.json` | the docstrings of Sphinx's `tests/test_ext_napoleon/test_ext_napoleon_docstring.py` and napoleon's output for them | 2007-2026 the Sphinx team | BSD-2-Clause |
| `crates/rstx-render/data/*.css` | docutils' stylesheets | 2015, 2021 Günter Milde | BSD-2-Clause |
| `crates/rstx-sphinx/src/difflib.rs` | Python's `difflib.py` (`SequenceMatcher` and `unified_diff`); changed to compare lines as numbers, to leave out what `unified_diff` does not use (junk, ratios) and to give up after a number of steps proportional to the input | 2001-2026 Python Software Foundation | PSF-2.0 |
| `crates/rstx-core/src/unicode_tables.rs` | the Unicode Character Database | 1991-2026 Unicode, Inc. | Unicode-3.0 |
| `crates/rstx-render/src/odt/mod.rs`, `translator.rs`, `template.rs` | docutils' `writers/odf_odt` and its stylesheet `styles.odt` | Dave Kuhlman and the Docutils contributors | public domain (`LicenseRef-Docutils-Public-Domain`) |
| `crates/rstx-core/src/language_tables.rs`, the other files of `crates/rstx-core/data/include`, `crates/rstx-render/src/html/uni2tex.rs` | docutils' language modules, standard include files and `utils/math/unichar2tex.py` | David Goodger and the Docutils contributors | public domain (`LicenseRef-Docutils-Public-Domain`) |

The C library, the binaries, the Python package's wheels, the Java package's jar and the JavaScript package's WebAssembly module also contain rubricator, which highlights code. It is Copyright 2026 Erich Seifert and licensed under MIT or Apache-2.0, but its lexers are generated or ported from Pygments, and its character tables from Pygments and the Unicode Character Database, under their licenses:

| Part of rubricator | Derived from | Copyright | License |
|---|---|---|---|
| Its lexers and their engine | Pygments' lexers and `RegexLexer` | 2006-2025 the Pygments team | BSD-2-Clause |
| Its Robot Framework lexer (not in the WebAssembly module) | Pygments' Robot Framework lexer, which is Robot Framework's own code | 2006-2025 the Pygments team; 2012 Nokia Siemens Networks Oyj | BSD-2-Clause, Apache-2.0 |
| Its tables of lexer names and characters | Pygments' lexer names; the Unicode Character Database | 2006-2025 the Pygments team; 1991-2026 Unicode, Inc. | BSD-2-Clause, Unicode-3.0 |

The binaries and the C library also contain other Rust crates that rstx depends on, under their own licenses; each release's SBOM (`rstx-VERSION-sbom.tar.gz`) lists them.
