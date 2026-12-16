// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

import assert from "node:assert/strict";
import { test } from "node:test";

import { Document, convert, convertBytes, parse, version } from "@rstx/rstx";

/** The node and its descendants in document order. */
function* walk(node) {
  yield node;
  for (const child of node.children ?? []) yield* walk(child);
}

const text = (node) => [...walk(node)].filter((n) => n.type === "text").map((n) => n.value).join("");

test("version", () => {
  assert.match(version, /^\d+\.\d+\.\d+/);
});

test("convert", () => {
  assert.equal(convert("Hello, *world*!\n"), "<main>\n<p>Hello, <em>world</em>!</p>\n</main>\n");
  assert.equal(convert("Hello, *world*!\n", "text"), "Hello, world!\n");
  assert.throws(() => convert("x", "docx"), RangeError);
  assert.ok(convert("Hello\n", "xml").endsWith("<paragraph>Hello</paragraph></document>"));
  assert.ok(convert("See https://example.org.\n", "man").includes("\\%<https://\\:example\\:.org>"));
});

test("tree", () => {
  const doc = parse("Ä Title\n=======\n\nSome *text* and `a link <https://example.org>`_.\n");
  assert.ok(doc instanceof Document);
  const root = doc.root;
  assert.equal(root.type, "document");
  assert.equal(root.attributes.title, "Ä Title");
  assert.deepEqual(root.attributes.ids, ["a-title"]);
  assert.equal(doc.root, root, "the tree is made once");

  const paragraph = root.children[1];
  assert.equal(paragraph.type, "paragraph");
  assert.equal(text(paragraph), "Some text and a link.");
  // Positions are UTF-16 offsets into the source, lines and columns 1-based.
  const { start, end } = paragraph.position;
  assert.deepEqual(start, { line: 4, column: 1, offset: 17 });
  assert.ok(doc.source.slice(start.offset, end.offset).startsWith("Some *text*"));

  const emphasis = paragraph.children.find((n) => n.type === "emphasis");
  assert.equal(doc.source.slice(emphasis.position.start.offset, emphasis.position.end.offset), "*text*");
  assert.deepEqual(emphasis.position.start, { line: 4, column: 6, offset: 22 });

  const reference = [...walk(root)].find((n) => n.type === "reference");
  assert.equal(reference.attributes.refuri, "https://example.org");
  assert.ok(Array.isArray(reference.children));
});

test("attribute values", () => {
  const doc = parse("3. three\n\n.. image:: a.png\n   :width: 20\n   :class: one two\n");
  const nodes = [...walk(doc.root)];
  assert.equal(nodes.find((n) => n.type === "enumerated_list").attributes.start, 3);
  const image = nodes.find((n) => n.type === "image");
  assert.deepEqual(image.attributes.classes, ["one", "two"]);
  assert.equal(image.attributes.width, "20");
});

test("diagnostics", () => {
  const doc = parse("Some *emphasis.\n\n.. unknown:: x\n", { reportLevel: 1 });
  const [first] = doc.diagnostics;
  assert.equal(first.level, 2);
  assert.equal(first.severity, "warning");
  assert.equal(first.line, 1);
  assert.match(first.message, /Inline emphasis/);
  assert.equal(first.position.start.offset, 5);
  assert.ok(doc.diagnostics.length >= 2);
});

test("options", () => {
  {
    const doc = parse('"Hello" -- |today|\n\n.. |today| date:: %Y\n', {
      smartQuotes: true,
      languageCode: "de",
      date: new Date(Date.UTC(2024, 4, 6)),
    });
    assert.match(text(doc.root), /„Hello“ – 2024/);
  }
  {
    const doc = parse(".. only:: html\n\n   HTML\n\n.. only:: latex\n\n   LaTeX\n", { dialect: "sphinx", tags: ["html"] });
    assert.equal(text(doc.root).trim(), "HTML");
  }
  for (const keepWarnings of [false, true]) {
    const html = parse("A `b\n", { dialect: "sphinx", keepWarnings }).render();
    assert.equal(html.includes('class="system-message"'), keepWarnings);
  }
  {
    const doc = parse(".. raw:: html\n\n   <b>x</b>\n", { rawEnabled: true });
    assert.match(doc.render(), /<b>x<\/b>/);
  }
});

test("option errors", () => {
  assert.throws(() => parse("x", { rawEnabeld: true }), { name: "TypeError", message: /unknown parse option rawEnabeld/ });
  assert.throws(() => parse("x", { rawEnabled: 1 }), TypeError);
  assert.throws(() => parse("x", { tabWidth: -1 }), RangeError);
  assert.throws(() => parse("x", { dialect: "markdown" }), RangeError);
  assert.throws(() => parse("x", "sphinx"), TypeError);
  assert.throws(() => parse(42), TypeError);
  const doc = parse("x\n", { rawEnabled: undefined });
  assert.throws(() => doc.render("html", { initialHeaderLevel: 9 }), RangeError);
  assert.throws(() => doc.render("html", { safe: "no" }), TypeError);
});

