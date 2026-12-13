// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

import assert from "node:assert/strict";
import { test } from "node:test";

import { parse } from "@rstx/rstx";

const extensions = {
  directives: {
    aside: {
      requiredArguments: 1,
      finalArgumentWhitespace: true,
      hasContent: true,
      run(cx) {
        const box = cx.createElement("container");
        cx.addClass(box, "aside");
        const tone = cx.option("tone");
        if (tone !== undefined) cx.setAttribute(box, "tone", tone);
        const title = cx.createElement("paragraph");
        cx.parseInline(title, cx.arguments[0]);
        cx.appendChild(box, title);
        cx.parseContent(box);
        cx.addName(box);
        return [box];
      },
    },
  },
  roles: {
    shout(cx) {
      if (cx.text.length > 10) throw Object.assign(new Error("Too loud."), { level: 2 });
      const literal = cx.createElement("literal");
      cx.appendText(literal, `${cx.text.toUpperCase()} (${cx.name})`);
      return [literal];
    },
    broken() {
      null.x;
    },
    misuse(cx) {
      cx.parseContent(cx.createElement("inline"));
    },
    stray() {
      return [7];
    },
  },
};

test("directives and roles", () => {
  const src = ".. aside:: A *note*\n   :tone: calm\n   :name: the-aside\n\n   Say :shout:`hello`.\n";
  const xml = parse(src, { extensions }).render("pseudoxml");
  for (const part of ['<container classes="aside" ids="the-aside" names="the-aside" tone="calm">', "<emphasis>", "HELLO (shout)", "Say "]) {
    assert.ok(xml.includes(part), `${part} in\n${xml}`);
  }
});

test("functions see the bytes the document can still store", () => {
  const seen = [];
  const budget = (cx) => {
    seen.push(cx.remainingBytes);
    return [];
  };
  parse(".. budget::\n\n:budget:`x`\n", { extensions: { directives: { budget: { run: budget } }, roles: { budget } }, maxNodes: 1000 });
  // At most 256 bytes for each of the 1000 nodes, less those made.
  assert.equal(seen.length, 2);
  for (const remaining of seen) {
    assert.ok(remaining > 900 * 256 && remaining <= 1000 * 256, String(remaining));
  }
});

test("errors become system messages", () => {
  const cases = [
    [":shout:`much too loud`\n", 2, /^Too loud\.$/],
    [":broken:`x`\n", 3, /^TypeError: /],
    [":misuse:`x`\n", 3, /parseContent is for directives/],
    [":stray:`x`\n", 3, /not an element it made/],
  ];
  for (const [src, level, message] of cases) {
    const [d, ...rest] = parse(src, { extensions }).diagnostics;
    assert.equal(rest.length, 0, src);
    assert.equal(d.level, level, src);
    assert.match(d.message, message);
  }
});

test("context checks", () => {
  let error;
  parse(":check:`x`\n", {
    extensions: {
      roles: {
        check(cx) {
          try {
            cx.createElement("no_such_kind");
          } catch (e) {
            error = e;
          }
          return [];
        },
      },
    },
  });
  assert.ok(error instanceof RangeError);
  let kept;
  parse(":keep:`x`\n", { extensions: { roles: { keep: (cx) => void (kept = cx) } } });
  assert.throws(() => kept.createElement("inline"), { code: "ERR_INVALID_STATE" });
  assert.throws(() => kept.text, { code: "ERR_INVALID_STATE" });
  assert.throws(() => parse("x", { extensions: { roles: { a: 1 } } }), TypeError);
  assert.throws(() => parse("x", { extensions: { directives: { a: {} } } }), TypeError);
  assert.throws(() => parse("x", { extensions: { filters: {} } }), TypeError);
});

test("nested parses", () => {
  const inner = { roles: { inner: (cx) => [cx.createElement("inline")] } };
  const outer = {
    roles: {
      outer(cx) {
        const nested = parse(":inner:`x`\n", { extensions: inner });
        const node = cx.createElement("literal");
        cx.appendText(node, nested.root.children[0].children[0].type);
        return [node];
      },
    },
  };
  assert.match(parse(":outer:`x` and :outer:`y`\n", { extensions: outer }).render("text"), /inline and inline/);
});

test("directive descriptions are checked", () => {
  const run = () => [];
  const directive = (description) => ({ extensions: { directives: { d: { run, ...description } } } });
  assert.throws(() => parse("x", directive({ content: true })), { name: "TypeError", message: /unknown key content/ });
  assert.throws(() => parse("x", directive({ hasContent: "yes" })), { name: "TypeError", message: /hasContent must be a boolean/ });
  assert.throws(() => parse("x", directive({ requiredArguments: "1" })), { name: "TypeError", message: /must be a number/ });
  assert.throws(() => parse("x", directive({ requiredArguments: 1.5 })), RangeError);
});
