// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.nio.charset.StandardCharsets;
import java.util.Objects;

/**
 * Conversions in one call, and the version of the C library.
 *
 * {@snippet :
 * String html = Rstx.convert("Hello, *world*!\n", Format.HTML);
 * }
 */
public final class Rstx {
    private Rstx() {}

    /** Returns the version of the C library, such as {@code 0.3.1}. */
    public static String version() {
        int v = Native.version();
        return (v >>> 16) + "." + (v >>> 8 & 0xFF) + "." + (v & 0xFF);
    }

    /**
     * Parses {@code source} with the default options, which are safe for untrusted input, and writes the document in
     * {@code format}.
     *
     * @throws RstxException if the input is too large
     */
    public static String convert(String source, Format format) {
        return new String(convertBytes(source, format), StandardCharsets.UTF_8);
    }

    /**
     * Converts {@code source} as {@link #convert} does, into bytes (UTF-8 for text formats), as {@link Format#ODT}
     * needs.
     *
     * @throws RstxException if the input is too large
     */
    public static byte[] convertBytes(String source, Format format) {
        Objects.requireNonNull(format, "format");
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment src = Native.utf8(arena, source);
            MemorySegment out = arena.allocate(ADDRESS);
            Native.check(Native.convert(src, src.byteSize(), format.code, out));
            return Native.takeBuffer(out.get(ADDRESS, 0));
        }
    }

    /** Returns the library's name of the node kind {@code code}. */
    static String kindName(int code) {
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment ptr = arena.allocate(ADDRESS);
            MemorySegment len = arena.allocate(JAVA_LONG);
            if (Native.nodeKindName(code, ptr, len) != Native.OK) {
                return "kind " + code;
            }
            return Native.string(ptr, len);
        }
    }
}
