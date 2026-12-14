// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.List;

/**
 * The function of a directive or role written in Java: it builds nodes with its {@link ExtensionContext} and returns
 * those that take the place of the directive or role. It is called on the thread that parses, during the parse; an
 * extension of options that several threads parse with at once must be thread-safe.
 *
 * <p>An {@link ExtensionException} becomes a system message in place of the directive or role. Other exceptions,
 * which are bugs, are thrown again by {@link Document#parse(String, ParseOptions)} once the library returns.
 */
@FunctionalInterface
public interface Extension {
    /**
     * Builds the nodes of a directive or role.
     *
     * @param context the directive's or role's parts and the means to build its nodes, valid during the call
     * @return the elements, made with {@code context}, that take the place of the directive or role, in order
     * @throws ExtensionException if the directive or role cannot be used as it is written
     */
    List<ExtensionContext.Element> run(ExtensionContext context) throws ExtensionException;
}
