// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Objects;

/**
 * A directive written in Java: what it accepts, and the function that builds its nodes. It accepts any options, as
 * text ({@link ExtensionContext#option}).
 *
 * {@snippet :
 * Directive aside = new Directive(1, 0, true, true, context -> List.of(...));
 * }
 *
 * @param arguments the number of arguments it requires
 * @param optionalArguments the number of arguments it accepts beyond those
 * @param finalArgumentWhitespace whether its last argument may contain whitespace
 * @param content whether it takes content
 * @param run the function that builds its nodes
 */
public record Directive(int arguments, int optionalArguments, boolean finalArgumentWhitespace, boolean content,
        Extension run) {
    /** Checks the components. */
    public Directive {
        if (arguments < 0 || optionalArguments < 0) {
            throw new IllegalArgumentException("negative number of arguments");
        }
        Objects.requireNonNull(run, "run");
    }

    /** Returns a directive without arguments and content. */
    public static Directive of(Extension run) {
        return new Directive(0, 0, false, false, run);
    }

    /** Returns a directive without arguments that takes content. */
    public static Directive withContent(Extension run) {
        return new Directive(0, 0, false, true, run);
    }
}
