// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { parse } from "@rstx/rstx";

const messages = (doc) => doc.diagnostics.map((d) => d.message).join("\n");
const text = (node) => (node.type === "#text" ? node.value : (node.children ?? []).map(text).join(""));

test("files", () => {
  const files = { "part.rst": "Included *text*.\n", "data.csv": new TextEncoder().encode("a,b\n1,2\n") };
  const asked = [];
  const doc = parse(".. include:: part.rst\n\n.. csv-table::\n   :file: data.csv\n\n.. include:: missing.rst\n", {
    files: (path, directive) => {
      asked.push([path, directive]);
      return files[path] ?? null;
    },
  });
  assert.deepEqual(asked, [["part.rst", "include"], ["data.csv", "csv-table"], ["missing.rst", "include"]]);
  assert.match(text(doc.root), /Included text\./);
  assert.match(text(doc.root), /12/);
  assert.match(messages(doc), /No such file or directory: 'missing.rst'/);

  // Without a function, or with file insertion off, nothing is read.
  assert.match(messages(parse(".. include:: part.rst\n")), /disabled/);
  const off = parse(".. include:: part.rst\n", { files: () => "x", fileInsertionEnabled: false });
  assert.match(messages(off), /disabled/);
});

test("files with node:fs", () => {
  const dir = mkdtempSync(join(tmpdir(), "rstx-"));
  writeFileSync(join(dir, "part.rst"), "From the disk.\n");
  const files = (path) => readFileSync(join(dir, path));
  const doc = parse(".. include:: part.rst\n\n.. include:: missing.rst\n", { files });
  assert.match(text(doc.root), /From the disk\./);
  assert.match(messages(doc), /\[Errno 2\] No such file or directory: 'missing.rst'/);
});

test("file errors", () => {
  const cases = [
    [() => { throw Object.assign(new Error("denied"), { code: "EACCES" }); }, /Permission denied/],
    [() => { throw Object.assign(new Error("no"), { code: "ERR_ACCESS_DENIED" }); }, /not allowed/],
    [() => { throw new Error("the disk is on fire"); }, /the disk is on fire/],
    [() => 42, /neither a string nor a Uint8Array/],
    [() => "x".repeat(10000), /exceeds the input size limit/],
  ];
  for (const [files, message] of cases) {
    assert.match(messages(parse(".. include:: x.rst\n", { files, maxInputBytes: 5000 })), message);
  }
  assert.throws(() => parse("x", { files: "dir" }), TypeError);
});

test("embedded images", () => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"/>';
  const doc = parse(".. image:: img/a.svg\n");
  const html = doc.render("html", { embedImages: true, safe: false, files: (path) => (path === "img/a.svg" ? svg : null) });
  assert.match(html, /<svg/);
  assert.doesNotMatch(doc.render("html", { embedImages: true }), /<svg/);
  assert.match(doc.htmlParts({ embedImages: true, safe: false, files: () => svg }).body, /<svg/);
});

test("xrefs", () => {
  const asked = [];
  const xrefs = (ref) => {
    asked.push(ref);
    if (ref.kind === "doc") return { uri: `${ref.target}.html`, title: "The Guide" };
    if (ref.kind === "func") return `api.html#${ref.target}`;
    return null;
  };
  const doc = parse("See :doc:`guide`, :doc:`Mine <other>`, :py:func:`spam.eggs` and :ref:`nowhere`.\n", {
    dialect: "sphinx",
    xrefs,
  });
  assert.deepEqual(asked, [
    { domain: "std", kind: "doc", target: "guide" },
    { domain: "std", kind: "doc", target: "other", title: "Mine" },
    { domain: "py", kind: "func", target: "spam.eggs" },
    { domain: "std", kind: "ref", target: "nowhere" },
  ]);
  const html = doc.render();
  for (const part of ['href="guide.html"', "The Guide", 'href="other.html"', "Mine", 'href="api.html#spam.eggs"']) {
    assert.ok(html.includes(part), part);
  }
});

test("xrefs that throw", () => {
  const boom = new Error("resolver");
  assert.throws(() => parse(":doc:`a`\n", { dialect: "sphinx", xrefs: () => { throw boom; } }), (e) => e === boom);
  assert.throws(() => parse(":doc:`a`\n", { dialect: "sphinx", xrefs: () => ({ url: "a" }) }), TypeError);
});
