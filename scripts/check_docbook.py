#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check that the output of rstx's DocBook writer is valid DocBook 5.

Usage: python3 -I scripts/check_docbook.py SCHEMA [CORPUS ...]
       (default: tests/corpus/docutils, tests/corpus/docutils-parser and
       tests/corpus/docutils-directives)

SCHEMA is DocBook's RELAX NG schema, ``docbook.rng`` (DocBook 5.2:
https://docs.oasis-open.org/docbook/docbook/v5.2/os/rng/docbook.rng). For
each ``.rst`` file, the script converts it with ``rstx convert --to
docbook`` and validates the result with lxml, and does the same for every
formula of ``tests/corpus/mathml/cases.json`` that docutils converts, as one
document (math is MathML). Invalid documents are printed, and the script
fails if there are any. libxml2, which lxml uses, may report an error at
the wrong element; Jing (``java -jar jing.jar docbook.rng FILE``) names
the right one. Build the CLI first: ``cargo build --release -p rstx-cli``.
"""

import json
import pathlib
import subprocess
import sys
import tempfile

from lxml import etree

RSTX = "target/release/rstx"
CORPORA = ["tests/corpus/docutils", "tests/corpus/docutils-parser", "tests/corpus/docutils-directives"]


def convert(path: pathlib.Path) -> bytes:
    return subprocess.run([RSTX, "convert", "--to", "docbook", str(path)], capture_output=True, check=False).stdout


def errors(schema: etree.RelaxNG, docbook: bytes) -> list[str]:
    try:
        document = etree.fromstring(docbook).getroottree()
    except etree.XMLSyntaxError as e:
        return [f"not well-formed: {e}"]
    if schema.validate(document):
        return []
    return [f"{e.line}: {e.message}" for e in schema.error_log]


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    schema = etree.RelaxNG(etree.parse(argv[0]))
    corpora = argv[1:] or CORPORA
    failures = 0
    checked = 0
    for corpus in corpora:
        for path in sorted(pathlib.Path(corpus).rglob("*.rst")):
            found = errors(schema, convert(path))
            checked += 1
            if found:
                failures += 1
                print(f"{path}:", *found[:3], sep="\n  ")
    cases = json.loads(pathlib.Path("tests/corpus/mathml/cases.json").read_text(encoding="utf-8"))
    formulas = [case["tex"] for case in cases if case.get("mathml")]
    document = "\n".join(".. math::\n\n" + "\n".join("   " + line for line in tex.split("\n")) + "\n" for tex in formulas)
    with tempfile.TemporaryDirectory() as tmp:
        source = pathlib.Path(tmp) / "math.rst"
        source.write_text(document, encoding="utf-8")
        found = errors(schema, convert(source))
    if found:
        failures += 1
        print(f"{len(formulas)} formulas:", *found[:10], sep="\n  ")
    print(f"{checked} documents and {len(formulas)} formulas, {failures} invalid", file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
