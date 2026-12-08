// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

import assert from "node:assert/strict";
import { test } from "node:test";

import { parseDocstring } from "@rstx/rstx";

const google = `Fetch rows.

    Args:
        table (Table): The table.
        keys: The *keys*.

    Returns:
        dict: The rows.
    `;

/** The node and its descendants in document order. */
function* walk(node) {
  yield node;
  for (const child of node.children ?? []) yield* walk(child);
}

test("parseDocstring", () => {
  const doc = parseDocstring(google);
  const xml = doc.render("pseudoxml");
  for (const part of ["Parameters", "table", "Returns", "The rows.", "<emphasis>"]) {
    assert.ok(xml.includes(part), part);
  }
  // Positions point into the docstring.
  const emphasis = [...walk(doc.root)].find((n) => n.type === "emphasis");
  assert.equal(google.slice(emphasis.position.start.offset, emphasis.position.end.offset), "*keys*");
  assert.equal(doc.source, google);
});

test("docstring options", () => {
  assert.match(parseDocstring(google, { style: "rest" }).render("text"), /Args:/);
  const doc = parseDocstring("Summary.\n\nArgs:\n    x (Table): An x.\n\nSide Effects:\n    Many.\n", {
    useParam: false,
    preprocessTypes: true,
    typeAliases: { Table: "mod.Table" },
    customSections: ["Side Effects"],
    dialect: "docutils",
  });
  const xml = doc.render("pseudoxml");
  for (const part of ["mod.Table", "Side Effects", "Many."]) {
    assert.ok(xml.includes(part), part);
  }
  assert.throws(() => parseDocstring("x", { style: "javadoc" }), RangeError);
  assert.throws(() => parseDocstring("x", { customSections: [["a"]] }), TypeError);
  assert.throws(() => parseDocstring("x", { bogus: true }), { name: "TypeError", message: /unknown docstring option bogus/ });
});
