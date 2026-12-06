#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check the escaping of rstx's Markdown writer with cmark.

Usage: python3 -I scripts/check_markdown.py [CORPUS ...]
       (default: tests/corpus/docutils-parser and tests/corpus/docutils-directives)

For each ``.rst`` file, the script converts it with ``rstx convert`` to
CommonMark and to the body of an HTML page, renders the CommonMark with
``cmark --unsafe`` (the CommonMark reference implementation, which must be
installed), and compares the characters with a meaning in Markdown
(``\\ * _ ` [ ] < > # | ~ $``) in the text of both HTML documents. A
difference means the Markdown shows markup that is text in the document,
or the other way round. Build the CLI first: ``cargo build --release -p
rstx-cli``.
"""

import collections
import html
import pathlib
import re
import subprocess
import sys

RSTX = "target/release/rstx"
SPECIAL = set("\\*_`[]<>#|~$")


def text(markup: str) -> str:
    markup = re.sub(r"<!--.*?-->", "", markup, flags=re.S)
    return html.unescape(re.sub(r"<[^>]+>", "", markup))


def run(*args: str, stdin: str | None = None) -> str:
    return subprocess.run(args, input=stdin, capture_output=True, text=True, check=False).stdout


def main(argv: list[str]) -> int:
    corpora = argv or ["tests/corpus/docutils-parser", "tests/corpus/docutils-directives"]
    failures = 0
    for corpus in corpora:
        files = sorted(pathlib.Path(corpus).rglob("*.rst"))
        for path in files:
            markdown = run(RSTX, "convert", "--to", "commonmark", str(path))
            expected = run(RSTX, "convert", "--to", "html-body", str(path))
            rendered = run("cmark", "--unsafe", stdin=markdown)
            want = collections.Counter(c for c in text(expected) if c in SPECIAL)
            got = collections.Counter(c for c in text(rendered) if c in SPECIAL)
            if want != got:
                failures += 1
                print(f"{path}: missing {dict(want - got)}, extra {dict(got - want)}")
        print(f"{corpus}: {len(files)} files checked", file=sys.stderr)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
