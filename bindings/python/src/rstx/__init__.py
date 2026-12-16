# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""rstx: a fast, safe reStructuredText parser and converter.

>>> import rstx
>>> rstx.to_html("Hello, *world*!\\n")
'<main>\\n<p>Hello, <em>world</em>!</p>\\n</main>\\n'
>>> doc = rstx.parse("Hello, *world*!\\n")
>>> [node.tagname for node in doc.root.children]
['paragraph']

The defaults are safe for untrusted input: no files are read, ``raw`` is
disabled, resources are limited and HTML only links to harmless URLs. The
package calls the C library ``librstx`` through ctypes.
"""

from __future__ import annotations

import contextlib
import ctypes
import dataclasses
import datetime
import enum
import json
import math
import os
import struct
import threading
import weakref
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from typing import Any, Literal, NamedTuple, Self, SupportsIndex, TypeAlias, TypedDict, Unpack, get_args, overload

from . import _ffi
from ._ffi import lib as _lib

__all__ = [
    "AttributeValue",
    "Diagnostic",
    "DocstringOptions",
    "DocstringStyle",
    "Document",
    "Error",
    "ExtensionContext",
    "ExtensionError",
    "ExtensionFunction",
    "Extensions",
    "FileNotAllowedError",
    "FileReader",
    "Format",
    "InputError",
    "Level",
    "Node",
    "ParseOptions",
    "RenderOptions",
    "Span",
    "TargetName",
    "TextFormat",
    "XrefResolver",
    "convert",
    "library_version",
    "parse",
    "parse_docstring",
    "to_html",
    "to_json",
    "to_markdown",
    "to_text",
]

TextFormat: TypeAlias = Literal[
    "html",
    "html-page",
    "json",
    "markdown",
    "commonmark",
    "myst",
    "text",
    "pseudoxml",
    "xml",
    "man",
    "latex",
    "xetex",
    "typst",
    "docbook",
]
"""An output format of :meth:`Document.render` and :func:`convert` that is
text."""

Format: TypeAlias = Literal[TextFormat, "odt"]
"""An output format of :meth:`Document.render` and :func:`convert`:
``"odt"`` (OpenDocument text) is binary."""

# Output formats (RSTX_FORMAT_*).
# RSTX_FORMAT_HTML_PARTS, which Document.html_parts decodes.
_HTML_PARTS = 8

_FORMATS: dict[str, int] = {
    "html": 0,
    "html-page": 1,
    "json": 2,
    "markdown": 3,
    "commonmark": 4,
    "myst": 5,
    "text": 6,
    "pseudoxml": 7,
    "xml": 9,
    "man": 10,
    "latex": 11,
    "xetex": 12,
    "odt": 13,
    "typst": 14,
    "docbook": 15,
}


class Level(enum.IntEnum):
    """The level of a diagnostic: docutils' levels of system messages."""

    DEBUG = 0
    INFO = 1
    WARNING = 2
    ERROR = 3
    SEVERE = 4


class ParseOptions(TypedDict, total=False):
    """The parser options, keyword arguments of :func:`parse` (the
    ``RSTX_OPT_*`` options of ``rstx.h``). The defaults are safe for
    untrusted input."""

    raw_enabled: bool
    """Allow the ``raw`` directive (default ``False``)."""
    file_insertion_enabled: bool
    """Allow directives to read files (default ``False``); see ``files``
    and ``file_root`` of :func:`parse`."""
    lossy_utf8: bool
    """Replace invalid UTF-8 in ``bytes`` input instead of refusing it."""
    strip_bom: bool
    """Remove a leading byte order mark."""
    report_level: int
    """The lowest :class:`Level` of system messages kept in the document;
    5 for none (default ``Level.WARNING``)."""
    tab_width: int
    """The column width of a tab stop (default 8)."""
    date: datetime.datetime | int
    """The time the ``date`` directive formats (a naive ``datetime`` is
    local time; an ``int`` is seconds since the Unix epoch)."""
    line_length_limit: int
    """The longest line, in characters (default 10000)."""
    doctitle_xform: bool
    docinfo_xform: bool
    sectsubtitle_xform: bool
    apply_transforms: bool
    """Run docutils' transforms (default ``True``)."""
    smart_quotes: bool | Literal["alternative"]
    syntax_highlight: Literal["none", "long", "short"]
    legacy_ids: bool
    strip_comments: bool
    max_input_bytes: int
    max_nesting_depth: int
    max_nodes: int
    max_substitution_depth: int
    max_substitution_bytes: int
    max_include_depth: int
    max_table_cells: int
    language_code: str
    """docutils' language of the document, such as ``"de"``."""
    source_name: str
    max_nodes_per_input_byte: int
    auto_id_prefix: str
    dialect: Literal["docutils", "sphinx"]
    """``"sphinx"`` adds the single-document Sphinx subset."""
    tags: Iterable[str]
    """Sphinx's tags, for ``only``."""
    default_role: str
    """The role of interpreted text without one, such as ``"literal"``."""
    keep_warnings: bool
    """Keep system messages in the tree with the Sphinx subset, which
    removes them as Sphinx does (Sphinx's ``keep_warnings``)."""
    trim_footnote_reference_space: bool
    """Remove the whitespace before footnote references."""
    toc_backlinks: Literal["entry", "top", "none"]
    """Where section titles link back to from a table of contents: its
    entries (the default), the table itself, or nowhere."""
    toc_by_writer: bool
    """Leave tables of contents to the writer: LaTeX's ``\\tableofcontents``
    (docutils' ``use_latex_toc``)."""
    sectnum_by_writer: bool
    """Leave section numbers to the writer: LaTeX numbers the sections
    (docutils' ``sectnum_xform`` off)."""
    citations_by_writer: bool
    """Leave citation references without a citation to the writer, for
    ``latex_bibtex``."""


