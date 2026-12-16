# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests of the Python package, which run the C ABI end to end.

Run with the library built by cargo-c:
RSTX_LIBRARY=.../librstx.so python -m unittest discover bindings/python/tests
(pytest runs them too).
"""

import ctypes
import ctypes.util
import datetime
import doctest
import gc
import json
import os
import pathlib
import sys
import sysconfig
import tempfile
import threading
import typing
import unittest
import unittest.mock

import rstx
from rstx import _ffi


class ConvertTest(unittest.TestCase):
    def test_one_call_conversions(self) -> None:
        self.assertEqual(rstx.to_html("Hi *there*\n"), "<main>\n<p>Hi <em>there</em></p>\n</main>\n")
        self.assertEqual(rstx.to_markdown("Hi *there*\n"), "Hi *there*\n")
        self.assertEqual(rstx.to_text("Hi *there*\n"), "Hi there\n")
        self.assertRegex(rstx.library_version(), r"^\d+\.\d+\.\d+$")
        with self.assertRaisesRegex(ValueError, "unknown format 'html-parts'"):
            rstx.parse("x\n").render("html-parts")  # type: ignore[call-overload]
        self.assertTrue(issubclass(rstx.FileNotAllowedError, PermissionError))
        tree = json.loads(rstx.to_json("Hi\n"))
        self.assertEqual(tree["schema_version"], 1)
        self.assertEqual(tree["document"]["children"][0]["type"], "paragraph")
        self.assertIn("<paragraph>", rstx.convert(b"Hi\n", "pseudoxml"))
        self.assertTrue(rstx.convert("Hi\n", "xml").endswith("<paragraph>Hi</paragraph></document>"))
        indented = rstx.parse("Hi\n").render("xml", xml_indents=True)
        self.assertTrue(indented.endswith("\n    <paragraph>Hi</paragraph>\n</document>\n"))
        page = rstx.convert("Name\n====\n\nSee https://example.org.\n", "man")
        self.assertIn('.TH "Name"', page)
        self.assertIn("\\%<https://\\:example\\:.org>", page)
        page = rstx.parse("See https://example.org.\n").render("man", man_macro_references=True)
        self.assertIn(".UR \\%https://\\:example\\:.org\n", page)
        src = "Title\n=====\n\n.. contents::\n\nSection\n-------\n\nText [Knuth84]_.\n"
        latex = rstx.convert(src, "latex")
        self.assertTrue(latex.startswith("\\documentclass[a4paper]{article}\n"))
        self.assertIn("\n\\tableofcontents\n", latex)
        doc = rstx.parse(src, citations_by_writer=True)
        latex = doc.render("xetex", latex_documentclass="report", latex_bibtex=["alpha", "refs"])
        self.assertTrue(latex.startswith("\\documentclass[a4paper]{report}\n"))
        self.assertIn("\\usepackage{fontspec}", latex)
        self.assertIn("\\cite{Knuth84}", latex)
        self.assertIn("\\bibliographystyle{alpha}\n\\bibliography{refs}", latex)
        self.assertTrue(rstx.convert("Hi *there*\n", "typst").endswith("\nHi #emph[there]\n"))
        self.assertEqual(rstx.parse("Hi\n").render("typst", typst_preamble=False), "Hi\n")
        self.assertIn("<para>Hi</para>", rstx.convert("Hi\n", "docbook"))
        package = rstx.convert("Hi\n", "odt")
        self.assertIsInstance(package, bytes)
        self.assertTrue(package.startswith(b"PK\x03\x04"))
        package = rstx.parse("Hi\n\n.. comment\n").render("odt", odt_creator="Me", odt_date=0)
        self.assertIn(b"<dc:creator>Me</dc:creator><text:p>comment", package)

    def test_formats_have_numbers(self) -> None:
        self.assertEqual(set(rstx._FORMATS), set(typing.get_args(rstx.Format)))

    def test_unknown_format(self) -> None:
        with self.assertRaises(ValueError):
            rstx.convert("Hi\n", "pdf")  # type: ignore[call-overload]

    def test_safe_by_default(self) -> None:
        html = rstx.to_html("`x <javascript:alert(1)>`_\n\n.. raw:: html\n\n   <script>x</script>\n")
        self.assertNotIn("javascript:", html.replace("alert", ""))
        self.assertNotIn("<script>", html)

    def test_invalid_input(self) -> None:
        with self.assertRaises(rstx.InputError) as raised:
            rstx.parse(b"ok\xff")
        self.assertIsInstance(raised.exception, ValueError)
        self.assertIsInstance(raised.exception, rstx.Error)
        self.assertEqual(raised.exception.status, 3)
        self.assertIn("UTF-8", str(raised.exception))
        self.assertEqual(rstx.parse(b"ok\xff", lossy_utf8=True).root.astext(), "ok\ufffd")
        with self.assertRaises(rstx.InputError):
            rstx.parse("x" * 100, max_input_bytes=10)


class DocumentTest(unittest.TestCase):
    def test_tree(self) -> None:
        doc = rstx.parse("Title\n=====\n\n.. _target:\n\nSome *text*.\n")
        root = doc.root
        self.assertEqual(root.tagname, "document")
        self.assertEqual(root["title"], "Title")
        title, target, para = root.children
        self.assertEqual(title.astext(), "Title")
        self.assertEqual(target["refid"], "target")
        self.assertEqual(para["ids"], ["target"])
        self.assertEqual(para["classes"], [])
        self.assertIsNone(para.get("refuri"))
        self.assertEqual([n.tagname for n in para.children], ["#text", "emphasis", "#text"])
        self.assertEqual(para.children[0].text, "Some ")
        self.assertTrue(para.children[0].is_text)
        self.assertEqual(para.parent, root)
        self.assertEqual(para.line, 6)
        start, end = para.span
        self.assertEqual(doc.source[start:end], "Some *text*.")

    def test_serialized_tree_matches_node_calls(self) -> None:
        # Nodes read the tree that rstx_document_serialize exports; the C
        # API's functions for single nodes must agree with it.
        src = (
            "Title\n=====\n\n:Author: Me\n\n3. *one* [#]_\n\n.. [#] Note.\n\n"
            ".. image:: a.png\n   :width: 10\n\n.. math::\n   :label:\n\n   x\n\n"
            "Text with :py:func:`f` and ``code``.\n"
        )
        doc = rstx.parse(src, dialect="sphinx")
        handle, lib = doc._handle, _ffi.lib
        nodes = list(doc.root.iter())
        self.assertGreater(len(nodes), 20)
        kinds = set()
        for node in nodes:
            out = ctypes.c_uint32()
            for function, related in (
                (lib.rstx_node_parent, node.parent),
                (lib.rstx_node_first_child, node.first_child),
                (lib.rstx_node_next_sibling, node.next_sibling),
            ):
                self.assertEqual(function(handle, node.id, ctypes.byref(out)), _ffi.OK)
                self.assertEqual(out.value, _ffi.NO_NODE if related is None else related.id)
            kind = ctypes.c_int32()
            lib.rstx_node_kind(handle, node.id, ctypes.byref(kind))
            self.assertEqual(kind.value, node._kind)
            start, end, line, column = (ctypes.c_size_t() for _ in range(4))
            lib.rstx_node_span(handle, node.id, *(ctypes.byref(v) for v in (start, end, line, column)))
            self.assertEqual((start.value, end.value), node.span)
            self.assertEqual(line.value, node.line)
            ptr, length = ctypes.c_void_p(), ctypes.c_size_t()
            if lib.rstx_node_text(handle, node.id, ctypes.byref(ptr), ctypes.byref(length)) == _ffi.OK:
                self.assertEqual(ctypes.string_at(ptr.value or 0, length.value).decode(), node.text)
            else:
                self.assertIsNone(node.text)
            count = ctypes.c_size_t()
            lib.rstx_node_attr_count(handle, node.id, ctypes.byref(count))
            # The attributes as the library has them, without the empty lists
            # that ``attributes`` adds as docutils does.
            tree, record = node._record()
            stored = {a.name: a.value for a in tree.attributes(record)}
            self.assertEqual(count.value, len(stored))
            for index, (name, value) in enumerate(stored.items()):
                attr_type = ctypes.c_int32()
                lib.rstx_node_attr(
                    handle, node.id, index, ctypes.byref(ptr), ctypes.byref(length), ctypes.byref(attr_type)
                )
                self.assertEqual(ctypes.string_at(ptr.value or 0, length.value).decode(), name)
                kinds.add(attr_type.value)
                if attr_type.value in (_ffi.ATTR_INT, _ffi.ATTR_BOOL):
                    number = ctypes.c_int64()
                    lib.rstx_node_attr_int(handle, node.id, index, ctypes.byref(number))
                    self.assertEqual(number.value, value)
                elif attr_type.value == _ffi.ATTR_STRING:
                    lib.rstx_node_attr_string(handle, node.id, index, ctypes.byref(ptr), ctypes.byref(length))
                    self.assertEqual(ctypes.string_at(ptr.value or 0, length.value).decode(), value)
                elif attr_type.value == _ffi.ATTR_NONE:
                    self.assertIsNone(value)
                else:
                    self.assertIsInstance(value, list)
        self.assertEqual(kinds, {_ffi.ATTR_STRING, _ffi.ATTR_LIST, _ffi.ATTR_INT, _ffi.ATTR_BOOL, _ffi.ATTR_NONE})
        self.assertEqual([n.tagname for n in nodes[:3]], ["document", "title", "#text"])
        self.assertEqual(doc.root.astext(), "".join(n.text or "" for n in nodes))

    def test_nodes_are_containers(self) -> None:
        doc = rstx.parse("A `b <https://b.org>`_ and *c*.\n\n- one\n- two\n")
        para, bullets = doc.root
        self.assertEqual(len(doc.root), 2)
        self.assertEqual(len(bullets), 2)
        self.assertEqual(
            [child.tagname for child in para], ["#text", "reference", "target", "#text", "emphasis", "#text"]
        )
        self.assertEqual(para[1]["refuri"], "https://b.org")
        self.assertEqual(para[-2].astext(), "c")
        self.assertEqual([n.tagname for n in para[1:3]], ["reference", "target"])
        self.assertIn("refuri", para[1])
        self.assertNotIn("refid", para[1])
        self.assertIn(para[1], para)
        self.assertNotIn(bullets[0], para)
        self.assertTrue(para[0][:] == [] and para[0])
        with self.assertRaises(IndexError):
            para[7]
        with self.assertRaises(KeyError):
            para["refuri"]
        # Every element has docutils' five lists, as in docutils.
        self.assertEqual(para["ids"], [])
        self.assertIn("ids", para)
        self.assertEqual(list(para.attributes), ["ids", "classes", "names", "dupnames", "backrefs"])
        self.assertEqual(list(para[1].attributes)[:6], ["ids", "classes", "names", "dupnames", "backrefs", "name"])
        self.assertNotIn("ids", para[0])
        self.assertEqual(para[0].attributes, {})
        self.assertEqual([n["refuri"] for n in doc.root.iter("reference")], ["https://b.org"])
        self.assertEqual([n.astext() for n in bullets.iter("list_item")], ["one", "two"])
        self.assertEqual("".join(bullets.itertext()), "onetwo")
        self.assertEqual(next(para.iter("#text")).text, "A ")
        with self.assertRaises(ValueError):
            list(para.iter("no_such_kind"))
        self.assertEqual(para.span, rstx.Span(0, 31))
        self.assertEqual(doc.source[slice(*para.span)], "A `b <https://b.org>`_ and *c*.")

    def test_target_names(self) -> None:
        doc = rstx.parse(".. _a:\n\nSection\n=======\n\nText\n-----\n\n`Text`_\n\nText\n----\n")
        self.assertEqual(
            doc.target_names,
            [
                rstx.TargetName("a", True, "a"),
                rstx.TargetName("section", False, "section"),
                rstx.TargetName("text", False, None),
            ],
        )

    def test_nodes_keep_the_document_alive(self) -> None:
        node = rstx.parse("Some text.\n").root.children[0]
        gc.collect()
        self.assertEqual(node.astext(), "Some text.")

    def test_close(self) -> None:
        with rstx.parse("Hi\n") as doc:
            node = doc.root
            self.assertEqual(node.tagname, "document")
            self.assertFalse(doc.closed)
        self.assertTrue(doc.closed)
        with self.assertRaises(ValueError):
            _ = node.tagname
        with self.assertRaises(ValueError):
            _ = doc.root

    def test_diagnostics(self) -> None:
        doc = rstx.parse("*oops\n")
        (d,) = doc.diagnostics
        self.assertEqual((d.level, d.line, d.source), (rstx.Level.WARNING, 1, None))
        self.assertIs(d.level, rstx.Level.WARNING)
        self.assertEqual(d.message, "Inline emphasis start-string without end-string.")

    def test_options(self) -> None:
        doc = rstx.parse('"Hallo"\n\n.. note:: x\n', language_code="de", smart_quotes=True)
        html = doc.render()
        self.assertIn("„Hallo“", html)
        self.assertIn("Bemerkung", html)
        with self.assertRaisesRegex(TypeError, r"^parse\(\) got an unexpected keyword argument 'no_such_option'$"):
            rstx.parse("x\n", no_such_option=1)  # type: ignore[call-arg]
        with self.assertRaisesRegex(TypeError, r"^parse\(\) argument 'tab_width': expected an int, got str$"):
            rstx.parse("x\n", tab_width="8")  # type: ignore[arg-type]
        with self.assertRaisesRegex(ValueError, r"^parse\(\) argument 'report_level': "):
            rstx.parse("x\n", report_level=9)
        sphinx = rstx.parse(".. versionadded:: 1.0\n", dialect="sphinx")
        self.assertIn("Added in version 1.0.", sphinx.render())
        with self.assertRaisesRegex(ValueError, r"^parse\(\) argument 'dialect': expected one of 'docutils', 'sphinx'"):
            rstx.parse("x\n", dialect="markdown")  # type: ignore[arg-type]
        when = datetime.datetime(2026, 12, 7, 12, tzinfo=datetime.UTC)
        dated = rstx.parse(".. |d| date:: %Y-%m-%d %H\n\n|d|\n", date=when).root.children[-1].astext()
        self.assertEqual(dated, "2026-12-07 12")
        self.assertEqual(rstx.parse(".. |d| date:: %Y\n\n|d|\n", date=0).root.children[-1].astext(), "1970")
        sphinx_html = rstx.parse("Use ``x``.\n").render(flavor="sphinx")
        self.assertIn('<code class="docutils literal notranslate"><span class="pre">x</span></code>', sphinx_html)
        mathml = rstx.parse(":math:`x^2`\n").render(math_output="mathml")
        self.assertIn("<msup>", mathml)
        with self.assertRaisesRegex(ValueError, "'math_output' and 'mathjax_url' cannot both be given"):
            rstx.parse(":math:`x^2`\n").render(math_output="mathml", mathjax_url="https://example.org/m.js")
        qt_html = rstx.parse(".. note:: N\n").render(profile="qt")
        self.assertIn('<table class="admonition note"', qt_html)
        tagged = rstx.parse(".. only:: draft\n\n   Draft.\n", dialect="sphinx", tags=["html", "draft"])
        self.assertIn("Draft.", tagged.render())
        untagged = rstx.parse(".. only:: draft\n\n   Draft.\n", dialect="sphinx", tags=[])
        self.assertNotIn("Draft.", untagged.render())
        self.assertNotIn('class="system-message"', rstx.parse("A `b\n", dialect="sphinx").render())
        self.assertIn('class="system-message"', rstx.parse("A `b\n", dialect="sphinx", keep_warnings=True).render())

    def test_xrefs(self) -> None:
        asked = []

        def xrefs(domain: str, kind: str, target: str, title: "str | None") -> "str | tuple[str, str] | None":
            asked.append((domain, kind, target, title))
            if target == "elsewhere":
                return ("other.html#elsewhere", "Elsewhere")
            if target == "pkg.f":
                return "api.html#pkg.f"
            return None

        src = ":ref:`elsewhere`, :ref:`Mine <elsewhere>`, :func:`pkg.f`, :ref:`missing`\n"
        doc = rstx.parse(src, dialect="sphinx", xrefs=xrefs)
        html = doc.render()
        self.assertIn('href="other.html#elsewhere"', html)
        self.assertIn(">Elsewhere<", html)
        self.assertIn(">Mine<", html)
        self.assertIn('href="api.html#pkg.f"', html)
        self.assertEqual(
            asked,
            [
                ("std", "ref", "elsewhere", None),
                ("std", "ref", "elsewhere", "Mine"),
                ("py", "func", "pkg.f", None),
                ("std", "ref", "missing", None),
            ],
        )
        self.assertEqual([d.message for d in doc.diagnostics], ["undefined label: 'missing'"])

    def test_xref_exceptions_are_raised_by_parse(self) -> None:
        asked = []

        def xrefs(domain: str, kind: str, target: str, title: "str | None") -> None:
            asked.append(target)
            raise LookupError(f"no index for {target}")

        with self.assertRaisesRegex(LookupError, "^no index for one$"):
            rstx.parse(":ref:`one` and :ref:`two`\n", dialect="sphinx", xrefs=xrefs)
        # The library's other calls of the resolver failed without it.
        self.assertEqual(asked, ["one"])

    def test_node_limit(self) -> None:
        # A table of contents for each of many sections: far more nodes
        # than the input has bytes.
        src = "".join(f"S{i}\n{'=' * 8}\n\n.. contents::\n\n" for i in range(300))
        doc = rstx.parse(src)
        self.assertIn("node limit", doc.diagnostics[-1].message)
        doc = rstx.parse(src, max_nodes_per_input_byte=0)
        self.assertNotIn("node limit", " ".join(d.message for d in doc.diagnostics))

    def test_html_parts(self) -> None:
        doc = rstx.parse("Title\n=====\n\nSome *text*.\n")
        parts = doc.html_parts(initial_header_level=3)
        self.assertEqual(parts["title"], "Title")
        self.assertEqual(parts["body"], "<p>Some <em>text</em>.</p>\n")
        self.assertEqual(parts["whole"], doc.render("html-page", initial_header_level=3))
        self.assertTrue(parts["html_body"].startswith('<main id="title">\n<h1 class="title">Title</h1>'))

    def test_render_options(self) -> None:
        doc = rstx.parse("Title\n=====\n\nIntro.\n\nSection\n-------\n\nText.\n")
        page = doc.render("html-page", initial_header_level=3, stylesheet_links=["a.css"])
        self.assertIn("<h3>Section</h3>", page)
        self.assertIn('href="a.css"', page)
        with self.assertRaises(TypeError):
            doc.render(no_such_option=1)  # type: ignore[call-overload]
        self.assertIn("```{note}", rstx.parse(".. note:: x\n").render("myst"))


class FilesTest(unittest.TestCase):
    def test_reader(self) -> None:
        requests = []

        def files(path: str, directive: str) -> str:
            requests.append((path, directive))
            if path == "part.rst":
                return "Included *text*.\n"
            if path == "secret.rst":
                raise rstx.FileNotAllowedError()
            raise FileNotFoundError(path)

        src = ".. include:: part.rst\n\n.. include:: missing.rst\n\n.. include:: secret.rst\n"
        tree = rstx.parse(src, files=files).render("pseudoxml")
        self.assertIn("<emphasis>", tree)
        self.assertIn("No such file or directory: 'missing.rst'", tree)
        self.assertIn("Access not allowed: 'secret.rst'", tree)
        self.assertEqual(requests[0], ("part.rst", "include"))

    def test_reader_errors_do_not_escape(self) -> None:
        def files(path: str, directive: str) -> str:
            raise RuntimeError("disk on fire")

        tree = rstx.parse(".. include:: x.rst\n", files=files).render("pseudoxml")
        self.assertIn("disk on fire", tree)

    def test_interrupts_in_readers_are_raised(self) -> None:
        def files(path: str, directive: str) -> str:
            raise KeyboardInterrupt

        with self.assertRaises(KeyboardInterrupt):
            rstx.parse(".. include:: x.rst\n", files=files)
        doc = rstx.parse(".. image:: dot.png\n")
        with self.assertRaises(KeyboardInterrupt):
            doc.render(embed_images=True, files=files)

    def test_embedded_images(self) -> None:
        requests: list[tuple[str, str]] = []

        def files(path: str, directive: str) -> bytes:
            requests.append((path, directive))
            if path == "dot.png":
                return b"\x89PNG"
            raise FileNotFoundError(path)

        doc = rstx.parse(".. image:: dot.png\n\n.. image:: gone.png\n")
        html = doc.render(embed_images=True, files=files)
        self.assertIn('<img alt="dot.png" src="data:image/png;base64,iVBORw==" />', html)
        message = "Cannot embed image &quot;gone.png&quot;:\n  [Errno 2] No such file or directory: 'gone.png'"
        self.assertIn(message, html)
        self.assertEqual(requests, [("dot.png", "image"), ("gone.png", "image")])
        self.assertIn("data:image/png", doc.html_parts(embed_images=True, files=files)["body"])
        # Without files, nothing is read.
        self.assertIn('src="dot.png"', doc.render(embed_images=True))

    def test_embedded_images_below_a_root(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            image = pathlib.Path(root, "dot.svg").resolve()
            image.write_text('<svg xmlns="http://www.w3.org/2000/svg"/>')
            doc = rstx.parse(f".. image:: {image.as_uri()}\n   :loading: embed\n")
            html = doc.render(file_root=root, safe=False)
        self.assertEqual(html, '<main>\n<svg xmlns="http://www.w3.org/2000/svg" />\n</main>\n')


class LoadTest(unittest.TestCase):
    def test_missing_function(self) -> None:
        # An older library of the same ABI revision lacks newer functions.
        extra: dict[str, tuple[str, list[str]]] = {"rstx_no_such_function": ("rstx_status", [])}
        message = r"^librstx \d+\.\d+\.\d+ has no function rstx_no_such_function: this package needs a newer"
        with unittest.mock.patch.dict(_ffi.FUNCTIONS, extra), self.assertRaisesRegex(ImportError, message):
            _ffi._load()

    def test_not_librstx(self) -> None:
        libc = ctypes.util.find_library("c")
        if libc is None:
            self.skipTest("no C library to load")
        with (
            unittest.mock.patch.dict(os.environ, {"RSTX_LIBRARY": libc}),
            self.assertRaisesRegex(ImportError, "is not librstx$"),
        ):
            _ffi._load()


class DoctestTest(unittest.TestCase):
    def test_module_docstring(self) -> None:
        failures, _ = doctest.testmod(rstx)
        self.assertEqual(failures, 0)


class ExtensionTest(unittest.TestCase):
    def test_directives_and_roles(self) -> None:
        ext = rstx.Extensions()

        @ext.directive("aside", optional_arguments=1, final_argument_whitespace=True, has_content=True)
        def aside(cx: rstx.ExtensionContext) -> list[int]:
            if cx.arguments == ["fail"]:
                raise rstx.ExtensionError("No aside.", level=2)
            box = cx.new_element("container")
            cx.add_class(box, "aside")
            if cx.option("kind") is not None:
                cx.set_attribute(box, "kind", cx.option("kind") or "")
            for title in cx.arguments:
                cx.parse_inline(box, title)
            cx.parse_content(box)
            return [box]

        @ext.role("shout")
        def shout(cx: rstx.ExtensionContext) -> list[int]:
            node = cx.new_element("literal")
            cx.append_text(node, cx.text.upper())
            return [node]

        @ext.role("broken")
        def broken(cx: rstx.ExtensionContext) -> list[int]:
            raise ValueError("oops")

        src = ".. aside:: A *title*\n   :kind: tip\n\n   Say :shout:`hi`.\n\n.. aside:: fail\n\n:broken:`x`\n"
        doc = rstx.parse(src, extensions=ext)
        tree = doc.render("pseudoxml")
        self.assertIn('<container classes="aside" kind="tip">', tree)
        self.assertIn("<emphasis>", tree)
        self.assertIn("HI", tree)
        messages = [d.message for d in doc.diagnostics]
        self.assertIn("No aside.", messages)
        self.assertIn("ValueError: oops", messages)

    def test_exits_in_extensions_are_raised(self) -> None:
        ext = rstx.Extensions()
        calls = []

        @ext.role("leave")
        def leave(cx: rstx.ExtensionContext) -> list[int]:
            calls.append(cx.text)
            raise SystemExit(3)

        with self.assertRaises(SystemExit) as raised:
            rstx.parse(":leave:`a` :leave:`b`\n", extensions=ext)
        self.assertEqual(raised.exception.code, 3)
        self.assertEqual(calls, ["a"])

    def test_contexts_are_valid_only_during_their_call(self) -> None:
        ext = rstx.Extensions()
        kept: list[rstx.ExtensionContext] = []

        @ext.role("keep")
        def keep(cx: rstx.ExtensionContext) -> list[int]:
            kept.append(cx)
            return []

        rstx.parse(":keep:`x`\n", extensions=ext)
        with self.assertRaisesRegex(RuntimeError, "after its call"):
            _ = kept[0].text

    def test_remaining_bytes(self) -> None:
        ext = rstx.Extensions()
        seen: list[int] = []

        @ext.directive("budget")
        def budget(cx: rstx.ExtensionContext) -> list[int]:
            seen.append(cx.remaining_bytes())
            return []

        @ext.role("budget")
        def budget_role(cx: rstx.ExtensionContext) -> list[int]:
            seen.append(cx.remaining_bytes())
            return []

        rstx.parse(".. budget::\n\n:budget:`x`\n", extensions=ext, max_nodes=1000)
        # At most 256 bytes for each of the 1000 nodes, less those made.
        self.assertEqual(len(seen), 2)
        for remaining in seen:
            self.assertGreater(remaining, 900 * 256)
            self.assertLessEqual(remaining, 1000 * 256)


class DefaultRoleTest(unittest.TestCase):
    def test_default_role(self) -> None:
        tree = rstx.parse("A `b`.\n", default_role="literal").render("pseudoxml")
        self.assertIn("<literal>", tree)


class DocstringTest(unittest.TestCase):
    def test_parse_docstring(self) -> None:
        text = "Sum.\n\n    Args:\n        a (int): The first.\n    Returns:\n        int: The sum.\n"
        doc = rstx.parse_docstring(text)
        html = doc.render()
        self.assertIn("Parameters", html)
        self.assertIn("The first.", html)
        # Positions point into the docstring.
        paragraphs = [n for n in doc.root.children if n.tagname == "paragraph"]
        self.assertTrue(paragraphs)
        start, end = paragraphs[0].span
        self.assertEqual(text[start:end], "Sum.")
        rest = rstx.parse_docstring("A `b`.", style="rest", dialect="docutils")
        self.assertIn("<title_reference>", rest.render("pseudoxml"))
        with self.assertRaises(ValueError):
            rstx.parse_docstring("x", style="markdown")  # type: ignore[arg-type]


class ThreadTest(unittest.TestCase):
    """Parsing, rendering and closing on several threads at once, as
    free-threaded Python runs them in parallel (and ctypes releases the GIL
    during calls on other builds)."""

    def setUp(self) -> None:
        # Switch threads often on builds with a GIL.
        interval = sys.getswitchinterval()
        sys.setswitchinterval(1e-6)
        self.addCleanup(sys.setswitchinterval, interval)

    @staticmethod
    def run_threads(count: int, target: typing.Callable[[int], None]) -> list[BaseException]:
        errors: list[BaseException] = []
        barrier = threading.Barrier(count)

        def run(n: int) -> None:
            barrier.wait()
            try:
                target(n)
            except BaseException as error:
                errors.append(error)

        threads = [threading.Thread(target=run, args=(n,)) for n in range(count)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        return errors

    def test_parses_with_shared_extensions(self) -> None:
        ext = rstx.Extensions()

        @ext.role("shout")
        def shout(cx: rstx.ExtensionContext) -> list[int]:
            node = cx.new_element("strong")
            cx.append_text(node, cx.text.upper())
            return [node]

        def parse(n: int) -> None:
            for i in range(50):
                with rstx.parse(f"Say :shout:`hi {n} {i}`.\n", extensions=ext) as doc:
                    html = doc.render("html")
                    self.assertIn(f"<strong>HI {n} {i}</strong>", html)
                    self.assertEqual(len(list(doc.root.iter("strong"))), 1)

        self.assertEqual(self.run_threads(8, parse), [])

    def test_shared_document(self) -> None:
        doc = rstx.parse("Title\n=====\n\n" + "A *paragraph*.\n\n" * 200)
        expected = doc.render("html")

        def render(_: int) -> None:
            for _ in range(20):
                self.assertEqual(doc.render("html"), expected)
                self.assertEqual(len(list(doc.root.iter("emphasis"))), 200)
                self.assertEqual(doc.diagnostics, [])

        self.assertEqual(self.run_threads(8, render), [])

    def test_close_while_other_threads_render(self) -> None:
        for _ in range(10):
            doc = rstx.parse("A *paragraph*.\n\n" * 500)
            started = threading.Event()

            def render(n: int, doc: rstx.Document = doc, started: threading.Event = started) -> None:
                if n == 0:
                    started.wait()
                    doc.close()
                    return
                try:
                    while True:
                        started.set()
                        self.assertTrue(doc.render("html").startswith("<main>"))
                except ValueError as error:
                    self.assertEqual(str(error), "the document is closed")

            self.assertEqual(self.run_threads(4, render), [])
            self.assertTrue(doc.closed)

    def test_node_kinds_looked_up_at_once(self) -> None:
        doc = rstx.parse("A *paragraph*.\n")

        def look_up(_: int) -> None:
            self.assertEqual(len(list(doc.root.iter("emphasis"))), 1)

        with unittest.mock.patch.object(rstx, "_KIND_NUMBERS", {}):
            self.assertEqual(self.run_threads(8, look_up), [])


class InterpreterTest(unittest.TestCase):
    """CI runs the tests with CPython's JIT and on free-threaded builds;
    these make sure that they really ran there."""

    @unittest.skipUnless(os.environ.get("RSTX_EXPECT_JIT"), "RSTX_EXPECT_JIT is not set")
    def test_jit_is_on(self) -> None:
        jit = getattr(sys, "_jit", None)
        self.assertTrue(jit is not None and jit.is_enabled(), "CPython's JIT is off")

    @unittest.skipUnless(sysconfig.get_config_var("Py_GIL_DISABLED"), "not a free-threaded build")
    def test_gil_stays_off(self) -> None:
        # Importing a module that does not support free threading would
        # have turned the GIL on.
        self.assertFalse(getattr(sys, "_is_gil_enabled", lambda: True)())


if __name__ == "__main__":
    unittest.main()
