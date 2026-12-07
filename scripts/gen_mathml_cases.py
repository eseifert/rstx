#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Generate tests/corpus/mathml/cases.json: LaTeX math and docutils' MathML for it.

Also writes ``NAME.html`` for each ``NAME.rst`` in tests/corpus/mathml: the
body (``html_body``) of docutils' HTML5 page with ``math_output`` MathML.

Usage: python3 -I scripts/gen_mathml_cases.py DOCUTILS_SRC

DOCUTILS_SRC is an unpacked docutils source distribution. The LaTeX comes
from the math of its functional test documents (``math.rst`` and
``math_experiments.rst``), from the examples in ``latex2mathml.py`` and from
the list below; the installed docutils (the version CI pins) converts each,
inline and displayed, with ``latex2mathml.tex2mathml``. A case records the
MathML, or the message of the ``MathError`` docutils raises, or, where
docutils fails with another exception, only that it fails.
"""

import io
import json
import pathlib
import re
import sys

import docutils
import docutils.core
from docutils import nodes
from docutils.utils.math import MathError, latex2mathml

OUT = pathlib.Path("tests/corpus/mathml/cases.json")

SETTINGS = {
    "_disable_config": True,  # ignore docutils.conf files on this machine
    "halt_level": 5,  # never abort on errors
    "warning_stream": io.StringIO(),  # do not print warnings
    "math_output": "MathML",
    "file_insertion_enabled": False,
    "raw_enabled": False,
}

EXTRA = [
    # identifiers, numbers, operators
    r"x", r"\alpha\beta\Gamma\Delta", r"\hbar", r"\ell \Re \Im", r"23.4x", r"1,000.5", r"2.", r"1 000",
    r"a+b-c", r"-a", r"(-a)", r"[-1]", r"x=-1", r"\lvert -x \rvert", r"a:b", r"a~b", r"a/b", r"a|b",
    r"a*b", r"a<b>c", r"a, b; c!", r"f'(x)", r"x?", r"@", r"`", r"\{x\}", r"\#", r"\$", r"\%", r"\&",
    # functions and limits
    r"\sin x", r"\sin^2 x", r"\sin(x)", r"\sin", r"\log_2 n", r"\operatorname{abs}(x)",
    r"\operatorname x", r"\lim_{x\to 0} f", r"\limsup_n a", r"\liminf", r"\varlimsup_n", r"\varliminf",
    r"\varinjlim", r"\varprojlim", r"\max_i", r"\min x", r"\sup", r"\inf_{a}",
    r"\sum_{i=1}^n i", r"\sum^n_{i=1}", r"\prod\limits_i", r"\int\limits_0^1", r"\int_0^\infty",
    r"\sum\nolimits_i", r"\intop_a^b", r"\iint", r"\oint", r"\idotsint", r"x\limits", r"\sum\limits^2_1",
    r"\bigcup_{i} A_i", r"\bigoplus", r"\coprod_x",
    # modulo
    r"a \bmod n", r"a \pmod n", r"a \pmod{n+1}", r"a \mod n", r"a \pod{n}",
    # scripts
    r"x_1", r"x^2", r"x_i^2", r"x^{2}_{i}", r"x'^2", r"{x}^2", r"x_{i_j}", r"e^{-x^2}", r"a^b^c",
    r"\overbrace{x}^n", r"\underbrace{x}_n", r"\overline{x}_1", r"\underline x^2",
    # fractions and roots
    r"\frac12", r"\frac{a}{b}", r"\frac a b", r"\dfrac{1}{2}", r"\tfrac12", r"\cfrac{1}{2}",
    r"\cfrac[l]{1}{2}", r"\cfrac[r]{1}{x+1}", r"\binom{n}{k}", r"\dbinom nk", r"\tbinom{n}{k}",
    r"\sqrt{x}", r"\sqrt x", r"\sqrt[3]{x}", r"\sqrt[n+1]{x^2}", r"\sqrt[a\]b]{x}", r"\sqrt{\sqrt{x}}",
    r"\frac{\frac{1}{2}}{3}",
    # accents, over and under
    r"\hat x", r"\vec{v}", r"\bar{x}", r"\dot x \ddot y", r"\tilde{a}", r"\widehat{abc}", r"\widetilde{x}",
    r"\overrightarrow{AB}", r"\overleftarrow{x}", r"\overleftrightarrow x", r"\underrightarrow{x}",
    r"\overset{!}{=}", r"\underset{x}{\arg\max}", r"\xrightarrow{f}", r"\xleftarrow[g]{f}",
    r"\xrightarrow[a=1]{}", r"\mathring A", r"\check{c}\breve{b}\acute{a}\grave{e}",
    # delimiters
    r"\left( x \right)", r"\left[ x \right.", r"\left. x \right|", r"\left\{ x \right\}",
    r"\left\langle x \right\rangle", r"\left\lvert x \right\rvert", r"\left\| x \right\|",
    r"\bigl( x \bigr)", r"\Bigl[ x \Bigr]", r"\biggl\{ x \biggr\}", r"\Biggl| x \Biggr|",
    r"\left\uparrow x \right\Downarrow", r"\left x", r"\left\alpha", r"\big(", r"\left(", r"\right)",
    r"\left", r"\left{x}",
    # negation
    r"\not=", r"\not<", r"\not\in", r"\not\equiv", r"\not\subset", r"a \not\leq b", r"\not{=}",
    r"\not{\not{=}}", r"\not\alpha", r"\not a", r"\not", r"\nleqq", r"\not\nleqq",
    # text
    r"\text{if } x > 0", r"\text{ for } i", r"\mbox{abc}", r"\textrm{x}", r"\text{a $x^2$ b}", r"\text",
    r"\text x", r"\text{\$}", "\\text{a\nb}", "\\text{ab\n}", "\\text{a \n}",
    # spaces
    r"a\quad b\qquad c", r"a\,b\:c\;d\!e\ f", r"a\thinspace b\medspace c\thickspace d",
    r"a\negthinspace b\negmedspace c\negthickspace d", r"\hspace{1em}", r"\hspace{3mu}", r"\mspace{18mu}",
    r"\hspace{0.0001mu}", r"\hspace{xmu}", r"\hspace{1_0mu}", r"\hspace x", r'\hspace{a"<b}',
    # fonts
    r"\mathbb{R}", r"\mathbb{N}_0", r"\mathbf{x}", r"\mathbf{12}", r"\mathbfit{v}", r"\mathcal{A}",
    r"\mathfrak{g}", r"\mathit{xy}", r"\mathrm{d}x", r"\mathrm{dx}", r"\mathrm{x_1}", r"\mathrm{\alpha}",
    r"\mathscr{L}", r"\mathsf{ab}", r"\mathbfsfit{x}", r"\mathsfbfit{x}", r"\mathsfit{x}", r"\mathtt{x1}",
    r"\mathbb{\Gamma}", r"\mathbf\alpha", r"\boldsymbol{\alpha}", r"\pmb{x}", r"\mathbf{\sin x}",
    # styles, boxes
    r"\displaystyle x", r"{\scriptstyle x}", r"\textstyle{x}", r"{\scriptscriptstyle a+b}",
    r"x\displaystyle", r"\boxed{x=1}", r"\phantom{x}", r"\phantom x",
    # operators
    r"\pm\mp\times\div\cdot", r"\leq\geq\neq\approx\equiv", r"\to\rightarrow\Rightarrow\mapsto",
    r"\in\notin\subset\supseteq", r"\cup\cap\setminus", r"\forall\exists\nexists", r"\infty\partial\nabla",
    r"\ldots\cdots\vdots\ddots", r"\dotsb\dotsc", r"\colon", r"f\colon A\to B", r"\thicksim\thickapprox",
    r"\shortmid\smallint", r"\backslash", r"\lvert x\rvert", r"\lVert x\rVert", r"\centerdot",
    r"\varnothing", r"\triangle",
    # environments
    r"\begin{matrix} a & b \\ c & d \end{matrix}", r"\begin{pmatrix} 1 & 0 \\ 0 & 1 \end{pmatrix}",
    r"\begin{bmatrix} a \end{bmatrix}", r"\begin{Bmatrix} a \end{Bmatrix}", r"\begin{vmatrix} a \end{vmatrix}",
    r"\begin{Vmatrix} a \end{Vmatrix}", r"\begin{smallmatrix} a & b \end{smallmatrix}",
    r"\begin{cases} 1 & x>0 \\ 0 & \text{otherwise} \end{cases}", r"\begin{aligned} a &= b \\ c &= d \end{aligned}",
    r"\begin{array}{cc} a \end{array}", r"\begin{matrix} a", r"\end{matrix}", r"\begin matrix",
    # rows of displayed math
    r"a &= b \\ c &= d", r"a \\ b", r"a \\", r"\\ a", r"x = \begin{pmatrix} a \\ b \end{pmatrix} \\ y",
    # groups and errors
    r"{}", r"{x}", r"{{x}}", r"{x", r"x}", r"}", r"23}x", r"x_", r"x^", r"^2", r"_", r"\frac{2}", r"\sqrt",
    r"\sqrt[3", r"\sqrt[a[b]]{x}", r"\unknown", "\\", r"2⌘", r"a & b", r"\\", r"x \\ y", r"é", r"²",
    r"x²", "\u0661\u0662", r"\begin{foo}", r"\end{foo}", r"\displaystyle", r"a \displaystyle b",
    r"\frac{a}{b}{c}", r"\sqrt{a}{b}", r"x^{a}{b}", r"\mathbf", r"\operatorname", r"\text{",
    "\\not\\nleqq\\not\\ngeqq", r"\mathrm{}", r"\mathbb{}", r"\hat", r"\hat{}", r"\xrightarrow",
    r"x \sum", r"\sum", r"\lim", r"\nolimits", r"\movablelimits_x", r"\sum\movablelimits_x",
    r"\left(\frac{a}{b}\right)^2", r"\sqrt[\alpha]{x}", r"\int\!\!\!\int", r"\mathcal{F}\{f\}",
]


def collect_documents(src: pathlib.Path) -> list[str]:
    """The math of docutils' functional test documents."""
    found = []
    for name in ("math.rst", "math_experiments.rst"):
        path = src / "test/functional/input/data" / name
        if not path.exists():
            continue
        doctree = docutils.core.publish_doctree(
            path.read_text(encoding="utf-8"),
            source_path=str(path),
            settings_overrides={"report_level": 5, "halt_level": 5, "file_insertion_enabled": False},
        )
        for node in doctree.findall(lambda n: isinstance(n, (nodes.math, nodes.math_block))):
            found.append(node.astext())
    return found


