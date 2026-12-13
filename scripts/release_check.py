#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check that a release version is consistent, or print its notes.

Usage: python3 -I scripts/release_check.py VERSION [--notes]

VERSION is the tag without its ``v`` (``X.Y.Z`` or ``X.Y.Z-rc.N``). Checks
that the workspace version in Cargo.toml is VERSION, that the Python
package's version is the same in PEP 440 form (``X.Y.ZrcN``), that the
Ruby gem's is the same in RubyGems' form (``X.Y.Z.rc.N``), that the
JavaScript package's and the Java package's are VERSION, that the workspace
requires its own crates at exactly VERSION (``=VERSION``: the crates under
the facade are implementation details, released in lockstep), and that
CHANGELOG.md has a section
``## [VERSION]``. With ``--notes``, prints that
section's text instead (the release notes).
"""

import json
import pathlib
import re
import sys
import tomllib
import xml.etree.ElementTree as ET


def changelog_section(version: str) -> str | None:
    text = pathlib.Path("CHANGELOG.md").read_text(encoding="utf-8")
    # The section ends at the next one or at the link definitions.
    match = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## |^\[[^\]]+\]: |\Z)", text, re.M | re.S)
    return match.group(1).strip() if match else None


def pep440(version: str) -> str:
    return re.sub(r"-rc\.(\d+)$", r"rc\1", version)


def rubygems(version: str) -> str:
    return re.sub(r"-rc\.(\d+)$", r".rc.\1", version)


def main(argv: list[str]) -> int:
    if not argv or len(argv) > 2 or (len(argv) == 2 and argv[1] != "--notes"):
        print(__doc__, file=sys.stderr)
        return 2
    version = argv[0]
    if not re.fullmatch(r"\d+\.\d+\.\d+(-rc\.\d+)?", version):
        print(f"not a release version: {version}", file=sys.stderr)
        return 1
    section = changelog_section(version)
    if len(argv) == 2:
        if section is None:
            print(f"CHANGELOG.md has no section for {version}", file=sys.stderr)
            return 1
        print(section)
        return 0
    problems = []
    cargo = tomllib.loads(pathlib.Path("Cargo.toml").read_text(encoding="utf-8"))
    workspace = cargo["workspace"]["package"]["version"]
    if workspace != version:
        problems.append(f"Cargo.toml has version {workspace}")
    for name, dep in cargo["workspace"]["dependencies"].items():
        if isinstance(dep, dict) and "path" in dep and dep.get("version") != f"={version}":
            problems.append(f"Cargo.toml requires {name} as {dep.get('version')!r}, not '={version}'")
    python = tomllib.loads(pathlib.Path("bindings/python/pyproject.toml").read_text(encoding="utf-8"))
    if python["project"]["version"] != pep440(version):
        problems.append(f"bindings/python/pyproject.toml has version {python['project']['version']}, not {pep440(version)}")
    ruby = re.search(r'VERSION = "([^"]+)"', pathlib.Path("bindings/ruby/lib/rstx/version.rb").read_text(encoding="utf-8"))
    if ruby is None or ruby.group(1) != rubygems(version):
        found = ruby.group(1) if ruby else "none"
        problems.append(f"bindings/ruby/lib/rstx/version.rb has version {found}, not {rubygems(version)}")
    js = json.loads(pathlib.Path("bindings/js/package.json").read_text(encoding="utf-8"))
    if js["version"] != version:
        problems.append(f"bindings/js/package.json has version {js['version']}")
    pom = ET.parse("bindings/java/pom.xml").getroot().findtext("{http://maven.apache.org/POM/4.0.0}version")
    if pom != version:
        problems.append(f"bindings/java/pom.xml has version {pom}")
    if section is None:
        problems.append(f"CHANGELOG.md has no section ## [{version}]")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
