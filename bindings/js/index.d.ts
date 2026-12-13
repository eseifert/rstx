// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

// The package's API: the module's exports without the functions that
// instantiate it, which the entry points call.
export { Document, convert, convertBytes, parse, parseDocstring } from "./dist/rstx_wasm.js";
/** The version of rstx, such as "0.4.0". */
export declare const version: string;
export type {
  BinaryFormat,
  Context,
  Diagnostic,
  DirectiveDescription,
  DocstringOptions,
  Element,
  ExtensionFunction,
  Extensions,
  FileReader,
  Format,
  HtmlParts,
  Node,
  ParseOptions,
  Point,
  Position,
  RenderOptions,
  Text,
  Xref,
  XrefResolver,
} from "./dist/rstx_wasm.js";
