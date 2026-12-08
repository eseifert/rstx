#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check that the Java package declares the C functions it calls as rstx.h does.

Usage: python3 -I scripts/check_java_ffi.py

Compares the ``function("rstx_...", RESULT, ARGUMENTS...)`` declarations of
bindings/java/src/main/java/de/erichseifert/rstx/Native.java with the
prototypes of crates/rstx-capi/include/rstx.h: each function must exist, and
its result and parameters must have the Java layouts of their C types
(pointers ``ADDRESS``, ``size_t`` and 64-bit integers ``JAVA_LONG``, 32-bit
integers ``JAVA_INT``, ``void`` ``null``). A wrong layout makes Java call the
function wrongly, which can crash the process. The package need not declare
every function.
"""

import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from check_python_ffi import header_functions  # noqa: E402

NATIVE = pathlib.Path("bindings/java/src/main/java/de/erichseifert/rstx/Native.java")

# The 32-bit integer types of rstx.h (typedefs of int32_t included).
INT32 = {"int32_t", "uint32_t", "int"} | {
    f"rstx_{name}"
    for name in (
        "status", "attr_type", "docstring_option", "file_result", "option", "format",
        "render_option", "serial_format", "xref_result",
    )
}
INT64 = {"int64_t", "uint64_t", "size_t"}


def layout(ctype: str) -> str:
    if "*" in ctype:
        return "ADDRESS"
    base = ctype.replace("const ", "").strip()
    if base == "void":
        return "null"
    if base in INT32:
        return "JAVA_INT"
    if base in INT64:
        return "JAVA_LONG"
    if base.endswith("_fn") or base.endswith("_reader") or base.endswith("_resolver"):
        return "ADDRESS"  # function pointers
    sys.exit(f"no Java layout for the C type {ctype!r}: add it to scripts/check_java_ffi.py")


def java_functions() -> dict:
    text = NATIVE.read_text(encoding="utf-8")
    found = {}
    for match in re.finditer(r'\bfunction\(\s*"(rstx_\w+)"\s*,([^;]*?)\);', text, re.S):
        name, rest = match.groups()
        layouts = [part.strip() for part in re.sub(r"\s+", " ", rest).split(",") if part.strip()]
        found[name] = (layouts[0], layouts[1:])
    return found


def main() -> int:
    header = header_functions()
    problems = []
    declared = java_functions()
    if not declared:
        problems.append(f"no function declarations found in {NATIVE}")
    for name, (result, params) in sorted(declared.items()):
        if name not in header:
            problems.append(f"{name}: in Native.java, not in rstx.h")
            continue
        restype, types = header[name]
        want = (layout(restype), [layout(t) for t in types])
        if (result, params) != want:
            problems.append(f"{name}: rstx.h needs {want}, Native.java has {(result, params)}")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
