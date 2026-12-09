#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Collect the C libraries of the Python wheels for the Java package's jar.

Usage: python3 -I scripts/java_natives.py WHEEL_DIR [OUT_DIR] [--allow-missing]

Finds the wheels (``rstx-*-py3-none-PLATFORM.whl``) below WHEEL_DIR and copies
the library each one bundles (``rstx/_lib/``), with the libraries it depends on
that the wheel carries (``rstx.libs/`` from auditwheel and delvewheel,
``rstx/.dylibs/`` from delocate), to OUT_DIR/PLATFORM/ (default
bindings/java/natives), keeping their paths in the wheel: the library finds its
dependencies relative to itself (auditwheel sets its RPATH to
``$ORIGIN/../../rstx.libs``). OUT_DIR/PLATFORM/index lists the files, the
library first, for the Java package to extract. The platforms have the Java
package's names: ``linux-x86_64``, ``linux-aarch64``, ``linux-x86_64-musl``,
``linux-aarch64-musl``, ``macos-x86_64``, ``macos-aarch64`` and
``windows-x86_64``. The wheels' libraries are those to bundle: manylinux and
musllinux wheels are built for old C libraries, and their musl libraries are
shared ones. Fails if a platform is missing (unless --allow-missing) or comes
twice.
"""

import pathlib
import re
import shutil
import sys
import zipfile

PLATFORMS = {
    "linux-x86_64", "linux-aarch64", "linux-x86_64-musl", "linux-aarch64-musl",
    "macos-x86_64", "macos-aarch64", "windows-x86_64",
}
ARCHES = {"x86_64": "x86_64", "amd64": "x86_64", "aarch64": "aarch64", "arm64": "aarch64"}


def platform(tag: str) -> str:
    """The Java package's platform of a wheel's platform tag (the first of a compressed tag set)."""
    tag = tag.split(".")[0]
    if tag == "win_amd64":
        return "windows-x86_64"
    match = re.fullmatch(r"(manylinux|musllinux|macosx)_\d+_\d+_(\w+)|(manylinux\d+|linux)_(\w+)", tag)
    if match is None:
        sys.exit(f"unknown wheel platform {tag}")
    system, arch = (match.group(1), match.group(2)) if match.group(1) else (match.group(3), match.group(4))
    if arch not in ARCHES:
        sys.exit(f"unknown architecture in {tag}")
    if system == "macosx":
        return f"macos-{ARCHES[arch]}"
    return f"linux-{ARCHES[arch]}" + ("-musl" if system == "musllinux" else "")


def main(argv: list[str]) -> int:
    allow_missing = "--allow-missing" in argv
    args = [a for a in argv if a != "--allow-missing"]
    if not 1 <= len(args) <= 2:
        print(__doc__, file=sys.stderr)
        return 2
    out = pathlib.Path(args[1] if len(args) > 1 else "bindings/java/natives")
    shutil.rmtree(out, ignore_errors=True)
    found = set()
    for wheel in sorted(pathlib.Path(args[0]).rglob("rstx-*-py3-none-*.whl")):
        name = platform(wheel.stem.split("-py3-none-")[1])
        if name in found:
            sys.exit(f"two wheels for {name}")
        found.add(name)
        with zipfile.ZipFile(wheel) as zf:
            names = [n for n in zf.namelist() if not n.endswith("/")]
            libraries = [n for n in names if n.startswith("rstx/_lib/")]
            if len(libraries) != 1:
                sys.exit(f"{wheel.name} has {len(libraries)} libraries in rstx/_lib")
            dependencies = sorted(n for n in names if n.startswith(("rstx.libs/", "rstx/.dylibs/")))
            files = libraries + dependencies
            for member in files:
                target = out / name / member
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(zf.read(member))
                print(f"{wheel.name}: {member} -> {target}")
            (out / name / "index").write_text("".join(f + "\n" for f in files), encoding="utf-8")
    missing = PLATFORMS - found
    if missing and not allow_missing:
        sys.exit(f"no wheels for {', '.join(sorted(missing))}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
