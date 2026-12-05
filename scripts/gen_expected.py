#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Regenerate the expected pseudo-XML (.pxml) of conformance fixtures with docutils.

Usage: python3 -I scripts/gen_expected.py [CORPUS ...]
       (default: every corpus below)

Each FILE.rst gets a FILE.pxml next to it. Review the diff before committing.
Two corpora, which differ in what docutils runs:

* tests/corpus/docutils: the full publisher with its standard transforms,
  like ``rst2pseudoxml`` (configuration files ignored, warnings kept in the
  tree but not printed);
* tests/corpus/docutils-parser: the parser only, without transforms, like
  docutils' own parser tests (``Parser.parse`` then ``document.pformat``).
"""

import io
import pathlib
import sys

import docutils
from docutils.core import publish_string
from docutils.frontend import get_default_settings
from docutils.parsers.rst import Parser
from docutils.utils import new_document

SETTINGS = {
    "_disable_config": True,  # ignore docutils.conf files on this machine
    "halt_level": 5,  # never abort on errors; keep system_messages in the tree
    "warning_stream": io.StringIO(),  # do not print warnings
    "output_encoding": "utf-8",
}


def publish(src: bytes) -> bytes:
    return publish_string(src, writer_name="pseudoxml", settings_overrides=dict(SETTINGS))


def parse_only(src: bytes) -> bytes:
    parser = Parser()
    settings = get_default_settings(Parser)  # reads no configuration files
    settings.halt_level = 5
    settings.warning_stream = io.StringIO()
    document = new_document("<string>", settings)
    # Like the publisher's default input encoding (utf-8): a BOM stays text.
    parser.parse(src.decode("utf-8"), document)
    return document.pformat().encode("utf-8")


CORPORA = {
    "tests/corpus/docutils": publish,
    "tests/corpus/docutils-parser": parse_only,
}


def main(argv: list[str]) -> int:
    names = argv or list(CORPORA)
    count = 0
    for name in names:
        convert = CORPORA.get(name.rstrip("/"))
        if convert is None:
            print(f"unknown corpus {name!r}; known: {', '.join(CORPORA)}", file=sys.stderr)
            return 2
        for src in sorted(pathlib.Path(name).rglob("*.rst")):
            src.with_suffix(".pxml").write_bytes(convert(src.read_bytes()))
            count += 1
    print(f"docutils {docutils.__version__}: wrote {count} .pxml file(s)", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
