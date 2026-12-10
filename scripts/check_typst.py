#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check that the output of rstx's Typst writer compiles with Typst.

Usage: python3 -I scripts/check_typst.py [CORPUS ...]
       (default: tests/corpus/docutils, tests/corpus/docutils-parser and
       tests/corpus/docutils-directives)

For each ``.rst`` file, the script converts it with ``rstx convert --to
typst`` and compiles the result with ``typst compile`` (the ``typst`` on the
PATH, or the one ``$TYPST`` names), and does the same for every formula of
``tests/corpus/mathml/cases.json`` that docutils converts, as one document.
Errors other than missing image files (which the fixtures name but do not
have) are printed, and the script fails if there are any. Build the CLI
first: ``cargo build --release -p rstx-cli``.
"""

import json
import os
import pathlib
import subprocess
import sys
import tempfile

RSTX = "target/release/rstx"
CORPORA = ["tests/corpus/docutils", "tests/corpus/docutils-parser", "tests/corpus/docutils-directives"]
# Errors about the files a document names, which the fixtures do not have.
MISSING = ("file not found", "failed to load file", "escape the project root", "failed to decode image")


def compile_errors(typst: str, source: str, directory: pathlib.Path) -> list[str]:
    path = directory / "document.typ"
    path.write_text(source, encoding="utf-8")
    result = subprocess.run(
        [typst, "compile", "--root", str(directory), str(path), str(directory / "document.pdf")],
        capture_output=True,
        text=True,
        check=False,
    )
    lines = result.stderr.splitlines()
    return [line for line in lines if line.startswith("error") and not any(m in line for m in MISSING)]


def convert(path: pathlib.Path) -> str:
    return subprocess.run(
        [RSTX, "convert", "--to", "typst", str(path)], capture_output=True, text=True, check=False
    ).stdout


def main(argv: list[str]) -> int:
    typst = os.environ.get("TYPST", "typst")
    corpora = argv or CORPORA
    failures = 0
    checked = 0
    with tempfile.TemporaryDirectory() as tmp:
        directory = pathlib.Path(tmp)
        for corpus in corpora:
            for path in sorted(pathlib.Path(corpus).rglob("*.rst")):
                errors = compile_errors(typst, convert(path), directory)
                checked += 1
                if errors:
                    failures += 1
                    print(f"{path}:", *errors[:3], sep="\n  ")
        cases = json.loads(pathlib.Path("tests/corpus/mathml/cases.json").read_text(encoding="utf-8"))
        formulas = [case["tex"] for case in cases if case.get("mathml")]
        document = "\n".join(".. math::\n\n" + "\n".join("   " + line for line in tex.split("\n")) + "\n" for tex in formulas)
        source = directory / "math.rst"
        source.write_text(document, encoding="utf-8")
        errors = compile_errors(typst, convert(source), directory)
        if errors:
            failures += 1
            print(f"{len(formulas)} formulas:", *errors[:10], sep="\n  ")
    print(f"{checked} documents and {len(formulas)} formulas, {failures} with errors", file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
