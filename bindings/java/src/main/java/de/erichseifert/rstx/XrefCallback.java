// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.MemorySegment;
import java.lang.invoke.MethodHandles;
import java.util.Optional;

/** The library's cross-reference resolver callback, which calls the {@link XrefResolver} of its user data. */
final class XrefCallback {
    private XrefCallback() {}

    // The results of a resolver (RSTX_XREF_*).
    private static final int NOT_FOUND = 0;
    private static final int FOUND = 1;

    static final MemorySegment RESOLVER = Native.upcall(MethodHandles.lookup(), XrefCallback.class, "resolve",
            FunctionDescriptor.of(JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, ADDRESS, JAVA_LONG, ADDRESS, JAVA_LONG,
                    ADDRESS, JAVA_LONG, ADDRESS));

    /** Sets {@code resolver} in the library's parse options. */
    static void apply(MemorySegment options, XrefResolver resolver, Callbacks callbacks) {
        Native.check(Native.optionsSetXrefResolver(options, RESOLVER, callbacks.add(resolver)));
    }

    /** The resolver: returns an {@code RSTX_XREF_*} value and throws nothing. */
    private static int resolve(MemorySegment userData, MemorySegment domain, long domainLen, MemorySegment kind,
            long kindLen, MemorySegment target, long targetLen, MemorySegment title, long titleLen,
            MemorySegment sink) {
        Callbacks.Entry entry = Callbacks.entry(userData);
        if (entry == null || !(entry.value() instanceof XrefResolver resolver)) {
            return NOT_FOUND;
        }
        try {
            Xref ref = new Xref(Native.string(domain, domainLen), Native.string(kind, kindLen),
                    Native.string(target, targetLen),
                    title.equals(MemorySegment.NULL) ? Optional.empty() : Optional.of(Native.string(title, titleLen)));
            Optional<XrefTarget> found = resolver.resolve(ref);
            if (found == null || found.isEmpty()) {
                return NOT_FOUND;
            }
            try (Arena arena = Arena.ofConfined()) {
                MemorySegment uri = Native.utf8(arena, found.get().uri());
                Native.check(Native.xrefSinkSetUri(sink, uri, uri.byteSize()));
                if (found.get().title().isPresent()) {
                    MemorySegment text = Native.utf8(arena, found.get().title().get());
                    Native.check(Native.xrefSinkSetTitle(sink, text, text.byteSize()));
                }
            }
            return FOUND;
        } catch (Throwable t) {
            entry.owner().keep(t);
            return NOT_FOUND;
        }
    }
}
