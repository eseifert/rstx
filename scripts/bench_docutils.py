#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Time docutils on the inputs of rstx's benchmark (crates/rstx/benches/parse.rs).

Usage: python3 -I scripts/bench_docutils.py [DIR]

Without DIR, the inputs are the ``.rst`` files of tests/corpus; with DIR, its
``.rst`` and ``.txt`` files (like ``RSTX_BENCH_CORPUS``). Each file is a
document of its own. The script prints docutils' throughput for parsing
(``publish_doctree``, with the standard transforms) and for HTML
(``publish_parts`` with the html5 writer, math as LaTeX: parsing and
writing), to compare with ``parse`` and ``convert`` of
``cargo bench -p rstx --bench parse``.
"""

import io
import pathlib
import sys
import time

sys.modules["pygments"] = None  # rstx does not highlight either
sys.modules["PIL"] = None

from docutils.core import publish_doctree, publish_parts  # noqa: E402

SETTINGS = {
    "_disable_config": True,
    "halt_level": 5,
    "warning_stream": io.StringIO(),
    "file_insertion_enabled": False,
    "raw_enabled": False,
    "math_output": "latex",
}


def load(paths: list[pathlib.Path]) -> list[str]:
    docs = []
    for path in paths:
        try:
            docs.append(path.read_bytes().decode("utf-8"))
        except UnicodeDecodeError:
            pass
    return docs


def throughput(name: str, docs: list[str], convert) -> None:
    size = sum(len(d.encode("utf-8")) for d in docs)
    best = None
    for _ in range(3):
        start = time.perf_counter()
        for doc in docs:
            try:
                convert(doc)
            except Exception:  # noqa: BLE001 - docutils fails on some hostile fixtures
                pass
        elapsed = time.perf_counter() - start
        best = elapsed if best is None else min(best, elapsed)
    print(f"{name:6} {size / best / 1e6:8.3f} MB/s  ({len(docs)} documents, {size} bytes, {best:.3f} s)")


def main(argv: list[str]) -> int:
    if len(argv) > 1:
        print(__doc__, file=sys.stderr)
        return 2
    if argv:
        root = pathlib.Path(argv[0])
        paths = sorted(p for ext in ("rst", "txt") for p in root.rglob(f"*.{ext}"))
    else:
        paths = sorted(pathlib.Path("tests/corpus").rglob("*.rst"))
    docs = load(paths)
    if not docs:
        print("no documents", file=sys.stderr)
        return 1
    throughput("parse", docs, lambda d: publish_doctree(d, settings_overrides=SETTINGS))
    throughput("html", docs, lambda d: publish_parts(d, writer_name="html5", settings_overrides=SETTINGS))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
