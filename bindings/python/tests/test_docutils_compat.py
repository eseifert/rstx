# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests of rstx.docutils_compat, which need docutils."""

import importlib.util
import io
import pathlib
import unittest
import warnings
from collections.abc import Mapping

import rstx

HAS_DOCUTILS = importlib.util.find_spec("docutils") is not None
CORPUS = pathlib.Path(__file__).resolve().parents[3] / "tests" / "corpus"

if HAS_DOCUTILS:
    import docutils
    from docutils import core, nodes, utils

    from rstx.docutils_compat import UnsupportedSettingWarning, publish_doctree, publish_parts, to_docutils


@unittest.skipUnless(HAS_DOCUTILS, "needs docutils")
class ToDocutilsTest(unittest.TestCase):
    def test_tree(self) -> None:
        doc = rstx.parse("Title\n=====\n\n.. _target:\n\nSome *text* [1]_.\n\n.. [1] Note.\n")
        tree = to_docutils(doc)
        self.assertIsInstance(tree, nodes.document)
        self.assertEqual(tree["title"], "Title")
        paragraph = tree.children[2]
        self.assertIsInstance(paragraph, nodes.paragraph)
        self.assertEqual(paragraph.astext(), "Some text 1.")
        self.assertEqual(paragraph.line, 6)
        self.assertIs(tree.ids["target"], paragraph)
        self.assertEqual(tree.nameids["target"], "target")
        self.assertEqual(len(list(tree.findall(nodes.footnote_reference))), 1)
        self.assertEqual(tree.nametypes, {"title": False, "target": True, "1": True})

    def test_corpus(self) -> None:
        # docutils' pseudo-XML of the converted tree is rstx's, which is
        # docutils 0.23's (older versions write booleans differently).
        if docutils.__version_info__ < (0, 23):
            self.skipTest("needs docutils 0.23")
        files = sorted(CORPUS.rglob("*.rst"))
        if not files:
            self.skipTest("the corpus is not there")
        for path in files:
            sphinx = path.parent.name == "sphinx"
            with self.subTest(path.relative_to(CORPUS).as_posix()):
                doc = rstx.parse(path.read_bytes(), dialect="sphinx" if sphinx else "docutils", lossy_utf8=True)
                self.assertEqual(to_docutils(doc).pformat(), doc.render("pseudoxml"))

    def test_docutils_writers(self) -> None:
        from docutils.core import publish_from_doctree

        tree = publish_doctree("Title\n=====\n\nSome *text*.\n")
        html = publish_from_doctree(tree, writer_name="html5").decode()
        self.assertIn("<p>Some <em>text</em>.</p>", html)
        latex = publish_from_doctree(tree, writer_name="latex").decode()
        self.assertIn(r"\emph{text}", latex)

    def test_publish_doctree_settings(self) -> None:
        tree = publish_doctree(".. raw:: html\n\n   <b>x</b>\n", settings_overrides={"raw_enabled": True})
        self.assertEqual(tree.children[0].tagname, "raw")
        self.assertTrue(tree.settings.raw_enabled)
        refused = publish_doctree(".. raw:: html\n\n   <b>x</b>\n", settings_overrides={"warning_stream": False})
        self.assertEqual(refused.children[0].tagname, "system_message")


SAMPLE = """\
=====
Title
=====

:Author: Me
:Version: 1

Some *text* with a footnote [#]_ and a `link <https://example.org>`_.

.. [#] The note.

Section
=======

- one
- two

.. note:: A note.
"""

# Settings under which docutils' output can be compared with rstx's: no
# messages on stderr, and the secure defaults rstx keeps.
QUIET = {"warning_stream": False, "raw_enabled": False, "file_insertion_enabled": False}


@unittest.skipUnless(HAS_DOCUTILS, "needs docutils")
class PublishPartsTest(unittest.TestCase):
    def assertSameParts(self, writer: str, source: str, overrides: Mapping[str, object], keys: list[str]) -> None:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", PendingDeprecationWarning)
            expected = core.publish_parts(source, writer_name=writer, settings_overrides=overrides)
        parts = publish_parts(source, writer_name=writer, settings_overrides=overrides)
        for key in keys:
            self.assertEqual(parts[key], expected[key], key)

    def test_html5(self) -> None:
        if docutils.__version_info__ < (0, 23):
            self.skipTest("needs docutils 0.23")
        keys = ["body", "html_body", "fragment", "title", "subtitle", "docinfo", "html_title", "body_pre_docinfo"]
        keys += ["encoding", "errors", "version", "html_prolog", "stylesheet", "body_prefix", "body_suffix"]
        self.assertSameParts("html5", SAMPLE, QUIET, keys)
        self.assertSameParts("html5", SAMPLE, {**QUIET, "initial_header_level": 3, "doctitle_xform": False}, keys)

    def test_writers_rstx_does_not_have(self) -> None:
        # docutils writes the tree rstx parsed.
        # (Without footnotes: docutils' LaTeX writer turns on the parser's
        # trim_footnote_reference_space, which rstx does not have.)
        latex = SAMPLE.replace(" with a footnote [#]_", "").replace(".. [#] The note.\n\n", "")
        self.assertSameParts("latex", latex, QUIET, ["body", "title"])
        self.assertSameParts("html4", SAMPLE, QUIET, ["body", "html_body"])
        # Settings rstx's writer does not take, and math as MathML.
        overrides = {**QUIET, "embed_stylesheet": False, "stylesheet_path": "a.css", "table_style": "booktabs"}
        self.assertSameParts("html5", SAMPLE, overrides, ["stylesheet", "body"])
        self.assertSameParts("html5", "Math :math:`a^2`.\n", QUIET, ["body"])
        self.assertSameParts("html5", "Math :math:`a^2`.\n", {**QUIET, "math_output": "LaTeX"}, ["body"])

    def test_pseudoxml(self) -> None:
        if docutils.__version_info__ < (0, 23):
            self.skipTest("needs docutils 0.23")
        self.assertSameParts("pseudoxml", SAMPLE, QUIET, ["whole", "encoding", "errors", "version"])
        self.assertEqual(publish_parts("*x*\n")["whole"], core.publish_parts("*x*\n")["whole"])

    def test_reporting(self) -> None:
        stream = io.StringIO()
        publish_parts("*oops\n", writer_name="html5", settings_overrides={"warning_stream": stream})
        self.assertEqual(
            stream.getvalue(), "<string>:1: (WARNING/2) Inline emphasis start-string without end-string.\n"
        )
        stream = io.StringIO()
        publish_parts("*oops\n", source_path="a.rst", settings_overrides={"warning_stream": stream, "report_level": 3})
        self.assertEqual(stream.getvalue(), "")
        with self.assertRaises(utils.SystemMessage) as raised:
            publish_parts("*oops\n", settings_overrides={"warning_stream": False, "halt_level": 2})
        self.assertEqual(raised.exception.level, 2)
        self.assertIn("(WARNING/2) Inline emphasis", str(raised.exception))

    def test_unsupported_settings(self) -> None:
        with self.assertWarns(UnsupportedSettingWarning):
            publish_parts("PEP 8\n", settings_overrides={"pep_references": True})


if __name__ == "__main__":
    unittest.main()
