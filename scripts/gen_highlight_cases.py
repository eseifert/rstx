#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Regenerate the expected tokens of tests/corpus/highlight with Pygments.

Usage: python3 -I scripts/gen_highlight_cases.py

Each directory of tests/corpus/highlight is named after a language (a name
Pygments knows it by). For each source file NAME in it, NAME.tokens gets the
tokens docutils makes of it with Pygments (``utils.code_analyzer.Lexer`` with
long token names): a JSON list of ``[classes, text]``, the classes joined by
spaces. ``random.json`` gets snippets made of each language's FRAGMENTS (with
a fixed seed), with their tokens, which try the lexers' corner cases.
rstx's lexers must give exactly these tokens.
"""

import json
import pathlib
import random
import sys

import pygments
from docutils.utils.code_analyzer import Lexer

PYGMENTS_VERSION = "2.21.0"
CORPUS = pathlib.Path("tests/corpus/highlight")
SNIPPETS = 200

FRAGMENTS = {
    "python": [
        "def", "class", " ", "  ", "\t", "\n", "\n    ", "match", "case", "_", "x", "self", "print",
        "__init__", "__name__", 'f"', "f'", 'rb"', "u'", 'b"', 'r"', 'rf"', 'Rt"', 'fr"', '"""', "'''",
        '"', "'", "{", "}", "{{", "}}", "!r", ":>10", ":", "=", "\\", "\\n", "\\N{DASH}", "\\x4", "\\u12",
        "\\777", "%s", "%(a)5.2f", "%", "{0.x[1]}", "{a!s:<{w}}", "1", "1_0", "0x_F", "0o7", "1.", ".5",
        "1e5", "1j", "1e+_", ".", "(", ")", "[", "]", ",", ";", "@", "@deco", "->", "**", "!=", ":=", "!",
        "$", "?", "`", "#", "# c\n", "#!/py\n", "import", "from", "as", "None", "True", "yield", " from",
        "async", " for", "await", "lambda", "in", "not", "é", "ñame", "\U0001d431", "Ⅰ",
        "٣", "lazy", "type", "ifx", "_x", "x_",
    ],
    "latex": [
        "\\begin{equation}", "\\end{equation}", "\\begin{align*}", "\\end{align*}", "\\begin{itemize}",
        "\\[", "\\]", "\\(", "\\)", "$", "$$", "\\alpha", "\\", "\\\\", "\\@", "\\:", "\\x_y", "[opt]",
        "[", "]", "*", "{", "}", "&", "_", "^", "%", "% comment\n", "\n", " ", "x", "12", "+", "-", "=",
        "!", "(", ")", "/", "é", "text",
    ],
}


def lines(items):
    """A JSON list with one item per line."""
    return "[\n" + ",\n".join(json.dumps(item, ensure_ascii=False) for item in items) + "\n]\n"


def tokens(code, language):
    return [[" ".join(classes), value] for classes, value in Lexer(code, language, "long")]


def main() -> None:
    if pygments.__version__ != PYGMENTS_VERSION:
        sys.exit(f"needs Pygments {PYGMENTS_VERSION}, not {pygments.__version__}")
    for directory in sorted(p for p in CORPUS.iterdir() if p.is_dir()):
        language = directory.name
        for source in sorted(directory.iterdir()):
            if source.suffix == ".tokens" or source.name == "random.json":
                continue
            code = source.read_text(encoding="utf-8")
            out = source.with_name(source.name + ".tokens")
            out.write_text(lines(tokens(code, language)), encoding="utf-8")
        fragments = FRAGMENTS.get(language)
        if fragments:
            rng = random.Random(language)
            cases = []
            for _ in range(SNIPPETS):
                code = "".join(rng.choice(fragments) for _ in range(rng.randint(1, 30)))
                cases.append({"code": code, "tokens": tokens(code, language)})
            (directory / "random.json").write_text(lines(cases), encoding="utf-8")


if __name__ == "__main__":
    main()
