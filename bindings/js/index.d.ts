// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// The package's API: the module's exports without the functions that
// instantiate it, which the entry points call.
export { Document, convert, parse, version } from "./dist/rstx_wasm.js";
export type {
  Diagnostic,
  FileReader,
  Format,
  Node,
  ParseOptions,
  Point,
  Position,
  RenderOptions,
  Xref,
  XrefResolver,
} from "./dist/rstx_wasm.js";
