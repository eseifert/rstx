// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** Typographic quotes and dashes, as docutils' {@code smart_quotes} setting makes them. */
public enum SmartQuotes {
    /** ASCII quotes and dashes stay. */
    OFF(0),
    /** The quotes of the text's language. */
    ON(1),
    /** The language's alternative quotes. */
    ALTERNATIVE(2);

    final int code;

    SmartQuotes(int code) {
        this.code = code;
    }
}
