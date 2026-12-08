// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** The directives and roles a document can use. */
public enum Dialect {
    /** docutils' directives and roles. */
    DOCUTILS(0),
    /** docutils' and those of the single-document Sphinx subset. */
    SPHINX(1);

    final int code;

    Dialect(int code) {
        this.code = code;
    }
}