class RenderOptions(TypedDict, total=False):
    """The options of the writers, keyword arguments of
    :meth:`Document.render` (the ``RSTX_RENDER_*`` options of ``rstx.h``):
    those of the HTML writer, ``xml_indents``, ``man_macro_references`` and
    those of the LaTeX writer (``latex_*``)."""

    safe: bool
    """Safe for untrusted input (default ``True``): HTML with only harmless
    URLs and no ``<meta http-equiv>``, LaTeX that keeps the document from
    making TeX read or write files or define commands."""
    initial_header_level: int
    compact_lists: bool
    compact_field_lists: bool
    footnote_backlinks: bool
    contents_title_backlink: bool
    """Link the title of a table of contents to the top (default ``True``)."""
    section_self_link: bool
    cloak_email_addresses: bool
    lazy_images: bool
    embed_images: bool
    """Embed images in the page, as images with the ``loading`` option
    ``embed`` always are (default ``False``): raster images as ``data:``
    URLs, SVG images as ``<svg>`` elements (as ``data:`` URLs with
    ``safe``). The files are read with ``files`` or below ``file_root`` of
    :meth:`Document.render`."""
    xml_declaration: bool
    mathjax_url: str
    """Write math for the MathJax script at this URL (not with ``math_output``)."""
    math_output: Literal["latex", "mathml"]
    """Write math as LaTeX (the default) or as MathML (converted as docutils converts it)."""
    stylesheet_links: str | Sequence[str]
    """Link these stylesheets instead of embedding docutils'."""
    flavor: Literal["docutils", "sphinx"]
    """Whose HTML to write: docutils' or Sphinx's (for its themes)."""
    xml_indents: bool
    """Put XML elements that are not inline on lines of their own, indented
    (docutils' ``indents``; default ``False``)."""
    man_macro_references: bool
    """Write the references of manual pages with the macros ``UR`` and ``MT``
    instead of as text (docutils' ``--macro-references``; default ``False``)."""
    profile: Literal["browser", "qt"]
    """What renders it: web browsers, or Qt's rich text (``QTextBrowser``)."""
    latex_documentclass: str
    """The LaTeX document class (default ``"article"``)."""
    latex_documentoptions: str
    """The options of the document class (default ``"a4paper"``)."""
    latex_preamble: str
    """The preamble, instead of docutils' default (PDF standard fonts)."""
    latex_stylesheets: Iterable[str]
    """LaTeX packages or ``.tex`` files, referred to, not embedded."""
    latex_table_style: Iterable[str]
    """Table styles, such as ``"booktabs"``, ``"borderless"`` or
    ``"colwidths-auto"`` (default ``"standard"``)."""
    latex_bibtex: Iterable[str]
    """The BibTeX style and databases, for citation references without a
    citation (parse with ``citations_by_writer``)."""
    latex_docinfo: bool
    """Write the authors, the date and the other bibliographic fields with
    ``\\maketitle`` (docutils' ``use_latex_docinfo``)."""
    latex_footnotes: bool
    """Write footnotes with LaTeX's ``\\footnote``."""
    latex_citations: bool
    """Write citations with LaTeX's ``thebibliography`` (docutils'
    ``use_latex_citations``)."""
    odt_stylesheet: str
    """The ``styles.xml`` of another ODT stylesheet."""
    odt_links: bool
    """Links for references in ODT (docutils' ``create_links``)."""
    odt_sections: bool
    """ODT sections for the document's sections (default ``True``)."""
    odt_endnotes: bool
    """Endnotes instead of footnotes in ODT."""
    odt_native_toc: bool
    """Tables of contents as ODF's own (default ``True``), not as lists."""
    odt_header: str
    """A line in the header of each ODT page, with fields such as ``%p%``
    (the page number; docutils' ``custom_header``)."""
    odt_footer: str
    """A line in the footer of each ODT page."""
    odt_creator: str
    """The author of comments and the creator of the ODT document."""
    odt_date: datetime.datetime | int
    """The creation time of the ODT document (default: none)."""
    typst_preamble: bool
    """Start Typst with the preamble that defines the ``rst-*`` functions
    the body calls (default ``True``); without it, a template defines
    them."""


def _flag(value: object) -> int:
    return int(bool(value))


def _number(value: object) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        raise TypeError(f"expected an int, got {type(value).__name__}")
    return value


def _text(value: object) -> str:
    if not isinstance(value, str):
        raise TypeError(f"expected a str, got {type(value).__name__}")
    return value


def _words(value: object) -> str:
    if isinstance(value, str):
        return value
    if not isinstance(value, Iterable):
        raise TypeError(f"expected an iterable of str, got {type(value).__name__}")
    return " ".join(_text(v) for v in value)


def _comma_list(value: object) -> str:
    if isinstance(value, str):
        return value
    if not isinstance(value, Iterable):
        raise TypeError(f"expected an iterable of str, got {type(value).__name__}")
    return ",".join(_text(v) for v in value)


def _timestamp(value: object) -> int:
    if isinstance(value, datetime.datetime):
        return math.floor(value.timestamp())
    return _number(value)


def _choice(choices: dict[Any, int]) -> Callable[[object], int]:
    def convert(value: object) -> int:
        try:
            return choices[value]
        except (KeyError, TypeError):
            raise ValueError(f"expected one of {', '.join(map(repr, choices))}, got {value!r}") from None

    return convert


# Option name -> (RSTX_OPT_* id, conversion to an int or str value).
_Converter: TypeAlias = Callable[[object], int | str]
_OPTIONS: dict[str, tuple[int, _Converter]] = {
    "raw_enabled": (1, _flag),
    "file_insertion_enabled": (2, _flag),
    "lossy_utf8": (3, _flag),
    "strip_bom": (4, _flag),
    "report_level": (5, _number),
    "tab_width": (6, _number),
    "date": (7, _timestamp),
    "line_length_limit": (8, _number),
    "doctitle_xform": (9, _flag),
    "docinfo_xform": (10, _flag),
    "sectsubtitle_xform": (11, _flag),
    "apply_transforms": (12, _flag),
    "smart_quotes": (13, _choice({False: 0, True: 1, "off": 0, "on": 1, "alternative": 2})),
    "syntax_highlight": (14, _choice({"none": 0, "long": 1, "short": 2})),
    "legacy_ids": (15, _flag),
    "strip_comments": (16, _flag),
    "max_input_bytes": (17, _number),
    "max_nesting_depth": (18, _number),
    "max_nodes": (19, _number),
    "max_substitution_depth": (20, _number),
    "max_substitution_bytes": (21, _number),
    "max_include_depth": (22, _number),
    "max_table_cells": (23, _number),
    "language_code": (24, _text),
    "source_name": (25, _text),
    "max_nodes_per_input_byte": (26, _number),
    "auto_id_prefix": (27, _text),
    "dialect": (28, _choice({"docutils": 0, "sphinx": 1})),
    "tags": (29, _words),
    "default_role": (30, _text),
    "trim_footnote_reference_space": (31, _flag),
    "toc_backlinks": (32, _choice({"entry": 0, "top": 1, "none": 2})),
    "toc_by_writer": (33, _flag),
    "sectnum_by_writer": (34, _flag),
    "citations_by_writer": (35, _flag),
    "keep_warnings": (36, _flag),
}

# Render option name -> (RSTX_RENDER_* id, conversion).
_RENDER_OPTIONS: dict[str, tuple[int, _Converter]] = {
    "safe": (1, _flag),
    "initial_header_level": (2, _number),
    "compact_lists": (3, _flag),
    "compact_field_lists": (4, _flag),
    "footnote_backlinks": (5, _flag),
    "contents_title_backlink": (6, _flag),
    "section_self_link": (7, _flag),
    "cloak_email_addresses": (8, _flag),
    "lazy_images": (9, _flag),
    "xml_declaration": (10, _flag),
    "mathjax_url": (11, _text),
    "stylesheet_links": (12, _comma_list),
    "flavor": (13, _choice({"docutils": 0, "sphinx": 1})),
    "profile": (14, _choice({"browser": 0, "qt": 1})),
    "math_output": (15, _choice({"latex": 0, "mathml": 1})),
    "embed_images": (16, _flag),
    "xml_indents": (17, _flag),
    "man_macro_references": (18, _flag),
    "latex_documentclass": (19, _text),
    "latex_documentoptions": (20, _text),
    "latex_preamble": (21, _text),
    "latex_stylesheets": (22, _comma_list),
    "latex_table_style": (23, _comma_list),
    "latex_bibtex": (24, _comma_list),
    "latex_docinfo": (25, _flag),
    "latex_footnotes": (26, _flag),
    "latex_citations": (27, _flag),
    "odt_stylesheet": (28, _text),
    "odt_links": (29, _flag),
    "odt_sections": (30, _flag),
    "odt_endnotes": (31, _flag),
    "odt_native_toc": (32, _flag),
    "odt_header": (33, _text),
    "odt_footer": (34, _text),
    "odt_creator": (35, _text),
    "odt_date": (36, _timestamp),
    "typst_preamble": (37, _flag),
}


