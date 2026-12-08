// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** What renders the HTML. */
public enum HtmlProfile {
    /** Web browsers. */
    BROWSER(0),
    /**
     * Qt's rich text, as in {@code QTextBrowser}: HTML 4, with admonitions, field lists and footnotes as tables; whole
     * pages and the {@code stylesheet} part embed a stylesheet for Qt instead of docutils'.
     */
    QT(1);

    final int code;

    HtmlProfile(int code) {
        this.code = code;
    }
}
