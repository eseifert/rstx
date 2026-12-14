// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.util.List;
import java.util.Objects;

/**
 * The value of an attribute of a node: a string, a list of strings (such as {@code ids} or {@code classes}), an
 * integer, a boolean, or no value. A {@code switch} over the records takes it apart:
 *
 * {@snippet :
 * String text = switch (value) {
 *     case AttributeValue.Str(String s) -> s;
 *     case AttributeValue.Strings(List<String> items) -> String.join(" ", items);
 *     case AttributeValue.Int(long n) -> Long.toString(n);
 *     case AttributeValue.Bool(boolean b) -> Boolean.toString(b);
 *     case AttributeValue.None none -> "";
 * };
 * }
 */
public sealed interface AttributeValue {
    /**
     * A string.
     *
     * @param value the string
     */
    record Str(String value) implements AttributeValue {
        /** Checks the value. */
        public Str {
            Objects.requireNonNull(value, "value");
        }

        @Override
        public String toString() {
            return value;
        }
    }

    /**
     * A list of strings.
     *
     * @param items the strings, an unmodifiable list
     */
    record Strings(List<String> items) implements AttributeValue {
        /** Copies the items. */
        public Strings {
            items = List.copyOf(items);
        }

        @Override
        public String toString() {
            return items.toString();
        }
    }

    /**
     * An integer.
     *
     * @param value the integer
     */
    record Int(long value) implements AttributeValue {
        @Override
        public String toString() {
            return Long.toString(value);
        }
    }

    /**
     * A boolean.
     *
     * @param value the boolean
     */
    record Bool(boolean value) implements AttributeValue {
        @Override
        public String toString() {
            return Boolean.toString(value);
        }
    }

    /**
     * No value: Python's {@code None}, as Sphinx gives the {@code label} of an equation without one. It has one
     * instance, as Python's {@code None}.
     */
    enum None implements AttributeValue {
        /** The value. */
        INSTANCE;

        @Override
        public String toString() {
            return "None";
        }
    }
}
