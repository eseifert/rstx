// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** Where section titles link back to from a table of contents, docutils' {@code toc_backlinks} setting. */
public enum TocBacklinks {
    /** To the title's entry in the table of contents. */
    ENTRY(0),
    /** To the table of contents. */
    TOP(1),
    /** Nowhere. */
    NONE(2);

    final int code;

    TocBacklinks(int code) {
        this.code = code;
    }
}
