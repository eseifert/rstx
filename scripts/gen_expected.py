#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Regenerate the expected pseudo-XML (.pxml) of conformance fixtures with docutils.

Usage: python3 -I scripts/gen_expected.py [DIR ...]
       (default DIR: tests/corpus/docutils)

Each FILE.rst gets a FILE.pxml next to it, produced by docutils with its
default settings (configuration files ignored, warnings kept in the tree but
not printed). Review the diff before committing.
"""

import io
import pathlib
import sys

import docutils
from docutils.core import publish_string

SETTINGS = {
    "_disable_config": True,  # ignore docutils.conf files on this machine
    "halt_level": 5,  # never abort on errors; keep system_messages in the tree
    "warning_stream": io.StringIO(),  # do not print warnings
    "output_encoding": "utf-8",
}


def main(argv: list[str]) -> int:
    dirs = [pathlib.Path(a) for a in argv] or [pathlib.Path("tests/corpus/docutils")]
    count = 0
    for d in dirs:
        for src in sorted(d.rglob("*.rst")):
            out = publish_string(
                src.read_bytes(), writer_name="pseudoxml", settings_overrides=dict(SETTINGS)
            )
            src.with_suffix(".pxml").write_bytes(out)
            count += 1
    print(f"docutils {docutils.__version__}: wrote {count} .pxml file(s)", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
