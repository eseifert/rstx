# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""rstx in docutils' pipelines.

:func:`to_docutils` builds a ``docutils.nodes.document`` from an rstx
:class:`~rstx.Document`, so that docutils' writers and tools that walk
docutils' trees can use rstx's parser. :func:`publish_doctree` and
:func:`publish_parts` stand in for the functions of ``docutils.core`` of
the same names: rstx parses, and docutils writes what rstx's own writers
cannot write as docutils would with the settings given.

This module needs docutils (``pip install rstx[docutils]``); the rest of
rstx does not. Unlike docutils, rstx keeps its secure defaults unless the
settings say otherwise: ``raw`` and file insertion are off, files are read
only below the directory of ``source_path``, and rstx's HTML writer only
links to harmless URLs.
"""

from __future__ import annotations

import codecs
import copy
import os
import sys
import warnings
from collections.abc import Mapping
from typing import IO, Any

import docutils
from docutils import frontend, io, nodes, utils, writers
from docutils.core import Publisher
from docutils.parsers.rst import Parser
from docutils.readers import doctree
from docutils.writers import html5_polyglot

from . import Document, Level, ParseOptions, _kind_name, _Tree, parse

__all__ = ["UnsupportedSettingWarning", "publish_doctree", "publish_parts", "to_docutils"]

_NONE = 0xFFFFFFFF

# The other names of docutils' writers (renamed in docutils 0.22).
_WRITER_ALIASES: dict[str, str] = getattr(writers, "WRITER_ALIASES", None) or getattr(writers, "_writer_aliases", {})


class UnsupportedSettingWarning(UserWarning):
    """A docutils setting rstx's parser does not support; it is ignored."""


def _element_classes() -> dict[str, type[nodes.Element]]:
    """docutils' element classes by their names, and Sphinx's if Sphinx is
    installed."""
    classes: dict[str, type[nodes.Element]] = {}
    modules: list[Any] = [nodes]
    try:
        from sphinx import addnodes

        modules.append(addnodes)
    except ImportError:
        pass
    for module in modules:
        for value in vars(module).values():
            if isinstance(value, type) and issubclass(value, nodes.Element):
                classes.setdefault(value.__name__, value)
    return classes


def _element_class(name: str, classes: dict[str, type[nodes.Element]]) -> type[nodes.Element]:
    """The class of elements named ``name``: docutils' (or Sphinx's), or a
    new subclass of ``Element`` for kinds neither knows."""
    cls = classes.get(name)
    if cls is None:
        cls = classes[name] = type(name, (nodes.Element,), {})
    return cls


def to_docutils(doc: Document, *, settings: Any = None) -> nodes.document:
    """A ``docutils.nodes.document`` with the tree of ``doc``: the same
    elements, attributes and text, with each element's ``line`` and
    ``source``. Its ``ids``, ``nameids`` and ``nametypes`` hold the ids
    and target names of its elements. ``settings`` are the document's
    docutils settings (the defaults of docutils' reStructuredText parser if
    not given).

    ``pending`` elements, which remain only if the transforms did not run,
    are left out: docutils' transforms cannot run on them. Elements of
    Sphinx's subset get Sphinx's classes if Sphinx is installed."""
    tree: _Tree = doc._tree
    if settings is None:
        settings = frontend.get_default_settings(Parser)
    root_attributes = {a.name: a.value for a in tree.attributes(0)} if tree.nodes else {}
    source = root_attributes.get("source")
    document = utils.new_document(source if isinstance(source, str) else "<string>", settings)
    classes = _element_classes()
    # The docutils node of each record, None for those left out.
    built: list[nodes.Node | None] = []
    for index, record in enumerate(tree.nodes):
        kind, parent, text = record[1], record[2], record[5]
        name = _kind_name(kind)
        node: nodes.Node | None
        if index == 0:
            node = document
        elif parent == _NONE or built[parent] is None or name == "pending":
            node = None
        elif text != _NONE:
            node = nodes.Text(tree.strings[text])
        else:
            # Only Element's constructor: the attributes and children come
            # from the tree, not from the constructors of subclasses.
            cls = _element_class(name, classes)
            node = object.__new__(cls)
            nodes.Element.__init__(node)
            node.line = record[10]
            node.source = document["source"]
        if isinstance(node, nodes.Element):
            for attribute in tree.attributes(index):
                node[attribute.name] = attribute.value
            for id in node["ids"]:
                document.ids.setdefault(id, node)
        parent_node = built[parent] if index > 0 and parent != _NONE else None
        if node is not None and isinstance(parent_node, nodes.Element):
            parent_node.append(node)
        built.append(node)
    for target in tree.names:
        document.nameids[target.name] = target.id
        document.nametypes[target.name] = target.explicit
    return document


