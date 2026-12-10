#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Regenerate the expected pseudo-XML (.pxml) of conformance fixtures with docutils.

Usage: python3 -I scripts/gen_expected.py [CORPUS ...]
       (default: every corpus below)

Each FILE.rst gets a FILE.pxml next to it. Review the diff before committing.
docutils highlights code with Pygments, which must be the version CI pins
(rstx's lexers are checked against it).

The corpora differ in what docutils runs:

* tests/corpus/docutils: the full publisher with its standard transforms,
  like ``rst2pseudoxml`` (configuration files ignored, warnings kept in the
  tree but not printed), ``FILE.html``, the HTML5 writer's whole page
  (with links to the stylesheets ``minimal.css`` and ``plain.css``),
  ``FILE.xml``, the XML writer's output with indentation,
  ``FILE.man``, the manpage writer's output, and ``FILE.tex``, the LaTeX
  writer's output, and ``FILE.odt.xml``, the ``content.xml`` of the ODT
  writer's output;
* tests/corpus/docutils-parser: the parser only, without transforms, like
  docutils' own parser tests (``Parser.parse`` then ``document.pformat``);
* tests/corpus/docutils-directives: the parser only, with file insertion and
  the ``raw`` directive disabled, which are rstx's secure defaults;
* tests/corpus/docutils-transforms: the parser, then the transforms and with
  the settings that ``GROUP.meta`` next to ``GROUP-NN.rst`` lists, like
  docutils' own transform tests;
* tests/corpus/docutils-writers: the full publisher with the writer and the
  settings that ``GROUP.meta`` lists, like docutils' own writer tests:
  ``FILE.man`` for the manpage writer.

For the parser and directive corpora, ``FILE.publish.pxml`` is the output of
the full publisher with the same settings, which checks the parser and the
standard transforms together, ``FILE.html`` the body of the HTML5
writer's output (``publish_parts()["html_body"]``, with math as LaTeX),
``FILE.xml`` the XML writer's output with indentation (``indents``),
``FILE.man`` the manpage writer's output, ``FILE.tex`` the LaTeX writer's
output and ``FILE.odt.xml`` the ``content.xml`` of the ODT writer's output.
Where docutils' writer fails (on nodes it does not know, such as ``header``
and ``meta``, or on documents its ODT writer cannot handle), that file is
missing.
"""

import ast
import importlib
import io
import pathlib
import sys

# docutils' `code` role and directive highlight code with Pygments; rstx's
# lexers are ported from this version.
PYGMENTS_VERSION = "2.21.0"
import pygments  # noqa: E402

if pygments.__version__ != PYGMENTS_VERSION:
    sys.exit(f"needs Pygments {PYGMENTS_VERSION}, not {pygments.__version__}")
# Hide the Python Imaging Library, which docutils' HTML writer uses to read
# the size of scaled images, so that the output does not depend on whether
# it is installed.
sys.modules["PIL"] = None

import docutils  # noqa: E402
from docutils.core import publish_parts, publish_string  # noqa: E402
from docutils.parsers.rst import directives, roles  # noqa: E402
from docutils.frontend import get_default_settings  # noqa: E402
from docutils.parsers.rst import Parser  # noqa: E402
from docutils.utils import new_document  # noqa: E402

SETTINGS = {
    "_disable_config": True,  # ignore docutils.conf files on this machine
    "halt_level": 5,  # never abort on errors; keep system_messages in the tree
    "warning_stream": io.StringIO(),  # do not print warnings
    "output_encoding": "utf-8",
}


def fresh_registries() -> None:
    """Forget the roles and directives earlier fixtures looked up or defined.

    docutils caches them per process, and the ``role`` directive adds to the
    cache, so without this a fixture could see another fixture's custom
    roles, and whether a lookup reports an info message would depend on
    the order of the fixtures. Each fixture is processed like a document
    converted on its own.
    """
    roles._roles.clear()
    directives._directives.clear()


def publish(src: bytes, secure: bool = False) -> bytes:
    fresh_registries()
    settings = dict(SETTINGS)
    if secure:
        settings.update(file_insertion_enabled=False, raw_enabled=False)
    return publish_string(src, writer_name="pseudoxml", settings_overrides=settings)


def publish_html(src: bytes, secure: bool = False) -> bytes:
    """The body of the HTML5 writer's output (``html_body``), with math as
    LaTeX."""
    fresh_registries()
    settings = dict(SETTINGS, math_output="latex")
    if secure:
        settings.update(file_insertion_enabled=False, raw_enabled=False)
    parts = publish_parts(src, writer_name="html5", settings_overrides=settings)
    return parts["html_body"].encode("utf-8")


def publish_page(src: bytes) -> bytes:
    """The HTML5 writer's whole page, with links to its stylesheets."""
    fresh_registries()
    settings = dict(SETTINGS, math_output="latex", embed_stylesheet=False,
                    stylesheet_path="", stylesheet="minimal.css,plain.css")
    return publish_string(src, writer_name="html5", settings_overrides=settings)


