// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// The entry point for Node.js, which cannot fetch file: URLs: the module
// is read from next to this file and instantiated synchronously.
import { readFileSync } from "node:fs";
import { initSync, libraryVersion } from "./dist/rstx_wasm.js";

initSync({ module: readFileSync(new URL("./dist/rstx_wasm_bg.wasm", import.meta.url)) });

/** The version of rstx, such as "0.4.0". */
export const version = libraryVersion();

export { Document, convert, convertBytes, parse, parseDocstring } from "./dist/rstx_wasm.js";
