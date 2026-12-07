#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check that the Python package declares the C ABI exactly as rstx.h does.

Usage: python3 -I scripts/check_python_ffi.py

Compares the function prototypes of crates/rstx-capi/include/rstx.h with
``FUNCTIONS`` in bindings/python/src/rstx/_ffi.py (read with ``ast``, so the
library need not be built): every function, its return type and its
parameter types must agree, and every C type must have a ctypes type.
"""

import ast
import pathlib
import re
import sys

HEADER = pathlib.Path("crates/rstx-capi/include/rstx.h")
FFI = pathlib.Path("bindings/python/src/rstx/_ffi.py")


def normalize(ctype: str) -> str:
    ctype = re.sub(r"\s*\*", " *", ctype.strip())
    return re.sub(r"\* \*", "**", re.sub(r"\s+", " ", ctype))


def header_functions() -> dict:
    text = re.sub(r"//[^\n]*", "", HEADER.read_text(encoding="utf-8"))
    # Preprocessor lines and the C++ linkage block are not prototypes.
    text = re.sub(r"(?m)^\s*#[^\n]*", "", text)
    text = text.replace('extern "C" {', "").replace("}  // extern \"C\"", "")
    text = re.sub(r"\s+", " ", text)
    functions = {}
    for match in re.finditer(r"([A-Za-z_][\w ]*?\**)\s*\b(rstx_\w+)\(([^()]*)\);", text):
        restype, name, params = match.groups()
        if restype.strip().startswith("typedef"):
            continue
        types = []
        for param in params.split(","):
            param = param.strip()
            if param in ("", "void"):
                continue
            # Drop the parameter name.
            types.append(normalize(re.sub(r"\b\w+$", "", param)))
        functions[name] = (normalize(restype), types)
    return functions


def ffi_functions() -> tuple:
    tree = ast.parse(FFI.read_text(encoding="utf-8"))
    functions = types = None
    for node in tree.body:
        target = node.target if isinstance(node, ast.AnnAssign) else (node.targets[0] if isinstance(node, ast.Assign) else None)
        if isinstance(target, ast.Name) and target.id == "FUNCTIONS":
            functions = ast.literal_eval(node.value)
        if isinstance(target, ast.Name) and target.id == "TYPES":
            types = {k.value for k in node.value.keys if isinstance(k, ast.Constant)}
    return functions, types


def main() -> int:
    header = header_functions()
    ffi, known = ffi_functions()
    problems = []
    for name in sorted(set(header) | set(ffi)):
        if name not in ffi:
            problems.append(f"{name}: in rstx.h, not in _ffi.py")
        elif name not in header:
            problems.append(f"{name}: in _ffi.py, not in rstx.h")
        elif (normalize(ffi[name][0]), [normalize(t) for t in ffi[name][1]]) != header[name]:
            problems.append(f"{name}: rstx.h has {header[name]}, _ffi.py has {ffi[name]}")
    handles = ("rstx_options", "rstx_render_options", "rstx_document", "rstx_buffer", "rstx_file_sink", "rstx_xref_sink", "rstx_extensions", "rstx_extension_context", "rstx_docstring_options")
    for restype, params in header.values():
        for ctype in [restype, *params]:
            base = ctype.replace("const ", "").replace(" *", "").replace("*", "").strip()
            if ctype not in known and base not in handles:
                problems.append(f"no ctypes type for {ctype!r}")
    for problem in sorted(set(problems)):
        print(problem, file=sys.stderr)
    print(f"{len(header)} functions checked", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
