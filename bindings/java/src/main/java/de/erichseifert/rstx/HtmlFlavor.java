// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** Whose HTML the HTML writer writes. */
public enum HtmlFlavor {
    /** docutils'. */
    DOCUTILS(0),
    /** Sphinx's, for its themes. */
    SPHINX(1);

    final int code;

    HtmlFlavor(int code) {
        this.code = code;
    }
}
