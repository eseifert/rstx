# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Checks that the Ruby gem supports, and CI tests, every maintained Ruby.

A Ruby series is maintained until its end of life (``SERIES`` below, from
https://www.ruby-lang.org/en/downloads/branches/). The gemspec's
``required_ruby_version`` must allow each maintained series, and the matrix
of the ``ruby`` job in ``.github/workflows/ci.yml`` must test each of them,
and ``ruby``, the newest release, which catches a new series before it is
added here. Add a series when it is released (each Christmas).

Usage: python3 -I scripts/check_ruby_versions.py
"""

import datetime
import pathlib
import re
import sys

# Ruby series and the dates their maintenance ends (security maintenance
# included), as ruby-lang.org gives or plans them.
SERIES = {
    "3.3": datetime.date(2027, 3, 31),
    "3.4": datetime.date(2028, 3, 31),
    "4.0": datetime.date(2029, 3, 31),
}


def version(text: str) -> tuple[int, ...]:
    return tuple(int(part) for part in text.split("."))


def main() -> int:
    gemspec = pathlib.Path("bindings/ruby/rstx.gemspec").read_text(encoding="utf-8")
    required = re.search(r'required_ruby_version = ">= ([\d.]+)"', gemspec)
    workflow = pathlib.Path(".github/workflows/ci.yml").read_text(encoding="utf-8")
    job = re.search(r"^  ruby:\n(?:    .*\n|\n)*?        ruby: \[(.*)\]$", workflow, re.MULTILINE)
    if required is None or job is None:
        print("no required_ruby_version in the gemspec, or no matrix of Rubies in ci.yml", file=sys.stderr)
        return 1
    tested = {v.strip().strip('"') for v in job.group(1).split(",")}
    today = datetime.date.today()
    problems = []
    for series, end in SERIES.items():
        if end < today:
            continue
        if version(series) < version(required.group(1)):
            problems.append(f"required_ruby_version >= {required.group(1)} excludes Ruby {series}, maintained until {end}")
        if series not in tested:
            problems.append(f"ci.yml does not test Ruby {series}, maintained until {end}")
    if "ruby" not in tested:
        problems.append("ci.yml does not test the newest Ruby (ruby)")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