def _set_options(
    function: str,
    options: Mapping[str, object],
    table: dict[str, tuple[int, _Converter]],
    set_int: Callable[[int, int], int],
    set_str: Callable[[int, bytes, int], int],
) -> None:
    """Sets ``options`` through ``set_int`` and ``set_str``; unknown names
    and wrong types are reported as Python reports them for arguments of
    ``function``."""
    for name, value in options.items():
        if name not in table:
            raise TypeError(f"{function}() got an unexpected keyword argument {name!r}")
        option, convert = table[name]
        try:
            converted = convert(value)
        except (TypeError, ValueError) as error:
            raise type(error)(f"{function}() argument {name!r}: {error}") from None
        if isinstance(converted, str):
            data = converted.encode()
            status = set_str(option, data, len(data))
        else:
            status = set_int(option, converted)
        if status == _ffi.ERROR_INVALID_ARGUMENT:
            raise ValueError(f"{function}() argument {name!r}: {_last_error()}")
        _check(status)


# The attributes every docutils element has, empty lists by default, in the
# order docutils' ``Element.attributes`` has them.
_LIST_ATTRIBUTES = ("ids", "classes", "names", "dupnames", "backrefs")


class Error(Exception):
    """A failed call into the library."""

    def __init__(self, status: int, message: str) -> None:
        super().__init__(message)
        self.status = status
        """The ``rstx_status`` of the call."""


class InputError(Error, ValueError):
    """Input the parser refuses: not UTF-8 (unless ``lossy_utf8``) or
    larger than ``max_input_bytes``."""


class FileNotAllowedError(PermissionError):
    """Raise from a file reader to refuse a file that the host does not let
    documents read, such as one outside the directory it serves (a
    ``PermissionError`` is the operating system's refusal)."""


def _last_error() -> str:
    ptr = ctypes.c_void_p()
    length = ctypes.c_size_t()
    _lib.rstx_last_error(ctypes.byref(ptr), ctypes.byref(length))
    return _string(ptr, length)


def _check(status: int) -> None:
    if status == _ffi.OK:
        return
    if status in (_ffi.ERROR_INVALID_UTF8, _ffi.ERROR_TOO_LARGE):
        raise InputError(status, _last_error())
    raise Error(status, _last_error())


def _string(ptr: ctypes.c_void_p, length: ctypes.c_size_t) -> str:
    if not length.value or ptr.value is None:
        return ""
    return ctypes.string_at(ptr.value, length.value).decode("utf-8")


def _encode(text: str | bytes) -> bytes:
    return text.encode("utf-8") if isinstance(text, str) else text


class _Raised(threading.local):
    """For each running library call of the thread that runs Python
    callbacks, the exception one of them raised, if any."""

    def __init__(self) -> None:
        self.calls: list[list[BaseException]] = []


_raised = _Raised()


@contextlib.contextmanager
def _callbacks() -> Iterator[None]:
    """Runs a library call whose callbacks may raise exceptions that must
    not be lost: the first one kept (see ``_keep``) is raised once the call
    returns."""
    raised: list[BaseException] = []
    _raised.calls.append(raised)
    try:
        yield
    finally:
        _raised.calls.pop()
    if raised:
        raise raised[0]


def _keep(error: BaseException) -> None:
    """Keeps ``error``, raised in a callback, to be raised once the library
    call returns; exceptions cannot cross the library."""
    if _raised.calls and not _raised.calls[-1]:
        _raised.calls[-1].append(error)


def _stopped() -> bool:
    """Whether a callback of the running library call raised an exception
    that is kept: the others then fail at once."""
    return bool(_raised.calls and _raised.calls[-1])


def library_version() -> str:
    """The version of the C library the package loaded, such as
    ``"0.4.0"``, as ``sqlite3.sqlite_version`` is SQLite's."""
    v = _lib.rstx_version()
    return f"{v >> 16}.{(v >> 8) & 0xFF}.{v & 0xFF}"


FileReader: TypeAlias = Callable[[str, str], str | bytes]
#: ``xrefs(domain, kind, target, title)``: where a cross-reference leads, as
#: a URI or a ``(uri, title)`` pair, or ``None``.
XrefResolver: TypeAlias = Callable[[str, str, str, str | None], str | tuple[str, str] | None]


class _Options:
    """An ``rstx_options`` handle with the keyword arguments of ``parse``."""

    def __init__(
        self,
        options: Mapping[str, object],
        files: FileReader | None,
        file_root: str | os.PathLike[str] | None,
        xrefs: XrefResolver | None,
        extensions: Extensions | None,
        function: str,
    ) -> None:
        handle = ctypes.c_void_p()
        _check(_lib.rstx_options_new(ctypes.byref(handle)))
        self.handle = handle
        self._finalizer = weakref.finalize(self, _lib.rstx_options_free, handle)
        # The callback objects, which must live as long as the handle.
        self._reader: object | None = None
        self._resolver: object | None = None
        # The extensions, whose callbacks the options use.
        self._extensions = extensions
        if extensions is not None:
            _check(_lib.rstx_options_set_extensions(handle, extensions._handle))
        _set_options(
            function,
            options,
            _OPTIONS,
            lambda option, value: _lib.rstx_options_set_int(handle, option, value),
            lambda option, data, size: _lib.rstx_options_set_str(handle, option, data, size),
        )
        if file_root is not None:
            path = os.fsencode(file_root)
            _check(_lib.rstx_options_set_file_root(handle, path, len(path)))
        if files is not None:
            self._set_reader(files)
        if xrefs is not None:
            self._set_resolver(xrefs)

    def _set_resolver(self, xrefs: XrefResolver) -> None:
        def text(ptr: int | None, length: int) -> str:
            return ctypes.string_at(ptr, length).decode("utf-8") if ptr and length else ""

        def trampoline(
            _user_data: int | None,
            domain: int,
            domain_len: int,
            kind: int,
            kind_len: int,
            target: int,
            target_len: int,
            title: int | None,
            title_len: int,
            sink: int,
        ) -> int:
            # No exception may cross into the library: the parse raises it
            # once it returns.
            if _stopped():
                return _ffi.XREF_NOT_FOUND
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
                _lib.rstx_xref_sink_set_uri(sink, data, len(data))
                if shown is not None:
                    data = _encode(shown)
                    _lib.rstx_xref_sink_set_title(sink, data, len(data))
                return _ffi.XREF_FOUND
            except BaseException as error:
                _keep(error)
                return _ffi.XREF_NOT_FOUND

        self._resolver = _ffi.XREF_RESOLVER(trampoline)
        _check(_lib.rstx_options_set_xref_resolver(self.handle, self._resolver, None))

    def _set_reader(self, files: FileReader) -> None:
        self._reader = _file_reader(files)
        _check(_lib.rstx_options_set_file_reader(self.handle, self._reader, None))