# docutils' settings of its parser and reader that rstx's parser does not
# support.
_UNSUPPORTED = frozenset(
    (
        "character_level_inline_markup",
        "id_prefix",
        "pep_base_url",
        "pep_file_url_template",
        "pep_references",
        "rfc_base_url",
        "rfc_references",
        "sectnum_xform",
        "smartquotes_locales",
    )
)

# Settings this module handles itself.
_HANDLED = frozenset(
    (
        "_disable_config",
        "exit_status_level",
        "halt_level",
        "input_encoding",
        "input_encoding_error_handler",
        "output_encoding_error_handler",
        "traceback",
        "warning_stream",
    )
)


def _parse(
    source: str | bytes,
    source_path: str | os.PathLike[str] | None,
    overrides: Mapping[str, Any],
    options: Mapping[str, Any],
    writer: writers.Writer | None = None,
) -> Document:
    """Parses ``source`` with the parser options among ``overrides`` (and
    ``options``), and reports its messages as docutils' reporter does.
    ``writer`` is the docutils writer whose defaults apply too."""
    defaults = frontend.get_default_settings(Parser, *([] if writer is None else [writer]))
    for name in sorted(_UNSUPPORTED & overrides.keys()):
        if overrides[name] != getattr(defaults, name, None):
            warnings.warn(f"rstx ignores the docutils setting {name!r}", UnsupportedSettingWarning, stacklevel=3)
    parser: dict[str, Any] = {k: v for k, v in overrides.items() if k in ParseOptions.__optional_keys__}
    if parser.get("smart_quotes") == "alt":
        parser["smart_quotes"] = "alternative"
    if "toc_backlinks" in parser:
        # docutils' value for "none" is False.
        parser["toc_backlinks"] = parser["toc_backlinks"] or "none"
    # docutils trims the space before footnote references if the setting
    # says so, or by default for superscript references (as writers such
    # as LaTeX's ask for).
    settings = copy.copy(defaults)
    for name, value in overrides.items():
        setattr(settings, name, value)
    parser["trim_footnote_reference_space"] = bool(utils.get_trim_footnote_ref_space(settings))
    parser.update(options)
    if source_path is not None:
        parser.setdefault("source_name", os.fspath(source_path))
    file_root = None
    if parser.get("file_insertion_enabled"):
        file_root = os.path.dirname(os.fspath(source_path)) if source_path is not None else os.curdir
    if isinstance(source, bytes):
        encoding = overrides.get("input_encoding") or "utf-8"
        if codecs.lookup(encoding).name != "utf-8":
            source = source.decode(encoding, overrides.get("input_encoding_error_handler") or "strict")
    doc = parse(source, file_root=file_root or None, **parser)
    _report(doc, overrides, "<string>" if source_path is None else os.fspath(source_path))
    return doc


def _report(doc: Document, overrides: Mapping[str, Any], source: str) -> None:
    """Writes the messages at or above the report level to the warning
    stream, and raises ``docutils.utils.SystemMessage`` for the first at or
    above the halt level, as docutils' reporter does."""
    report_level = int(overrides.get("report_level", 2))
    halt_level = int(overrides.get("halt_level", 4))
    stream: IO[str] | None
    target = overrides.get("warning_stream")
    opened = None
    if target is None:
        stream = sys.stderr
    elif target is False:
        stream = None
    elif isinstance(target, (str, os.PathLike)):
        stream = opened = open(target, "a", encoding="utf-8")  # noqa: SIM115 - closed below
    else:
        stream = target
    try:
        for diagnostic in doc.diagnostics:
            if diagnostic.level < min(report_level, halt_level):
                continue
            message = nodes.system_message(
                diagnostic.message,
                level=int(diagnostic.level),
                type=Level(diagnostic.level).name,
                source=diagnostic.source or source,
                line=diagnostic.line or "",
            )
            if stream is not None and diagnostic.level >= report_level:
                stream.write(message.astext() + "\n")
            if diagnostic.level >= halt_level:
                raise utils.SystemMessage(message, int(diagnostic.level))
    finally:
        if opened is not None:
            opened.close()


def publish_doctree(
    source: str | bytes,
    source_path: str | os.PathLike[str] | None = None,
    *,
    settings_overrides: Mapping[str, Any] | None = None,
    **options: Any,
) -> nodes.document:
    """Parses ``source`` with rstx and returns docutils' document tree of
    it, as ``docutils.core.publish_doctree`` does. ``settings_overrides``
    are docutils' settings: those that are rstx's parser options too
    (``raw_enabled``, ``file_insertion_enabled``, ``report_level``,
    ``language_code``, ...) go to the parser, which reads files below the
    directory of ``source_path`` (or the current directory) if file
    insertion is enabled, and messages are reported to ``warning_stream``
    and halt at ``halt_level`` as in docutils. Keyword arguments are further
    parser options (:class:`~rstx.ParseOptions`)."""
    overrides = dict(settings_overrides or {})
    settings = frontend.get_default_settings(Parser)
    for name, value in overrides.items():
        setattr(settings, name, value)
    return to_docutils(_parse(source, source_path, overrides, options), settings=settings)


