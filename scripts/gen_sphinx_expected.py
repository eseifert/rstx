#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Regenerate the expected pseudo-XML of the Sphinx subset's fixtures with Sphinx.

Usage: python3 -I scripts/gen_sphinx_expected.py

Each FILE.rst in tests/corpus/sphinx gets a FILE.pxml next to it: the
document Sphinx makes of it as the only document of a project, after all of
Sphinx's transforms, written by its ``pseudoxml`` builder. The project's
``conf.py`` turns smart quotes off, rstx's default. Review the diff before
committing.

Sphinx keeps bookkeeping in the tree that rstx has no use for, so the output
is normalised: the document element is written as rstx writes it, and the
``translatable`` attributes are left out.

The fixtures were generated with Sphinx 9.2.0, which this script requires,
so that the output does not depend on the machine. Sphinx is not needed to
run the tests, and CI does not run this script.
"""

import io
import pathlib
import re
import sys
import tempfile

import sphinx
from sphinx.application import Sphinx

SPHINX_VERSION = "9.2.0"
CORPUS = pathlib.Path("tests/corpus/sphinx")
CONF = "smartquotes = False\n"


def build(source: bytes) -> str:
    """Sphinx's pseudo-XML of a project whose only document is `source`."""
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(tmp)
        (root / "src").mkdir()
        (root / "src" / "conf.py").write_text(CONF)
        (root / "src" / "index.rst").write_bytes(source)
        app = Sphinx(
            str(root / "src"),
            str(root / "src"),
            str(root / "out"),
            str(root / "doctrees"),
            "pseudoxml",
            status=None,
            warning=io.StringIO(),
            freshenv=True,
        )
        app.build()
        return (root / "out" / "index.pseudoxml").read_text(encoding="utf-8")


def normalise(pxml: str) -> str:
    """`pxml` without what only Sphinx keeps."""
    first, _, rest = pxml.partition("\n")
    if not first.startswith("<document "):
        raise ValueError(f"unexpected first line: {first!r}")
    rest = re.sub(r' translatable="[^"]*"', "", rest)
    return '<document source="<string>">\n' + rest


def main() -> int:
    if sphinx.__version__ != SPHINX_VERSION:
        print(f"Sphinx {SPHINX_VERSION} required, found {sphinx.__version__}", file=sys.stderr)
        return 1
    count = 0
    for path in sorted(CORPUS.glob("*.rst")):
        path.with_suffix(".pxml").write_text(normalise(build(path.read_bytes())), encoding="utf-8")
        count += 1
    print(f"wrote {count} fixtures", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
