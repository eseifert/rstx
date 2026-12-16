// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import org.junit.jupiter.api.Test;

class DocumentTest {
    @Test
    void version() {
        assertEquals(2, Rstx.version().chars().filter(c -> c == '.').count(), Rstx.version());
    }

    @Test
    void tree() {
        try (Document doc = Document.parse("Title\n=====\n\nSome *text* and `a link <https://example.org>`_.\n")) {
            Node root = doc.root();
            assertEquals(NodeKind.DOCUMENT, root.kind());
            assertTrue(root.parent().isEmpty());
            assertEquals(
                    List.of("title", "#text", "paragraph", "#text", "emphasis", "#text", "#text", "reference", "#text",
                            "target", "#text"),
                    root.descendants().map(Node::tagName).toList());
            assertEquals("Title", root.attribute("title").orElseThrow().toString());

            Node paragraph = root.children().get(1);
            assertEquals(NodeKind.PARAGRAPH, paragraph.kind());
            assertSame(root, paragraph.parent().orElseThrow());
            assertSame(root.children().getFirst(), paragraph.previousSibling().orElseThrow());
            assertEquals("Some text and a link.", paragraph.asText());
            assertEquals(4, paragraph.span().line());
            assertEquals(0, paragraph.span().column());
            assertTrue(doc.source().substring(paragraph.span().start(), paragraph.span().end())
                    .startsWith("Some *text*"));

            assertEquals(6, paragraph.children().size());
            Node last = paragraph.lastChild().orElseThrow();
            assertTrue(last.isText());
            assertEquals(".", last.text());
            assertEquals("<paragraph>", paragraph.toString());

            Node reference = root.descendants().filter(n -> n.kind() == NodeKind.REFERENCE).findFirst().orElseThrow();
            assertEquals(Optional.of(new AttributeValue.Str("https://example.org")), reference.attribute("refuri"));
            assertEquals(List.of(NodeKind.REFERENCE, NodeKind.PARAGRAPH, NodeKind.DOCUMENT),
                    reference.firstChild().orElseThrow().ancestors().map(Node::kind).toList());
        }
    }

    @Test
    void attributeValues() {
        try (Document doc = Document.parse(
                ".. _label:\n\nText\n\n.. image:: a.png\n   :width: 20\n   :class: one two\n\n3. three\n")) {
            Map<String, AttributeValue> values = new java.util.HashMap<>();
            doc.root().descendants().forEach(n -> n.attributes().forEach((k, v) -> values.put(n.tagName() + "." + k, v)));
            assertEquals(new AttributeValue.Strings(List.of("one", "two")), values.get("image.classes"));
            assertEquals(new AttributeValue.Int(3), values.get("enumerated_list.start"));
            assertEquals("20", values.get("image.width").toString());
            assertEquals(new AttributeValue.Strings(List.of("label")), values.get("paragraph.ids"));
            String described = switch (values.get("enumerated_list.start")) {
                case AttributeValue.Str(String s) -> s;
                case AttributeValue.Strings(List<String> items) -> String.join(" ", items);
                case AttributeValue.Int(long n) -> "int " + n;
                case AttributeValue.Bool(boolean b) -> Boolean.toString(b);
                case AttributeValue.None none -> "";
            };
            assertEquals("int 3", described);
            assertEquals(List.of(new TargetName("label", true, Optional.of("label"))), doc.targetNames());
        }
    }

    @Test
    void attributesKeepTheirOrder() {
        try (Document doc = Document.parse("`a link <https://example.org>`_\n")) {
            Node reference = doc.root().descendants().filter(n -> n.kind() == NodeKind.REFERENCE).findFirst()
                    .orElseThrow();
            assertEquals(List.of("name", "refuri"),
                    List.copyOf(reference.attributes().keySet()));
            assertThrows(UnsupportedOperationException.class, () -> reference.attributes().clear());
        }
    }