# HTML settings rstx's writer takes as docutils' writer does.
_HTML_SETTINGS = frozenset(
    (
        "cloak_email_addresses",
        "compact_field_lists",
        "compact_lists",
        "footnote_backlinks",
        "section_self_link",
        "xml_declaration",
    )
)


def _html_options(doc: Document, overrides: Mapping[str, Any]) -> dict[str, Any] | None:
    """The options with which rstx's HTML writer writes what docutils'
    HTML5 writer would with ``overrides``, or ``None`` if it cannot."""
    defaults = frontend.get_default_settings(Parser, html5_polyglot.Writer)
    options: dict[str, Any] = {}
    for name, value in overrides.items():
        if name == "toc_backlinks":
            # The parser's setting, which links the contents' title too.
            options["contents_title_backlink"] = bool(value)
            continue
        if name in _HANDLED or name in ParseOptions.__optional_keys__ or name in _UNSUPPORTED:
            continue
        if name in _HTML_SETTINGS:
            options[name] = bool(value)
        elif name == "initial_header_level":
            options[name] = int(value)
        elif name == "output_encoding":
            if codecs.lookup(value).name != "utf-8":
                return None
        elif name != "math_output" and value != getattr(defaults, name, None):
            return None
    math = str(overrides.get("math_output", defaults.math_output)).split()
    if math and math[0].lower() == "mathjax" and len(math) > 1:
        options["mathjax_url"] = math[1]
    elif not (math and math[0].lower() == "latex") and any(
        node.tagname in ("math", "math_block") for node in doc.root.iter()
    ):
        return None
    return options


def publish_parts(
    source: str | bytes,
    source_path: str | os.PathLike[str] | None = None,
    *,
    destination_path: str | os.PathLike[str] | None = None,
    writer: writers.Writer | str | None = None,
    writer_name: str | None = None,
    settings_overrides: Mapping[str, Any] | None = None,
    **options: Any,
) -> dict[str, Any]:
    """Parses ``source`` with rstx and returns the parts of the output of
    ``writer`` (a docutils writer or its name; ``writer_name`` too), as
    ``docutils.core.publish_parts`` does, with docutils' settings in
    ``settings_overrides`` (see :func:`publish_doctree`). Keyword arguments
    are further parser options.

    rstx writes HTML5 (``"html5"``) and pseudo-XML itself where it writes as
    docutils does with the settings given; otherwise docutils' writer writes
    the tree rstx parsed."""
    overrides = dict(settings_overrides or {})
    if isinstance(writer, writers.Writer):
        return _docutils_parts(
            _parse(source, source_path, overrides, options, writer), writer, overrides, destination_path
        )
    name = (writer if isinstance(writer, str) else writer_name) or "pseudoxml"
    name = _WRITER_ALIASES.get(name, name)
    instance = writers.get_writer_class(name)()
    doc = _parse(source, source_path, overrides, options, instance)
    encoding = overrides.get("output_encoding", "utf-8")
    if name == "pseudoxml":
        errors = overrides.get("output_encoding_error_handler", "strict")
        return {
            "whole": doc.render("pseudoxml"),
            "encoding": encoding,
            "errors": errors,
            "version": docutils.__version__,
        }
    html = _html_options(doc, overrides) if name == "html5_polyglot" else None
    if html is not None:
        parts: dict[str, Any] = doc.html_parts(**html)
        whole = parts["whole"]
        parts.update(
            encoding=encoding,
            errors=overrides.get("output_encoding_error_handler", "xmlcharrefreplace"),
            version=docutils.__version__,
            fragment=parts["body"],
            html_prolog=whole[: whole.find("<html")].replace('encoding="utf-8"', 'encoding="%s"'),
            html_head=parts["head"].replace('<meta charset="utf-8" />', '<meta charset="%s" />'),
        )
        return parts
    return _docutils_parts(doc, instance, overrides, destination_path)


def _docutils_parts(
    doc: Document,
    writer: writers.Writer,
    overrides: Mapping[str, Any],
    destination_path: str | os.PathLike[str] | None,
) -> dict[str, Any]:
    """The parts docutils' ``writer`` writes of ``doc``'s tree."""
    publisher = Publisher(
        reader=doctree.Reader(),
        writer=writer,
        source=io.DocTreeInput(to_docutils(doc)),
        destination_class=io.StringOutput,
    )
    publisher.process_programmatic_settings(None, overrides, None)
    publisher.set_destination(None, None if destination_path is None else os.fspath(destination_path))
    publisher.publish()
    result: dict[str, Any] = publisher.writer.parts
    return result
