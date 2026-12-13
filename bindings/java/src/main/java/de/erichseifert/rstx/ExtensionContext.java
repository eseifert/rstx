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
import java.util.List;
import java.util.Objects;
import java.util.Optional;

/**
 * What a directive or role written in Java runs with: its parts (name, arguments, options and content of a directive,
 * text of a role) and the means to build its nodes. It is valid only during the call of its {@link Extension}; its
 * methods throw {@link IllegalStateException} afterwards. Methods that build nodes throw
 * {@link IllegalArgumentException} if the library refuses what they ask, such as appending an element that already
 * has a parent, and an {@link RstxException} with the code {@link RstxException.Code#TOO_LARGE} once the document
 * reached its node limit ({@link ParseOptions.Builder#maxNodes}): an extension that lets that one pass becomes a
 * system message, as problems of the document do, while the parse goes on.
 */
public final class ExtensionContext {
    /** The library's directive and role callback, which runs the {@link Extension} of its user data. */
    static final MemorySegment RUN = Native.upcall(MethodHandles.lookup(), ExtensionContext.class, "run",
            FunctionDescriptor.of(JAVA_INT, ADDRESS, ADDRESS));

    // Statuses the callback returns (RSTX_OK, RSTX_ERROR_INVALID_ARGUMENT, RSTX_ERROR_INTERNAL).
    private static final int OK = 0;
    private static final int FAILED = 2;
    private static final int INTERNAL = 6;

    /** The library's context; {@link MemorySegment#NULL} once the call is done. */
    private MemorySegment cx;
    private final Arena arena;

    private ExtensionContext(MemorySegment cx, Arena arena) {
        this.cx = cx;
        this.arena = arena;
    }

    /**
     * An element that the directive or role made, not attached to the tree yet. Its methods build it; they are valid
     * only during the call of its {@link Extension}.
     */
    public final class Element {
        private final int id;

        private Element(int id) {
            this.id = id;
        }

        private ExtensionContext outer() {
            return ExtensionContext.this;
        }

        /** Appends a text node with {@code text}. */
        public Element appendText(String text) {
            MemorySegment bytes = utf8(text);
            Native.check(Native.contextAppendText(live(), id, bytes, bytes.byteSize()));
            return this;
        }

        /** Appends {@code child}, which has no parent yet. */
        public Element appendChild(Element child) {
            Native.check(Native.contextAppendChild(live(), id, own(child).id));
            return this;
        }

        /** Sets the string attribute {@code name} to {@code value}. */
        public Element setAttribute(String name, String value) {
            MemorySegment key = utf8(name);
            MemorySegment bytes = utf8(value);
            Native.check(Native.contextSetAttribute(live(), id, key, key.byteSize(), bytes, bytes.byteSize()));
            return this;
        }

        /** Adds the class {@code name} to the element's {@code classes}. */
        public Element addClass(String name) {
            MemorySegment bytes = utf8(name);
            Native.check(Native.contextAddClass(live(), id, bytes, bytes.byteSize()));
            return this;
        }

        /**
         * Parses {@code text} for inline markup into the element (directives only); system messages about the markup
         * are placed after the directive's nodes.
         */
        public Element parseInline(String text) {
            MemorySegment bytes = utf8(text);
            Native.check(Native.contextParseInline(live(), id, bytes, bytes.byteSize()));
            return this;
        }

        /** Has the directive's content parsed as reStructuredText into the element once the function returns. */
        public Element parseContent() {
            Native.check(Native.contextParseContent(live(), id));
            return this;
        }

        /** Makes the directive's {@code name} option, if given, a name of the element (a hyperlink target). */
        public Element addName() {
            Native.check(Native.contextAddName(live(), id));
            return this;
        }
    }

    private MemorySegment live() {
        if (cx.equals(MemorySegment.NULL)) {
            throw new IllegalStateException("the context is used after its call");
        }
        return cx;
    }

    private Element own(Element element) {
        if (element.outer() != this) {
            throw new IllegalArgumentException("the element was made by another context");
        }
        return element;
    }

    private MemorySegment utf8(String s) {
        live();
        return Native.utf8(arena, Objects.requireNonNull(s));
    }

    /** Calls a function of the library that stores a string, and returns the string, or empty if it fails. */
    private Optional<String> string(StringGetter getter) {
        MemorySegment ptr = arena.allocate(ADDRESS);
        MemorySegment len = arena.allocate(JAVA_LONG);
        if (getter.get(live(), ptr, len) != Native.OK) {
            return Optional.empty();
        }
        return Optional.of(Native.string(ptr, len));
    }

