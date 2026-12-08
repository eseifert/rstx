// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Objects;
import java.util.Optional;

/**
 * The name of a target of a document, as docutils' {@code document.nameids} and {@code nametypes} hold it.
 *
 * @param name the normalised name (lowercase, whitespace collapsed)
 * @param explicit whether an explicit target ({@code .. _name:}, a footnote or a citation) has the name, rather
 *     than an implicit one (a section title)
 * @param id the id of the element with the name; empty if several elements have it
 */
public record TargetName(String name, boolean explicit, Optional<String> id) {
    /** Checks the components. */
    public TargetName {
        Objects.requireNonNull(name, "name");
        Objects.requireNonNull(id, "id");
    }
}
