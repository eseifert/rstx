#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Import the inputs of docutils' reStructuredText parser tests as fixtures.

Usage: python3 -I scripts/import_docutils_tests.py DOCUTILS_SRC

DOCUTILS_SRC is an unpacked docutils source distribution; the installed
package does not contain the tests. Every case of every ``totest[GROUP]``
list in ``test_MODULE.py`` of a test directory becomes
``DEST/MODULE/GROUP-NN.rst``, where DEST is the corpus for that directory:

* test/test_parsers/test_rst: tests/corpus/docutils-parser;
* test/test_parsers/test_rst/test_directives: tests/corpus/docutils-directives;
* test/test_transforms: tests/corpus/docutils-transforms;
* test/test_writers: tests/corpus/docutils-writers (see below);
* test/functional: tests/corpus/docutils-functional (see below).

The transform tests apply some transforms after parsing, with some settings,
which differ from module to module (see TRANSFORM_TESTS). For them, each
group also gets ``DEST/MODULE/GROUP.meta``, one ``transform NAME [PRIORITY]``
or ``setting NAME VALUE`` per line: the transforms to apply (as modules of
``docutils.transforms`` and class names, in no particular order) and the
settings that differ from the defaults (Python literals).

The writer tests convert their cases with a writer of rstx and some
settings (see WRITER_TESTS). Each dictionary of cases of a module becomes a
group, or, in modules that keep pairs of settings and cases in one
dictionary (``samples[NAME] = ({...}, [cases])``), each entry does:
``DEST/MODULE/GROUP-NN.rst`` with ``DEST/MODULE/GROUP.meta``, a ``writer
NAME`` line and a ``setting NAME VALUE`` line (a Python literal) for each
setting that differs from the defaults.

Only the inputs are imported. Run scripts/gen_expected.py afterwards: it
produces the expected output with the docutils version CI pins, using
default settings (some docutils tests change settings; their expected
output in docutils differs, ours is always the default behaviour).

Most test modules are public domain; the script warns about each one whose
header does not say so, which then needs its own annotation in REUSE.toml.

docutils' functional tests convert whole documents with a writer and some
settings and compare the result with a file of expected output. Those whose
writer rstx has (see FUNCTIONAL_WRITERS) are imported: ``tests/NAME.py``
becomes ``DEST/NAME.meta``, with a ``source``, ``expected`` and ``writer``
line and one ``setting NAME VALUE`` line (a Python literal) for each of the
functional tests' default settings and the test's own, and the source, the
expected output and every file docutils reads while converting the source
(the included files and images, as its ``record_dependencies`` lists them)
are copied with their paths in the docutils sources. This runs docutils,
which must be installed (the version CI pins); the expected output is
docutils' own, as the sources have it.