def _file_reader(files: FileReader) -> object:
    """An ``rstx_file_reader`` callback that calls ``files``; it must live
    as long as the library may call it."""

    def trampoline(
        _user_data: int | None, path: int, path_len: int, directive: int, directive_len: int, sink: int
    ) -> int:
        # No exception may cross into the library: other exceptions become
        # the document's message, and those that are not ``Exception``\ s
        # (``KeyboardInterrupt``, ``SystemExit``) are raised once it returns.
        if _stopped():
            return _ffi.FILE_ERROR
        try:
            data = files(
                ctypes.string_at(path, path_len).decode("utf-8"),
                ctypes.string_at(directive, directive_len).decode("utf-8"),
            )
        except FileNotFoundError:
            return _ffi.FILE_NOT_FOUND
        except FileNotAllowedError:
            return _ffi.FILE_NOT_ALLOWED
        except PermissionError:
            return _ffi.FILE_PERMISSION_DENIED
        except Exception as error:
            message = _encode(str(error) or type(error).__name__)
            _lib.rstx_file_sink_set_error(sink, message, len(message))
            return _ffi.FILE_ERROR
        except BaseException as error:
            _keep(error)
            return _ffi.FILE_ERROR
        data = _encode(data)
        if _lib.rstx_file_sink_write(sink, data, len(data)) != _ffi.OK:
            return _ffi.FILE_ERROR
        return _ffi.FILE_OK

    return _ffi.FILE_READER(trampoline)


def parse(
    text: str | bytes,
    *,
    files: FileReader | None = None,
    file_root: str | os.PathLike[str] | None = None,
    xrefs: XrefResolver | None = None,
    extensions: Extensions | None = None,
    **options: Unpack[ParseOptions],
) -> Document:
    """Parses reStructuredText.

    Keyword arguments set the parser options of :class:`ParseOptions`, such
    as ``raw_enabled``, ``report_level``, ``language_code``,
    ``smart_quotes``, ``dialect`` (``"sphinx"`` for the single-document
    Sphinx subset) and the ``max_*`` limits. ``files`` is a function
    ``files(path, directive)`` that returns the text or bytes of a file for
    directives such as ``include`` (raise ``FileNotFoundError``,
    ``PermissionError`` or ``FileNotAllowedError`` to refuse it); ``file_root``
    instead lets the library read the files below a directory. ``xrefs``
    is a function ``xrefs(domain, kind, target, title)`` that says where a
    cross-reference the document cannot resolve itself leads (in the
    ``"sphinx"`` dialect): a URI, a ``(uri, title)`` pair, or ``None``.
    ``extensions`` are directives and roles defined in Python
    (:class:`Extensions`).

    Other exceptions of ``files`` become the document's message about the
    file, and those of extensions system messages. Exceptions of
    ``xrefs``, and those that are no :class:`Exception` (such as
    ``KeyboardInterrupt``) wherever they are raised, are raised by
    ``parse`` once the library returns; the functions are not called again
    meanwhile.
    """
    data = _encode(text)
    needed = options or files or file_root is not None or xrefs is not None or extensions is not None
    opts = _Options(options, files, file_root, xrefs, extensions, "parse") if needed else None
    handle = ctypes.c_void_p()
    try:
        with _callbacks():
            _check(_lib.rstx_parse(data, len(data), opts.handle if opts else None, ctypes.byref(handle)))
    except BaseException:
        _lib.rstx_document_free(handle)
        raise
    return Document(handle)


class ExtensionError(Exception):
    """Raised by a directive or role function: a system message of
    ``level`` (an error by default) replaces the directive or role."""

    def __init__(self, message: str, level: Level | int = Level.ERROR) -> None:
        super().__init__(message)
        self.message = message
        self.level = level


_KIND_NUMBERS: dict[str, int] = {}


def _kind_number(name: str) -> int:
    """The ``RSTX_NODE_*`` value of the node kind named ``name``."""
    global _KIND_NUMBERS
    if not _KIND_NUMBERS:
        # Filled completely before it is shared, as other threads may read
        # it meanwhile.
        numbers = {}
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        number = 0
        while _lib.rstx_node_kind_name(number, ctypes.byref(ptr), ctypes.byref(length)) == _ffi.OK:
            numbers[_string(ptr, length)] = number
            number += 1
        _KIND_NUMBERS = numbers
    try:
        return _KIND_NUMBERS[name]
    except KeyError:
        raise ValueError(f"no node kind {name!r}") from None


class ExtensionContext:
    """What a directive or role function runs with: its parts and the means
    to build its nodes. Node ids are integers; it is valid only during the
    call, and raises ``RuntimeError`` afterwards."""

    def __init__(self, handle: int) -> None:
        self._context: int | None = handle

    @property
    def _handle(self) -> int:
        # The library frees the context when the call returns.
        if self._context is None:
            raise RuntimeError("the extension context is used after its call")
        return self._context

    def _str(self, function: Any, *args: Any) -> str:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(function(self._handle, *args, ctypes.byref(ptr), ctypes.byref(length)))
        return _string(ptr, length)

    @property
    def name(self) -> str:
        """The name of the directive or role, as written."""
        return self._str(_lib.rstx_context_name)

    @property
    def arguments(self) -> list[str]:
        """A directive's arguments."""
        count = ctypes.c_uint32()
        _check(_lib.rstx_context_argument_count(self._handle, ctypes.byref(count)))
        return [self._str(_lib.rstx_context_argument, i) for i in range(count.value)]

    def option(self, name: str) -> str | None:
        """A directive's option ``name`` (empty without a value), or
        ``None`` if it was not given."""
        data = _encode(name)
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        status = _lib.rstx_context_option(self._handle, data, len(data), ctypes.byref(ptr), ctypes.byref(length))
        if status == _ffi.ERROR_NOT_FOUND:
            return None
        _check(status)
        return _string(ptr, length)

    @property
    def content(self) -> str:
        """A directive's content, its lines joined."""
        return self._str(_lib.rstx_context_content)

    @property
    def text(self) -> str:
        """A role's text, backslash escapes resolved."""
        return self._str(_lib.rstx_context_text)

    def remaining_bytes(self) -> int:
        """How many more bytes of text and attribute values the document can
        store before it reaches the node limit (``max_nodes`` and
        ``max_nodes_per_input_byte``; 0 once it was reached): a function that
        builds large text can stop once it outgrows this, as appending it
        would fail anyway."""
        count = ctypes.c_size_t()
        _check(_lib.rstx_context_remaining_bytes(self._handle, ctypes.byref(count)))
        return count.value

    def new_element(self, tagname: str) -> int:
        """A new element named ``tagname`` (docutils' name of its class,
        such as ``"container"``), not attached to the tree yet."""
        node = ctypes.c_uint32()
        _check(_lib.rstx_context_new_element(self._handle, _kind_number(tagname), ctypes.byref(node)))
        return node.value

    def append_text(self, parent: int, text: str) -> None:
        """Appends a text node to the element ``parent``."""
        data = _encode(text)
        _check(_lib.rstx_context_append_text(self._handle, parent, data, len(data)))

    def append_child(self, parent: int, child: int) -> None:
        """Appends ``child``, which has no parent, to ``parent``."""
        _check(_lib.rstx_context_append_child(self._handle, parent, child))

    def set_attribute(self, node: int, name: str, value: str) -> None:
        """Sets the string attribute ``name`` of ``node``."""
        key, data = _encode(name), _encode(value)
        _check(_lib.rstx_context_set_attribute(self._handle, node, key, len(key), data, len(data)))

    def add_class(self, node: int, cls: str) -> None:
        """Adds the class ``cls`` to ``node``."""
        data = _encode(cls)
        _check(_lib.rstx_context_add_class(self._handle, node, data, len(data)))

    def parse_inline(self, parent: int, text: str) -> None:
        """Parses ``text`` for inline markup into the element ``parent`` (in
        a directive)."""
        data = _encode(text)
        _check(_lib.rstx_context_parse_inline(self._handle, parent, data, len(data)))

    def parse_content(self, node: int) -> None:
        """Has a directive's content parsed into ``node``."""
        _check(_lib.rstx_context_parse_content(self._handle, node))

    def add_name(self, node: int) -> None:
        """Makes a directive's ``name`` option a name of ``node``."""
        _check(_lib.rstx_context_add_name(self._handle, node))


