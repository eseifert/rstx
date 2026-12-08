// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** The convention of a Python docstring. */
public enum DocstringStyle {
    /** Google's or NumPy's, whichever sections the docstring has; plain reStructuredText if neither. */
    AUTO(0),
    /** Plain reStructuredText. */
    REST(1),
    /** Google's convention. */
    GOOGLE(2),
    /** NumPy's convention. */
    NUMPY(3);

    final int code;

    DocstringStyle(int code) {
        this.code = code;
    }
}
