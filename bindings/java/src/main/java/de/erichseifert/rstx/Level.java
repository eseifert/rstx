// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** The level of a system message, as docutils numbers them. */
public enum Level {
    /** Debugging information. */
    DEBUG,
    /** Information. */
    INFO,
    /** A warning. */
    WARNING,
    /** An error. */
    ERROR,
    /** A severe error. */
    SEVERE;

    static Level of(int level) {
        Level[] levels = values();
        return levels[Math.clamp(level, 0, levels.length - 1)];
    }
}