ExtensionFunction: TypeAlias = Callable[[ExtensionContext], Sequence[int]]


class Extensions:
    """Directives and roles defined in Python, for :func:`parse`. A
    function gets an :class:`ExtensionContext` and returns the ids of the
    nodes that take the place of the directive or role; it may raise
    :class:`ExtensionError`, or another :class:`Exception`, which becomes a
    system message too (the others, such as ``KeyboardInterrupt``, are
    raised by :func:`parse`).

    >>> ext = Extensions()
    >>> @ext.role("shout")
    ... def shout(cx):
    ...     node = cx.new_element("literal")
    ...     cx.append_text(node, cx.text.upper())
    ...     return [node]
    """

    def __init__(self) -> None:
        handle = ctypes.c_void_p()
        _check(_lib.rstx_extensions_new(ctypes.byref(handle)))
        self._handle = handle
        self._finalizer = weakref.finalize(self, _lib.rstx_extensions_free, handle)
        # The callback objects, which must live as long as the registry.
        self._callbacks: list[object] = []

    def _callback(self, function: ExtensionFunction) -> object:
        def trampoline(_user_data: int | None, cx: int) -> int:
            # No exception may cross into the library: ``Exception``\ s
            # become system messages, and the others (``KeyboardInterrupt``,
            # ``SystemExit``) are raised once the parse returns.
            if _stopped():
                return _ffi.ERROR_INVALID_ARGUMENT
            context = ExtensionContext(cx)
            try:
                for node in function(context):
                    _check(_lib.rstx_context_emit(cx, node))
                return _ffi.OK
            except ExtensionError as error:
                level, message = error.level, error.message
            except Exception as error:
                level, message = 3, f"{type(error).__name__}: {error}"
            except BaseException as error:
                _keep(error)
                return _ffi.ERROR_INVALID_ARGUMENT
            finally:
                context._context = None
            data = _encode(message)
            _lib.rstx_context_set_error(cx, level if 0 <= level <= 4 else 3, data, len(data))
            return _ffi.ERROR_INVALID_ARGUMENT

        callback = _ffi.EXTENSION_FN(trampoline)
        self._callbacks.append(callback)
        return callback

    def directive(
        self,
        name: str,
        *,
        required_arguments: int = 0,
        optional_arguments: int = 0,
        final_argument_whitespace: bool = False,
        has_content: bool = False,
    ) -> Callable[[ExtensionFunction], ExtensionFunction]:
        """Registers the decorated function as directive ``name``, which
        takes the numbers of arguments, any options, and content if
        ``has_content``: the attributes of docutils' ``Directive``."""

        def register(function: ExtensionFunction) -> ExtensionFunction:
            flags = (_ffi.DIRECTIVE_FINAL_ARGUMENT_WHITESPACE if final_argument_whitespace else 0) | (
                _ffi.DIRECTIVE_CONTENT if has_content else 0
            )
            data = _encode(name)
            callback = self._callback(function)
            _check(
                _lib.rstx_extensions_add_directive(
                    self._handle, data, len(data), required_arguments, optional_arguments, flags, callback, None
                )
            )
            return function

        return register

    def role(self, name: str) -> Callable[[ExtensionFunction], ExtensionFunction]:
        """Registers the decorated function as role ``name``."""

        def register(function: ExtensionFunction) -> ExtensionFunction:
            data = _encode(name)
            callback = self._callback(function)
            _check(_lib.rstx_extensions_add_role(self._handle, data, len(data), callback, None))
            return function

        return register


class DocstringOptions(ParseOptions, total=False):
    """The keyword arguments of :func:`parse_docstring`: napoleon's
    settings (the ``RSTX_DOCSTRING_*`` options of ``rstx.h``) and the
    parser options."""

    what: str
    """What the docstring documents, as autodoc's ``what``: ``"function"``,
    ``"class"``, ``"attribute"``, ..."""
    name: str
    """The name of what the docstring documents."""
    use_admonition_for_examples: bool
    use_admonition_for_notes: bool
    use_admonition_for_references: bool
    use_ivar: bool
    use_param: bool
    use_rtype: bool
    use_keyword: bool
    preprocess_types: bool
    markdown_fences: bool
    """Make Markdown code fences ``code-block`` directives."""


DocstringStyle: TypeAlias = Literal["auto", "rest", "google", "numpy"]

# Docstring option name -> (RSTX_DOCSTRING_* id, conversion).
_DOCSTRING_OPTIONS: dict[str, tuple[int, _Converter]] = {
    "style": (0, _choice({style: number for number, style in enumerate(get_args(DocstringStyle))})),
    "what": (1, _text),
    "name": (2, _text),
    "use_admonition_for_examples": (3, _flag),
    "use_admonition_for_notes": (4, _flag),
    "use_admonition_for_references": (5, _flag),
    "use_ivar": (6, _flag),
    "use_param": (7, _flag),
    "use_rtype": (8, _flag),
    "use_keyword": (9, _flag),
    "preprocess_types": (10, _flag),
    "markdown_fences": (11, _flag),
}


class _DocstringOptions:
    """An ``rstx_docstring_options`` handle."""

    def __init__(
        self,
        options: Mapping[str, object],
        type_aliases: Mapping[str, str] | None,
        custom_sections: Iterable[str | tuple[str, str]] | None,
    ) -> None:
        handle = ctypes.c_void_p()
        _check(_lib.rstx_docstring_options_new(ctypes.byref(handle)))
        self.handle = handle
        self._finalizer = weakref.finalize(self, _lib.rstx_docstring_options_free, handle)
        _set_options(
            "parse_docstring",
            options,
            _DOCSTRING_OPTIONS,
            lambda option, value: _lib.rstx_docstring_options_set_int(handle, option, value),
            lambda option, data, size: _lib.rstx_docstring_options_set_str(handle, option, data, size),
        )
        for alias, target in (type_aliases or {}).items():
            a, t = _encode(alias), _encode(target)
            _check(_lib.rstx_docstring_options_add_type_alias(handle, a, len(a), t, len(t)))
        for section in custom_sections or ():
            name, like = (section, "") if isinstance(section, str) else section
            n, k = _encode(name), _encode(like)
            _check(_lib.rstx_docstring_options_add_section(handle, n, len(n), k, len(k)))


