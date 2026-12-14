// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Objects;

/**
 * Opens the files that directives such as {@code include}, {@code csv-table} and {@code literalinclude} read when it
 * is given to {@link ParseOptions.Builder#files}, and the images the HTML writer embeds, or reads the sizes of, when it
 * is given to {@link RenderOptions.Builder#files}. The host decides which files may be read.
 *
 * {@snippet :
 * ParseOptions options = ParseOptions.newBuilder().files(FileResolver.below(Path.of("docs"))).build();
 * ParseOptions fromResources = ParseOptions.newBuilder()
 *         .files((path, directive) -> MyClass.class.getResourceAsStream("/docs/" + path))
 *         .build();
 * }
 *
 * <p>It is called on the thread that parses or renders, during the call; options are immutable and may be shared,
 * so a resolver of options that several threads use at once must be thread-safe. Its exceptions say why a file cannot be
 * read, and the document reports them: {@link java.nio.file.NoSuchFileException} and
 * {@link java.io.FileNotFoundException} that there is no such file, {@link java.nio.file.AccessDeniedException} that
 * the operating system denies access, {@link SecurityException} that the host does not allow the file to be read,
 * and other {@link IOException}s their message. Other exceptions are thrown again by
 * {@link Document#parse(String, ParseOptions)} or {@link Document#render(Format, RenderOptions)} once the library
 * returns.
 */
@FunctionalInterface
public interface FileResolver {
    /**
     * Opens the file at {@code path}, which the directive {@code directive} asks for.
     *
     * @param path the path, {@code /}-separated and relative to the directory of the document as docutils resolves
     *     it; for an image, the path of its URI, relative to where the page goes
     * @param directive the directive's name, {@code image} for images the HTML writer reads
     * @return the file's content, which is read until its end and then closed; null if there is no such file
     * @throws IOException if the file cannot be read
     * @throws SecurityException if the host does not allow the file to be read
     */
    InputStream open(String path, String directive) throws IOException;

    /**
     * Returns a resolver that reads the files below the directory {@code root}, on any file system (such as a ZIP
     * file's): paths are resolved against it, and those that lead out of it, with {@code ..}, as absolute paths or
     * through symbolic links, are refused.
     */
    static FileResolver below(Path root) {
        Path base = Objects.requireNonNull(root, "root").toAbsolutePath().normalize();
        return (path, directive) -> {
            Path file = base.resolve(path).normalize();
            if (!file.startsWith(base)) {
                throw new SecurityException(path + " is not below " + root);
            }
            Path real = file.toRealPath();
            if (!real.startsWith(base.toRealPath())) {
                throw new SecurityException(path + " leads out of " + root);
            }
            return Files.newInputStream(real);
        };
    }
}