def publish_xml(src: bytes, secure: bool = False) -> bytes:
    """The XML writer's output, indented."""
    fresh_registries()
    settings = dict(SETTINGS, indents=True)
    if secure:
        settings.update(file_insertion_enabled=False, raw_enabled=False)
    return publish_string(src, writer_name="xml", settings_overrides=settings)


def publish_man(src: bytes, secure: bool = False) -> bytes | None:
    """The manpage writer's output, or None where it fails."""
    fresh_registries()
    settings = dict(SETTINGS)
    if secure:
        settings.update(file_insertion_enabled=False, raw_enabled=False)
    try:
        return publish_string(src, writer_name="manpage", settings_overrides=settings)
    except Exception:  # noqa: BLE001 (docutils' writer fails on unknown nodes)
        return None


def publish_tex(src: bytes, secure: bool = False) -> bytes | None:
    """The LaTeX writer's output, or None where it fails."""
    import warnings

    fresh_registries()
    settings = dict(SETTINGS)
    if secure:
        settings.update(file_insertion_enabled=False, raw_enabled=False)
    try:
        with warnings.catch_warnings():
            # The FutureWarnings about changing defaults.
            warnings.simplefilter("ignore")
            return publish_string(src, writer_name="latex", settings_overrides=settings)
    except Exception:  # noqa: BLE001 (docutils' writer fails on unknown nodes)
        return None


def publish_odt(src: bytes, secure: bool = False) -> bytes | None:
    """The ``content.xml`` of the ODT writer's output, or None where it fails.

    The writer names the user (``$USER``) as the author of comments, which
    is empty here, and numbers its images across documents, which starts
    anew for each."""
    import itertools
    import os
    import warnings
    import zipfile

    from docutils.writers import odf_odt

    fresh_registries()
    odf_odt.IMAGE_NAME_COUNTER = itertools.count()
    os.environ["USER"] = ""
    settings = dict(SETTINGS)
    if secure:
        settings.update(file_insertion_enabled=False, raw_enabled=False)
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            package = publish_string(src, writer_name="odt", settings_overrides=settings)
    except Exception:  # noqa: BLE001 (docutils' writer fails on some documents)
        return None
    return zipfile.ZipFile(io.BytesIO(package)).read("content.xml")


def write_or_remove(path: pathlib.Path, data: bytes | None) -> int:
    """Writes ``data`` to ``path``, or removes it for None; returns the
    number of files written."""
    if data is None:
        path.unlink(missing_ok=True)
        return 0
    path.write_bytes(data)
    return 1


def parse_only(src: bytes, secure: bool = False) -> bytes:
    fresh_registries()
    parser = Parser()
    settings = get_default_settings(Parser)  # reads no configuration files
    if secure:
        settings.file_insertion_enabled = False
        settings.raw_enabled = False
    settings.halt_level = 5
    settings.warning_stream = io.StringIO()
    document = new_document("<string>", settings)
    # Like the publisher's default input encoding (utf-8): a BOM stays text.
    parser.parse(src.decode("utf-8"), document)
    return document.pformat().encode("utf-8")


