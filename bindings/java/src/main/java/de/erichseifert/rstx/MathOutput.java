// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** How the HTML writer writes math. */
public enum MathOutput {
    /** LaTeX source. */
    LATEX(0),
    /** MathML, converted from LaTeX as docutils converts it. */
    MATHML(1);

    final int code;

    MathOutput(int code) {
        this.code = code;
    }
}
