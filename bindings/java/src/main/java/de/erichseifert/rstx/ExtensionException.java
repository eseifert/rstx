// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.io.Serial;
import java.util.Objects;

/**
 * A problem with a directive or role written in Java, such as an argument it does not accept: an {@link Extension}
 * throws it, and the document gets a system message of its level with its message, in place of the directive or role.
 */
public class ExtensionException extends Exception {
    @Serial
    private static final long serialVersionUID = 1L;

    private final Level level;

    /** Makes an exception for an error ({@link Level#ERROR}) with {@code message}. */
    public ExtensionException(String message) {
        this(Level.ERROR, message);
    }

    /** Makes an exception for a problem of {@code level} with {@code message}. */
    public ExtensionException(Level level, String message) {
        super(Objects.requireNonNull(message, "message"));
        this.level = Objects.requireNonNull(level, "level");
    }

    /** Returns the level of the system message. */
    public Level level() {
        return level;
    }
}
