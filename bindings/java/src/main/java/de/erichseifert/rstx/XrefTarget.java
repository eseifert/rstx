// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Objects;
import java.util.Optional;

/**
 * Where an {@link XrefResolver} found that a cross-reference leads.
 *
 * @param uri the URI the reference links to
 * @param title the text a reference without a title of its own shows, such as the title of the section it refers to;
 *     without one, it shows its target
 */
public record XrefTarget(String uri, Optional<String> title) {
    /** Checks the components. */
    public XrefTarget {
        Objects.requireNonNull(uri, "uri");
        Objects.requireNonNull(title, "title");
    }

    /** Returns a target at {@code uri}, without a title. */
    public static XrefTarget of(String uri) {
        return new XrefTarget(uri, Optional.empty());
    }

    /** Returns a target at {@code uri} with {@code title}. */
    public static XrefTarget of(String uri, String title) {
        return new XrefTarget(uri, Optional.of(title));
    }
}
