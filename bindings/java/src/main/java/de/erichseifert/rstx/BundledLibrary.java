// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.stream.Stream;

/**
 * The copy of {@code librstx} in the jar, if it has one for the platform: released jars have the libraries of Linux
 * (x86_64 and aarch64, glibc and musl), macOS (x86_64 and arm64) and Windows (x86_64) at
 * {@code de/erichseifert/rstx/native/PLATFORM/}, with the libraries they depend on, as the Python wheels have them
 * ({@code scripts/java_natives.py} collects them).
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

    /** A library copied out of the jar: the directory it is in, with its dependencies, and the library itself. */
    record Extracted(Path directory, Path library) {}

    /** The resources of the bundled libraries. */
    private static final String RESOURCES = "/de/erichseifert/rstx/native/";

    /**
     * Copies the bundled library of the platform, with the libraries it depends on, into a new temporary directory
     * (only for the user on POSIX systems), and returns where; nothing if the jar has none for the platform. The
     * platform's {@code index} lists the files, the library first, by their paths in the Python wheel they come from,
     * which they keep: the library finds its dependencies relative to itself.
     */
    static Optional<Extracted> extract() throws IOException {
        Optional<String> platform = platform();
        if (platform.isEmpty()) {
            return Optional.empty();
        }
        String base = RESOURCES + platform.get() + "/";
        List<String> files;
        try (InputStream index = BundledLibrary.class.getResourceAsStream(base + "index")) {
            if (index == null) {
                return Optional.empty();
            }
            files = new String(index.readAllBytes(), StandardCharsets.UTF_8).lines().filter(l -> !l.isEmpty())
                    .toList();
        }
        if (files.isEmpty() || !files.stream().allMatch(f -> f.matches("[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*")
                && Arrays.stream(f.split("/")).noneMatch(".."::equals))) {
            throw new IOException("the index of the bundled libraries for " + platform.get() + " is invalid");
        }
        Path directory = Files.createTempDirectory("rstx-");
        Extracted extracted = new Extracted(directory, directory.resolve(files.getFirst()));
        try {
            for (String file : files) {
                try (InputStream in = BundledLibrary.class.getResourceAsStream(base + file)) {
                    if (in == null) {
                        throw new IOException("the jar lacks " + base + file);
                    }
                    Path target = directory.resolve(file);
                    Files.createDirectories(target.getParent());
                    Files.copy(in, target);
                }
            }
        } catch (IOException e) {
            delete(extracted);
            throw e;
        }
        return Optional.of(extracted);
    }

    /**
     * Deletes the extracted files once the library is loaded: POSIX systems keep a loaded library mapped, Windows does
     * not let it be deleted, so there the files are left for the end of the JVM, which may not manage it either.
     */
    static void delete(Extracted extracted) {
        List<Path> paths;
        try (Stream<Path> walk = Files.walk(extracted.directory())) {
            paths = walk.sorted(Comparator.reverseOrder()).toList(); // files before their directories
        } catch (IOException | UncheckedIOException e) {
            return;
        }
        for (Path path : paths) {
            try {
                Files.delete(path);
            } catch (IOException e) {
                // deleteOnExit deletes in the reverse order of the calls: register the directories first.
                paths.reversed().forEach(p -> p.toFile().deleteOnExit());
                return;
            }
        }
    }
}