The test modules are read with ``ast`` and never executed. Cases that are
not plain string literals are skipped (settings that some modules attach to
their cases are ignored). DEST/MODULE directories are replaced.
"""

import ast
import pathlib
import re
import shutil
import sys
import urllib.parse

# Modules that test internal classes, or need a different harness.
SKIP_MODULES = {"test_SimpleTableParser", "test_TableParser", "test_source_line"}


def cases(module: pathlib.Path):
    """Yields (group, index, input) for each literal test case in `module`."""
    tree = ast.parse(module.read_text(encoding="utf-8"), str(module))
    for node in tree.body:
        if not (
            isinstance(node, ast.Assign)
            and len(node.targets) == 1
            and isinstance(target := node.targets[0], ast.Subscript)
            and isinstance(target.value, ast.Name)
            and target.value.id == "totest"
            and isinstance(target.slice, ast.Constant)
        ):
            continue
        value = node.value
        # Some modules pair the cases with settings: ({...}, [cases]).
        if isinstance(value, ast.Tuple) and value.elts:
            value = value.elts[-1]
        if not isinstance(value, ast.List):
            continue
        group = re.sub(r"[^A-Za-z0-9_]+", "_", str(target.slice.value))
        for i, case in enumerate(value.elts):
            try:
                pair = ast.literal_eval(case)
            except ValueError:
                continue
            if isinstance(pair, (list, tuple)) and pair and isinstance(pair[0], str):
                yield group, i, pair[0]


# Test directories of the docutils sources and the corpus each one becomes.
CORPORA = {
    "test/test_parsers/test_rst": "tests/corpus/docutils-parser",
    "test/test_parsers/test_rst/test_directives": "tests/corpus/docutils-directives",
}

FUNCTIONAL_TESTS_DIR = "test/functional"
FUNCTIONAL_CORPUS = "tests/corpus/docutils-functional"
# The writers of functional tests rstx has.
FUNCTIONAL_WRITERS = {"docutils_xml", "html5", "latex", "manpage", "pseudoxml", "xetex"}
# The settings docutils' test_functional.py gives every functional test.
FUNCTIONAL_DEFAULTS = {
    "_disable_config": True,
    "halt_level": 5,
    "warning_stream": "",
    "input_encoding": "utf-8",
    "embed_stylesheet": False,
    "syntax_highlight": "none",
}

WRITERS_TESTS_DIR = "test/test_writers"
WRITERS_CORPUS = "tests/corpus/docutils-writers"
# The writer test modules whose writers rstx has: for each dictionary of
# cases, the writer and the settings its harness uses. Where the cases are
# paired with settings, ``({...}, [cases])``, those are added (groups whose
# settings are not literals are skipped).
LATEX_SETTINGS = {"use_latex_citations": False, "legacy_column_widths": True}
WRITER_TESTS = {
    "test_manpage": {
        "totest": ("manpage", {}),
        "totest_refs": ("manpage", {"text_references": False}),
        "totest_system_msgs": ("manpage", {}),
    },
    "test_latex2e": {"samples": ("latex", LATEX_SETTINGS)},
    "test_latex2e_parts": {"samples": ("latex", LATEX_SETTINGS)},
}

TRANSFORMS_TESTS_DIR = "test/test_transforms"
TRANSFORMS_CORPUS = "tests/corpus/docutils-transforms"

# How the harness of each transform test module runs the cases of each of
# its dictionaries: the settings that differ from the defaults, and the
# transforms it adds to those of the group ("NAME" or "NAME@PRIORITY").
# With "replace" instead of a list, the harness applies these transforms
# and the group's first element is a dictionary of settings.
TM = "TestMessages"
FM890 = "FilterMessages@890"
SQ = {"smart_quotes": True, "syntax_highlight": "none", "trim_footnote_ref_space": True}
# test_peps is left out: it tests the PEP reader's transforms, which are not
# part of docutils' standard reader and parser.
TRANSFORM_TESTS = {
    "test_class": {"totest": ({}, [TM])},
    "test_contents": {"totest": ({}, [TM])},
    "test_docinfo": {
        "totest": ({}, [TM, FM890]),
        "totest_de": ({"language_code": "de"}, [TM, FM890]),
        "totest_ru": ({"language_code": "ru"}, [TM, FM890]),
    },
    "test_doctitle": {"totest": ({"legacy_ids": False}, [TM])},
    "test_expose_internals": {"totest": ({"expose_internals": ["rawsource", "source"]}, [TM])},
    "test_filter_messages": {"totest": ({"report_level": 5}, [TM])},
    "test_filter": {"totest": ({}, [TM])},
    "test_footnotes": {"totest": ({}, [TM])},
    "test_hyperlinks_de": {"totest": ({"language_code": "de"}, [TM])},
    "test_hyperlinks": {"totest": ({}, ("replace", [
        "PropagateTargets", "AnonymousHyperlinks", "IndirectHyperlinks", "ExternalTargets",
        "InternalTargets", "DanglingReferences", "SectionIDs", TM]))},
    "test_messages": {"totest": ({}, [TM])},
    "test_sectnum": {"totest": ({}, [TM])},
    "test_smartquotes": {
        "totest": (SQ, [TM]),
        "totest_de": ({**SQ, "language_code": "de"}, [TM, FM890]),
        "totest_de_alt": ({**SQ, "language_code": "de", "smart_quotes": "alternative"}, [TM]),
        "totest_locales": ({**SQ, "language_code": "de",
                            "smartquotes_locales": [("de", "«»()"), ("nl", "„”’’")]}, [TM]),
    },
    "test_strip_comments": {"totest": ({"strip_comments": True}, [TM])},
    "test_strip_elements_with_class": {"totest": ({
        "strip_elements_with_classes": ["spam", "no-ham"],
        "strip_classes": ["spam", "noise"]}, [TM])},
    "test_substitution_expansion_length_limit": {"totest": ({"line_length_limit": 80}, [TM])},
    "test_substitutions": {"totest": ({}, [TM])},
    "test_target_notes": {"totest": ({}, [TM])},
    "test_transitions": {"totest": ({"legacy_ids": False}, [TM])},
    "test_writer_aux": {"totest": ({}, [TM])},
}


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    for tests, dest in CORPORA.items():
        import_dir(pathlib.Path(argv[0]) / tests, pathlib.Path(dest))
    import_transform_tests(pathlib.Path(argv[0]) / TRANSFORMS_TESTS_DIR, pathlib.Path(TRANSFORMS_CORPUS))
    import_writer_tests(pathlib.Path(argv[0]) / WRITERS_TESTS_DIR, pathlib.Path(WRITERS_CORPUS))
    import_functional_tests(pathlib.Path(argv[0]), pathlib.Path(FUNCTIONAL_CORPUS))
    return 0


def transform_names(tree: ast.Module) -> dict:
    """The names a module imports from docutils.transforms, qualified."""
    names = {}
    for node in tree.body:
        if isinstance(node, ast.ImportFrom) and (node.module or "").startswith("docutils.transforms"):
            module = node.module.removeprefix("docutils.transforms").lstrip(".")
            for alias in node.names:
                names[alias.asname or alias.name] = f"{module}.{alias.name}" if module else alias.name
    return names


def qualify(expr: ast.expr, names: dict) -> str:
    """The qualified name of a transform class in a group's tuple."""
    if isinstance(expr, ast.Name):
        return names.get(expr.id, "universal." + expr.id if expr.id == TM else expr.id)
    if isinstance(expr, ast.Attribute) and isinstance(expr.value, ast.Name):
        return f"{expr.value.id}.{expr.attr}"
    raise ValueError(ast.dump(expr))


