// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import org.junit.jupiter.api.Test;

class ExtensionsTest {
    private static final Extensions EXTENSIONS = Extensions.newBuilder()
            .directive("aside", Directive.newBuilder(context -> {
                ExtensionContext.Element box = context.newElement(NodeKind.CONTAINER).addClass("aside");
                context.option("tone").ifPresent(tone -> box.setAttribute("tone", tone));
                ExtensionContext.Element title = context.newElement(NodeKind.PARAGRAPH)
                        .parseInline(context.arguments().getFirst());
                box.appendChild(title).parseContent().addName();
                return List.of(box);
            }).requiredArguments(1).finalArgumentWhitespace(true).hasContent(true).build())
            .role("shout", context -> {
                if (context.text().length() > 10) {
                    throw new ExtensionException(Level.WARNING, "Too loud.");
                }
                return List.of(context.newElement(NodeKind.LITERAL)
                        .appendText(context.text().toUpperCase(Locale.ROOT) + " (" + context.name() + ")"));
            })
            .role("broken", context -> {
                throw new ExtensionException("it broke");
            })
            .build();

    private static ParseOptions options(Extensions extensions) {
        return ParseOptions.newBuilder().extensions(extensions).build();
    }

    @Test
    void extensions() {
        String source = ".. aside:: A *note*\n   :tone: calm\n   :name: the-aside\n\n   Say :shout:`hello`.\n";
        try (Document doc = Document.parse(source, options(EXTENSIONS))) {
            String xml = doc.render(Format.PSEUDO_XML);
            for (String part : List.of(
                    "<container classes=\"aside\" ids=\"the-aside\" names=\"the-aside\" tone=\"calm\">",
                    "<emphasis>", "HELLO (shout)", "Say ")) {
                assertTrue(xml.contains(part), part + " in " + xml);
            }
            assertTrue(doc.diagnostics().isEmpty(), doc.diagnostics()::toString);
        }
        assertEquals(List.of("aside"), List.copyOf(EXTENSIONS.directives().keySet()));
        assertEquals(EXTENSIONS, EXTENSIONS.toBuilder().build());
    }

    @Test
    void extensionExceptions() {
        record Case(String source, Level level, String message) {}
        for (Case c : List.of(
                new Case(":shout:`much too loud`\n", Level.WARNING, "Too loud."),
                new Case(":broken:`x`\n", Level.ERROR, "it broke"))) {
            try (Document doc = Document.parse(c.source(), options(EXTENSIONS))) {
                List<Diagnostic> diagnostics = doc.diagnostics();
                assertEquals(1, diagnostics.size(), diagnostics::toString);
                assertEquals(c.level(), diagnostics.getFirst().level());
                assertTrue(diagnostics.getFirst().message().startsWith(c.message()), diagnostics::toString);
            }
        }
    }

    @Test
    void arguments() {
        List<String> got = new ArrayList<>();
        Extensions extensions = Extensions.newBuilder()
                .directive("args", Directive.newBuilder(context -> {
                    got.addAll(context.arguments());
                    got.add(context.content());
                    got.add(context.text());
                    return List.of();
                }).requiredArguments(1).optionalArguments(1).build())
                .build();
        Document.parse(".. args:: one two\n", options(extensions)).close();
        assertEquals(List.of("one", "two", "", ""), got);
        assertThrows(IllegalArgumentException.class,
                () -> Directive.newBuilder(context -> List.of()).requiredArguments(-1));
        Extension none = context -> List.of();
        assertEquals(Directive.of(none), Directive.newBuilder(none).build());
    }

    @Test
    void remainingBytes() {
        List<Long> seen = new ArrayList<>();
        Extension budget = context -> {
            seen.add(context.remainingBytes());
            return List.of();
        };
        Extensions extensions = Extensions.newBuilder()
                .directive("budget", Directive.of(budget))
                .role("budget", budget)
                .build();
        ParseOptions options = ParseOptions.newBuilder().extensions(extensions).maxNodes(1000).build();
        Document.parse(".. budget::\n\n:budget:`x`\n", options).close();
        // At most 256 bytes for each of the 1000 nodes, less those made.
        assertEquals(2, seen.size(), seen::toString);
        for (long remaining : seen) {
            assertTrue(remaining > 900 * 256 && remaining <= 1000 * 256, () -> Long.toString(remaining));
        }
    }

    @Test
    void theNodeLimitIsAProblemOfTheDocument() {
        Extension flood = context -> {
            while (true) {
                context.newElement(NodeKind.CONTAINER);
            }
        };
        Extensions extensions = Extensions.newBuilder()
                .directive("flood", Directive.of(flood))
                .build();
        ParseOptions options = ParseOptions.newBuilder().extensions(extensions).maxNodes(1000).build();
        try (Document document = Document.parse(".. flood::\n", options)) {
            assertTrue(document.diagnostics().stream()
                    .anyMatch(d -> d.level() == Level.SEVERE && d.message().startsWith("node limit of 1000 reached")),
                    () -> document.diagnostics().toString());
        }
    }

    @Test
    void unexpectedExceptionsAreThrownAgain() {
        IllegalStateException boom = new IllegalStateException("boom");
        Extensions extensions = Extensions.newBuilder().role("boom", context -> {
            throw boom;
        }).build();
        assertSame(boom, assertThrows(IllegalStateException.class,
                () -> Document.parse(":boom:`x`\n", options(extensions))));
    }

    @Test
    void misuse() {
        Extensions extensions = Extensions.newBuilder().role("twice", context -> {
            ExtensionContext.Element child = context.newElement(NodeKind.LITERAL);
            context.newElement(NodeKind.INLINE).appendChild(child);
            context.newElement(NodeKind.INLINE).appendChild(child); // it has a parent already
            return List.of();
        }).build();
        assertThrows(IllegalArgumentException.class, () -> Document.parse(":twice:`x`\n", options(extensions)));
    }

    @Test
    void contextAfterItsCall() {
        List<ExtensionContext> kept = new ArrayList<>();
        Extensions extensions = Extensions.newBuilder().role("keep", context -> {
            kept.add(context);
            return List.of();
        }).build();
        Document.parse(":keep:`x`\n", options(extensions)).close();
        assertThrows(IllegalStateException.class, () -> kept.getFirst().newElement(NodeKind.LITERAL));
        assertThrows(IllegalStateException.class, () -> kept.getFirst().text());
        assertThrows(IllegalStateException.class, () -> kept.getFirst().remainingBytes());
    }

    @Test
    void elementsOfAnotherContext() {
        List<ExtensionContext.Element> kept = new ArrayList<>();
        Extensions extensions = Extensions.newBuilder().role("keep", context -> {
            if (kept.isEmpty()) {
                kept.add(context.newElement(NodeKind.LITERAL));
                return List.of();
            }
            return List.of(kept.getFirst());
        }).build();
        assertThrows(IllegalArgumentException.class,
                () -> Document.parse(":keep:`x` :keep:`y`\n", options(extensions)));
    }
}
