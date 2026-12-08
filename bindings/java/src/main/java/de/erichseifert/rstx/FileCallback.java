// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.MemorySegment;
import java.lang.invoke.MethodHandles;
import java.nio.file.AccessDeniedException;
import java.nio.file.NoSuchFileException;
import java.util.Objects;

/** The library's file reader callback, which calls the {@link FileResolver} of its user data. */
final class FileCallback {
    private FileCallback() {}

    // The results of a file reader (RSTX_FILE_*).
    private static final int FILE_OK = 0;
    private static final int FILE_NOT_FOUND = 1;
    private static final int FILE_PERMISSION_DENIED = 2;
    private static final int FILE_NOT_ALLOWED = 3;
    private static final int FILE_ERROR = 4;

    /** The library's file reader, which calls the resolver of its user data. */
    static final MemorySegment READER = Native.upcall(MethodHandles.lookup(), FileCallback.class, "read",
            FunctionDescriptor.of(JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, ADDRESS, JAVA_LONG, ADDRESS));

    /**
     * The file reader: opens the file with the resolver and copies it into {@code sink} in pieces, so that the library
     * can refuse a file that is too large before it is read whole. It returns an {@code RSTX_FILE_*} value and throws
     * nothing.
     */
    private static int read(MemorySegment userData, MemorySegment path, long pathLen, MemorySegment directive,
            long directiveLen, MemorySegment sink) {
        Callbacks.Entry entry = Callbacks.entry(userData);
        if (entry == null || !(entry.value() instanceof FileResolver resolver)) {
            return FILE_ERROR;
        }
        try {
            String name = Native.string(path, pathLen);
            try (InputStream in = resolver.open(name, Native.string(directive, directiveLen))) {
                if (in == null) {
                    return FILE_NOT_FOUND;
                }
                return copy(in, sink);
            }
        } catch (NoSuchFileException | FileNotFoundException e) {
            return FILE_NOT_FOUND;
        } catch (AccessDeniedException e) {
            return FILE_PERMISSION_DENIED;
        } catch (SecurityException e) {
            return FILE_NOT_ALLOWED;
        } catch (IOException e) {
            setError(sink, Objects.requireNonNullElse(e.getMessage(), e.toString()));
            return FILE_ERROR;
        } catch (Throwable t) {
            entry.owner().keep(t);
            setError(sink, t.toString());
            return FILE_ERROR;
        }
    }

    private static int copy(InputStream in, MemorySegment sink) throws IOException {
        byte[] chunk = new byte[64 << 10];
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment buffer = arena.allocate(chunk.length);
            int n;
            while ((n = in.read(chunk)) >= 0) {
                if (n == 0) {
                    continue;
                }
                MemorySegment.copy(chunk, 0, buffer, JAVA_BYTE, 0, n);
                if (Native.fileSinkWrite(sink, buffer, n) != Native.OK) {
                    return FILE_ERROR; // too large; the library says so
                }
            }
        }
        return FILE_OK;
    }

    private static void setError(MemorySegment sink, String message) {
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment bytes = Native.utf8(arena, message);
            int ignored = Native.fileSinkSetError(sink, bytes, bytes.byteSize());
        }
    }
}