    @Test
    void diagnostics() {
        try (Document doc = Document.parse("Some *emphasis.\n\n.. unknown:: x\n",
                ParseOptions.newBuilder().reportLevel(Level.INFO).build())) {
            List<Diagnostic> diagnostics = doc.diagnostics();
            assertTrue(diagnostics.size() >= 2, diagnostics::toString);
            Diagnostic first = diagnostics.getFirst();
            assertEquals(Level.WARNING, first.level());
            assertEquals(1, first.line());
            assertTrue(first.message().contains("Inline emphasis"), first.message());
            assertTrue(first.toString().startsWith("<string>:1: (WARNING) "), first.toString());
            assertEquals(Optional.empty(), first.file());
        }
        try (Document doc = Document.parse("Some *emphasis.\n", ParseOptions.newBuilder().sourceName("a.rst").build())) {
            Diagnostic first = doc.diagnostics().getFirst();
            assertEquals(Optional.of("a.rst"), first.file());
            assertTrue(first.toString().startsWith("a.rst:1: (WARNING) "), first.toString());
        }
    }

    @Test
    void offsetsCountUtf16CodeUnits() {
        String source = "Grüße 😀 *x*\n\n*unclosed\n";
        try (Document doc = Document.parse(source)) {
            Node emphasis = doc.root().descendants().filter(n -> n.kind() == NodeKind.EMPHASIS).findFirst()
                    .orElseThrow();
            Span span = emphasis.span();
            assertEquals("*x*", source.substring(span.start(), span.end()));
            assertEquals(source.indexOf("*x*"), span.column());
            Diagnostic d = doc.diagnostics().getFirst();
            assertEquals(source.indexOf("*unclosed"), d.start());
        }
    }

    @Test
    void errors() {
        byte[] invalid = "café\n".getBytes(StandardCharsets.ISO_8859_1);
        RstxException e = assertThrows(RstxException.class, () -> Document.parse(invalid, ParseOptions.defaults()));
        assertEquals(RstxException.Code.INVALID_UTF8, e.code());
        assertFalse(e.getMessage().isEmpty());
        try (Document doc = Document.parse(invalid, ParseOptions.newBuilder().lossyUtf8(true).build())) {
            assertEquals("caf�\n", doc.source());
        }
        e = assertThrows(RstxException.class,
                () -> Document.parse("x".repeat(100), ParseOptions.newBuilder().maxInputBytes(10).build()));
        assertEquals(RstxException.Code.TOO_LARGE, e.code());
        assertThrows(IllegalArgumentException.class,
                () -> Document.parse("x\n", ParseOptions.newBuilder().tabWidth(-1).build()));
    }

