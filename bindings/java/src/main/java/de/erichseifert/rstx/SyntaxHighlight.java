// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/**
 * Code highlighting, docutils' {@code syntax_highlight} setting: highlighted code is split into tokens with the classes
 * of Pygments' token types.
 */
public enum SyntaxHighlight {
    /** Code stays plain text (the default). */
    NONE(0),
    /** docutils' default {@code long}: the long names of the token types as classes ({@code keyword constant}). */
    LONG(1),
    /** docutils' {@code short}: Pygments' short class names ({@code kc}). */
    SHORT(2);

    final int code;

    SyntaxHighlight(int code) {
        this.code = code;
    }
}
