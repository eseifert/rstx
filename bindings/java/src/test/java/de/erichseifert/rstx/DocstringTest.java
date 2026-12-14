// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.List;
import org.junit.jupiter.api.Test;

class DocstringTest {
    private static final String GOOGLE = "Fetch rows.\n\n"
            + "    Args:\n"
            + "        table (Table): The table.\n"
            + "        keys: The *keys*.\n\n"
            + "    Returns:\n"
            + "        dict: The rows.\n"
            + "    ";

    @Test
    void parseDocstring() {
        try (Document doc = Document.parseDocstring(GOOGLE)) {
            String xml = doc.render(Format.PSEUDO_XML);
            for (String part : List.of("Parameters", "table", "Returns", "The rows.", "<emphasis>")) {
                assertTrue(xml.contains(part), part + " in " + xml);
            }
            // Spans point into the docstring.
            Node emphasis = doc.root().descendants().filter(n -> n.kind() == NodeKind.EMPHASIS).findFirst()
                    .orElseThrow();
            assertEquals("*keys*", GOOGLE.substring(emphasis.span().start(), emphasis.span().end()));
            assertEquals(GOOGLE, doc.source());
            // The Sphinx dialect groups the fields.
            assertTrue(xml.contains("<desc_content") || xml.contains("<field_list"), xml);
        }
    }

    @Test
    void options() {
        try (Document doc = Document.parseDocstring(GOOGLE,
                DocstringOptions.newBuilder().style(DocstringStyle.REST).build(), ParseOptions.defaults())) {
            assertTrue(doc.root().asText().contains("Args:"), doc.root().asText());
        }

        DocstringOptions options = DocstringOptions.newBuilder()
                .useParam(false)
                .preprocessTypes(true)
                .typeAlias("Table", "mod.Table")
                .customSection("Side Effects")
                .build();
        assertEquals(options, options.toBuilder().build());
        try (Document doc = Document.parseDocstring("Summary.\n\nArgs:\n    x (Table): An x.\n\nSide Effects:\n    Many.\n",
                options, ParseOptions.newBuilder().dialect(Dialect.DOCUTILS).build())) {
            String xml = doc.render(Format.PSEUDO_XML);
            for (String part : List.of("mod.Table", "Side Effects", "Many.")) {
                assertTrue(xml.contains(part), part + " in " + xml);
            }
        }
    }

    @Test
    void sphinxDialectByDefault() {
        String docstring = "Do it.\n\n:param x: An x.\n\n.. versionadded:: 1.0\n";
        try (Document doc = Document.parseDocstring(docstring)) {
            assertTrue(doc.diagnostics().isEmpty(), doc.diagnostics()::toString);
        }
        try (Document doc = Document.parseDocstring(docstring, DocstringOptions.defaults(),
                ParseOptions.newBuilder().dialect(Dialect.DOCUTILS).build())) {
            assertTrue(doc.diagnostics().stream().anyMatch(d -> d.message().contains("versionadded")),
                    doc.diagnostics()::toString);
        }
    }
}