test("input errors", () => {
  assert.throws(() => parse(new Uint8Array([0x63, 0x61, 0x66, 0xe9])), {
    name: "TypeError",
    code: "ERR_ENCODING_INVALID_ENCODED_DATA",
  });
  const lossy = parse(new Uint8Array([0x63, 0x61, 0x66, 0xe9, 0x0a]), { lossyUtf8: true });
  assert.equal(lossy.source, "caf�\n");
  assert.throws(() => parse("x".repeat(100), { maxInputBytes: 10 }), { name: "RangeError", code: "ERR_INPUT_TOO_LARGE" });
});

test("render", () => {
  const doc = parse("Title\n=====\n\nText with :math:`x^2`.\n\nSection\n-------\n\nMore.\n");
  const html = doc.render("html", { initialHeaderLevel: 3, mathOutput: "mathml" });
  assert.match(html, /<h3/);
  assert.match(html, /<math/);
  assert.throws(() => doc.render("html", { mathOutput: "mathml", mathjaxUrl: "https://example.org/m.js" }), {
    name: "TypeError",
    code: "ERR_INCOMPATIBLE_OPTION_PAIR",
  });
  const page = doc.render("html-page", { stylesheetLinks: ["a.css", "b.css"] });
  assert.match(page, /href="a\.css"/);
  assert.match(page, /href="b\.css"/);
  const parts = doc.htmlParts();
  assert.match(parts.htmlBody, /^<main/);
  assert.deepEqual(Object.keys(parts), [
    "whole", "headPrefix", "head", "stylesheet", "bodyPrefix", "bodyPreDocinfo", "bodySuffix", "htmlBody", "body",
    "htmlTitle", "htmlSubtitle", "title", "subtitle", "docinfo", "header", "footer", "meta",
  ]);
  assert.equal(parts.title, "Title");
  assert.match(parts.body, /More\./);
  assert.match(doc.render("markdown"), /^# Title/);
  assert.equal(JSON.parse(doc.render("json")).schema_version, 1);
  assert.match(doc.render("xml", { xmlIndents: true }), /\n {4}<section ids="section" names="section">\n/);
  assert.match(doc.render("man", { manMacroReferences: true }), /^\.SH Section$/m);
});

test("LaTeX", () => {
  const src = "Title\n=====\n\n.. contents::\n\nSection\n-------\n\nText [Knuth84]_.\n";
  const latex = convert(src, "latex");
  assert.ok(latex.startsWith("\\documentclass[a4paper]{article}\n"), latex);
  assert.ok(latex.includes("\n\\tableofcontents\n"), latex);
  const doc = parse(src, { citationsByWriter: true });
  const xetex = doc.render("xetex", { latexDocumentClass: "report", latexBibtex: ["alpha", "refs"] });
  assert.ok(xetex.startsWith("\\documentclass[a4paper]{report}\n"), xetex);
  assert.ok(xetex.includes("\\cite{Knuth84}"), xetex);
  assert.ok(xetex.includes("\\bibliographystyle{alpha}\n\\bibliography{refs}"), xetex);
});

test("Typst", () => {
  assert.equal(parse("Hi *there*\n").render("typst", { typstPreamble: false }), "Hi #emph[there]\n");
  assert.ok(convert("Hi\n", "typst").startsWith("// The functions"));
  assert.ok(convert("Hi\n", "docbook").includes("<para>Hi</para>"));
});

test("ODT", () => {
  const pkg = convertBytes("Hi\n", "odt");
  assert.ok(pkg instanceof Uint8Array);
  assert.deepEqual([...pkg.subarray(0, 4)], [0x50, 0x4b, 3, 4]);
  assert.throws(() => convert("Hi\n", "odt"), RangeError);
  const doc = parse("Hi\n\n.. comment\n");
  const bytes = doc.renderBytes("odt", { odtCreator: "Me", odtDate: 0 });
  assert.ok(new TextDecoder().decode(bytes).includes("<dc:creator>Me</dc:creator><text:p>comment"));
  assert.equal(new TextDecoder().decode(doc.renderBytes("text")), "Hi\n");
});

test("Symbol.dispose frees", () => {
  const doc = parse("Text\n");
  doc[Symbol.dispose]();
  assert.throws(() => doc.render());
});

test("free", () => {
  const doc = parse("Text\n");
  const root = doc.root;
  doc.free();
  assert.equal(root.children[0].type, "paragraph", "the tree outlives the document");
  assert.throws(() => doc.render());
});
