// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// The entry point for browsers, bundlers and Deno: the module is fetched
// from next to this file (bundlers copy it, as it is named with
// import.meta.url) and instantiated before the exports can be used.
import init from "./dist/rstx_wasm.js";

await init();

export { Document, convert, convertBytes, parse, parseDocstring, version } from "./dist/rstx_wasm.js";
