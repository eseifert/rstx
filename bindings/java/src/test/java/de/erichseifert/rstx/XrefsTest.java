// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import org.junit.jupiter.api.Test;

class XrefsTest {
    private static final String SOURCE =
            "See :doc:`guide`, :doc:`Mine <other>`, :py:func:`spam.eggs` and :ref:`nowhere`.\n";

    @Test
    void xrefs() {
        List<Xref> asked = new ArrayList<>();
        XrefResolver resolver = ref -> {
            asked.add(ref);
            return switch (ref.kind()) {
                case "doc" -> Optional.of(XrefTarget.of(ref.target() + ".html", "The Guide"));
                case "func" -> Optional.of(XrefTarget.of("api.html#" + ref.target()));
                default -> Optional.empty();
            };
        };
        ParseOptions options = ParseOptions.newBuilder().dialect(Dialect.SPHINX).xrefs(resolver).build();
        try (Document doc = Document.parse(SOURCE, options)) {
            assertEquals(List.of(
                    new Xref("std", "doc", "guide", Optional.empty()),
                    new Xref("std", "doc", "other", Optional.of("Mine")),
                    new Xref("py", "func", "spam.eggs", Optional.empty()),
                    new Xref("std", "ref", "nowhere", Optional.empty())), asked);
            String html = doc.render(Format.HTML);
            for (String part : List.of("href=\"guide.html\"", "The Guide", "href=\"other.html\"", "Mine",
                    "href=\"api.html#spam.eggs\"")) {
                assertTrue(html.contains(part), part + " in " + html);
            }
            assertFalse(html.contains("nowhere.html"), html);
        }

        asked.clear();
        Document.parse(SOURCE, options.toBuilder().noXrefs().build()).close();
        assertEquals(List.of(), asked);
    }

    @Test
    void exceptionsAreThrownAgain() {
        UnsupportedOperationException broken = new UnsupportedOperationException("resolver");
        ParseOptions options = ParseOptions.newBuilder().dialect(Dialect.SPHINX).xrefs(ref -> {
            throw broken;
        }).build();
        assertSame(broken, assertThrows(UnsupportedOperationException.class,
                () -> Document.parse(":doc:`a`\n", options)));
    }
}