def with_transforms(path: pathlib.Path) -> bytes:
    """The parser, then the transforms of the fixture's group, with its
    settings (``GROUP.meta``)."""
    fresh_registries()
    group = path.stem.rsplit("-", 1)[0]
    settings = get_default_settings(Parser)  # reads no configuration files
    settings.halt_level = 5
    settings.warning_stream = io.StringIO()
    transforms = []
    for line in (path.parent / f"{group}.meta").read_text(encoding="utf-8").splitlines():
        kind, name, *rest = line.split(" ", 2)
        if kind == "setting":
            setattr(settings, name, ast.literal_eval(rest[0]))
        else:
            module, _, cls = name.rpartition(".")
            transform = getattr(importlib.import_module(f"docutils.transforms.{module}"), cls)
            transforms.append((transform, int(rest[0]) if rest else None))
    document = new_document("<string>", settings)
    Parser().parse(path.read_bytes().decode("utf-8"), document)
    for transform, priority in transforms:
        document.transformer.add_transform(transform, priority)
    document.transformer.apply_transforms()
    return document.pformat().encode("utf-8")


# The corpora whose fixtures also get the full publisher's output, and
# whether with the secure settings.
# The extension of each writer's output.
WRITER_EXTENSIONS = {"latex": ".tex", "manpage": ".man"}


def with_writer(path: pathlib.Path) -> tuple[str, bytes]:
    """The extension and the output of the writer of the fixture's group,
    with its settings (``GROUP.meta``)."""
    fresh_registries()
    group = path.stem.rsplit("-", 1)[0]
    settings = dict(SETTINGS)
    writer = ""
    for line in (path.parent / f"{group}.meta").read_text(encoding="utf-8").splitlines():
        kind, name, *rest = line.split(" ", 2)
        if kind == "writer":
            writer = name
        else:
            settings[name] = ast.literal_eval(rest[0])
    output = publish_string(path.read_bytes(), writer_name=writer, settings_overrides=settings)
    return WRITER_EXTENSIONS[writer], output


PUBLISHED = {
    "tests/corpus/docutils-parser": False,
    "tests/corpus/docutils-directives": True,
}

CORPORA = {
    "tests/corpus/docutils": lambda path: publish(path.read_bytes()),
    "tests/corpus/docutils-parser": lambda path: parse_only(path.read_bytes()),
    "tests/corpus/docutils-directives": lambda path: parse_only(path.read_bytes(), secure=True),
    "tests/corpus/docutils-transforms": with_transforms,
    "tests/corpus/docutils-writers": with_writer,
}


def main(argv: list[str]) -> int:
    names = argv or list(CORPORA)
    count = 0
    for name in names:
        convert = CORPORA.get(name.rstrip("/"))
        if convert is None:
            print(f"unknown corpus {name!r}; known: {', '.join(CORPORA)}", file=sys.stderr)
            return 2
        published = PUBLISHED.get(name.rstrip("/"))
        if name.rstrip("/") == "tests/corpus/docutils-writers":
            for src in sorted(pathlib.Path(name).rglob("*.rst")):
                extension, output = with_writer(src)
                src.with_suffix(extension).write_bytes(output)
                count += 1
            continue
        for src in sorted(pathlib.Path(name).rglob("*.rst")):
            src.with_suffix(".pxml").write_bytes(convert(src))
            count += 1
            if name.rstrip("/") == "tests/corpus/docutils":
                src.with_suffix(".html").write_bytes(publish_page(src.read_bytes()))
                src.with_suffix(".xml").write_bytes(publish_xml(src.read_bytes()))
                count += 2 + write_or_remove(src.with_suffix(".man"), publish_man(src.read_bytes()))
                count += write_or_remove(src.with_suffix(".tex"), publish_tex(src.read_bytes()))
                count += write_or_remove(src.with_suffix(".odt.xml"), publish_odt(src.read_bytes()))
            if published is not None:
                out = src.with_suffix(".publish.pxml")
                out.write_bytes(publish(src.read_bytes(), secure=published))
                src.with_suffix(".html").write_bytes(publish_html(src.read_bytes(), secure=published))
                src.with_suffix(".xml").write_bytes(publish_xml(src.read_bytes(), secure=published))
                man = publish_man(src.read_bytes(), secure=published)
                count += 3 + write_or_remove(src.with_suffix(".man"), man)
                tex = publish_tex(src.read_bytes(), secure=published)
                count += write_or_remove(src.with_suffix(".tex"), tex)
                odt = publish_odt(src.read_bytes(), secure=published)
                count += write_or_remove(src.with_suffix(".odt.xml"), odt)
    print(f"docutils {docutils.__version__}: wrote {count} file(s)", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