def parse_docstring(
    text: str | bytes,
    *,
    style: DocstringStyle = "auto",
    type_aliases: Mapping[str, str] | None = None,
    custom_sections: Iterable[str | tuple[str, str]] | None = None,
    files: FileReader | None = None,
    file_root: str | os.PathLike[str] | None = None,
    xrefs: XrefResolver | None = None,
    extensions: Extensions | None = None,
    **options: Unpack[DocstringOptions],
) -> Document:
    """Parses a Python docstring: its indentation removed, the sections of
    the Google and NumPy conventions converted as Sphinx's napoleon does
    (``style`` is ``"auto"``, ``"google"``, ``"numpy"`` or ``"rest"``),
    and parsed in the Sphinx dialect unless ``dialect`` says otherwise.
    Keyword arguments set napoleon's settings (:class:`DocstringOptions`;
    ``type_aliases`` and ``custom_sections`` too, a section being a name or
    a ``(name, like)`` pair) and the parser options as for :func:`parse`.
    Positions in the document point into ``text``."""
    data = _encode(text)
    parser: dict[str, object] = dict(options)
    docstring = {k: parser.pop(k) for k in list(parser) if k in _DOCSTRING_OPTIONS}
    docstring["style"] = style
    parser.setdefault("dialect", "sphinx")
    docstring_options = _DocstringOptions(docstring, type_aliases, custom_sections)
    opts = _Options(parser, files, file_root, xrefs, extensions, "parse_docstring")
    handle = ctypes.c_void_p()
    try:
        with _callbacks():
            _check(
                _lib.rstx_parse_docstring(data, len(data), docstring_options.handle, opts.handle, ctypes.byref(handle))
            )
    except BaseException:
        _lib.rstx_document_free(handle)
        raise
    return Document(handle)


def _render_options(
    function: str,
    options: Mapping[str, object],
    files: FileReader | None = None,
    file_root: str | os.PathLike[str] | None = None,
) -> tuple[ctypes.c_void_p | None, object | None]:
    """An ``rstx_render_options`` handle with ``options`` and the reader of
    the images to embed, or ``None`` for the defaults, and the callback the
    handle uses; the caller frees the handle and keeps the callback alive
    until then."""
    if not options and files is None and file_root is None:
        return None, None
    if "math_output" in options and "mathjax_url" in options:
        # Both choose how math is written.
        raise ValueError(f"{function}() arguments 'math_output' and 'mathjax_url' cannot both be given")
    handle = ctypes.c_void_p()
    _check(_lib.rstx_render_options_new(ctypes.byref(handle)))
    reader = None
    try:
        _set_options(
            function,
            options,
            _RENDER_OPTIONS,
            lambda option, value: _lib.rstx_render_options_set_int(handle, option, value),
            lambda option, data, size: _lib.rstx_render_options_set_str(handle, option, data, size),
        )
        if file_root is not None:
            path = os.fsencode(file_root)
            _check(_lib.rstx_render_options_set_file_root(handle, path, len(path)))
        if files is not None:
            reader = _file_reader(files)
            _check(_lib.rstx_render_options_set_file_reader(handle, reader, None))
    except BaseException:
        _lib.rstx_render_options_free(handle)
        raise
    return handle, reader


def _take_bytes(buffer: ctypes.c_void_p) -> bytes:
    try:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(_lib.rstx_buffer_data(buffer, ctypes.byref(ptr), ctypes.byref(length)))
        return ctypes.string_at(ptr.value or 0, length.value) if length.value else b""
    finally:
        _lib.rstx_buffer_free(buffer)


def _take(buffer: ctypes.c_void_p) -> str:
    return _take_bytes(buffer).decode("utf-8")


def _format(name: str) -> int:
    try:
        return _FORMATS[name]
    except KeyError:
        raise ValueError(f"unknown format {name!r}; expected one of {', '.join(_FORMATS)}") from None


@dataclasses.dataclass(frozen=True, slots=True)
class Diagnostic:
    """A problem found in a document."""

    level: Level
    message: str
    span: Span
    """The source the problem is about: byte offsets (UTF-8) into
    :attr:`Document.source`."""
    line: int | None
    """The line number docutils reports, if any."""
    source: str | None
    """The included file the line is in, if not the document."""


# The value of an attribute (``None`` for Python's ``None``, which Sphinx
# gives some attributes).
AttributeValue: TypeAlias = str | int | bool | list[str] | None


@dataclasses.dataclass(frozen=True, slots=True)
class _Attribute:
    """An attribute of a node."""

    name: str
    value: AttributeValue


_KIND_NAMES: dict[int, str] = {}


def _kind_name(kind: int) -> str:
    name = _KIND_NAMES.get(kind)
    if name is None:
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        _check(_lib.rstx_node_kind_name(kind, ctypes.byref(ptr), ctypes.byref(length)))
        name = _KIND_NAMES[kind] = _string(ptr, length)
    return name


_NONE = 0xFFFFFFFF
_HEADER = struct.Struct("<8s10I")
_NODE = struct.Struct("<12I")
_ATTR = struct.Struct("<4I")


class TargetName(NamedTuple):
    """The name of a target in a document, as docutils' ``nameids`` and
    ``nametypes`` hold them."""

    name: str
    """The name, normalised (lowercase, whitespace collapsed)."""
    explicit: bool
    """Whether it is an explicit target's name (as ``.. _name:``), unlike a
    section title."""
    id: str | None
    """The id of the element it names; ``None`` if several elements have
    the name."""


class _Tree:
    """A document's tree, decoded from the binary format of
    ``rstx_document_serialize`` (``docs/serialization.md``): per-node
    tuples, indexed by the nodes' positions in document order."""

    __slots__ = ("attrs", "index", "items", "names", "nodes", "strings")

    def __init__(self, data: bytes) -> None:
        magic, version, header_size, node_size, attr_size, nodes, attrs, items, strings, string_bytes, names = (
            _HEADER.unpack_from(data)
        )
        if magic != b"RSTXTREE" or version != _ffi.SERIAL_BINARY_VERSION:
            raise Error(_ffi.ERROR_INTERNAL, f"unknown serialization format (version {version})")
        view = memoryview(data)
        offset = header_size
        # id, kind, parent, first child, next sibling, text, attribute start
        # and count, span start and end, line, column.
        self.nodes: list[tuple[int, ...]] = [_NODE.unpack_from(view, offset + i * node_size) for i in range(nodes)]
        offset += nodes * node_size
        # name, type, a, b.
        self.attrs: list[tuple[int, ...]] = [_ATTR.unpack_from(view, offset + i * attr_size) for i in range(attrs)]
        offset += attrs * attr_size
        self.items: tuple[int, ...] = struct.unpack_from(f"<{items}I", view, offset)
        offset += items * 4
        found = struct.unpack_from(f"<{3 * names}I", view, offset)
        offset += names * 12
        table = struct.unpack_from(f"<{2 * strings}I", view, offset)
        offset += strings * 8
        text = bytes(view[offset : offset + string_bytes])
        self.strings: list[str] = [
            text[table[k] : table[k] + table[k + 1]].decode("utf-8") for k in range(0, 2 * strings, 2)
        ]
        self.index: dict[int, int] = {node[0]: i for i, node in enumerate(self.nodes)}
        self.names: list[TargetName] = [
            TargetName(self.strings[name], bool(explicit), None if id == _NONE else self.strings[id])
            for name, explicit, id in zip(found[0::3], found[1::3], found[2::3], strict=True)
        ]

    def attribute(self, k: int) -> _Attribute | None:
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
        return _Attribute(self.strings[name], value)

    def attributes(self, i: int) -> list[_Attribute]:
        start, count = self.nodes[i][6:8]
        found = (self.attribute(k) for k in range(start, start + count))
        return [a for a in found if a is not None]


