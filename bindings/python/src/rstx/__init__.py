# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""rstx: a fast, safe reStructuredText parser and converter.

>>> import rstx
>>> rstx.to_html("Hello, *world*!\\n")
'<main>\\n<p>Hello, <em>world</em>!</p>\\n</main>\\n'
>>> doc = rstx.parse("Hello, *world*!\\n")
>>> [node.kind_name for node in doc.root.children]
['paragraph']

The defaults are safe for untrusted input: no files are read, ``raw`` is
disabled, resources are limited and HTML only links to harmless URLs. The
package calls the C library ``librstx`` through ctypes.
"""

from __future__ import annotations

import ctypes
import dataclasses
import json
import struct
import weakref
from typing import Any, Callable, Dict, Iterator, List, Optional, Sequence, Tuple, Union

from . import _ffi
from ._ffi import lib

__all__ = [
    "Attribute",
    "Diagnostic",
    "Document",
    "Error",
    "ExtensionError",
    "Extensions",
    "ExtensionContext",
    "FileNotAllowed",
    "Node",
    "convert",
    "parse",
    "parse_docstring",
    "to_html",
    "to_json",
    "to_markdown",
    "to_text",
    "version",
]

# Output formats (RSTX_FORMAT_*).
FORMATS: Dict[str, int] = {
    "html": 0,
    "html-page": 1,
    "json": 2,
    "markdown": 3,
    "commonmark": 4,
    "myst": 5,
    "text": 6,
    "pseudoxml": 7,
    "html-parts": 8,
}

# Parser options (RSTX_OPT_*): keyword argument -> (id, is a string).
_OPTIONS: Dict[str, Tuple[int, bool]] = {
    "raw_enabled": (1, False),
    "file_insertion_enabled": (2, False),
    "lossy_utf8": (3, False),
    "strip_bom": (4, False),
    "report_level": (5, False),
    "tab_width": (6, False),
    "date": (7, False),
    "line_length_limit": (8, False),
    "doctitle_xform": (9, False),
    "docinfo_xform": (10, False),
    "sectsubtitle_xform": (11, False),
    "apply_transforms": (12, False),
    "smart_quotes": (13, False),
    "syntax_highlight": (14, False),
    "legacy_ids": (15, False),
    "strip_comments": (16, False),
    "max_input_bytes": (17, False),
    "max_nesting_depth": (18, False),
    "max_nodes": (19, False),
    "max_substitution_depth": (20, False),
    "max_substitution_bytes": (21, False),
    "max_include_depth": (22, False),
    "max_table_cells": (23, False),
    "language_code": (24, True),
    "source_name": (25, True),
    "max_nodes_per_input_byte": (26, False),
    "auto_id_prefix": (27, True),
    "dialect": (28, False),
    "tags": (29, True),
    "default_role": (30, True),
}

_SMART_QUOTES_NAMES = {"off": 0, "on": 1, "alternative": 2}
_SYNTAX_HIGHLIGHT = {"none": 0, "long": 1, "short": 2}
_DIALECTS = {"docutils": 0, "sphinx": 1}

# Render options (RSTX_RENDER_*): keyword argument -> (id, is a string).
_RENDER_OPTIONS: Dict[str, Tuple[int, bool]] = {
    "safe": (1, False),
    "initial_header_level": (2, False),
    "compact_lists": (3, False),
    "compact_field_lists": (4, False),
    "footnote_backlinks": (5, False),
    "toc_backlinks": (6, False),
    "section_self_link": (7, False),
    "cloak_email_addresses": (8, False),
    "lazy_images": (9, False),
    "xml_declaration": (10, False),
    "mathjax_url": (11, True),
    "stylesheet_links": (12, True),
    "flavor": (13, False),
}

_HTML_FLAVORS = {"docutils": 0, "sphinx": 1}

OptionValue = Union[bool, int, str, List[str]]
RenderValue = Union[bool, int, str, Sequence[str]]

_LIST_ATTRIBUTES = frozenset(("ids", "classes", "names", "dupnames", "backrefs"))


class Error(Exception):
    """A failed call into the library."""

    def __init__(self, status: int, message: str) -> None:
        super().__init__(message)
        self.status = status


class FileNotAllowed(Exception):
    """Raise from a file reader to refuse a file."""


def _last_error() -> str:
    ptr = ctypes.c_void_p()
    length = ctypes.c_size_t()
    lib.rstx_last_error(ctypes.byref(ptr), ctypes.byref(length))
    return _string(ptr, length)


def _check(status: int) -> None:
    if status != _ffi.OK:
        raise Error(status, _last_error())


def _string(ptr: ctypes.c_void_p, length: ctypes.c_size_t) -> str:
    if not length.value or ptr.value is None:
        return ""
    return ctypes.string_at(ptr.value, length.value).decode("utf-8")


def _encode(text: Union[str, bytes]) -> bytes:
    return text.encode("utf-8") if isinstance(text, str) else text


def version() -> str:
    """The version of the C library, such as ``"0.1.0"``."""
    v = lib.rstx_version()
    return f"{v >> 16}.{(v >> 8) & 0xFF}.{v & 0xFF}"


FileReader = Callable[[str, str], Union[str, bytes]]
#: ``xrefs(domain, kind, target, title)``: where a cross-reference leads, as
#: a URI or a ``(uri, title)`` pair, or ``None``.
XrefResolver = Callable[[str, str, str, Optional[str]], Union[None, str, Tuple[str, str]]]


def _int_value(name: str, value: OptionValue) -> int:
    if name == "smart_quotes":
        if isinstance(value, str):
            return _SMART_QUOTES_NAMES[value]
        return 1 if value else 0
    if name == "syntax_highlight":
        return _SYNTAX_HIGHLIGHT[str(value)]
    if name == "dialect":
        return _DIALECTS[str(value)]
    if isinstance(value, list):
        raise TypeError(f"option {name!r} takes a number")
    return int(value)


class _Options:
    """An ``rstx_options`` handle with the keyword arguments of ``parse``."""

    def __init__(
        self,
        options: Dict[str, OptionValue],
        files: Optional[FileReader],
        file_root: Optional[str],
        xrefs: Optional[XrefResolver] = None,
        extensions: Optional["Extensions"] = None,
    ) -> None:
        handle = ctypes.c_void_p()
        _check(lib.rstx_options_new(ctypes.byref(handle)))
        self.handle = handle
        self._finalizer = weakref.finalize(self, lib.rstx_options_free, handle)
        # The callback objects, which must live as long as the handle.
        self._reader: Optional[object] = None
        self._resolver: Optional[object] = None
        # The extensions, whose callbacks the options use.
        self._extensions = extensions
        if extensions is not None:
            _check(lib.rstx_options_set_extensions(handle, extensions.handle))
        for name, value in options.items():
            if name not in _OPTIONS:
                raise TypeError(f"unknown option {name!r}")
            option, is_string = _OPTIONS[name]
            if isinstance(value, list):
                value = " ".join(value)
            if is_string:
                data = _encode(str(value))
                _check(lib.rstx_options_set_str(handle, option, data, len(data)))
            else:
                _check(lib.rstx_options_set_int(handle, option, _int_value(name, value)))
        if file_root is not None:
            path = _encode(file_root)
            _check(lib.rstx_options_set_file_root(handle, path, len(path)))
        if files is not None:
            self._set_reader(files)
        if xrefs is not None:
            self._set_resolver(xrefs)

    def _set_resolver(self, xrefs: XrefResolver) -> None:
        def text(ptr: Optional[int], length: int) -> str:
            return ctypes.string_at(ptr, length).decode("utf-8") if ptr and length else ""

        def trampoline(
            _user_data: Optional[int],
            domain: int,
            domain_len: int,
            kind: int,
            kind_len: int,
            target: int,
            target_len: int,
            title: Optional[int],
            title_len: int,
            sink: int,
        ) -> int:
            # No exception may cross into the library: one means "not found".
            try:
                found = xrefs(
                    text(domain, domain_len),
                    text(kind, kind_len),
                    text(target, target_len),
                    text(title, title_len) if title else None,
                )
                if found is None:
                    return _ffi.XREF_NOT_FOUND
                uri, shown = (found, None) if isinstance(found, str) else found
                data = _encode(uri)
                lib.rstx_xref_sink_set_uri(sink, data, len(data))
                if shown is not None:
                    data = _encode(shown)
                    lib.rstx_xref_sink_set_title(sink, data, len(data))
                return _ffi.XREF_FOUND
            except BaseException:  # noqa: BLE001 - not raised into C
                return _ffi.XREF_NOT_FOUND

        self._resolver = _ffi.XREF_RESOLVER(trampoline)
        _check(lib.rstx_options_set_xref_resolver(self.handle, self._resolver, None))

    def _set_reader(self, files: FileReader) -> None:
        def trampoline(
            _user_data: Optional[int], path: int, path_len: int, directive: int, directive_len: int, sink: int
        ) -> int:
            # No exception may cross into the library.
            try:
                data = files(
                    ctypes.string_at(path, path_len).decode("utf-8"),
                    ctypes.string_at(directive, directive_len).decode("utf-8"),
                )
            except FileNotFoundError:
                return _ffi.FILE_NOT_FOUND
            except PermissionError:
                return _ffi.FILE_PERMISSION_DENIED
            except FileNotAllowed:
                return _ffi.FILE_NOT_ALLOWED
            except BaseException as error:  # noqa: BLE001 - reported, not raised
                message = _encode(str(error) or type(error).__name__)
                lib.rstx_file_sink_set_error(sink, message, len(message))
                return _ffi.FILE_ERROR
            data = _encode(data)
            if lib.rstx_file_sink_write(sink, data, len(data)) != _ffi.OK:
                return _ffi.FILE_ERROR
            return _ffi.FILE_OK

        self._reader = _ffi.FILE_READER(trampoline)
        _check(lib.rstx_options_set_file_reader(self.handle, self._reader, None))


def parse(
    text: Union[str, bytes],
    *,
    files: Optional[FileReader] = None,
    file_root: Optional[str] = None,
    xrefs: Optional[XrefResolver] = None,
    extensions: Optional["Extensions"] = None,
    **options: OptionValue,
) -> Document:
    """Parses reStructuredText.

    Keyword arguments set the parser options: ``raw_enabled``,
    ``report_level``, ``language_code``, ``smart_quotes`` (``True``,
    ``False`` or ``"alternative"``), ``syntax_highlight`` (``"none"``,
    ``"long"`` or ``"short"``), ``dialect`` (``"docutils"`` or ``"sphinx"``,
    the single-document Sphinx subset), ``tags`` (Sphinx's tags for ``only``,
    a list of names), ``default_role`` (the role of interpreted text without
    one, such as ``"literal"``), the ``max_*`` limits and more (the
    ``RSTX_OPT_*`` options of ``rstx.h``). ``files`` is a function
    ``files(path, directive)`` that returns the text or bytes of a file for
    directives such as ``include`` (raise ``FileNotFoundError``,
    ``PermissionError`` or ``FileNotAllowed`` to refuse it); ``file_root``
    instead lets the library read the files below a directory. ``xrefs``
    is a function ``xrefs(domain, kind, target, title)`` that says where a
    cross-reference the document cannot resolve itself leads (in the
    ``"sphinx"`` dialect): a URI, a ``(uri, title)`` pair, or ``None``.
    ``extensions`` are directives and roles defined in Python
    (:class:`Extensions`).
    """
    data = _encode(text)
    needed = options or files or file_root is not None or xrefs is not None or extensions is not None
    opts = _Options(options, files, file_root, xrefs, extensions) if needed else None
    handle = ctypes.c_void_p()
    _check(lib.rstx_parse(data, len(data), opts.handle if opts else None, ctypes.byref(handle)))
    return Document(handle)


class ExtensionError(Exception):
    """Raised by a directive or role function: a system message of
    ``level`` (0 to 4, docutils' levels; 3, an error, by default) replaces
    the directive or role."""

    def __init__(self, message: str, level: int = 3) -> None:
        super().__init__(message)
        self.message = message
        self.level = level


_KIND_NUMBERS: Dict[str, int] = {}


def _kind_number(name: str) -> int:
    """The ``RSTX_NODE_*`` value of the node kind named ``name``."""
    if not _KIND_NUMBERS:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        number = 0
        while lib.rstx_node_kind_name(number, ctypes.byref(ptr), ctypes.byref(length)) == _ffi.OK:
            _KIND_NUMBERS[_string(ptr, length)] = number
            number += 1
    try:
        return _KIND_NUMBERS[name]
    except KeyError:
        raise ValueError(f"no node kind {name!r}") from None


class ExtensionContext:
    """What a directive or role function runs with: its parts and the means
    to build its nodes. Node ids are integers; it is valid only during the
    call."""

    def __init__(self, handle: int) -> None:
        self._handle = handle

    def _str(self, function: Any, *args: Any) -> str:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(function(self._handle, *args, ctypes.byref(ptr), ctypes.byref(length)))
        return _string(ptr, length)

    @property
    def name(self) -> str:
        """The name of the directive or role, as written."""
        return self._str(lib.rstx_context_name)

    @property
    def arguments(self) -> List[str]:
        """A directive's arguments."""
        count = ctypes.c_uint32()
        _check(lib.rstx_context_argument_count(self._handle, ctypes.byref(count)))
        return [self._str(lib.rstx_context_argument, i) for i in range(count.value)]

    def option(self, name: str) -> Optional[str]:
        """A directive's option ``name`` (empty without a value), or
        ``None`` if it was not given."""
        data = _encode(name)
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        status = lib.rstx_context_option(self._handle, data, len(data), ctypes.byref(ptr), ctypes.byref(length))
        if status == _ffi.ERROR_NOT_FOUND:
            return None
        _check(status)
        return _string(ptr, length)

    @property
    def content(self) -> str:
        """A directive's content, its lines joined."""
        return self._str(lib.rstx_context_content)

    @property
    def text(self) -> str:
        """A role's text, backslash escapes resolved."""
        return self._str(lib.rstx_context_text)

    def new_element(self, kind: str) -> int:
        """A new element of ``kind`` (a docutils name such as
        ``"container"``), not attached to the tree yet."""
        node = ctypes.c_uint32()
        _check(lib.rstx_context_new_element(self._handle, _kind_number(kind), ctypes.byref(node)))
        return node.value

    def append_text(self, parent: int, text: str) -> None:
        """Appends a text node to the element ``parent``."""
        data = _encode(text)
        _check(lib.rstx_context_append_text(self._handle, parent, data, len(data)))

    def append_child(self, parent: int, child: int) -> None:
        """Appends ``child``, which has no parent, to ``parent``."""
        _check(lib.rstx_context_append_child(self._handle, parent, child))

    def set_attribute(self, node: int, name: str, value: str) -> None:
        """Sets the string attribute ``name`` of ``node``."""
        key, data = _encode(name), _encode(value)
        _check(lib.rstx_context_set_attribute(self._handle, node, key, len(key), data, len(data)))

    def add_class(self, node: int, cls: str) -> None:
        """Adds the class ``cls`` to ``node``."""
        data = _encode(cls)
        _check(lib.rstx_context_add_class(self._handle, node, data, len(data)))

    def parse_inline(self, parent: int, text: str) -> None:
        """Parses ``text`` for inline markup into the element ``parent`` (in
        a directive)."""
        data = _encode(text)
        _check(lib.rstx_context_parse_inline(self._handle, parent, data, len(data)))

    def parse_content(self, node: int) -> None:
        """Has a directive's content parsed into ``node``."""
        _check(lib.rstx_context_parse_content(self._handle, node))

    def add_name(self, node: int) -> None:
        """Makes a directive's ``name`` option a name of ``node``."""
        _check(lib.rstx_context_add_name(self._handle, node))


ExtensionFunction = Callable[[ExtensionContext], Sequence[int]]


class Extensions:
    """Directives and roles defined in Python, for :func:`parse`. A
    function gets an :class:`ExtensionContext` and returns the ids of the
    nodes that take the place of the directive or role; it may raise
    :class:`ExtensionError`.

    >>> ext = Extensions()
    >>> @ext.role("shout")
    ... def shout(cx):
    ...     node = cx.new_element("literal")
    ...     cx.append_text(node, cx.text.upper())
    ...     return [node]
    """

    def __init__(self) -> None:
        handle = ctypes.c_void_p()
        _check(lib.rstx_extensions_new(ctypes.byref(handle)))
        self.handle = handle
        self._finalizer = weakref.finalize(self, lib.rstx_extensions_free, handle)
        # The callback objects, which must live as long as the registry.
        self._callbacks: List[object] = []

    def _callback(self, function: ExtensionFunction) -> object:
        def trampoline(_user_data: Optional[int], cx: int) -> int:
            # No exception may cross into the library.
            context = ExtensionContext(cx)
            try:
                for node in function(context):
                    _check(lib.rstx_context_emit(cx, node))
                return _ffi.OK
            except ExtensionError as error:
                level, message = error.level, error.message
            except BaseException as error:  # noqa: BLE001 - reported, not raised
                level, message = 3, f"{type(error).__name__}: {error}"
            data = _encode(message)
            lib.rstx_context_set_error(cx, level if 0 <= level <= 4 else 3, data, len(data))
            return _ffi.ERROR_INVALID_ARGUMENT

        callback = _ffi.EXTENSION_FN(trampoline)
        self._callbacks.append(callback)
        return callback

    def directive(
        self,
        name: str,
        *,
        arguments: int = 0,
        optional_arguments: int = 0,
        final_argument_whitespace: bool = False,
        content: bool = False,
    ) -> Callable[[ExtensionFunction], ExtensionFunction]:
        """Registers the decorated function as directive ``name``, which
        takes the numbers of arguments, any options, and content if
        ``content``."""

        def register(function: ExtensionFunction) -> ExtensionFunction:
            flags = (_ffi.DIRECTIVE_FINAL_ARGUMENT_WHITESPACE if final_argument_whitespace else 0) | (
                _ffi.DIRECTIVE_CONTENT if content else 0
            )
            data = _encode(name)
            callback = self._callback(function)
            _check(
                lib.rstx_extensions_add_directive(
                    self.handle, data, len(data), arguments, optional_arguments, flags, callback, None
                )
            )
            return function

        return register

    def role(self, name: str) -> Callable[[ExtensionFunction], ExtensionFunction]:
        """Registers the decorated function as role ``name``."""

        def register(function: ExtensionFunction) -> ExtensionFunction:
            data = _encode(name)
            callback = self._callback(function)
            _check(lib.rstx_extensions_add_role(self.handle, data, len(data), callback, None))
            return function

        return register


# Docstring options (RSTX_DOCSTRING_*): name -> (id, is a string).
_DOCSTRING_OPTIONS: Dict[str, Tuple[int, bool]] = {
    "what": (1, True),
    "name": (2, True),
    "use_admonition_for_examples": (3, False),
    "use_admonition_for_notes": (4, False),
    "use_admonition_for_references": (5, False),
    "use_ivar": (6, False),
    "use_param": (7, False),
    "use_rtype": (8, False),
    "use_keyword": (9, False),
    "preprocess_types": (10, False),
    "markdown_fences": (11, False),
}

_DOCSTRING_STYLES = {"auto": 0, "rest": 1, "google": 2, "numpy": 3}


class _DocstringOptions:
    """An ``rstx_docstring_options`` handle."""

    def __init__(
        self,
        style: str,
        options: Dict[str, OptionValue],
        type_aliases: Optional[Dict[str, str]],
        custom_sections: Optional[Sequence[Union[str, Tuple[str, str]]]],
    ) -> None:
        handle = ctypes.c_void_p()
        _check(lib.rstx_docstring_options_new(ctypes.byref(handle)))
        self.handle = handle
        self._finalizer = weakref.finalize(self, lib.rstx_docstring_options_free, handle)
        if style not in _DOCSTRING_STYLES:
            raise ValueError(f"unknown docstring style {style!r}")
        _check(lib.rstx_docstring_options_set_int(handle, 0, _DOCSTRING_STYLES[style]))
        for name, value in options.items():
            option, is_string = _DOCSTRING_OPTIONS[name]
            if is_string:
                data = _encode(str(value))
                _check(lib.rstx_docstring_options_set_str(handle, option, data, len(data)))
            else:
                _check(lib.rstx_docstring_options_set_int(handle, option, int(bool(value))))
        for alias, target in (type_aliases or {}).items():
            a, t = _encode(alias), _encode(target)
            _check(lib.rstx_docstring_options_add_type_alias(handle, a, len(a), t, len(t)))
        for section in custom_sections or []:
            name, like = (section, "") if isinstance(section, str) else section
            n, k = _encode(name), _encode(like)
            _check(lib.rstx_docstring_options_add_section(handle, n, len(n), k, len(k)))


def parse_docstring(
    text: Union[str, bytes],
    *,
    style: str = "auto",
    type_aliases: Optional[Dict[str, str]] = None,
    custom_sections: Optional[Sequence[Union[str, Tuple[str, str]]]] = None,
    files: Optional[FileReader] = None,
    file_root: Optional[str] = None,
    xrefs: Optional[XrefResolver] = None,
    extensions: Optional["Extensions"] = None,
    **options: OptionValue,
) -> Document:
    """Parses a Python docstring: its indentation removed, the sections of
    the Google and NumPy conventions converted as Sphinx's napoleon does
    (``style`` is ``"auto"``, ``"google"``, ``"numpy"`` or ``"rest"``),
    and parsed in the Sphinx dialect unless ``dialect`` says otherwise. The
    keyword arguments ``what``, ``name``, ``use_param``, ``use_rtype``,
    ``use_keyword``, ``use_ivar``, ``use_admonition_for_examples``,
    ``use_admonition_for_notes``, ``use_admonition_for_references``,
    ``preprocess_types`` and ``markdown_fences`` set napoleon's settings
    (``type_aliases`` and ``custom_sections`` too); the others are parser
    options as for :func:`parse`. Positions in the document point into
    ``text``."""
    data = _encode(text)
    docstring = {k: options.pop(k) for k in list(options) if k in _DOCSTRING_OPTIONS}
    options.setdefault("dialect", "sphinx")
    docstring_options = _DocstringOptions(style, docstring, type_aliases, custom_sections)
    opts = _Options(options, files, file_root, xrefs, extensions)
    handle = ctypes.c_void_p()
    _check(lib.rstx_parse_docstring(data, len(data), docstring_options.handle, opts.handle, ctypes.byref(handle)))
    return Document(handle)


def _render_options(options: Dict[str, RenderValue]) -> Optional[ctypes.c_void_p]:
    """An ``rstx_render_options`` handle with ``options``, or ``None`` for
    the defaults; the caller frees it."""
    if not options:
        return None
    handle = ctypes.c_void_p()
    _check(lib.rstx_render_options_new(ctypes.byref(handle)))
    try:
        for name, value in options.items():
            if name not in _RENDER_OPTIONS:
                raise TypeError(f"unknown render option {name!r}")
            option, is_string = _RENDER_OPTIONS[name]
            if name == "flavor":
                _check(lib.rstx_render_options_set_int(handle, option, _HTML_FLAVORS[str(value)]))
            elif is_string:
                if isinstance(value, (bool, int)):
                    raise TypeError(f"render option {name!r} takes a string")
                text = value if isinstance(value, str) else ",".join(value)
                data = _encode(text)
                _check(lib.rstx_render_options_set_str(handle, option, data, len(data)))
            elif isinstance(value, (bool, int)):
                _check(lib.rstx_render_options_set_int(handle, option, int(value)))
            else:
                raise TypeError(f"render option {name!r} takes a number")
    except BaseException:
        lib.rstx_render_options_free(handle)
        raise
    return handle


def _take_bytes(buffer: ctypes.c_void_p) -> bytes:
    try:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(lib.rstx_buffer_data(buffer, ctypes.byref(ptr), ctypes.byref(length)))
        return ctypes.string_at(ptr.value or 0, length.value) if length.value else b""
    finally:
        lib.rstx_buffer_free(buffer)


def _take(buffer: ctypes.c_void_p) -> str:
    return _take_bytes(buffer).decode("utf-8")


def _format(name: str) -> int:
    try:
        return FORMATS[name]
    except KeyError:
        raise ValueError(f"unknown format {name!r}; known: {', '.join(FORMATS)}") from None


@dataclasses.dataclass(frozen=True)
class Diagnostic:
    """A problem found in a document."""

    level: int
    """0 debug, 1 info, 2 warning, 3 error, 4 severe."""
    message: str
    start: int
    """Byte offset of the start of the source the problem is about."""
    end: int
    line: Optional[int]
    """The line number docutils reports, if any."""
    source: Optional[str]
    """The included file the line is in, if not the document."""


# The value of an attribute (``None`` for Python's ``None``, which Sphinx
# gives some attributes).
AttributeValue = Union[str, int, bool, List[str], None]


@dataclasses.dataclass(frozen=True)
class Attribute:
    """An attribute of a node."""

    name: str
    value: AttributeValue


_KIND_NAMES: Dict[int, str] = {}


def _kind_name(kind: int) -> str:
    name = _KIND_NAMES.get(kind)
    if name is None:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(lib.rstx_node_kind_name(kind, ctypes.byref(ptr), ctypes.byref(length)))
        name = _KIND_NAMES[kind] = _string(ptr, length)
    return name


_NONE = 0xFFFFFFFF
_HEADER = struct.Struct("<8s9I")
_NODE = struct.Struct("<12I")
_ATTR = struct.Struct("<4I")


class _Tree:
    """A document's tree, decoded from the binary format of
    ``rstx_document_serialize`` (``docs/serialization.md``): per-node
    tuples, indexed by the nodes' positions in document order."""

    __slots__ = ("index", "nodes", "attrs", "items", "strings")

    def __init__(self, data: bytes) -> None:
        magic, version, header_size, node_size, attr_size, nodes, attrs, items, strings, string_bytes = _HEADER.unpack_from(data)
        if magic != b"RSTXTREE" or version != _ffi.SERIAL_BINARY_VERSION:
            raise Error(_ffi.ERROR_INTERNAL, f"unknown serialization format (version {version})")
        view = memoryview(data)
        offset = header_size
        # id, kind, parent, first child, next sibling, text, attribute start
        # and count, span start and end, line, column.
        self.nodes: List[Tuple[int, ...]] = [
            _NODE.unpack_from(view, offset + i * node_size) for i in range(nodes)
        ]
        offset += nodes * node_size
        # name, type, a, b.
        self.attrs: List[Tuple[int, ...]] = [
            _ATTR.unpack_from(view, offset + i * attr_size) for i in range(attrs)
        ]
        offset += attrs * attr_size
        self.items: Tuple[int, ...] = struct.unpack_from(f"<{items}I", view, offset)
        offset += items * 4
        table = struct.unpack_from(f"<{2 * strings}I", view, offset)
        offset += strings * 8
        text = bytes(view[offset : offset + string_bytes])
        self.strings: List[str] = [
            text[table[k] : table[k] + table[k + 1]].decode("utf-8") for k in range(0, 2 * strings, 2)
        ]
        self.index: Dict[int, int] = {node[0]: i for i, node in enumerate(self.nodes)}

    def attribute(self, k: int) -> Optional[Attribute]:
        name, kind, a, b = self.attrs[k]
        value: AttributeValue
        if kind == _ffi.ATTR_STRING:
            value = self.strings[a]
        elif kind == _ffi.ATTR_LIST:
            value = [self.strings[i] for i in self.items[a : a + b]]
        elif kind == _ffi.ATTR_INT:
            value = a | b << 32
            if value >= 1 << 63:
                value -= 1 << 64
        elif kind == _ffi.ATTR_BOOL:
            value = bool(a)
        elif kind == _ffi.ATTR_NONE:
            value = None
        else:
            return None  # a type of a later version
        return Attribute(self.strings[name], value)

    def attributes(self, i: int) -> List[Attribute]:
        start, count = self.nodes[i][6:8]
        found = (self.attribute(k) for k in range(start, start + count))
        return [a for a in found if a is not None]


class Document:
    """A parsed document. Use it as a context manager to free it early."""

    def __init__(self, handle: ctypes.c_void_p) -> None:
        self._handle: Optional[ctypes.c_void_p] = handle
        self._finalizer = weakref.finalize(self, lib.rstx_document_free, handle)
        self._decoded: Optional[_Tree] = None

    @property
    def _tree(self) -> _Tree:
        # The tree is read in one call when a node is first used.
        if self._decoded is None:
            buffer = ctypes.c_void_p()
            _check(lib.rstx_document_serialize(self.handle, _ffi.SERIAL_BINARY, ctypes.byref(buffer)))
            self._decoded = _Tree(_take_bytes(buffer))
        return self._decoded

    @property
    def handle(self) -> ctypes.c_void_p:
        if self._handle is None:
            raise ValueError("the document is closed")
        return self._handle

    def close(self) -> None:
        """Frees the document; its nodes cannot be used any more."""
        self._handle = None
        self._finalizer()

    def __enter__(self) -> Document:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    @property
    def root(self) -> Node:
        """The root node, of kind ``document``."""
        out = ctypes.c_uint32()
        _check(lib.rstx_document_root(self.handle, ctypes.byref(out)))
        return Node(self, out.value)

    @property
    def source(self) -> str:
        """The source the document was parsed from."""
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(lib.rstx_document_source(self.handle, ctypes.byref(ptr), ctypes.byref(length)))
        return _string(ptr, length)

    @property
    def diagnostics(self) -> List[Diagnostic]:
        """Every problem found, also those below the report level."""
        count = ctypes.c_size_t()
        _check(lib.rstx_document_diagnostic_count(self.handle, ctypes.byref(count)))
        result = []
        for i in range(count.value):
            level = ctypes.c_int32()
            ptr = ctypes.c_void_p()
            length = ctypes.c_size_t()
            start = ctypes.c_size_t()
            end = ctypes.c_size_t()
            line = ctypes.c_size_t()
            _check(
                lib.rstx_document_diagnostic(
                    self.handle,
                    i,
                    ctypes.byref(level),
                    ctypes.byref(ptr),
                    ctypes.byref(length),
                    ctypes.byref(start),
                    ctypes.byref(end),
                    ctypes.byref(line),
                )
            )
            message = _string(ptr, length)
            status = lib.rstx_document_diagnostic_source(self.handle, i, ctypes.byref(ptr), ctypes.byref(length))
            source = _string(ptr, length) if status == _ffi.OK else None
            result.append(
                Diagnostic(level.value, message, start.value, end.value, line.value or None, source)
            )
        return result

    def render(self, format: str = "html", **options: RenderValue) -> str:
        """Renders the document: ``format`` is ``html`` (the body of a page),
        ``html-page``, ``json``, ``markdown``, ``commonmark``, ``myst``,
        ``text``, ``pseudoxml`` or ``html-parts`` (see ``html_parts``).
        Keyword arguments set the options of the
        HTML writer (``safe``, ``initial_header_level``, ``mathjax_url``,
        ``stylesheet_links``, ``flavor`` (``"docutils"`` or ``"sphinx"``)
        and the others of ``RSTX_RENDER_*``)."""
        handle = _render_options(options)
        try:
            buffer = ctypes.c_void_p()
            _check(lib.rstx_render(self.handle, _format(format), handle, ctypes.byref(buffer)))
            return _take(buffer)
        finally:
            if handle is not None:
                lib.rstx_render_options_free(handle)

    def html_parts(self, **options: RenderValue) -> Dict[str, str]:
        """The parts of the document's HTML page, as docutils'
        ``publish_parts`` returns them: ``whole``, ``head``, ``body``,
        ``html_body``, ``title`` and the others. Keyword arguments are
        options of the HTML writer, as for ``render``."""
        parts: Dict[str, str] = json.loads(self.render("html-parts", **options))
        return parts


class Node:
    """A node of a document. It keeps its document alive.

    Nodes read the document's tree, which the library exports in one call
    when a node is first used."""

    __slots__ = ("document", "id")

    def __init__(self, document: Document, id: int) -> None:
        self.document = document
        self.id = id

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Node) and other.document is self.document and other.id == self.id

    def __hash__(self) -> int:
        return hash((id(self.document), self.id))

    def __repr__(self) -> str:
        return f"<rstx.Node {self.kind_name} {self.id}>"

    def _record(self) -> Tuple[_Tree, int]:
        tree = self.document._tree
        index = tree.index.get(self.id)
        if index is None:
            raise Error(_ffi.ERROR_NOT_FOUND, f"no node {self.id}")
        return tree, index

    def _related(self, field: int) -> Optional[Node]:
        tree, i = self._record()
        other = tree.nodes[i][field]
        return None if other == _NONE else Node(self.document, tree.nodes[other][0])

    @property
    def kind(self) -> int:
        """The kind, an ``RSTX_NODE_*`` value (new kinds may appear)."""
        tree, i = self._record()
        return tree.nodes[i][1]

    @property
    def kind_name(self) -> str:
        """The docutils name of the kind, such as ``paragraph`` or ``#text``."""
        return _kind_name(self.kind)

    @property
    def is_text(self) -> bool:
        return self.kind == _ffi.NODE_TEXT

    @property
    def text(self) -> Optional[str]:
        """The text of a text node; ``None`` for other nodes."""
        tree, i = self._record()
        text = tree.nodes[i][5]
        return None if text == _NONE else tree.strings[text]

    @property
    def parent(self) -> Optional[Node]:
        return self._related(2)

    @property
    def next_sibling(self) -> Optional[Node]:
        return self._related(4)

    @property
    def first_child(self) -> Optional[Node]:
        return self._related(3)

    @property
    def children(self) -> List[Node]:
        return list(self.iter_children())

    def iter_children(self) -> Iterator[Node]:
        tree, i = self._record()
        child = tree.nodes[i][3]
        while child != _NONE:
            node = tree.nodes[child]
            yield Node(self.document, node[0])
            child = node[4]

    def walk(self) -> Iterator[Node]:
        """The node and its descendants, in document order."""
        tree, i = self._record()
        nodes = tree.nodes
        # Descendants follow their ancestor in document order, and their
        # parents are the node or come after it: the subtree ends at the
        # first node whose parent comes before the node.
        yield self
        for k in range(i + 1, len(nodes)):
            parent = nodes[k][2]
            if parent < i or parent == _NONE:
                break
            yield Node(self.document, nodes[k][0])

    def astext(self) -> str:
        """The text of the node and its descendants."""
        return "".join(node.text or "" for node in self.walk())

    @property
    def span(self) -> Tuple[int, int]:
        """The byte offsets of the node's source."""
        tree, i = self._record()
        return tree.nodes[i][8], tree.nodes[i][9]

    @property
    def line(self) -> int:
        """The 1-based line of the start of the node's source."""
        tree, i = self._record()
        return tree.nodes[i][10]

    @property
    def attributes(self) -> Dict[str, AttributeValue]:
        """The attributes, in the order they were set."""
        tree, i = self._record()
        return {a.name: a.value for a in tree.attributes(i)}

    def __getitem__(self, name: str) -> AttributeValue:
        """The attribute ``name``, like docutils' ``node[name]``."""
        tree, i = self._record()
        for attribute in tree.attributes(i):
            if attribute.name == name:
                return attribute.value
        # docutils' elements always have these lists, empty by default.
        if name in _LIST_ATTRIBUTES and not self.is_text:
            return []
        raise KeyError(name)

    def get(self, name: str, default: AttributeValue = None) -> AttributeValue:
        try:
            return self[name]
        except KeyError:
            return default


def convert(text: Union[str, bytes], format: str = "html") -> str:
    """Converts reStructuredText to ``format`` (see ``Document.render``) in
    one call, with the secure defaults."""
    data = _encode(text)
    buffer = ctypes.c_void_p()
    _check(lib.rstx_convert(data, len(data), _format(format), ctypes.byref(buffer)))
    return _take(buffer)


def to_html(text: Union[str, bytes]) -> str:
    """The body of an HTML page for ``text``, safe for untrusted input."""
    return convert(text, "html")


def to_markdown(text: Union[str, bytes]) -> str:
    """GitHub Flavored Markdown for ``text``."""
    return convert(text, "markdown")


def to_text(text: Union[str, bytes]) -> str:
    """The plain text of ``text``."""
    return convert(text, "text")


def to_json(text: Union[str, bytes]) -> str:
    """The document tree of ``text`` as JSON (see ``docs/json.md``)."""
    return convert(text, "json")
