# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Checks that CI tests the Python package on every Python it declares.

The package supports every CPython version that has not reached its end of
life, and their free-threaded builds from 3.14 on, when free threading
became supported. ``bindings/python/pyproject.toml`` declares them: the
lowest in ``requires-python``, each in a ``Programming Language :: Python
:: 3.N`` classifier. This script checks that the classifiers have no gaps,
start at ``requires-python``, and that the matrix of the ``python`` job in
``.github/workflows/ci.yml`` has each version and, from 3.14 on, its
free-threaded build (``3.Nt``).

When a new CPython is released, add its classifier, and this check asks for
it in CI; when the oldest reaches its end of life, raise
``requires-python``.

Usage: python3 -I scripts/check_python_versions.py
"""

import pathlib
import re
import sys
import tomllib

# The first CPython whose free-threaded build is supported (PEP 779).
FREE_THREADED_SINCE = 14


def main() -> int:
    project = tomllib.loads(pathlib.Path("bindings/python/pyproject.toml").read_text(encoding="utf-8"))["project"]
    problems = []
    lowest = re.fullmatch(r">=3\.(\d+)", project["requires-python"])
    if lowest is None:
        print(f"unexpected requires-python {project['requires-python']!r}", file=sys.stderr)
        return 1
    minors = sorted(
        int(m.group(1))
        for c in project["classifiers"]
        if (m := re.fullmatch(r"Programming Language :: Python :: 3\.(\d+)", c))
    )
    if not minors or minors != list(range(int(lowest.group(1)), minors[-1] + 1)):
        problems.append(f"the classifiers' versions {minors} do not run from requires-python without gaps")
    free_threading = "Programming Language :: Python :: Free Threading :: 3 - Stable"
    if free_threading not in project["classifiers"]:
        problems.append(f"the classifier {free_threading!r} is missing")
    workflow = pathlib.Path(".github/workflows/ci.yml").read_text(encoding="utf-8")
    job = re.search(r"^  python:\n(?:    .*\n|\n)*?        python: \[(.*)\]$", workflow, re.MULTILINE)
    if job is None:
        print("no matrix of Pythons in the python job of ci.yml", file=sys.stderr)
        return 1
    tested = {v.strip().strip('"') for v in job.group(1).split(",")}
    for minor in minors:
        wanted = [f"3.{minor}"] + ([f"3.{minor}t"] if minor >= FREE_THREADED_SINCE else [])
        problems += [f"ci.yml does not test Python {v}" for v in wanted if v not in tested]
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
