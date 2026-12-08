// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.ByteArrayInputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.AccessDeniedException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.stream.Collectors;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class FilesTest {
    /** A resolver of the files in {@code files}. */
    private static FileResolver map(Map<String, String> files) {
        return (path, directive) -> {
            String text = files.get(path);
            return text == null ? null : new ByteArrayInputStream(text.getBytes(StandardCharsets.UTF_8));
        };
    }

    private static String messages(Document doc) {
        return doc.diagnostics().stream().map(Diagnostic::message).collect(Collectors.joining("\n"));
    }

    @Test
    void files() {
        FileResolver files = map(Map.of(
                "part.rst", "Included *text*.\n",
                "sub/deep.rst", ".. include:: ../part.rst\n",
                "data.csv", "a,b\n1,2\n"));
        ParseOptions options = ParseOptions.newBuilder().files(files).build();
        try (Document doc = Document.parse(".. include:: sub/deep.rst\n\n.. csv-table::\n   :file: data.csv\n",
                options)) {
            String text = doc.root().asText();
            assertTrue(text.contains("Included text.") && text.contains("12"), text + "\n" + messages(doc));
        }

        // Without a resolver, nothing is read.
        try (Document doc = Document.parse(".. include:: part.rst\n")) {
            assertTrue(messages(doc).contains("disabled"), messages(doc));
        }
        try (Document doc = Document.parse(".. include:: part.rst\n", options.toBuilder().noFiles().build())) {
            assertFalse(doc.root().asText().contains("Included"));
        }
        assertNotEquals(options, options.toBuilder().noFiles().build());
        assertEquals(options, options.toBuilder().build());
    }

    @Test
    void refused() {
        FileResolver files = map(Map.of("big.rst", "x".repeat(10000) + "\n"));
        Map<String, String> cases = Map.of(
                ".. include:: missing.rst\n", "No such file",
                ".. include:: big.rst\n", "exceeds the input size limit");
        cases.forEach((source, message) -> {
            try (Document doc = Document.parse(source,
                    ParseOptions.newBuilder().files(files).maxInputBytes(5000).build())) {
                assertTrue(messages(doc).toLowerCase().contains(message.toLowerCase()), messages(doc));
            }
        });
    }

    @Test
    void exceptions() {
        Map<IOException, String> cases = Map.of(
                new FileNotFoundException("x.rst"), "No such file",
                new AccessDeniedException("x.rst"), "ermission",
                new IOException("the disk is on fire"), "the disk is on fire");
        cases.forEach((exception, message) -> {
            ParseOptions options = ParseOptions.newBuilder().files((path, directive) -> {
                throw exception;
            }).build();
            try (Document doc = Document.parse(".. include:: x.rst\n", options)) {
                assertTrue(messages(doc).contains(message), exception + ": " + messages(doc));
            }
        });
        ParseOptions refusing = ParseOptions.newBuilder().files((path, directive) -> {
            throw new SecurityException("no");
        }).build();
        try (Document doc = Document.parse(".. include:: x.rst\n", refusing)) {
            assertTrue(messages(doc).contains("not allowed"), messages(doc));
        }
    }

    @Test
    void unexpectedExceptionsAreThrownAgain() {
        IllegalStateException broken = new IllegalStateException("broken");
        ParseOptions options = ParseOptions.newBuilder().files((path, directive) -> {
            throw broken;
        }).build();
        assertSame(broken, assertThrows(IllegalStateException.class,
                () -> Document.parse(".. include:: x.rst\n\n.. include:: y.rst\n", options)));
    }

    @Test
    void below(@TempDir Path dir) throws IOException {
        Files.writeString(dir.resolve("secret.rst"), "Secret.\n");
        Path root = Files.createDirectory(dir.resolve("root"));
        Files.writeString(root.resolve("part.rst"), "From the root.\n");
        Files.createSymbolicLink(root.resolve("link.rst"), dir.resolve("secret.rst"));
        ParseOptions options = ParseOptions.newBuilder().files(FileResolver.below(root)).build();
        String source = ".. include:: part.rst\n\n.. include:: ../secret.rst\n\n.. include:: link.rst\n\n"
                + ".. include:: /etc/passwd\n\n.. include:: missing.rst\n";
        try (Document doc = Document.parse(source, options)) {
            String text = doc.root().asText();
            assertTrue(text.contains("From the root.") && !text.contains("Secret."), text);
            String messages = messages(doc);
            assertEquals(3, messages.split("not allowed", -1).length - 1, messages);
            assertTrue(messages.contains("No such file"), messages);
        }
    }

    @Test
    void fileRoot(@TempDir Path dir) throws IOException {
        Path root = Files.createDirectory(dir.resolve("root"));
        Files.writeString(root.resolve("part.rst"), "From the root.\n");
        ParseOptions options = ParseOptions.newBuilder().fileRoot(root).build();
        try (Document doc = Document.parse(".. include:: " + root.resolve("part.rst") + "\n", options)) {
            assertTrue(doc.root().asText().contains("From the root."), messages(doc));
        }
        RstxException e = assertThrows(RstxException.class, () -> Document.parse("x\n",
                ParseOptions.newBuilder().fileRoot(dir.resolve("missing")).build()));
        assertEquals(RstxException.Code.NOT_FOUND, e.code());
    }

    @Test
    void embedImages() {
        String svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"2\"/>";
        FileResolver files = (path, directive) -> {
            assertEquals("image", directive);
            return path.equals("img/a.svg") ? new ByteArrayInputStream(svg.getBytes(StandardCharsets.UTF_8)) : null;
        };
        try (Document doc = Document.parse(".. image:: img/a.svg\n")) {
            String html = doc.render(Format.HTML,
                    RenderOptions.newBuilder().embedImages(true).files(files).safe(false).build());
            assertTrue(html.contains("<svg"), html);
            html = doc.render(Format.HTML, RenderOptions.newBuilder().embedImages(true).build());
            assertFalse(html.contains("<svg"), html);
        }
    }

    @Test
    void streamsAreClosed() {
        boolean[] closed = {false};
        ParseOptions options = ParseOptions.newBuilder().files((path, directive) -> new InputStream() {
            private final ByteArrayInputStream in = new ByteArrayInputStream("Text.\n".getBytes(StandardCharsets.UTF_8));

            @Override
            public int read() {
                return in.read();
            }

            @Override
            public void close() {
                closed[0] = true;
            }
        }).build();
        try (Document doc = Document.parse(".. include:: x.rst\n", options)) {
            assertEquals("Text.", doc.root().asText());
        }
        assertTrue(closed[0]);
    }
}
