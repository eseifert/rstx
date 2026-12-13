// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// The entry point for browsers, bundlers and Deno: the module is fetched
// from next to this file (bundlers copy it, as it is named with
// import.meta.url) and instantiated before the exports can be used.
import init, { libraryVersion } from "./dist/rstx_wasm.js";

await init();

/** The version of rstx, such as "0.4.0". */
export const version = libraryVersion();

export { Document, convert, convertBytes, parse, parseDocstring } from "./dist/rstx_wasm.js";
