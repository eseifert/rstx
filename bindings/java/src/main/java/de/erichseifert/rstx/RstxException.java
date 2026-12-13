// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.io.Serial;

/**
 * A failure the C library reports, such as input it refuses ({@link Code#INVALID_UTF8}, {@link Code#TOO_LARGE}).
 * Problems in a document itself are no exceptions: they are system messages in its tree and {@link Diagnostic}s.
 * Invalid arguments, such as option values out of range, throw {@link IllegalArgumentException}s instead.
 */
public final class RstxException extends RuntimeException {
    @Serial
    private static final long serialVersionUID = 1L;

    /** What went wrong, the library's status. */
    public enum Code {
        /** The input is not valid UTF-8 (see {@link ParseOptions.Builder#lossyUtf8}). */
        INVALID_UTF8,
        /**
         * The input is larger than the limit of {@link ParseOptions.Builder#maxInputBytes}, or, in an extension, the
         * document reached its node limit ({@link ParseOptions.Builder#maxNodes}).
         */
        TOO_LARGE,
        /** What was asked for does not exist. */
        NOT_FOUND,
        /** An internal error: a bug in rstx. */
        INTERNAL;

        static Code of(int status) {
            return switch (status) {
                case Native.ERROR_INVALID_UTF8 -> INVALID_UTF8;
                case Native.ERROR_TOO_LARGE -> TOO_LARGE;
                case Native.ERROR_NOT_FOUND -> NOT_FOUND;
                default -> INTERNAL;
            };
        }
    }

    private final Code code;

    RstxException(Code code, String message) {
        super(message.isEmpty() ? code.toString() : message);
        this.code = code;
    }

    /** Returns what went wrong. */
    public Code code() {
        return code;
    }
}
