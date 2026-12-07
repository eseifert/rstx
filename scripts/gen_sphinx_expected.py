#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Regenerate the expected pseudo-XML of the Sphinx subset's fixtures with Sphinx.

Usage: python3 -I scripts/gen_sphinx_expected.py

Each FILE.rst in tests/corpus/sphinx gets a FILE.pxml next to it: the
document Sphinx makes of it as the only document of a project, after all of
Sphinx's transforms, written by its ``pseudoxml`` builder. FILE.html is the
body of the HTML page Sphinx makes of it (from its ``json`` builder). The
project's ``conf.py`` turns smart quotes off, rstx's default, and sets the
tag ``mytag`` for ``only`` (fixtures use no tags of Sphinx's builders). The
files in tests/corpus/sphinx/files are copied into the project, for
directives that include them. Review the diff
before committing.

Sphinx keeps bookkeeping in the tree that rstx has no use for, so the output
is normalised: the document element is written as rstx writes it, and the
``translatable`` attributes, the ``candidates`` of images and the
``docname`` of equations (which Sphinx's environment adds for its builders)
are left out.

The fixtures were generated with Sphinx 9.2.0, which this script requires,
so that the output does not depend on the machine. Sphinx is not needed to
run the tests, and CI does not run this script.
"""

import io
import json
import pathlib
import re
import shutil
import sys
import tempfile

import sphinx
from sphinx.application import Sphinx

SPHINX_VERSION = "9.2.0"
CORPUS = pathlib.Path("tests/corpus/sphinx")
# The files the fixtures include, copied into the project.
FILES = CORPUS / "files"
CONF = "smartquotes = False\ntags.add('mytag')\n"


def build(source: bytes, builder: str) -> str:
    """What Sphinx's `builder` writes for a project whose only document is
    `source`: the pseudo-XML, or the HTML body."""
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(tmp)
        (root / "src").mkdir()
        (root / "src" / "conf.py").write_text(CONF)
        (root / "src" / "index.rst").write_bytes(source)
        shutil.copytree(FILES, root / "src" / "files")
        app = Sphinx(
            str(root / "src"),
            str(root / "src"),
            str(root / "out"),
            str(root / "doctrees"),
            builder,
            status=None,
            warning=io.StringIO(),
            freshenv=True,
        )
        app.build()
        if builder == "json":
            page = json.loads((root / "out" / "index.fjson").read_text(encoding="utf-8"))
            output = page["body"]
        else:
            output = (root / "out" / "index.pseudoxml").read_text(encoding="utf-8")
        # Paths of included files relative to the project, as rstx gives them.
        return output.replace(str(root / "src") + "/", "")


def normalise(pxml: str) -> str:
    """`pxml` without what only Sphinx keeps."""
    first, _, rest = pxml.partition("\n")
    if not first.startswith("<document "):
        raise ValueError(f"unexpected first line: {first!r}")
    rest = re.sub(r' translatable="[^"]*"', "", rest)
    rest = re.sub(r' candidates="[^"]*"', "", rest)
    rest = re.sub(r' docname="[^"]*"', "", rest)
    return '<document source="<string>">\n' + rest


def main() -> int:
    if sphinx.__version__ != SPHINX_VERSION:
        print(f"Sphinx {SPHINX_VERSION} required, found {sphinx.__version__}", file=sys.stderr)
        return 1
    count = 0
    for path in sorted(CORPUS.glob("*.rst")):
        source = path.read_bytes()
        pxml = normalise(build(source, "pseudoxml"))
        path.with_suffix(".pxml").write_text(pxml, encoding="utf-8")
        path.with_suffix(".html").write_text(build(source, "json"), encoding="utf-8")
        count += 1
    print(f"wrote {count} fixtures", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
