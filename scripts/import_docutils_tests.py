#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Import the inputs of docutils' reStructuredText parser tests as fixtures.

Usage: python3 -I scripts/import_docutils_tests.py DOCUTILS_SRC

DOCUTILS_SRC is an unpacked docutils source distribution; the installed
package does not contain the tests. Every case of every ``totest[GROUP]``
list in ``test_MODULE.py`` of a test directory becomes
``DEST/MODULE/GROUP-NN.rst``, where DEST is the corpus for that directory:

* test/test_parsers/test_rst: tests/corpus/docutils-parser;
* test/test_parsers/test_rst/test_directives: tests/corpus/docutils-directives.

Only the inputs are imported. Run scripts/gen_expected.py afterwards: it
produces the expected output with the docutils version CI pins, using
default settings (some docutils tests change settings; their expected
output in docutils differs, ours is always the default behaviour).

Most test modules are public domain; the script warns about each one whose
header does not say so, which then needs its own annotation in REUSE.toml.

The test modules are read with ``ast`` and never executed. Cases that are
not plain string literals are skipped (settings that some modules attach to
their cases are ignored). DEST/MODULE directories are replaced.
"""

import ast
import pathlib
import re
import shutil
import sys

# Modules that test internal classes, or need a different harness.
SKIP_MODULES = {"test_SimpleTableParser", "test_TableParser", "test_source_line"}


def cases(module: pathlib.Path):
    """Yields (group, index, input) for each literal test case in `module`."""
    tree = ast.parse(module.read_text(encoding="utf-8"), str(module))
    for node in tree.body:
        if not (
            isinstance(node, ast.Assign)
            and len(node.targets) == 1
            and isinstance(target := node.targets[0], ast.Subscript)
            and isinstance(target.value, ast.Name)
            and target.value.id == "totest"
            and isinstance(target.slice, ast.Constant)
        ):
            continue
        value = node.value
        # Some modules pair the cases with settings: ({...}, [cases]).
        if isinstance(value, ast.Tuple) and value.elts:
            value = value.elts[-1]
        if not isinstance(value, ast.List):
            continue
        group = re.sub(r"[^A-Za-z0-9_]+", "_", str(target.slice.value))
        for i, case in enumerate(value.elts):
            try:
                pair = ast.literal_eval(case)
            except ValueError:
                continue
            if isinstance(pair, (list, tuple)) and pair and isinstance(pair[0], str):
                yield group, i, pair[0]


# Test directories of the docutils sources and the corpus each one becomes.
CORPORA = {
    "test/test_parsers/test_rst": "tests/corpus/docutils-parser",
    "test/test_parsers/test_rst/test_directives": "tests/corpus/docutils-directives",
}


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    for tests, dest in CORPORA.items():
        import_dir(pathlib.Path(argv[0]) / tests, pathlib.Path(dest))
    return 0


def import_dir(tests: pathlib.Path, dest: pathlib.Path) -> None:
    count = 0
    for module in sorted(tests.glob("test_*.py")):
        if module.stem in SKIP_MODULES:
            continue
        found = list(cases(module))
        if not found:
            continue
        header = module.read_text(encoding="utf-8")[:1000]
        if "public domain" not in header:
            print(f"warning: {module.name} is not public domain; annotate it in REUSE.toml",
                  file=sys.stderr)
        out = dest / module.stem.removeprefix("test_")
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        for group, i, text in found:
            (out / f"{group}-{i:02}.rst").write_bytes(text.encode("utf-8"))
            count += 1
    print(f"imported {count} case(s) into {dest}", file=sys.stderr)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
