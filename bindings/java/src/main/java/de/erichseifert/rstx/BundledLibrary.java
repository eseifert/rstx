// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;
import java.util.Optional;

/**
 * The copy of {@code librstx} in the jar, if it has one for the platform: released jars have the libraries of Linux
 * (x86_64 and aarch64, glibc and musl), macOS (x86_64 and arm64) and Windows (x86_64) at
 * {@code de/erichseifert/rstx/native/PLATFORM/} ({@code scripts/java_natives.py} collects them).
 */
final class BundledLibrary {
    private BundledLibrary() {}

    /** Returns the name of the platform the JVM runs on, as the jar's directories name them, if it is known. */
    static Optional<String> platform() {
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        String arch = switch (System.getProperty("os.arch", "").toLowerCase(Locale.ROOT)) {
            case "amd64", "x86_64" -> "x86_64";
            case "aarch64", "arm64" -> "aarch64";
            default -> null;
        };
        if (arch == null) {
            return Optional.empty();
        }
        if (os.startsWith("linux")) {
            return Optional.of("linux-" + arch + (isMusl() ? "-musl" : ""));
        }
        if (os.startsWith("mac")) {
            return Optional.of("macos-" + arch);
        }
        if (os.startsWith("windows")) {
            return Optional.of("windows-" + arch);
        }
        return Optional.empty();
    }

    /** Returns whether the JVM runs on musl rather than glibc, as on Alpine Linux. */
    private static boolean isMusl() {
        try {
            // The process maps musl's dynamic loader (and C library), ld-musl-ARCH.so.1.
            for (String line : Files.readAllLines(Path.of("/proc/self/maps"))) {
                if (line.contains("/ld-musl-")) {
                    return true;
                }
            }
            return false;
        } catch (IOException | UncheckedIOException e) {
            try (DirectoryStream<Path> loaders = Files.newDirectoryStream(Path.of("/lib"), "ld-musl-*")) {
                return loaders.iterator().hasNext();
            } catch (IOException noLib) {
                return false;
            }
        }
    }

    /**
     * Copies the bundled library of the platform into a new temporary directory (readable only by the user on POSIX
     * systems) and returns its path, or nothing if the jar has none for the platform.
     */
    static Optional<Path> extract() throws IOException {
        Optional<String> platform = platform();
        if (platform.isEmpty()) {
            return Optional.empty();
        }
        String name = System.mapLibraryName("rstx");
        try (InputStream in = BundledLibrary.class.getResourceAsStream(
                "/de/erichseifert/rstx/native/" + platform.get() + "/" + name)) {
            if (in == null) {
                return Optional.empty();
            }
            Path directory = Files.createTempDirectory("rstx-");
            Path file = directory.resolve(name);
            Files.copy(in, file);
            return Optional.of(file);
        }
    }

    /**
     * Deletes the extracted library and its directory once it is loaded: POSIX systems keep a loaded library mapped,
     * Windows does not let it be deleted, so there it is left for the end of the JVM, which may not manage it either.
     */
    static void delete(Path file) {
        try {
            Files.delete(file);
            Files.delete(file.getParent());
        } catch (IOException e) {
            file.toFile().deleteOnExit();
            file.getParent().toFile().deleteOnExit();
        }
    }
}
