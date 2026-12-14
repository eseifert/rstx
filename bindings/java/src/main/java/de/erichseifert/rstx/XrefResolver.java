// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Optional;

/**
 * Resolves the cross-references that a document in the Sphinx dialect cannot resolve itself, such as {@code :doc:}
 * and {@code :ref:} to other documents, for {@link ParseOptions.Builder#xrefs}. rstx has no model of a project of
 * several documents: the host knows them.
 *
 * {@snippet :
 * XrefResolver resolver = ref -> ref.kind().equals("doc")
 *         ? Optional.of(XrefTarget.of(ref.target() + ".html"))
 *         : Optional.empty(); // shown as text
 * }
 *
 * <p>It is called on the thread that parses, during the parse; a resolver of options that several threads parse with
 * at once must be thread-safe. Its exceptions are thrown again by
 * {@link Document#parse(String, ParseOptions)} once the library returns.
 */
@FunctionalInterface
public interface XrefResolver {
    /** Returns where {@code ref} leads, or nothing if the resolver does not know its target. */
    Optional<XrefTarget> resolve(Xref ref);
}
