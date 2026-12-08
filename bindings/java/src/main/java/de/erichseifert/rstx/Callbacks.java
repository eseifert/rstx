// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import java.lang.foreign.MemorySegment;
import java.lang.reflect.UndeclaredThrowableException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;

/**
 * The Java objects the library's callbacks use during one call into it, such as a parse. The library gets the id of
 * an entry as user data; the entries are removed when the call is done.
 *
 * <p>An exception must not leave an upcall (the JVM would end), so a callback catches what it does not report to the
 * library, keeps it here and reports a failure; once the library returns, {@link #close()} throws it again on the
 * calling thread.
 */
final class Callbacks implements AutoCloseable {
    /** What a callback's user data stands for. */
    record Entry(Object value, Callbacks owner) {}

    private static final ConcurrentHashMap<Long, Entry> ENTRIES = new ConcurrentHashMap<>();
    private static final AtomicLong NEXT_ID = new AtomicLong(1);

    private final List<Long> ids = new ArrayList<>();
    private Throwable caught;

    /** Returns the user data for a callback that uses {@code value}. */
    MemorySegment add(Object value) {
        long id = NEXT_ID.getAndIncrement();
        ENTRIES.put(id, new Entry(value, this));
        ids.add(id);
        return MemorySegment.ofAddress(id);
    }

    /** Returns the entry of a callback's user data, or null if there is none. */
    static Entry entry(MemorySegment userData) {
        return ENTRIES.get(userData.address());
    }

    /** Keeps the first exception of a callback; later ones are suppressed by it. */
    synchronized void keep(Throwable t) {
        if (caught == null) {
            caught = t;
        } else if (caught != t) {
            caught.addSuppressed(t);
        }
    }

    /** Removes the entries, then throws the exception a callback threw, if any. */
    @Override
    public void close() {
        ids.forEach(ENTRIES::remove);
        ids.clear();
        Throwable t;
        synchronized (this) {
            t = caught;
            caught = null;
        }
        switch (t) {
            case null -> {}
            case RuntimeException e -> throw e;
            case Error e -> throw e;
            default -> throw new UndeclaredThrowableException(t);
        }
    }
}