    @Test
    void options() {
        ParseOptions options = ParseOptions.newBuilder()
                .smartQuotes(SmartQuotes.ON)
                .date(Instant.parse("2024-05-06T00:00:00Z"))
                .languageCode("de")
                .defaultRole("literal")
                .build();
        try (Document doc = Document.parse("\"Hello\" -- |today|\n\n.. |today| date:: %Y\n\n:sub:`x`\n", options)) {
            assertTrue(doc.root().asText().contains("„Hello“ – 2024"), doc.root().asText());
        }

        options = ParseOptions.newBuilder().dialect(Dialect.SPHINX).tags("html").build();
        try (Document doc = Document.parse(".. only:: html\n\n   HTML\n\n.. only:: latex\n\n   LaTeX\n", options)) {
            String text = doc.root().asText();
            assertTrue(text.contains("HTML") && !text.contains("LaTeX"), text);
        }
        for (boolean keep : new boolean[] {false, true}) {
            options = ParseOptions.newBuilder().dialect(Dialect.SPHINX).keepWarnings(keep).build();
            try (Document doc = Document.parse("A `b\n", options)) {
                assertEquals(keep, doc.render(Format.HTML).contains("class=\"system-message\""));
            }
        }

        try (Document doc = Document.parse(".. raw:: html\n\n   <b>x</b>\n",
                ParseOptions.newBuilder().rawEnabled(true).build())) {
            assertTrue(doc.render(Format.HTML).contains("<b>x</b>"));
        }

        ParseOptions raw = ParseOptions.newBuilder().rawEnabled(true).build();
        assertEquals(raw, ParseOptions.newBuilder().rawEnabled(true).build());
        assertNotEquals(ParseOptions.defaults(), raw);
        assertEquals(raw, ParseOptions.defaults().toBuilder().rawEnabled(true).build());

        // Values out of range fail where they are set.
        assertThrows(IllegalArgumentException.class, () -> ParseOptions.newBuilder().maxNodes(-1));
        assertThrows(IllegalArgumentException.class, () -> ParseOptions.newBuilder().tabWidth(65));
        assertThrows(IllegalArgumentException.class, () -> ParseOptions.newBuilder().tags("two words"));
        assertThrows(IllegalArgumentException.class, () -> RenderOptions.newBuilder().initialHeaderLevel(7));
        assertThrows(IllegalArgumentException.class, () -> RenderOptions.newBuilder().stylesheetLinks("a.css,b.css"));
        assertThrows(NullPointerException.class,
                () -> RenderOptions.newBuilder().stylesheetLinks(java.util.Arrays.asList("a.css", null)));

        // Both choose how math is written: the call made last decides, whatever came before.
        String url = "https://example.org/MathJax.js";
        RenderOptions mathMl = RenderOptions.newBuilder().mathOutput(MathOutput.MATHML).build();
        assertEquals(mathMl, RenderOptions.newBuilder().mathJaxUrl(url).mathOutput(MathOutput.MATHML).build());
        assertNotEquals(mathMl, RenderOptions.newBuilder().mathOutput(MathOutput.MATHML).mathJaxUrl(url).build());
    }

    @Test
    void render() {
        try (Document doc = Document.parse("Title\n=====\n\nText with :math:`x^2`.\n\nSection\n-------\n\nMore.\n")) {
            String html = doc.render(Format.HTML,
                    RenderOptions.newBuilder().initialHeaderLevel(3).mathOutput(MathOutput.MATHML).build());
            assertTrue(html.contains("<h3") && html.contains("<math"), html);
            String page = doc.render(Format.HTML_PAGE, RenderOptions.newBuilder().stylesheetLinks("a.css", "b.css")
                    .build());
            assertTrue(page.contains("href=\"a.css\"") && page.contains("href=\"b.css\""), page);
            Map<String, String> parts = doc.htmlParts();
            assertEquals("Title", parts.get("title"));
            assertTrue(parts.get("body").contains("More."));
            assertEquals("whole", parts.keySet().iterator().next());
            assertTrue(doc.render(Format.MARKDOWN).startsWith("# Title"));
            assertThrows(IllegalArgumentException.class,
                    () -> doc.render(Format.HTML, RenderOptions.newBuilder().initialHeaderLevel(9).build()));
        }
    }

    @Test
    void htmlPartsWithEscapes() {
        try (Document doc = Document.parse("\"Quotes\" \\\\ and ünïcödé\n=========================\n")) {
            assertEquals("&quot;Quotes&quot; \\ and ünïcödé", doc.htmlParts().get("title"));
        }
    }

    @Test
    void convert() {
        assertEquals("Hello, world!\n", Rstx.convert("Hello, *world*!\n", Format.TEXT));
        assertTrue(Rstx.convert("Hello\n", Format.PSEUDO_XML).startsWith("<document source=\"<string>\">"));
        assertEquals("", Rstx.convert("", Format.TEXT));
    }

    @Test
    void xml() {
        assertTrue(Rstx.convert("Hello\n", Format.XML).endsWith("<paragraph>Hello</paragraph></document>"));
        try (Document doc = Document.parse("Hello\n")) {
            String xml = doc.render(Format.XML, RenderOptions.newBuilder().xmlIndents(true).build());
            assertTrue(xml.endsWith("\n    <paragraph>Hello</paragraph>\n</document>\n"), xml);
        }
    }