def list_items(expr: ast.expr) -> list:
    """The items of a list literal, or of a sum of list literals."""
    if isinstance(expr, ast.List):
        return expr.elts
    if isinstance(expr, ast.BinOp) and isinstance(expr.op, ast.Add):
        return list_items(expr.left) + list_items(expr.right)
    return []


def import_transform_tests(tests: pathlib.Path, dest: pathlib.Path) -> None:
    count = 0
    for stem, dicts in TRANSFORM_TESTS.items():
        module = tests / f"{stem}.py"
        tree = ast.parse(module.read_text(encoding="utf-8"), str(module))
        names = transform_names(tree)
        names.setdefault(TM, "universal.TestMessages")
        names.setdefault("FilterMessages", "universal.FilterMessages")
        header = module.read_text(encoding="utf-8")[:1000]
        if "public domain" not in header:
            print(f"warning: {module.name} is not public domain; annotate it in REUSE.toml",
                  file=sys.stderr)
        out = dest / stem.removeprefix("test_")
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        for node in tree.body:
            if not (
                isinstance(node, ast.Assign)
                and len(node.targets) == 1
                and isinstance(target := node.targets[0], ast.Subscript)
                and isinstance(target.value, ast.Name)
                and target.value.id in dicts
                and isinstance(target.slice, ast.Constant)
                and isinstance(node.value, ast.Tuple)
                and len(node.value.elts) == 2
            ):
                continue
            settings, extra = dicts[target.value.id]
            settings = dict(settings)
            first, cases_list = node.value.elts
            if isinstance(extra, tuple):  # ("replace", transforms)
                settings.update(ast.literal_eval(first))
                transforms = list(extra[1])
            else:
                transforms = [qualify(e, names) for e in first.elts] + list(extra)
            suffix = target.value.id.removeprefix("totest")
            group = re.sub(r"[^A-Za-z0-9_]+", "_", str(target.slice.value) + suffix)
            meta = []
            for t in transforms:
                name, _, priority = t.partition("@")
                name = names.get(name, name)
                meta.append(f"transform {name} {priority}".rstrip())
            meta += [f"setting {k} {v!r}" for k, v in sorted(settings.items())]
            (out / f"{group}.meta").write_text("\n".join(meta) + "\n", encoding="utf-8")
            for i, case in enumerate(list_items(cases_list)):
                # Only the input matters; the expected output may be an
                # f-string.
                if not isinstance(case, (ast.List, ast.Tuple)) or not case.elts:
                    continue
                try:
                    text = ast.literal_eval(case.elts[0])
                except ValueError:
                    continue
                if isinstance(text, str):
                    (out / f"{group}-{i:02}.rst").write_bytes(text.encode("utf-8"))
                    count += 1
    print(f"imported {count} case(s) into {dest}", file=sys.stderr)


