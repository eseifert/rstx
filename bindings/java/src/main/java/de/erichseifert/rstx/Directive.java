// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.Objects;

/**
 * A directive written in Java: what it accepts, with the names of docutils' {@code Directive} attributes, and the
 * function that builds its nodes. It accepts any options, as text ({@link ExtensionContext#option}). Directives are
 * immutable and made with a {@link Builder}, or with {@link #of} for one without arguments and content.
 *
 * {@snippet :
 * Directive aside = Directive.newBuilder(context -> List.of(...))
 *         .requiredArguments(1)
 *         .finalArgumentWhitespace(true)
 *         .hasContent(true)
 *         .build();
 * }
 */
public final class Directive {
    private final int requiredArguments;
    private final int optionalArguments;
    private final boolean finalArgumentWhitespace;
    private final boolean hasContent;
    private final Extension function;

    private Directive(Builder builder) {
        requiredArguments = builder.requiredArguments;
        optionalArguments = builder.optionalArguments;
        finalArgumentWhitespace = builder.finalArgumentWhitespace;
        hasContent = builder.hasContent;
        function = builder.function;
    }

    /** Returns a directive without arguments and content that builds its nodes with {@code function}. */
    public static Directive of(Extension function) {
        return newBuilder(function).build();
    }

    /** Returns a builder of a directive that builds its nodes with {@code function}, without arguments and content. */
    public static Builder newBuilder(Extension function) {
        return new Builder(function);
    }

    /** Returns the number of arguments the directive requires. */
    public int requiredArguments() {
        return requiredArguments;
    }

    /** Returns the number of arguments it accepts beyond those it requires. */
    public int optionalArguments() {
        return optionalArguments;
    }

    /** Returns whether its last argument may contain whitespace. */
    public boolean finalArgumentWhitespace() {
        return finalArgumentWhitespace;
    }

    /** Returns whether it takes content. */
    public boolean hasContent() {
        return hasContent;
    }

    /** Returns the function that builds its nodes. */
    public Extension function() {
        return function;
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof Directive d && requiredArguments == d.requiredArguments
                && optionalArguments == d.optionalArguments && finalArgumentWhitespace == d.finalArgumentWhitespace
                && hasContent == d.hasContent && function.equals(d.function);
    }

    @Override
    public int hashCode() {
        return Objects.hash(requiredArguments, optionalArguments, finalArgumentWhitespace, hasContent, function);
    }

    @Override
    public String toString() {
        return "Directive[requiredArguments=" + requiredArguments + ", optionalArguments=" + optionalArguments
                + ", finalArgumentWhitespace=" + finalArgumentWhitespace + ", hasContent=" + hasContent + "]";
    }

    /** Builds a {@link Directive}. Builders are not thread-safe. */
    public static final class Builder {
        private final Extension function;
        private int requiredArguments;
        private int optionalArguments;
        private boolean finalArgumentWhitespace;
        private boolean hasContent;

        private Builder(Extension function) {
            this.function = Objects.requireNonNull(function, "function");
        }

        /**
         * Sets the number of arguments the directive requires (default 0).
         *
         * @throws IllegalArgumentException if {@code count} is negative
         */
        public Builder requiredArguments(int count) {
            requiredArguments = count(count);
            return this;
        }

        /**
         * Sets the number of arguments it accepts beyond those it requires (default 0).
         *
         * @throws IllegalArgumentException if {@code count} is negative
         */
        public Builder optionalArguments(int count) {
            optionalArguments = count(count);
            return this;
        }

        /** Lets its last argument contain whitespace (default false). */
        public Builder finalArgumentWhitespace(boolean allowed) {
            finalArgumentWhitespace = allowed;
            return this;
        }

        /** Says whether it takes content (default false). */
        public Builder hasContent(boolean hasContent) {
            this.hasContent = hasContent;
            return this;
        }

        /** Returns the directive. */
        public Directive build() {
            return new Directive(this);
        }

        private static int count(int count) {
            if (count < 0) {
                throw new IllegalArgumentException("negative number of arguments: " + count);
            }
            return count;
        }
    }
}
