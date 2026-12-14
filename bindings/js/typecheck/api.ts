// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// Not run, but type-checked (npm run typecheck): the API as TypeScript code
// uses it, against the package's declarations.
import { parse, convert, version, type Node, type Element, type HtmlParts, type ExtensionFunction, type Diagnostic } from "@rstx/rstx";

const v: string = version;
const html: string = convert("Hi\n", "html");
const shout: ExtensionFunction = (cx) => {
  const id = cx.createElement("literal");
  cx.appendText(id, cx.text.toUpperCase());
  return [id];
};
const keep: ExtensionFunction = () => {};
using doc = parse("Hi :shout:`x`\n", {
  reportLevel: 1,
  tags: "html",
  extensions: { roles: { shout, keep }, directives: { d: { run: shout, requiredArguments: 1, hasContent: true } } },
});
function text(node: Node): string {
  if (node.type === "text" && "value" in node) return node.value;
  return (node as Element).children.map(text).join("");
}
const all: string = text(doc.root);
const parts: HtmlParts = doc.htmlParts({ contentsTitleBacklink: false });
const body: string = parts.htmlBody;
const d: Diagnostic | undefined = doc.diagnostics[0];
const severity: "debug" | "info" | "warning" | "error" | "severe" | undefined = d?.severity;
const source: string = doc.source;
export const used = [v, html, all, body, severity, source];
