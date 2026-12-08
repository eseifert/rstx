// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Objects;
import java.util.Optional;

/**
 * A cross-reference that a document cannot resolve itself, which an {@link XrefResolver} gets.
 *
 * @param domain the domain, such as {@code std} or {@code py}; empty for {@code :any:}
 * @param kind the type of the reference, such as {@code ref}, {@code doc} or {@code func}
 * @param target the target, such as a label, a document or a qualified name
 * @param title the title written with the reference, as in {@code :doc:`Title <target>`}
 */
public record Xref(String domain, String kind, String target, Optional<String> title) {
    /** Checks the components. */
    public Xref {
        Objects.requireNonNull(domain, "domain");
        Objects.requireNonNull(kind, "kind");
        Objects.requireNonNull(target, "target");
        Objects.requireNonNull(title, "title");
    }
}
