// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.nio.file.Path;
import java.util.Objects;

/** Where the library reads files from: a {@link FileResolver}, or a directory that the library reads itself. */
sealed interface FileReading {
    /** Files from a resolver, read through the library's file reader callback. */
    record Resolver(FileResolver resolver) implements FileReading {
        public Resolver {
            Objects.requireNonNull(resolver, "resolver");
        }
    }

    /** The files below a directory, which the library reads itself. */
    record Root(Path directory) implements FileReading {
        public Root {
            Objects.requireNonNull(directory, "directory");
        }
    }

    /** Sets this source of files in parse options ({@code render} false) or render options ({@code render} true). */
    default void apply(MemorySegment options, boolean render, Arena arena, Callbacks callbacks) {
        switch (this) {
            case Resolver r -> {
                MemorySegment userData = callbacks.add(r.resolver());
                Native.check(render
                        ? Native.renderOptionsSetFileReader(options, FileCallback.READER, userData)
                        : Native.optionsSetFileReader(options, FileCallback.READER, userData));
            }
            case Root r -> {
                MemorySegment path = Native.utf8(arena, r.directory().toString());
                Native.check(render
                        ? Native.renderOptionsSetFileRoot(options, path, path.byteSize())
                        : Native.optionsSetFileRoot(options, path, path.byteSize()));
            }
        }
    }
}
