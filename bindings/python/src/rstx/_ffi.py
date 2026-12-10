# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""The C ABI of librstx, declared for ctypes.

``FUNCTIONS`` lists every function of ``rstx.h`` with its C types, written as
in the header; ``scripts/check_python_ffi.py`` checks that the two agree.
The library is loaded from ``RSTX_LIBRARY``, from the copy in the package,
or from the system, and refused if its ABI revision is not the one this
package was written for.
"""

from __future__ import annotations

import ctypes
import ctypes.util
import os
import pathlib
import sys
from typing import Any

# The ABI revision this package was written for (RSTX_ABI_VERSION).
ABI_VERSION = 1

# Status codes (RSTX_OK, RSTX_ERROR_*).
OK = 0
ERROR_NULL_POINTER = 1
ERROR_INVALID_ARGUMENT = 2
ERROR_INVALID_UTF8 = 3
ERROR_TOO_LARGE = 4
ERROR_NOT_FOUND = 5
ERROR_INTERNAL = 6

NO_NODE = 0xFFFFFFFF
NODE_TEXT = 1

ATTR_STRING = 0
ATTR_LIST = 1
ATTR_INT = 2
ATTR_BOOL = 3
ATTR_NONE = 4

SERIAL_BINARY = 0
SERIAL_JSON = 1
SERIAL_BINARY_VERSION = 1

FILE_OK = 0
FILE_NOT_FOUND = 1
FILE_PERMISSION_DENIED = 2
FILE_NOT_ALLOWED = 3
FILE_ERROR = 4

FILE_READER = ctypes.CFUNCTYPE(
    ctypes.c_int32,
    ctypes.c_void_p,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
)

XREF_NOT_FOUND = 0
XREF_FOUND = 1

XREF_RESOLVER = ctypes.CFUNCTYPE(
    ctypes.c_int32,
    ctypes.c_void_p,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
)

EXTENSION_FN = ctypes.CFUNCTYPE(ctypes.c_int32, ctypes.c_void_p, ctypes.c_void_p)

DIRECTIVE_FINAL_ARGUMENT_WHITESPACE = 1
DIRECTIVE_CONTENT = 2

_INT32 = ctypes.c_int32
_HANDLE = ctypes.c_void_p
_HANDLE_OUT = ctypes.POINTER(ctypes.c_void_p)

# C type (as written in rstx.h) -> ctypes type.
TYPES: dict[str, Any] = {
    "void": None,
    "rstx_status": _INT32,
    "rstx_option": _INT32,
    "rstx_render_option": _INT32,
    "rstx_docstring_option": _INT32,
    "rstx_format": _INT32,
    "rstx_serial_format": _INT32,
    "rstx_attr_type": _INT32,
    "rstx_file_result": _INT32,
    "rstx_xref_result": _INT32,
    "int32_t": _INT32,
    "uint32_t": ctypes.c_uint32,
    "int64_t": ctypes.c_int64,
    "size_t": ctypes.c_size_t,
    "const char *": ctypes.c_char_p,
    "const char **": ctypes.POINTER(ctypes.c_void_p),
    "void *": ctypes.c_void_p,
    "int32_t *": ctypes.POINTER(_INT32),
    "rstx_attr_type *": ctypes.POINTER(_INT32),
    "uint32_t *": ctypes.POINTER(ctypes.c_uint32),
    "int64_t *": ctypes.POINTER(ctypes.c_int64),
    "size_t *": ctypes.POINTER(ctypes.c_size_t),
    "rstx_file_reader": FILE_READER,
    "rstx_xref_resolver": XREF_RESOLVER,
    "rstx_extension_fn": EXTENSION_FN,
}
for _handle in (
    "rstx_options",
    "rstx_render_options",
    "rstx_document",
    "rstx_buffer",
    "rstx_file_sink",
    "rstx_xref_sink",
    "rstx_extensions",
    "rstx_extension_context",
    "rstx_docstring_options",
):
    TYPES[f"{_handle} *"] = _HANDLE
    TYPES[f"const {_handle} *"] = _HANDLE
    TYPES[f"{_handle} **"] = _HANDLE_OUT

# Every function of rstx.h: name -> (return type, parameter types).
FUNCTIONS: dict[str, tuple[str, list[str]]] = {
    "rstx_version": ("uint32_t", []),
    "rstx_abi_version": ("uint32_t", []),
    "rstx_last_error": ("rstx_status", ["const char **", "size_t *"]),
    "rstx_options_new": ("rstx_status", ["rstx_options **"]),
    "rstx_options_free": ("void", ["rstx_options *"]),
    "rstx_options_set_int": ("rstx_status", ["rstx_options *", "rstx_option", "int64_t"]),
    "rstx_options_set_str": ("rstx_status", ["rstx_options *", "rstx_option", "const char *", "size_t"]),
    "rstx_options_set_file_reader": ("rstx_status", ["rstx_options *", "rstx_file_reader", "void *"]),
    "rstx_options_set_file_root": ("rstx_status", ["rstx_options *", "const char *", "size_t"]),
    "rstx_file_sink_write": ("rstx_status", ["rstx_file_sink *", "const char *", "size_t"]),
    "rstx_file_sink_set_error": ("rstx_status", ["rstx_file_sink *", "const char *", "size_t"]),
    "rstx_options_set_xref_resolver": ("rstx_status", ["rstx_options *", "rstx_xref_resolver", "void *"]),
    "rstx_xref_sink_set_uri": ("rstx_status", ["rstx_xref_sink *", "const char *", "size_t"]),
    "rstx_xref_sink_set_title": ("rstx_status", ["rstx_xref_sink *", "const char *", "size_t"]),
    "rstx_extensions_new": ("rstx_status", ["rstx_extensions **"]),
    "rstx_extensions_free": ("void", ["rstx_extensions *"]),
    "rstx_extensions_add_directive": (
        "rstx_status",
        [
            "rstx_extensions *",
            "const char *",
            "size_t",
            "uint32_t",
            "uint32_t",
            "uint32_t",
            "rstx_extension_fn",
            "void *",
        ],
    ),
    "rstx_extensions_add_role": (
        "rstx_status",
        ["rstx_extensions *", "const char *", "size_t", "rstx_extension_fn", "void *"],
    ),
    "rstx_options_set_extensions": ("rstx_status", ["rstx_options *", "const rstx_extensions *"]),
    "rstx_context_name": ("rstx_status", ["rstx_extension_context *", "const char **", "size_t *"]),
    "rstx_context_argument_count": ("rstx_status", ["rstx_extension_context *", "uint32_t *"]),
    "rstx_context_argument": ("rstx_status", ["rstx_extension_context *", "uint32_t", "const char **", "size_t *"]),
    "rstx_context_option": (
        "rstx_status",
        ["rstx_extension_context *", "const char *", "size_t", "const char **", "size_t *"],
    ),
    "rstx_context_content": ("rstx_status", ["rstx_extension_context *", "const char **", "size_t *"]),
    "rstx_context_text": ("rstx_status", ["rstx_extension_context *", "const char **", "size_t *"]),
    "rstx_context_remaining_bytes": ("rstx_status", ["rstx_extension_context *", "size_t *"]),
    "rstx_context_new_element": ("rstx_status", ["rstx_extension_context *", "int32_t", "uint32_t *"]),
    "rstx_context_append_text": ("rstx_status", ["rstx_extension_context *", "uint32_t", "const char *", "size_t"]),
    "rstx_context_append_child": ("rstx_status", ["rstx_extension_context *", "uint32_t", "uint32_t"]),
    "rstx_context_set_attribute": (
        "rstx_status",
        ["rstx_extension_context *", "uint32_t", "const char *", "size_t", "const char *", "size_t"],
    ),
    "rstx_context_add_class": ("rstx_status", ["rstx_extension_context *", "uint32_t", "const char *", "size_t"]),
    "rstx_context_parse_inline": ("rstx_status", ["rstx_extension_context *", "uint32_t", "const char *", "size_t"]),
    "rstx_context_parse_content": ("rstx_status", ["rstx_extension_context *", "uint32_t"]),
    "rstx_context_add_name": ("rstx_status", ["rstx_extension_context *", "uint32_t"]),
    "rstx_context_emit": ("rstx_status", ["rstx_extension_context *", "uint32_t"]),
    "rstx_context_set_error": ("rstx_status", ["rstx_extension_context *", "int32_t", "const char *", "size_t"]),
    "rstx_parse": ("rstx_status", ["const char *", "size_t", "const rstx_options *", "rstx_document **"]),
    "rstx_docstring_options_new": ("rstx_status", ["rstx_docstring_options **"]),
    "rstx_docstring_options_free": ("void", ["rstx_docstring_options *"]),
    "rstx_docstring_options_set_int": (
        "rstx_status",
        ["rstx_docstring_options *", "rstx_docstring_option", "int64_t"],
    ),
    "rstx_docstring_options_set_str": (
        "rstx_status",
        ["rstx_docstring_options *", "rstx_docstring_option", "const char *", "size_t"],
    ),
    "rstx_docstring_options_add_type_alias": (
        "rstx_status",
        ["rstx_docstring_options *", "const char *", "size_t", "const char *", "size_t"],
    ),
    "rstx_docstring_options_add_section": (
        "rstx_status",
        ["rstx_docstring_options *", "const char *", "size_t", "const char *", "size_t"],
    ),
    "rstx_parse_docstring": (
        "rstx_status",
        ["const char *", "size_t", "const rstx_docstring_options *", "const rstx_options *", "rstx_document **"],
    ),
    "rstx_document_free": ("void", ["rstx_document *"]),
    "rstx_document_root": ("rstx_status", ["const rstx_document *", "uint32_t *"]),
    "rstx_document_source": ("rstx_status", ["const rstx_document *", "const char **", "size_t *"]),
    "rstx_node_kind": ("rstx_status", ["const rstx_document *", "uint32_t", "int32_t *"]),
    "rstx_node_kind_name": ("rstx_status", ["int32_t", "const char **", "size_t *"]),
    "rstx_node_parent": ("rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]),
    "rstx_node_first_child": ("rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]),
    "rstx_node_last_child": ("rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]),
    "rstx_node_next_sibling": ("rstx_status", ["const rstx_document *", "uint32_t", "uint32_t *"]),
    "rstx_node_text": ("rstx_status", ["const rstx_document *", "uint32_t", "const char **", "size_t *"]),
    "rstx_node_span": (
        "rstx_status",
        ["const rstx_document *", "uint32_t", "size_t *", "size_t *", "size_t *", "size_t *"],
    ),
    "rstx_node_attr_count": ("rstx_status", ["const rstx_document *", "uint32_t", "size_t *"]),
    "rstx_node_attr": (
        "rstx_status",
        ["const rstx_document *", "uint32_t", "size_t", "const char **", "size_t *", "rstx_attr_type *"],
    ),
    "rstx_node_attr_find": (
        "rstx_status",
        ["const rstx_document *", "uint32_t", "const char *", "size_t", "size_t *"],
    ),
    "rstx_node_attr_string": (
        "rstx_status",
        ["const rstx_document *", "uint32_t", "size_t", "const char **", "size_t *"],
    ),
    "rstx_node_attr_int": ("rstx_status", ["const rstx_document *", "uint32_t", "size_t", "int64_t *"]),
    "rstx_node_attr_list_len": ("rstx_status", ["const rstx_document *", "uint32_t", "size_t", "size_t *"]),
    "rstx_node_attr_list_item": (
        "rstx_status",
        ["const rstx_document *", "uint32_t", "size_t", "size_t", "const char **", "size_t *"],
    ),
    "rstx_document_diagnostic_count": ("rstx_status", ["const rstx_document *", "size_t *"]),
    "rstx_document_diagnostic": (
        "rstx_status",
        [
            "const rstx_document *",
            "size_t",
            "int32_t *",
            "const char **",
            "size_t *",
            "size_t *",
            "size_t *",
            "size_t *",
        ],
    ),
    "rstx_document_diagnostic_source": (
        "rstx_status",
        ["const rstx_document *", "size_t", "const char **", "size_t *"],
    ),
    "rstx_render": (
        "rstx_status",
        ["const rstx_document *", "rstx_format", "const rstx_render_options *", "rstx_buffer **"],
    ),
    "rstx_convert": ("rstx_status", ["const char *", "size_t", "rstx_format", "rstx_buffer **"]),
    "rstx_buffer_data": ("rstx_status", ["const rstx_buffer *", "const char **", "size_t *"]),
    "rstx_buffer_free": ("void", ["rstx_buffer *"]),
    "rstx_render_options_new": ("rstx_status", ["rstx_render_options **"]),
    "rstx_render_options_free": ("void", ["rstx_render_options *"]),
    "rstx_render_options_set_int": (
        "rstx_status",
        ["rstx_render_options *", "rstx_render_option", "int64_t"],
    ),
    "rstx_render_options_set_str": (
        "rstx_status",
        ["rstx_render_options *", "rstx_render_option", "const char *", "size_t"],
    ),
    "rstx_render_options_set_file_reader": (
        "rstx_status",
        ["rstx_render_options *", "rstx_file_reader", "void *"],
    ),
    "rstx_render_options_set_file_root": ("rstx_status", ["rstx_render_options *", "const char *", "size_t"]),
    "rstx_document_serialize": (
        "rstx_status",
        ["const rstx_document *", "rstx_serial_format", "rstx_buffer **"],
    ),
}


def _library_names() -> list[str]:
    if sys.platform == "win32":
        return ["rstx.dll"]
    if sys.platform == "darwin":
        return ["librstx.dylib"]
    return ["librstx.so"]


def _find_library() -> str:
    path = os.environ.get("RSTX_LIBRARY")
    if path:
        return path
    bundled = pathlib.Path(__file__).parent / "_lib"
    for name in _library_names():
        for candidate in sorted(bundled.glob(name + "*")):
            return str(candidate)
    found = ctypes.util.find_library("rstx")
    if found:
        return found
    raise ImportError("librstx not found: set RSTX_LIBRARY, install a wheel with the library, or install librstx")


def _load() -> ctypes.CDLL:
    path = _find_library()
    lib = ctypes.CDLL(path)
    # The ABI revision changes with every incompatible change.
    try:
        abi_version = lib.rstx_abi_version
    except AttributeError:
        raise ImportError(f"{path} is not librstx") from None
    abi_version.restype = ctypes.c_uint32
    abi_version.argtypes = []
    abi = abi_version()
    if abi != ABI_VERSION:
        raise ImportError(f"librstx has ABI {abi}, this package needs {ABI_VERSION}")
    # Within an ABI revision, releases only add functions, so an older
    # library may lack some that this package declares.
    for name, (restype, argtypes) in FUNCTIONS.items():
        try:
            function = getattr(lib, name)
        except AttributeError:
            lib.rstx_version.restype = ctypes.c_uint32
            v = lib.rstx_version()
            raise ImportError(
                f"librstx {v >> 16}.{(v >> 8) & 0xFF}.{v & 0xFF} has no function {name}: "
                "this package needs a newer librstx"
            ) from None
        function.restype = TYPES[restype]
        function.argtypes = [TYPES[t] for t in argtypes]
    return lib


lib = _load()
