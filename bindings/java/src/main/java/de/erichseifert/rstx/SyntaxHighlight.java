// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** Code highlighting, docutils' {@code syntax_highlight} setting (rstx does not highlight code). */
public enum SyntaxHighlight {
    /** No highlighting and no warning. */
    NONE(0),
    /**
     * docutils' default {@code long}, which warns about every code block in a language, as docutils without Pygments
     * does.
     */
    LONG(1),
    /** docutils' {@code short}, which warns likewise. */
    SHORT(2);

    final int code;

    SyntaxHighlight(int code) {
        this.code = code;
    }
}