def import_writer_tests(tests: pathlib.Path, dest: pathlib.Path) -> None:
    count = 0
    for stem, dicts in WRITER_TESTS.items():
        module = tests / f"{stem}.py"
        tree = ast.parse(module.read_text(encoding="utf-8"), str(module))
        header = module.read_text(encoding="utf-8")[:1000]
        if "public domain" not in header:
            print(f"warning: {module.name} is not public domain; annotate it in REUSE.toml",
                  file=sys.stderr)
        out = dest / stem.removeprefix("test_")
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        for node in tree.body:
            if not (
                isinstance(node, ast.Assign)
                and len(node.targets) == 1
                and isinstance(target := node.targets[0], ast.Subscript)
                and isinstance(target.value, ast.Name)
                and target.value.id in dicts
                and isinstance(target.slice, ast.Constant)
            ):
                continue
            writer, settings = dicts[target.value.id]
            suffix = target.value.id.removeprefix("totest").removeprefix("samples")
            group = re.sub(r"[^A-Za-z0-9_]+", "_", str(target.slice.value) + suffix).strip("_")
            value = node.value
            if isinstance(value, ast.Tuple) and len(value.elts) == 2:
                try:
                    settings = settings | ast.literal_eval(value.elts[0])
                except ValueError:
                    print(f"skipped {module.name}: {group} (settings are not literals)",
                          file=sys.stderr)
                    continue
                value = value.elts[1]
            meta = [f"writer {writer}"] + [f"setting {k} {v!r}" for k, v in sorted(settings.items())]
            (out / f"{group}.meta").write_text("\n".join(meta) + "\n", encoding="utf-8")
            for i, case in enumerate(list_items(value)):
                # Only the input matters; the expected output may be built
                # from other strings.
                if not isinstance(case, (ast.List, ast.Tuple)) or not case.elts:
                    continue
                try:
                    text = ast.literal_eval(case.elts[0])
                except ValueError:
                    continue
                if isinstance(text, str):
                    (out / f"{group}-{i:02}.rst").write_bytes(text.encode("utf-8"))
                    count += 1
    print(f"imported {count} case(s) into {dest}", file=sys.stderr)


def import_dir(tests: pathlib.Path, dest: pathlib.Path) -> None:
    count = 0
    for module in sorted(tests.glob("test_*.py")):
        if module.stem in SKIP_MODULES:
            continue
        found = list(cases(module))
        if not found:
            continue
        header = module.read_text(encoding="utf-8")[:1000]
        if "public domain" not in header:
            print(f"warning: {module.name} is not public domain; annotate it in REUSE.toml",
                  file=sys.stderr)
        out = dest / module.stem.removeprefix("test_")
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        for group, i, text in found:
            (out / f"{group}-{i:02}.rst").write_bytes(text.encode("utf-8"))
            count += 1
    print(f"imported {count} case(s) into {dest}", file=sys.stderr)


def assignments(module: pathlib.Path) -> dict:
    """The literal values a module assigns to names at its top level."""
    values = {}
    for node in ast.parse(module.read_text(encoding="utf-8"), str(module)).body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            try:
                values[node.targets[0].id] = ast.literal_eval(node.value)
            except ValueError:
                pass
    return values


