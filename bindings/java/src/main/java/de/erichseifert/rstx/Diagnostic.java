// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Objects;
import java.util.Optional;

/**
 * A problem found in a document.
 *
 * @param level how serious it is
 * @param message the description
 * @param start the offset of the start of the source it is about in {@link Document#source()}, in UTF-16 code
 *     units
 * @param end the offset of its end, likewise
 * @param line the line number docutils reports, 0 if none
 * @param file the source the line is in: a file the {@code include} directive inserted, or else the document's
 *     source name if one was set ({@link ParseOptions.Builder#sourceName})
 */
public record Diagnostic(Level level, String message, int start, int end, int line, Optional<String> file) {
    /** Checks the components. */
    public Diagnostic {
        Objects.requireNonNull(level, "level");
        Objects.requireNonNull(message, "message");
        Objects.requireNonNull(file, "file");
    }

    /** Returns the diagnostic as docutils writes it, such as {@code <string>:3: (WARNING) ...}. */
    @Override
    public String toString() {
        if (line == 0) {
            return "(" + level + ") " + message;
        }
        return file.orElse("<string>") + ":" + line + ": (" + level + ") " + message;
    }
}
