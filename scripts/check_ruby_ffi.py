#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Check that the Ruby gem declares the C ABI exactly as rstx.h does.

Usage: python3 -I scripts/check_ruby_ffi.py

Compares the function prototypes of crates/rstx-capi/include/rstx.h (read as
scripts/check_python_ffi.py reads them) with ``FUNCTIONS`` in
bindings/ruby/lib/rstx/abi.rb, which Ruby prints as JSON (the file needs
neither the ffi gem nor the library): every function, its return type and its
parameter types must agree, and every C type must have an ffi type in
``TYPES``.
"""

import importlib.util
import json
import pathlib
import subprocess
import sys

ABI = pathlib.Path("bindings/ruby/lib/rstx/abi.rb")
DUMP = (
    'require "json"; load ARGV[0]; '
    "puts JSON.generate(functions: Rstx.const_get(:ABI)::FUNCTIONS, types: Rstx.const_get(:ABI)::TYPES.keys)"
)


def python_check():
    path = pathlib.Path(__file__).with_name("check_python_ffi.py")
    spec = importlib.util.spec_from_file_location("check_python_ffi", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main() -> int:
    check = python_check()
    header = check.header_functions()
    dumped = json.loads(subprocess.run(["ruby", "-e", DUMP, str(ABI)], check=True, capture_output=True, text=True).stdout)
    ffi = dumped["functions"]
    known = set(dumped["types"])
    problems = []
    for name in sorted(set(header) | set(ffi)):
        if name not in ffi:
            problems.append(f"{name}: in rstx.h, not in abi.rb")
        elif name not in header:
            problems.append(f"{name}: in abi.rb, not in rstx.h")
        elif (check.normalize(ffi[name][0]), [check.normalize(t) for t in ffi[name][1]]) != header[name]:
            problems.append(f"{name}: rstx.h has {header[name]}, abi.rb has {ffi[name]}")
    for restype, params in header.values():
        for ctype in [restype, *params]:
            if ctype not in known:
                problems.append(f"no ffi type for {ctype!r}")
    for problem in sorted(set(problems)):
        print(problem, file=sys.stderr)
    print(f"{len(header)} functions checked", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