    @FunctionalInterface
    private interface StringGetter {
        int get(MemorySegment cx, MemorySegment ptr, MemorySegment len);
    }

    /** Returns the name of the directive or role, as written. */
    public String name() {
        return string(Native::contextName).orElse("");
    }

    /** Returns the arguments of a directive; empty for a role. */
    public List<String> arguments() {
        MemorySegment count = arena.allocate(JAVA_INT);
        if (Native.contextArgumentCount(live(), count) != Native.OK) {
            return List.of();
        }
        String[] arguments = new String[count.get(JAVA_INT, 0)];
        for (int i = 0; i < arguments.length; i++) {
            int index = i;
            arguments[i] = string((c, ptr, len) -> Native.contextArgument(c, index, ptr, len)).orElse("");
        }
        return List.of(arguments);
    }

    /**
     * Returns the value of the directive's option {@code name} (lowercase), empty for an option without a value, if
     * the option was given.
     */
    public Optional<String> option(String name) {
        MemorySegment key = utf8(name);
        return string((c, ptr, len) -> Native.contextOption(c, key, key.byteSize(), ptr, len));
    }

    /** Returns the content of a directive, its lines joined with {@code \n}; empty for a role. */
    public String content() {
        return string(Native::contextContent).orElse("");
    }

    /** Returns the text of a role, backslash escapes resolved; empty for a directive. */
    public String text() {
        return string(Native::contextText).orElse("");
    }

    /**
     * Returns how many more bytes of text and attribute values the document can store before it reaches the node
     * limit ({@link ParseOptions.Builder#maxNodes} and {@link ParseOptions.Builder#maxNodesPerInputByte}; 0 once it
     * was reached): a function that builds large text can stop once it outgrows this, as appending it would fail
     * anyway.
     */
    public long remainingBytes() {
        MemorySegment bytes = arena.allocate(JAVA_LONG);
        Native.check(Native.contextRemainingBytes(live(), bytes));
        return bytes.get(JAVA_LONG, 0);
    }

    /**
     * Makes a new element of {@code kind}, not attached to the tree yet.
     *
     * @throws IllegalArgumentException for {@link NodeKind#TEXT} and {@link NodeKind#UNKNOWN}, which are no elements
     *     that can be made
     */
    public Element newElement(NodeKind kind) {
        if (kind == NodeKind.UNKNOWN) {
            throw new IllegalArgumentException("an unknown kind");
        }
        MemorySegment id = arena.allocate(JAVA_INT);
        Native.check(Native.contextNewElement(live(), kind.code, id));
        return new Element(id.get(JAVA_INT, 0));
    }

    /** The callback: runs the extension and places its elements; returns a status and throws nothing. */
    private static int run(MemorySegment userData, MemorySegment cx) {
        Callbacks.Entry entry = Callbacks.entry(userData);
        if (entry == null || !(entry.value() instanceof Extension extension)) {
            return INTERNAL;
        }
        try (Arena arena = Arena.ofConfined()) {
            ExtensionContext context = new ExtensionContext(cx, arena);
            try {
                List<Element> elements = extension.run(context);
                if (elements != null) {
                    for (Element element : elements) {
                        Native.check(Native.contextEmit(cx, context.own(element).id));
                    }
                }
                return OK;
            } catch (ExtensionException e) {
                setError(cx, arena, e.level(), e.getMessage());
            } catch (RstxException e) {
                if (e.code() == RstxException.Code.TOO_LARGE) {
                    // The document reached its node limit: a problem of the document, not of the extension.
                    setError(cx, arena, Level.SEVERE, e.getMessage());
                } else {
                    entry.owner().keep(e);
                    setError(cx, arena, Level.ERROR, e.toString());
                }
            } catch (Throwable t) {
                entry.owner().keep(t);
                setError(cx, arena, Level.ERROR, t.toString());
            } finally {
                context.cx = MemorySegment.NULL;
            }
            return FAILED;
        } catch (Throwable t) {
            entry.owner().keep(t);
            return INTERNAL;
        }
    }

    private static void setError(MemorySegment cx, Arena arena, Level level, String message) {
        MemorySegment bytes = Native.utf8(arena, message);
        int ignored = Native.contextSetError(cx, level.ordinal(), bytes, bytes.byteSize());
    }
}
