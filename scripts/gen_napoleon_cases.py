# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Collect the docstrings of Sphinx's napoleon tests and what napoleon makes of them.

Usage: python3 -I scripts/gen_napoleon_cases.py SPHINX_SRC

SPHINX_SRC is an unpacked Sphinx source tree (for its tests). The script runs
the tests of tests/test_ext_napoleon/test_ext_napoleon_docstring.py without
pytest (with a stub of it): every GoogleDocstring and NumpyDocstring a test
makes is recorded with its style, configuration, ``what`` and ``name``, and
napoleon's output, in tests/corpus/napoleon/cases.json. Cases that need a
Python object (``obj``), a Sphinx application or autodoc's options are left
out: rstx has none of them. Inputs given as lists of lines stay lists. Sphinx 9.2.0 is required, so that the output does not depend on the
machine.
"""

import inspect
import json
import pathlib
import sys
import types

SPHINX_VERSION = "9.2.0"
OUT = pathlib.Path("tests/corpus/napoleon/cases.json")


def stub_pytest() -> None:
    """A `pytest` module with what the tests use at import time."""
    pytest = types.ModuleType("pytest")

    class Mark:
        def parametrize(self, names, values, **_):
            def decorate(function):
                params = getattr(function, "_params", [])
                params.append((names, list(values)))
                function._params = params
                return function

            return decorate

        def __getattr__(self, _name):
            return lambda *a, **k: (lambda f: f)

    pytest.mark = Mark()
    pytest.fixture = lambda *a, **k: (a[0] if a and callable(a[0]) else (lambda f: f))
    pytest.raises = lambda *a, **k: _Ignore()
    pytest.warns = lambda *a, **k: _Ignore()
    pytest.param = lambda *values, **_: values
    sys.modules["pytest"] = pytest


class _Ignore:
    def __enter__(self):
        return self

    def __exit__(self, *_):
        return True


def expand(function):
    """The keyword arguments of each run of a parametrized test."""
    runs = [{}]
    for names, values in getattr(function, "_params", []):
        names = [n.strip() for n in names.split(",")] if isinstance(names, str) else list(names)
        new = []
        for run in runs:
            for value in values:
                value = value if len(names) > 1 else (value,)
                new.append({**run, **dict(zip(names, value))})
        runs = new
    return runs


def main() -> int:
    import sphinx

    if sphinx.__version__ != SPHINX_VERSION:
        print(f"Sphinx {SPHINX_VERSION} required, found {sphinx.__version__}", file=sys.stderr)
        return 1
    source = pathlib.Path(sys.argv[1]).resolve()
    sys.path.insert(0, str(source))
    stub_pytest()
    from sphinx.ext.napoleon import Config
    from sphinx.ext.napoleon import docstring as module

    defaults = {value[0]: value[1] for value in Config._config_values}
    cases = {}
    original = module.GoogleDocstring.__init__

    def record(self, docstring, config=None, app=None, what="object", name="", obj=None, options=None):
        original(self, docstring, config, app, what, name, obj, options)
        # rstx has no Python objects, application or autodoc options.
        if obj is not None or app is not None or self._app is not None or options is not None:
            return
        config = self._config
        settings = {}
        for key, default in defaults.items():
            value = getattr(config, key, default)
            if value != default:
                settings[key] = value
        case = {
            "style": "numpy" if isinstance(self, module.NumpyDocstring) else "google",
            "what": what,
            "name": name,
            "config": settings,
            # Lines given as a list stay a list: their last empty lines would
            # be lost in a string.
            "input": docstring if isinstance(docstring, str) else list(docstring),
            "output": str(self),
        }
        cases[json.dumps(case, sort_keys=True)] = case

    module.GoogleDocstring.__init__ = record
    tests = __import__("tests.test_ext_napoleon.test_ext_napoleon_docstring", fromlist=["*"])
    runnable = []
    for name, value in vars(tests).items():
        if name.startswith("Test") and inspect.isclass(value):
            for method in [m for m in dir(value) if m.startswith("test")]:
                runnable.append((value, getattr(value, method)))
        elif name.startswith("test") and callable(value):
            runnable.append((None, value))
    for cls, function in runnable:
        params = inspect.signature(function).parameters
        for run in expand(function):
            needed = [p for p in params if p != "self" and p not in run]
            if any(params[p].default is inspect.Parameter.empty for p in needed):
                continue
            try:
                if cls is None:
                    function(**run)
                else:
                    function(cls(), **run)
            except Exception:  # noqa: BLE001 - only the recorded cases matter
                pass
    OUT.parent.mkdir(parents=True, exist_ok=True)
    ordered = sorted(cases.values(), key=lambda c: json.dumps(c, sort_keys=True))
    OUT.write_text(json.dumps(ordered, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {len(ordered)} cases", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