def collect_examples(src: pathlib.Path) -> list[str]:
    """The LaTeX of the examples in latex2mathml.py."""
    text = (src / "docutils/utils/math/latex2mathml.py").read_text(encoding="utf-8")
    found = []
    for m in re.finditer(r"parse_latex_math\(math\(\), '((?:[^'\\]|\\.)*)'\)", text):
        # A Python string literal: `\\` is one backslash, other escapes
        # in these examples are not escapes.
        found.append(m.group(1).replace("\\\\", "\\"))
    for m in re.finditer(r"tex2mathml\(r?'((?:[^'\\]|\\.)*)'", text):
        found.append(m.group(1))
    return found


def convert(tex: str, block: bool) -> dict:
    case = {"tex": tex, "block": block}
    try:
        case["mathml"] = latex2mathml.tex2mathml(tex, as_block=block)
    except MathError as error:
        case["error"] = str(error)
    except Exception as error:  # noqa: BLE001 - docutils fails; rstx must not
        case["fails"] = type(error).__name__
    return case


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    if docutils.__version__ != "0.23":
        print(f"docutils 0.23 needed, found {docutils.__version__}", file=sys.stderr)
        return 1
    src = pathlib.Path(argv[0])
    texs = []
    for tex in collect_documents(src) + collect_examples(src) + EXTRA:
        if tex not in texs:
            texs.append(tex)
    cases = [convert(tex, block) for tex in texs for block in (False, True)]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(cases, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"wrote {OUT}: {len(cases)} cases from {len(texs)} formulas")
    sys.modules["PIL"] = None  # the size of images is not read
    for rst in sorted(OUT.parent.glob("*.rst")):
        parts = docutils.core.publish_parts(
            rst.read_bytes(), writer_name="html5", settings_overrides=SETTINGS
        )
        rst.with_suffix(".html").write_text(parts["html_body"], encoding="utf-8")
        print(f"wrote {rst.with_suffix('.html')}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
