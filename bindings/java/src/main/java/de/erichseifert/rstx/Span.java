// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/**
 * Where a node or diagnostic is in the source.
 *
 * @param start the offset of the start in {@link Document#source()}, in UTF-16 code units ({@code char}s), as
 *     {@link String#substring(int, int)} takes it
 * @param end the offset of the end, likewise
 * @param line the 1-based line of the start
 * @param column the 0-based column of the start, in UTF-16 code units
 */
public record Span(int start, int end, int line, int column) {}