def import_functional_tests(src: pathlib.Path, dest: pathlib.Path) -> None:
    """Imports docutils' functional tests whose writer rstx has, with the
    files they read (see the module's documentation)."""
    import os

    from docutils.core import publish_string
    from docutils.utils import DependencyList

    test = src / "test"
    shutil.rmtree(dest, ignore_errors=True)
    dest.mkdir(parents=True)
    count = 0
    for config in sorted((src / FUNCTIONAL_TESTS_DIR / "tests").glob("*.py")):
        values = assignments(config)
        if values.get("writer") not in FUNCTIONAL_WRITERS:
            continue
        source = f"functional/input/{values['test_source']}"
        expected = f"functional/expected/{values['test_destination']}"
        settings = {**FUNCTIONAL_DEFAULTS, **values.get("settings_overrides", {})}
        dependencies = DependencyList()
        cwd = os.getcwd()
        # docutils resolves the paths of the test relative to its test directory.
        os.chdir(test)
        try:
            publish_string(
                pathlib.Path(source).read_text(encoding="utf-8"),
                source_path=source,
                destination_path=f"functional/output/{values['test_destination']}",
                writer=values["writer"],
                settings_overrides={**settings, "record_dependencies": dependencies},
            )
        finally:
            os.chdir(cwd)
        for path in [source, expected, *dependencies.list]:
            if os.path.isabs(path):
                # docutils' standard include files, which rstx has.
                continue
            # Paths outside the test directory (docs/...) keep their place
            # in the docutils sources.
            relative = os.path.normpath(os.path.join("test", path))
            (dest / relative).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src / relative, dest / relative)
        lines = [f"source {source}", f"expected {expected}", f"writer {values['writer']}"]
        lines += [f"setting {name} {value!r}" for name, value in settings.items()]
        (dest / f"{config.stem}.meta").write_text("\n".join(lines) + "\n", encoding="utf-8")
        count += 1
    count += import_odt_tests(src, dest)
    print(f"imported {count} functional test(s) into {dest}", file=sys.stderr)


def odt_cases(module: pathlib.Path):
    """Yields (input, expected, settings) for each ``process_test`` call of
    docutils' test_odt.py (settings as its harness uses them)."""
    defaults = {"_disable_config": True, "language_code": "en-US"}
    for function in ast.parse(module.read_text(encoding="utf-8")).body:
        for cls in [function] if not isinstance(function, ast.ClassDef) else function.body:
            if not isinstance(cls, ast.FunctionDef) or not cls.name.startswith("test_"):
                continue
            local = {}
            for statement in cls.body:
                if isinstance(statement, ast.Assign) and isinstance(statement.targets[0], ast.Name):
                    local[statement.targets[0].id] = ast.literal_eval(statement.value)
                call = getattr(statement, "value", None)
                if not (isinstance(call, ast.Call) and getattr(call.func, "attr", "") == "process_test"):
                    continue
                source, expected = (ast.literal_eval(a) for a in call.args[:2])
                settings = defaults
                for keyword in call.keywords:
                    if keyword.arg == "settings_overrides":
                        value = keyword.value
                        settings = local[value.id] if isinstance(value, ast.Name) else ast.literal_eval(value)
                yield source, expected, settings


def import_odt_tests(src: pathlib.Path, dest: pathlib.Path) -> int:
    """Imports the cases of docutils' test_odt.py as functional tests with
    the writer ``odt``. docutils compares the ``content.xml`` of the
    packages (with sorted attributes); the expected file is the
    ``content.xml`` docutils writes now, with no ``$USER`` and the images
    numbered from the first, and the images the documents show are copied."""
    import io
    import itertools
    import os
    import re
    import zipfile

    from docutils.core import publish_string
    from docutils.writers import odf_odt

    test = src / "test"
    count = 0
    for source, expected, settings in odt_cases(test / "test_writers" / "test_odt.py"):
        stem = source.removesuffix(".rst")
        source = f"functional/input/{source}"
        expected = f"functional/expected/{stem}.odt.xml"
        odf_odt.IMAGE_NAME_COUNTER = itertools.count()
        os.environ["USER"] = ""
        cwd = os.getcwd()
        os.chdir(test)
        try:
            package = publish_string(
                pathlib.Path(source).read_bytes(),
                source_path=os.path.join(test, source),
                writer=odf_odt.Writer(),
                settings_overrides={**settings, "warning_stream": ""},
            )
        finally:
            os.chdir(cwd)
        content = zipfile.ZipFile(io.BytesIO(package)).read("content.xml")
        (dest / "test" / expected).parent.mkdir(parents=True, exist_ok=True)
        (dest / "test" / expected).write_bytes(content)
        text = (test / source).read_text(encoding="utf-8")
        paths = [source]
        for uri in re.findall(r"^\.\. (?:image|figure):: (\S+)", text, re.M):
            paths.append(os.path.join(os.path.dirname(source), urllib.parse.unquote(uri)))
        for path in paths:
            (dest / "test" / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(test / path, dest / "test" / path)
        lines = [f"source {source}", f"expected {expected}", "writer odt"]
        lines += [f"setting {name} {value!r}" for name, value in settings.items()]
        (dest / f"{stem}.meta").write_text("\n".join(lines) + "\n", encoding="utf-8")
        count += 1
    return count


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