    @Test
    void manPages() {
        String page = Rstx.convert("Name\n====\n\nSee https://example.org.\n", Format.MAN);
        assertTrue(page.contains("\\%<https://\\:example\\:.org>"), page);
        try (Document doc = Document.parse("See https://example.org.\n")) {
            page = doc.render(Format.MAN, RenderOptions.newBuilder().manMacroReferences(true).build());
            assertTrue(page.contains(".UR \\%https://\\:example\\:.org\n"), page);
        }
    }

    @Test
    void latex() {
        String src = "Title\n=====\n\n.. contents::\n\nSection\n-------\n\nText [Knuth84]_.\n";
        String latex = Rstx.convert(src, Format.LATEX);
        assertTrue(latex.startsWith("\\documentclass[a4paper]{article}\n"), latex);
        assertTrue(latex.contains("\n\\tableofcontents\n"), latex);
        var parseOptions = ParseOptions.newBuilder().citationsByWriter(true).build();
        try (Document doc = Document.parse(src, parseOptions)) {
            latex = doc.render(Format.XETEX,
                    RenderOptions.newBuilder().latexDocumentClass("report").latexBibtex("alpha", "refs").build());
            assertTrue(latex.startsWith("\\documentclass[a4paper]{report}\n"), latex);
            assertTrue(latex.contains("\\cite{Knuth84}"), latex);
            assertTrue(latex.contains("\\bibliographystyle{alpha}\n\\bibliography{refs}"), latex);
        }
    }

    @Test
    void typst() {
        try (Document doc = Document.parse("Hi *there*\n")) {
            var options = RenderOptions.newBuilder().typstPreamble(false).build();
            assertEquals("Hi #emph[there]\n", doc.render(Format.TYPST, options));
            assertTrue(doc.render(Format.DOCBOOK).contains("<para>Hi <emphasis>there</emphasis></para>"));
        }
    }

    @Test
    void odt() {
        byte[] pkg = Rstx.convertBytes("Hi\n", Format.ODT);
        assertEquals("PK\u0003\u0004", new String(pkg, 0, 4, StandardCharsets.ISO_8859_1));
        try (Document doc = Document.parse("Hi\n\n.. comment\n")) {
            var options = RenderOptions.newBuilder().odtCreator("Me").odtDate(Instant.EPOCH).build();
            String text = new String(doc.renderBytes(Format.ODT, options), StandardCharsets.ISO_8859_1);
            assertTrue(text.contains("<dc:creator>Me</dc:creator><text:p>comment"), text);
        }
    }

    @Test
    void close() {
        Document doc = Document.parse("Text\n");
        Node root = doc.root();
        doc.close();
        doc.close();
        assertThrows(IllegalStateException.class, () -> doc.render(Format.HTML));
        assertSame(root, doc.root());
        assertEquals("Text", root.asText());
        assertEquals("Text\n", doc.source());

        Document unread = Document.parse("Text\n");
        unread.close();
        assertThrows(IllegalStateException.class, unread::root);
    }

    @Test
    void concurrentUse() throws Exception {
        try (Document doc = Document.parse("Title\n=====\n\nText.\n");
                ExecutorService executor = Executors.newVirtualThreadPerTaskExecutor()) {
            List<Future<?>> futures = new ArrayList<>();
            for (int i = 0; i < 16; i++) {
                futures.add(executor.submit(() -> {
                    doc.render(Format.HTML);
                    doc.root();
                    try (Document other = Document.parse("*x*\n")) {
                        return other.render(Format.TEXT);
                    }
                }));
            }
            for (Future<?> f : futures) {
                assertEquals("x\n", f.get());
            }
        }
    }

    @Test
    void kinds() {
        assertEquals("pending_xref", NodeKind.PENDING_XREF.tagName());
        assertEquals("#text", NodeKind.TEXT.tagName());
        assertEquals(NodeKind.UNKNOWN, NodeKind.of(100000));
        for (NodeKind kind : NodeKind.values()) {
            if (kind != NodeKind.UNKNOWN) {
                assertEquals(Rstx.kindName(kind.code), kind.tagName());
                assertSame(kind, NodeKind.of(kind.code));
            }
        }
    }
}
