# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""rstx's documents for docutils' pipelines.

:func:`to_docutils` builds a ``docutils.nodes.document`` from an rstx
:class:`~rstx.Document`, so that docutils' writers and tools that walk
docutils' trees can use rstx's parser; :func:`publish_doctree` parses and
converts in one call, as ``docutils.core.publish_doctree`` does. This
module needs docutils (``pip install docutils``); rstx itself does not.
"""

from __future__ import annotations

import os
from collections.abc import Mapping
from typing import TYPE_CHECKING, Any

from . import Document, ParseOptions, _kind_name, _Tree, parse

if TYPE_CHECKING:
    from docutils import nodes

__all__ = ["publish_doctree", "to_docutils"]

_NONE = 0xFFFFFFFF


def _element_classes() -> dict[str, type[nodes.Element]]:
    """docutils' element classes by their names, and Sphinx's if Sphinx is
    installed."""
    from docutils import nodes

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
        from docutils import nodes

        cls = classes[name] = type(name, (nodes.Element,), {})
    return cls


def to_docutils(doc: Document, *, settings: Any = None) -> nodes.document:
    """A ``docutils.nodes.document`` with the tree of ``doc``: the same
    elements, attributes and text, with each element's ``line`` and
    ``source``. Its ``ids``, ``nameids`` and ``nametypes`` hold the ids
    and target names of its elements. ``settings`` are the document's docutils settings (the
    defaults of docutils' reStructuredText parser if not given).

    ``pending`` elements, which remain only if the transforms did not run,
    are left out: docutils' transforms cannot run on them. Elements of
    Sphinx's subset get Sphinx's classes if Sphinx is installed."""
    from docutils import frontend, nodes, utils
    from docutils.parsers.rst import Parser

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


def publish_doctree(
    source: str | bytes,
    source_path: str | os.PathLike[str] | None = None,
    settings_overrides: Mapping[str, Any] | None = None,
    **options: Any,
) -> nodes.document:
    """Parses ``source`` with rstx and returns docutils' document tree of
    it, as ``docutils.core.publish_doctree`` does. ``settings_overrides``
    are docutils' settings of the document; those that are rstx's parser
    options too (``raw_enabled``, ``file_insertion_enabled``,
    ``report_level``, ``language_code``, ...) are given to the parser, which
    reads files below the directory of ``source_path`` (or the current
    directory) if file insertion is enabled. Keyword arguments are further
    parser options (:class:`~rstx.ParseOptions`)."""
    from docutils import frontend
    from docutils.parsers.rst import Parser

    overrides = dict(settings_overrides or {})
    settings = frontend.get_default_settings(Parser)
    for name, value in overrides.items():
        setattr(settings, name, value)
    parser_options: dict[str, Any] = {k: v for k, v in overrides.items() if k in ParseOptions.__optional_keys__}
    parser_options.update(options)
    if source_path is not None:
        parser_options.setdefault("source_name", os.fspath(source_path))
    file_root = None
    if parser_options.get("file_insertion_enabled"):
        file_root = os.path.dirname(os.fspath(source_path)) if source_path is not None else os.curdir
    doc = parse(source, file_root=file_root or None, **parser_options)
    return to_docutils(doc, settings=settings)