class Document:
    """A parsed document. Use it as a context manager to free it early.

    A document may be used by several threads at once, also while one of
    them closes it: the library's document is freed once the calls that
    use it have returned."""

    def __init__(self, handle: ctypes.c_void_p) -> None:
        self._handle: ctypes.c_void_p | None = handle
        self._finalizer = weakref.finalize(self, _lib.rstx_document_free, handle)
        self._decoded: _Tree | None = None
        # The calls into the library that use the handle, which ``close``
        # must not free under them (ctypes releases the GIL during a call,
        # and free-threaded Python has none).
        self._lock = threading.Lock()
        self._calls = 0

    @contextlib.contextmanager
    def _use(self) -> Iterator[ctypes.c_void_p]:
        """The handle, kept alive until the block ends."""
        with self._lock:
            handle = self._handle
            if handle is None:
                raise ValueError("the document is closed")
            self._calls += 1
        try:
            yield handle
        finally:
            with self._lock:
                self._calls -= 1
                last = self._handle is None and self._calls == 0
            if last:
                self._finalizer()

    @property
    def _tree(self) -> _Tree:
        # The tree is read in one call when a node is first used; threads
        # that get here at once each read it, and the last one is kept.
        tree = self._decoded
        if tree is None:
            buffer = ctypes.c_void_p()
            with self._use() as handle:
                _check(_lib.rstx_document_serialize(handle, _ffi.SERIAL_BINARY, ctypes.byref(buffer)))
            tree = _Tree(_take_bytes(buffer))
            with self._lock:
                if self._handle is not None:
                    self._decoded = tree
        return tree

    @property
    def closed(self) -> bool:
        """Whether the document was closed."""
        return self._handle is None

    def close(self) -> None:
        """Frees the document; its nodes cannot be used any more. Closing
        it again does nothing. Calls running on other threads finish first,
        and the last of them frees it."""
        with self._lock:
            self._handle = None
            self._decoded = None
            free = self._calls == 0
        if free:
            self._finalizer()

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    @property
    def root(self) -> Node:
        """The root node, of kind ``document``."""
        out = ctypes.c_uint32()
        with self._use() as handle:
            _check(_lib.rstx_document_root(handle, ctypes.byref(out)))
        return Node(self, out.value)

    @property
    def source(self) -> str:
        """The source the document was parsed from."""
        ptr = ctypes.c_void_p()
        length = ctypes.c_size_t()
        with self._use() as handle:
            _check(_lib.rstx_document_source(handle, ctypes.byref(ptr), ctypes.byref(length)))
            return _string(ptr, length)

    @property
    def target_names(self) -> list[TargetName]:
        """The names of the document's targets, sorted."""
        return list(self._tree.names)

    @property
    def diagnostics(self) -> list[Diagnostic]:
        """Every problem found, also those below the report level."""
        with self._use() as handle:
            return self._diagnostics(handle)

    def _diagnostics(self, handle: ctypes.c_void_p) -> list[Diagnostic]:
        count = ctypes.c_size_t()
        _check(_lib.rstx_document_diagnostic_count(handle, ctypes.byref(count)))
        result = []
        for i in range(count.value):
            level = ctypes.c_int32()
            ptr = ctypes.c_void_p()
            length = ctypes.c_size_t()
            start = ctypes.c_size_t()
            end = ctypes.c_size_t()
            line = ctypes.c_size_t()
            _check(
                _lib.rstx_document_diagnostic(
                    handle,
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
            status = _lib.rstx_document_diagnostic_source(handle, i, ctypes.byref(ptr), ctypes.byref(length))
            source = _string(ptr, length) if status == _ffi.OK else None
            span = Span(start.value, end.value)
            result.append(Diagnostic(Level(level.value), message, span, line.value or None, source))
        return result

    @overload
    def render(
        self,
        format: TextFormat = "html",
        *,
        files: FileReader | None = None,
        file_root: str | os.PathLike[str] | None = None,
        **options: Unpack[RenderOptions],
    ) -> str: ...
    @overload
    def render(
        self,
        format: Literal["odt"],
        *,
        files: FileReader | None = None,
        file_root: str | os.PathLike[str] | None = None,
        **options: Unpack[RenderOptions],
    ) -> bytes: ...

    def render(
        self,
        format: Format = "html",
        *,
        files: FileReader | None = None,
        file_root: str | os.PathLike[str] | None = None,
        **options: Unpack[RenderOptions],
    ) -> str | bytes:
        """Renders the document: ``format`` is ``"html"`` (the body of a
        page), ``"html-page"``, ``"json"``, ``"markdown"``,
        ``"commonmark"``, ``"myst"``, ``"text"``, ``"pseudoxml"``,
        ``"xml"`` (docutils' XML), ``"man"`` (a manual page), ``"latex"`` (LaTeX for pdfTeX) or
        ``"xetex"`` (LaTeX for XeTeX and LuaTeX; parse with
        ``toc_by_writer`` and ``trim_footnote_reference_space`` for
        docutils' LaTeX, as :func:`convert` does), ``"typst"``, ``"docbook"`` (DocBook 5), or ``"odt"``
        (OpenDocument text, as ``bytes``). Keyword arguments set the options
        of the writers (:class:`RenderOptions`). ``files`` and ``file_root``
        let the HTML writer read the images it embeds, and the sizes of
        scaled images, as they let :func:`parse` read files: ``files(path,
        "image")`` with the path of the image's URI, relative to where the
        page goes; the ODT writer reads the images it stores the same way,
        with their paths relative to the document's source."""
        data = self._render("render", _format(format), files, file_root, options)
        return data if format == "odt" else data.decode("utf-8")

    def _render(
        self,
        function: str,
        format: int,
        files: FileReader | None,
        file_root: str | os.PathLike[str] | None,
        options: Mapping[str, object],
    ) -> bytes:
        """The output of ``rstx_render`` in ``format``."""
        # The reader's callback stays alive until the call returns.
        handle, _reader = _render_options(function, options, files, file_root)
        try:
            buffer = ctypes.c_void_p()
            try:
                with self._use() as document, _callbacks():
                    _check(_lib.rstx_render(document, format, handle, ctypes.byref(buffer)))
            except BaseException:
                _lib.rstx_buffer_free(buffer)
                raise
            return _take_bytes(buffer)
        finally:
            if handle is not None:
                _lib.rstx_render_options_free(handle)

    def html_parts(
        self,
        *,
        files: FileReader | None = None,
        file_root: str | os.PathLike[str] | None = None,
        **options: Unpack[RenderOptions],
    ) -> dict[str, str]:
        """The parts of the document's HTML page, as docutils'
        ``publish_parts`` returns them: ``whole``, ``head``, ``body``,
        ``html_body``, ``title`` and the others. The arguments are those of
        ``render``."""
        data = self._render("html_parts", _HTML_PARTS, files, file_root, options)
        parts: dict[str, str] = json.loads(data)
        return parts


class Span(NamedTuple):
    """The source of a node or diagnostic: offsets of bytes of UTF-8 into
    :attr:`Document.source`, as the library counts them. They index the
    string itself only while it is ASCII; in general,
    ``doc.source.encode()[start:end].decode()`` is the text."""

    start: int
    end: int


class Node:
    """A node of a document, which it keeps alive.

    A node is a container of its children, as docutils' nodes and
    ``xml.etree.ElementTree`` elements are: ``len(node)``, ``node[0]``,
    ``node[1:]`` and ``for child in node`` see the children, while a string
    index reads an attribute (``node["ids"]``, as in docutils) and ``in``
    tests for an attribute name or a child. A node is always true.

    Nodes read the document's tree, which the library exports in one call
    when a node is first used."""

    __slots__ = ("_document", "_id")

    def __init__(self, document: Document, id: int) -> None:
        # Nodes are made by the package; their document and id never change.
        self._document = document
        self._id = id

    @property
    def document(self) -> Document:
        """The document the node belongs to."""
        return self._document

    @property
    def id(self) -> int:
        """The node's id in the C API (``rstx_node_*``)."""
        return self._id

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Node) and other.document is self.document and other.id == self.id

    def __hash__(self) -> int:
        return hash((id(self.document), self.id))

    def __repr__(self) -> str:
        return f"<rstx.Node {self.tagname} {self.id}>"

    def _record(self) -> tuple[_Tree, int]:
        tree = self.document._tree
        index = tree.index.get(self.id)
        if index is None:
            raise Error(_ffi.ERROR_NOT_FOUND, f"no node {self.id}")
        return tree, index

    def _related(self, field: int) -> Node | None:
        tree, i = self._record()
        other = tree.nodes[i][field]
        return None if other == _NONE else Node(self.document, tree.nodes[other][0])

    @property
    def _kind(self) -> int:
        """The kind, an ``RSTX_NODE_*`` value."""
        tree, i = self._record()
        return tree.nodes[i][1]

    @property
    def tagname(self) -> str:
        """The name of the node's docutils class, as docutils' ``tagname``:
        ``"paragraph"``, ``"reference"``, ..., or ``"#text"`` for text
        (newer libraries may have names this package does not know)."""
        return _kind_name(self._kind)

    @property
    def is_text(self) -> bool:
        """Whether the node is text (``tagname`` ``"#text"``)."""
        return self._kind == _ffi.NODE_TEXT

    @property
    def text(self) -> str | None:
        """The text of a text node; ``None`` for other nodes."""
        tree, i = self._record()
        text = tree.nodes[i][5]
        return None if text == _NONE else tree.strings[text]

    @property
    def parent(self) -> Node | None:
        return self._related(2)

    @property
    def next_sibling(self) -> Node | None:
        return self._related(4)

    @property
    def first_child(self) -> Node | None:
        return self._related(3)

    @property
    def children(self) -> list[Node]:
        return list(self)

    def __iter__(self) -> Iterator[Node]:
        """The children."""
        tree, i = self._record()
        child = tree.nodes[i][3]
        while child != _NONE:
            node = tree.nodes[child]
            yield Node(self.document, node[0])
            child = node[4]

    def __len__(self) -> int:
        """The number of children."""
        return sum(1 for _ in self)

    def __bool__(self) -> bool:
        return True

    @overload
    def __getitem__(self, key: str) -> AttributeValue: ...
    @overload
    def __getitem__(self, key: SupportsIndex) -> Node: ...
    @overload
    def __getitem__(self, key: slice) -> list[Node]: ...

    def __getitem__(self, key: str | SupportsIndex | slice) -> AttributeValue | Node | list[Node]:
        """The attribute named ``key``, as docutils' ``node[name]``, or the
        children at an index or slice."""
        if isinstance(key, str):
            tree, i = self._record()
            for attribute in tree.attributes(i):
                if attribute.name == key:
                    return attribute.value
            # docutils' elements always have these lists, empty by default.
            if key in _LIST_ATTRIBUTES and not self.is_text:
                return []
            raise KeyError(key)
        return self.children[key]

    def __contains__(self, key: object) -> bool:
        """Whether the node has the attribute ``key`` (a string) or the
        child ``key`` (a node), as in docutils."""
        if isinstance(key, str):
            if key in _LIST_ATTRIBUTES and not self.is_text:
                return True
            tree, i = self._record()
            return any(attribute.name == key for attribute in tree.attributes(i))
        return isinstance(key, Node) and key.parent == self

    def get(self, key: str, default: AttributeValue = None) -> AttributeValue:
        """The attribute ``key``, or ``default``."""
        try:
            return self[key]
        except KeyError:
            return default

    @property
    def attributes(self) -> dict[str, AttributeValue]:
        """The attributes, as docutils' ``Element.attributes``: an element's
        ``ids``, ``classes``, ``names``, ``dupnames`` and ``backrefs``
        first, empty lists unless set, then the others in the order they
        were set. Text has none."""
        tree, i = self._record()
        found = {a.name: a.value for a in tree.attributes(i)}
        if self.is_text:
            return found
        lists: dict[str, AttributeValue] = {name: [] for name in _LIST_ATTRIBUTES}
        return lists | found

    def iter(self, tagname: str | None = None) -> Iterator[Node]:
        """The node and its descendants in document order, as
        ``ElementTree``'s ``Element.iter``: those named ``tagname`` (such
        as ``"reference"``, or ``"#text"``; ``ValueError`` if there is no
        such name), or all of them."""
        tree, i = self._record()
        nodes = tree.nodes
        kind = None if tagname is None else _kind_number(tagname)
        # Descendants follow their ancestor in document order, and their
        # parents are the node or come after it: the subtree ends at the
        # first node whose parent comes before the node.
        for k in range(i, len(nodes)):
            record = nodes[k]
            parent = record[2]
            if k > i and (parent < i or parent == _NONE):
                break
            if kind is None or record[1] == kind:
                yield Node(self.document, record[0])

    def itertext(self) -> Iterator[str]:
        """The text of the node and its descendants, as ``ElementTree``'s
        ``Element.itertext``."""
        for node in self.iter("#text"):
            yield node.text or ""

    def astext(self) -> str:
        """The text of the node and its descendants, as docutils'
        ``astext``."""
        return "".join(self.itertext())

    @property
    def span(self) -> Span:
        """The node's source."""
        tree, i = self._record()
        return Span(tree.nodes[i][8], tree.nodes[i][9])

    @property
    def line(self) -> int:
        """The 1-based line of the start of the node's source."""
        tree, i = self._record()
        return tree.nodes[i][10]


@overload
def convert(text: str | bytes, format: TextFormat = "html") -> str: ...
@overload
def convert(text: str | bytes, format: Literal["odt"]) -> bytes: ...


def convert(text: str | bytes, format: Format = "html") -> str | bytes:
    """Converts reStructuredText to ``format`` (see ``Document.render``) in
    one call, with the secure defaults."""
    data = _encode(text)
    buffer = ctypes.c_void_p()
    _check(_lib.rstx_convert(data, len(data), _format(format), ctypes.byref(buffer)))
    return _take_bytes(buffer) if format == "odt" else _take(buffer)


def to_html(text: str | bytes) -> str:
    """The body of an HTML page for ``text``, safe for untrusted input."""
    return convert(text, "html")


def to_markdown(text: str | bytes) -> str:
    """GitHub Flavored Markdown for ``text``."""
    return convert(text, "markdown")


def to_text(text: str | bytes) -> str:
    """The plain text of ``text``."""
    return convert(text, "text")


def to_json(text: str | bytes) -> str:
    """The document tree of ``text`` as JSON (see ``docs/json.md``)."""
    return convert(text, "json")
