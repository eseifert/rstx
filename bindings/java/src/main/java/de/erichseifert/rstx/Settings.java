// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Option values by the library's option ids, in the order they were last set (where the order matters, the option
 * set last decides).
 */
final class Settings {
    /** Sets an integer option of a handle; returns a status. */
    @FunctionalInterface
    interface IntSetter {
        int set(MemorySegment handle, int option, long value);
    }

    /** Sets a string option of a handle; returns a status. */
    @FunctionalInterface
    interface StrSetter {
        int set(MemorySegment handle, int option, MemorySegment value, long len);
    }

    private final LinkedHashMap<Integer, Object> values;

    Settings() {
        values = new LinkedHashMap<>();
    }

    Settings(Settings other) {
        values = new LinkedHashMap<>(other.values);
    }

    void put(int option, long value) {
        values.remove(option);
        values.put(option, value);
    }

    void put(int option, boolean value) {
        put(option, value ? 1L : 0L);
    }

    void put(int option, String value) {
        values.remove(option);
        values.put(option, value);
    }

    /** Unsets {@code option}. */
    void remove(int option) {
        values.remove(option);
    }

    /** Returns the value of the string option {@code option}, or null if it is not set. */
    String string(int option) {
        return values.get(option) instanceof String s ? s : null;
    }

    /** Returns whether {@code option} is set. */
    boolean contains(int option) {
        return values.containsKey(option);
    }

    /** Sets the options of the library's {@code handle}. */
    void apply(MemorySegment handle, Arena arena, IntSetter setInt, StrSetter setStr) {
        for (Map.Entry<Integer, Object> e : values.entrySet()) {
            if (e.getValue() instanceof String s) {
                MemorySegment bytes = Native.utf8(arena, s);
                Native.check(setStr.set(handle, e.getKey(), bytes, bytes.byteSize()));
            } else {
                Native.check(setInt.set(handle, e.getKey(), (Long) e.getValue()));
            }
        }
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof Settings s && values.equals(s.values);
    }

    @Override
    public int hashCode() {
        return values.hashCode();
    }
}
