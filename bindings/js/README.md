# rstx for JavaScript

`@rstx/rstx` on npm.

Fast, safe reStructuredText parsing and conversion in WebAssembly: the JavaScript package of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown (GitHub Flavored Markdown, CommonMark or MyST), LaTeX, Typst, DocBook, OpenDocument text, manual pages, plain text, JSON, docutils' XML and pseudo-XML. It also reads a single-document subset of Sphinx. It runs in browsers, Node.js (22 or later), Deno and bundlers, without native code.

```js
import { convert, parse } from "@rstx/rstx";

const html = convert("Hello, *world*!\n");            // the body of a page
const markdown = convert("Hello, *world*!\n", "markdown");

using doc = parse(text, { languageCode: "de", smartQuotes: true });
for (const d of doc.diagnostics) {
  console.log(d.line, d.message);
}
const page = doc.render("html-page", { initialHeaderLevel: 2 });
```

`parse` takes a string or UTF-8 bytes (a `Uint8Array`) and options with camelCase keys (`rawEnabled`, `reportLevel`, `dialect: "sphinx"` for the single-document Sphinx subset, `tags`, the `max*` limits, ...); `render` takes a format (`"html"`, `"html-page"`, `"json"`, `"markdown"`, `"commonmark"`, `"myst"`, `"text"`, `"pseudoxml"`, `"xml"`, `"man"`, `"latex"`, `"xetex"`, `"typst"` or `"docbook"`; `renderBytes` and `convertBytes` also take `"odt"` and return a `Uint8Array`) and writer options (`safe`, `initialHeaderLevel`, `mathOutput: "mathml"`, `flavor: "sphinx"`, `xmlIndents`, `manMacroReferences`, `latexDocumentClass`, ...). The package has TypeScript types for all of them. Unknown options and values of the wrong type throw a `TypeError`, values out of range a `RangeError`, and input the parser refuses a `RangeError` with the `code` `ERR_INPUT_TOO_LARGE` (larger than `maxInputBytes`) or a `TypeError` with the `code` `ERR_ENCODING_INVALID_ENCODED_DATA` (bytes that are not UTF-8), as Node.js's errors carry codes. Problems in the document itself are no errors: they are system messages in the tree and `diagnostics`, whose entries have docutils' `level` (0 to 4), its name as `severity` (`"warning"`, ...), a `message`, a `position`, and the `line` docutils reports and the `file` it is in, if known. `htmlParts()` gives the parts of an HTML page as docutils' `publish_parts` does, with camelCase names (`htmlBody`, `bodyPreDocinfo`, ...), and `version` is rstx's version.

## Files and cross-references

The defaults are safe for untrusted input: no files are read, `raw` is disabled, resources are limited, and HTML only links to harmless URLs. To let directives such as `include` read files, pass a function that returns a file's text or bytes, or `null` if there is none; it decides which files may be read. The parser calls it synchronously, as it calls all functions of the options, so in a browser the files must be fetched before (a function that returns a promise reads as one that returns no file). Errors that Node.js's `fs` throws work as they are (`ENOENT`, `EACCES`; `ERR_ACCESS_DENIED` for files the function refuses):

```js
const files = (path, directive) => readFileSync(join(docs, path));
const doc = parse(text, { files });
const html = doc.render("html", { files, embedImages: true });   // images as data: URLs
```

In the Sphinx dialect, rstx knows Sphinx's directives and roles (`code-block`, `versionadded`, `glossary`, `only`, Python object descriptions, `:ref:`, ...). It never reads `conf.py`: tags are an option, and references to other documents go to a function of yours:

```js
const doc = parse(text, {
  dialect: "sphinx",
  tags: ["html"],
  xrefs: ({ domain, kind, target, title }) => (kind === "doc" ? `${target}.html` : null), // or { uri, title }
});
```

The functions are called during `parse` and `render`. An exception of `xrefs` is thrown again by `parse`.

## Directives and roles

Directives and roles can be written in JavaScript. A function builds nodes with its context (`createElement`, `appendChild`, `setAttribute`, ..., as the DOM's) and returns the ids of those that take the place of the directive or role; an exception becomes a system message, of the exception's `level` (0 to 4) if it has one. The context works only during the call, and throws an `Error` with the `code` `ERR_INVALID_STATE` afterwards:

```js
const extensions = {
  roles: {
    shout(cx) {
      const node = cx.createElement("literal");
      cx.appendText(node, cx.text.toUpperCase());
      return [node];
    },
  },
  directives: {
    aside: {
      requiredArguments: 1,
      hasContent: true,
      run(cx) {
        const box = cx.createElement("container");
        cx.addClass(box, "aside");
        cx.parseContent(box);
        return [box];
      },
    },
  },
};
const doc = parse("Say :shout:`hello`.\n", { extensions });
```

## Docstrings

Python docstrings in reStructuredText or in the Google and NumPy conventions are converted as Sphinx's napoleon converts them, and parsed in the Sphinx dialect; positions point into the docstring. The options are those of `parse` and napoleon's settings:

```js
const doc = parseDocstring(docstring, { style: "google", useRtype: false, customSections: ["Side Effects"] });
```

## The tree

`doc.root` is the document tree as plain objects in the shape of [unist](https://github.com/syntax-tree/unist), so tools such as `unist-util-visit` work with it: each node has a `type` (docutils' element name, such as `"paragraph"`, or `"text"` for text, as in every unist tree), `children` (elements), `value` (text), `attributes` (docutils' attributes: strings, arrays of strings, numbers, booleans or `null`) and a `position` whose `start` and `end` have a 1-based `line` and `column` and an `offset` into `doc.source`, counted in UTF-16 code units as JavaScript strings are:

```js
const { start, end } = node.position;
const markup = doc.source.slice(start.offset, end.offset);
```

The tree is made on first use and stays valid after the document is freed.

## Memory

A document lives in the WebAssembly module's memory. Free it with `doc.free()`, or declare it with `using` (where JavaScript has explicit resource management) to free it at the end of the block; otherwise the garbage collector frees it some time after it is no longer used.

## Loading

In Node.js, the package reads its WebAssembly module from its directory when it is imported. Elsewhere it fetches the module from next to its JavaScript file (`new URL("rstx_wasm_bg.wasm", import.meta.url)`), which bundlers such as Vite and webpack copy into the build, and waits for it at the top level of the module, so the exports can be used as soon as the import is done.

## Building

The package is built from rstx's sources, with the Rust target `wasm32-unknown-unknown` and `wasm-bindgen-cli` of the version in `Cargo.lock`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
npm run build    # into dist/
npm test
```
