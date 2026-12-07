# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests of rstx.docutils_compat, which need docutils."""

import importlib.util
import pathlib
import unittest

import rstx

HAS_DOCUTILS = importlib.util.find_spec("docutils") is not None
CORPUS = pathlib.Path(__file__).resolve().parents[3] / "tests" / "corpus"

if HAS_DOCUTILS:
    import docutils
    from docutils import nodes

    from rstx.docutils_compat import publish_doctree, to_docutils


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
        refused = publish_doctree(".. raw:: html\n\n   <b>x</b>\n")
        self.assertEqual(refused.children[0].tagname, "system_message")


if __name__ == "__main__":
    unittest.main()
