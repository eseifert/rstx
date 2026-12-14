// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.lang.ref.Cleaner;
import java.lang.ref.Reference;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.SequencedMap;
import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantReadWriteLock;
import java.util.function.Function;

/**
 * A parsed document. It holds the document in the C library until it is closed; without {@link #close()}, the
 * garbage collector frees it some time after it is no longer used. Its methods may be called from several threads
 * at once.
 *
 * {@snippet :
 * try (Document doc = Document.parse(text, ParseOptions.newBuilder().languageCode("de").build())) {
 *     doc.diagnostics().forEach(System.err::println);
 *     Node root = doc.root();
 *     String html = doc.render(Format.HTML_PAGE, RenderOptions.newBuilder().initialHeaderLevel(1).build());
 * }
 * }
 *
 * <p>Problems in the document do not make parsing fail: they become system messages in the tree and
 * {@link Diagnostic}s. Offsets into the source, in spans and diagnostics, count UTF-16 code units of
 * {@link #source()}, as Java's strings do.
 */
public final class Document implements AutoCloseable {
    private static final Cleaner CLEANER = Cleaner.create();

    /** Frees the library's document; it refers to the handle only, not to the {@code Document}. */
    private record Free(MemorySegment handle) implements Runnable {
        @Override
        public void run() {
            Native.documentFree(handle);
        }
    }

    /** A diagnostic as the library gives it, with byte offsets. */
    private record RawDiagnostic(int level, String message, long start, long end, long line, Optional<String> file) {}

    // The read lock is held while the handle is used, the write lock while it is freed.
    private final ReentrantReadWriteLock lock = new ReentrantReadWriteLock();
    private MemorySegment handle;
    private final Cleaner.Cleanable cleanable;

    private final byte[] sourceBytes;
    private final List<RawDiagnostic> rawDiagnostics;

    // The name of the source set with ParseOptions.Builder#sourceName, or null; set once, before the document is
    // returned.
    private String sourceName;

    // Made on first use, under the monitor of the document.
    private String source;
    private Offsets offsets;
    private List<Diagnostic> diagnostics;
    private Tree tree;

    private Document(MemorySegment handle) {
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment ptr = arena.allocate(ADDRESS);
            MemorySegment len = arena.allocate(JAVA_LONG);
            Native.check(Native.documentSource(handle, ptr, len));
            sourceBytes = Native.bytes(ptr, len);
            rawDiagnostics = readDiagnostics(handle, arena);
        } catch (RuntimeException | Error e) {
            Native.documentFree(handle);
            throw e;
        }
        this.handle = handle;
        cleanable = CLEANER.register(this, new Free(handle));
    }

    /** Parses {@code source} with the default options, which are safe for untrusted input. */
    public static Document parse(String source) {
        return parse(source, ParseOptions.defaults());
    }

    /**
     * Parses {@code source} with {@code options}.
     *
     * @throws RstxException if the input is too large
     * @throws IllegalArgumentException if the library refuses a value of the options
     */
    public static Document parse(String source, ParseOptions options) {
        Objects.requireNonNull(source, "source");
        return parse(arena -> Native.utf8(arena, source), options, null);
    }

    /**
     * Parses the UTF-8 bytes {@code source} with {@code options}.
     *
     * @throws RstxException if the input is too large, or not UTF-8 (unless {@link ParseOptions.Builder#lossyUtf8}
     *     is on)
     * @throws IllegalArgumentException if the library refuses a value of the options
     */
    public static Document parse(byte[] source, ParseOptions options) {
        Objects.requireNonNull(source, "source");
        return parse(arena -> source.length == 0 ? MemorySegment.NULL : arena.allocateFrom(JAVA_BYTE, source),
                options, null);
    }

    /** Parses a docstring with {@code docstring} options, or a document if they are null. */
    private static Document parse(Function<Arena, MemorySegment> source, ParseOptions options,
            DocstringOptions docstring) {
        Objects.requireNonNull(options, "options");
        Document doc = null;
        Callbacks callbacks = new Callbacks();
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment src = source.apply(arena);
            MemorySegment nativeOptions = options.toNative(arena, callbacks);
            try {
                MemorySegment out = arena.allocate(ADDRESS);
                if (docstring == null) {
                    Native.check(Native.parse(src, src.byteSize(), nativeOptions, out));
                } else {
                    MemorySegment nativeDocstring = docstring.toNative(arena);
                    try {
                        Native.check(Native.parseDocstring(src, src.byteSize(), nativeDocstring, nativeOptions, out));
                    } finally {
                        Native.docstringOptionsFree(nativeDocstring);
                    }
                }
                doc = new Document(out.get(ADDRESS, 0));
                doc.sourceName = options.sourceName();
            } finally {
                Native.optionsFree(nativeOptions);
            }
        } finally {
            closeCallbacks(callbacks, doc);
        }
        return doc;
    }

    /** Throws what a callback threw, if anything, after closing {@code doc} (if not null). */
    private static void closeCallbacks(Callbacks callbacks, Document doc) {
        try {
            callbacks.close();
        } catch (RuntimeException | Error e) {
            if (doc != null) {
                doc.close();
            }
            throw e;
        }
    }

    /**
     * Parses the Python docstring {@code docstring} with the default options, as
     * {@link #parseDocstring(String, DocstringOptions, ParseOptions)}.
     */
    public static Document parseDocstring(String docstring) {
        return parseDocstring(docstring, DocstringOptions.defaults(), ParseOptions.defaults());
    }

    /**
     * Parses the Python docstring {@code docstring}: its indentation removed as Python's {@code inspect.cleandoc}
     * removes it, the sections of Google's and NumPy's conventions converted as Sphinx's napoleon converts them with
     * {@code docstringOptions}, and parsed with {@code options}, in {@link Dialect#SPHINX} unless they set a dialect.
     * Spans and diagnostics point into {@code docstring}, which is the document's {@link #source()}.
     *
     * @throws RstxException if the input is too large
     * @throws IllegalArgumentException if the library refuses a value of the options
     */
    public static Document parseDocstring(String docstring, DocstringOptions docstringOptions, ParseOptions options) {
        Objects.requireNonNull(docstring, "docstring");
        Objects.requireNonNull(docstringOptions, "docstringOptions");
        return parse(arena -> Native.utf8(arena, docstring), options.withDefaultDialect(Dialect.SPHINX),
                docstringOptions);
    }

    private static List<RawDiagnostic> readDiagnostics(MemorySegment handle, Arena arena) {
        MemorySegment count = arena.allocate(JAVA_LONG);
        Native.check(Native.diagnosticCount(handle, count));
        long n = count.get(JAVA_LONG, 0);
        MemorySegment level = arena.allocate(JAVA_INT);
        MemorySegment message = arena.allocate(ADDRESS);
        MemorySegment length = arena.allocate(JAVA_LONG);
        MemorySegment start = arena.allocate(JAVA_LONG);
        MemorySegment end = arena.allocate(JAVA_LONG);
        MemorySegment line = arena.allocate(JAVA_LONG);
        RawDiagnostic[] found = new RawDiagnostic[(int) n];
        for (int i = 0; i < n; i++) {
            Native.check(Native.diagnostic(handle, i, level, message, length, start, end, line));
            String text = Native.string(message, length);
            Optional<String> file = Native.diagnosticSource(handle, i, message, length) == Native.OK
                    ? Optional.of(Native.string(message, length))
                    : Optional.empty();
            found[i] = new RawDiagnostic(level.get(JAVA_INT, 0), text, start.get(JAVA_LONG, 0),
                    end.get(JAVA_LONG, 0), line.get(JAVA_LONG, 0), file);
        }
        return List.of(found);
    }

    /**
     * Frees the library's document. Afterwards {@link #render} and {@link #htmlParts} fail, and so do {@link #root}
     * and {@link #targetNames} unless they were called before; nodes stay valid. Closing a closed document does
     * nothing.
     */
    @Override
    public void close() {
        Lock write = lock.writeLock();
        write.lock();
        try {
            if (handle != null) {
                handle = null;
                cleanable.clean();
            }
        } finally {
            write.unlock();
        }
    }

    /** Calls {@code f} with the library's document, which stays alive meanwhile. */
    private <T> T use(Function<MemorySegment, T> f) {
        Lock read = lock.readLock();
        read.lock();
        try {
            if (handle == null) {
                throw new IllegalStateException("the document is closed");
            }
            return f.apply(handle);
        } finally {
            // Keeps the cleaner from freeing the handle during the call.
            Reference.reachabilityFence(this);
            read.unlock();
        }
    }

    private synchronized Offsets offsets() {
        if (offsets == null) {
            offsets = new Offsets(sourceBytes);
        }
        return offsets;
    }

    /**
     * Returns the text the document was parsed from (with invalid UTF-8 replaced if
     * {@link ParseOptions.Builder#lossyUtf8} was on).
     */
    public synchronized String source() {
        if (source == null) {
            source = new String(sourceBytes, StandardCharsets.UTF_8);
        }
        return source;
    }

    /** Returns every problem found, also those below the report level, which the tree leaves out. */
    public synchronized List<Diagnostic> diagnostics() {
        if (diagnostics == null) {
            Offsets o = offsets();
            diagnostics = rawDiagnostics.stream()
                    .map(d -> new Diagnostic(Level.of(d.level()), d.message(), o.toChars(d.start()), o.toChars(d.end()),
                            (int) d.line(), d.file().or(() -> Optional.ofNullable(sourceName))))
                    .toList();
        }
        return diagnostics;
    }

    private synchronized Tree tree() {
        if (tree == null) {
            byte[] data = use(h -> {
                try (Arena arena = Arena.ofConfined()) {
                    MemorySegment out = arena.allocate(ADDRESS);
                    Native.check(Native.documentSerialize(h, Native.SERIAL_BINARY, out));
                    return Native.takeBuffer(out.get(ADDRESS, 0));
                }
            });
            tree = Tree.decode(data, offsets());
        }
        return tree;
    }

    /**
     * Returns the root of the document's tree, of kind {@link NodeKind#DOCUMENT}. The first call copies the tree from
     * the library; the nodes stay valid after the document is closed.
     *
     * @throws IllegalStateException if the document was closed before the first call
     */
    public Node root() {
        return tree().root();
    }

    /**
     * Returns the names of the document's targets, sorted by their UTF-8 bytes.
     *
     * @throws IllegalStateException if the document was closed before the tree was copied
     */
    public List<TargetName> targetNames() {
        return tree().names();
    }

    /** Writes the document in {@code format} with the default options, which are safe for untrusted input. */
    public String render(Format format) {
        return render(format, RenderOptions.defaults());
    }

    /**
     * Writes the document in {@code format} with {@code options}.
     *
     * @throws IllegalArgumentException if the library refuses a value of the options
     * @throws IllegalStateException if the document is closed
     */
    public String render(Format format, RenderOptions options) {
        return new String(render(Objects.requireNonNull(format, "format").code, options), StandardCharsets.UTF_8);
    }

    /** Writes the document in {@code format} with the default options, as bytes, as {@link Format#ODT} needs. */
    public byte[] renderBytes(Format format) {
        return renderBytes(format, RenderOptions.defaults());
    }

    /**
     * Writes the document in {@code format} with {@code options}, as bytes (UTF-8 for text formats).
     *
     * @throws IllegalArgumentException if the library refuses a value of the options
     * @throws IllegalStateException if the document is closed
     */
    public byte[] renderBytes(Format format, RenderOptions options) {
        return render(Objects.requireNonNull(format, "format").code, options);
    }

    private byte[] render(int format, RenderOptions options) {
        Objects.requireNonNull(options, "options");
        return use(h -> {
            try (Callbacks callbacks = new Callbacks(); Arena arena = Arena.ofConfined()) {
                MemorySegment nativeOptions = options.toNative(arena, callbacks);
                try {
                    MemorySegment out = arena.allocate(ADDRESS);
                    Native.check(Native.render(h, format, nativeOptions, out));
                    return Native.takeBuffer(out.get(ADDRESS, 0));
                } finally {
                    Native.renderOptionsFree(nativeOptions);
                }
            }
        });
    }

    /** Returns the parts of the document's HTML page with the default options, as {@link #htmlParts(RenderOptions)}. */
    public SequencedMap<String, String> htmlParts() {
        return htmlParts(RenderOptions.defaults());
    }

    /**
     * Returns the parts of the document's HTML page, as docutils' {@code publish_parts} returns them: {@code whole},
     * {@code head}, {@code stylesheet}, {@code body}, {@code html_body}, {@code title}, {@code docinfo} and the others
     * (more may be added), in an unmodifiable map.
     *
     * @throws IllegalArgumentException if the library refuses a value of the options
     * @throws IllegalStateException if the document is closed
     */
    public SequencedMap<String, String> htmlParts(RenderOptions options) {
        return Json.stringObject(new String(render(Native.FORMAT_HTML_PARTS, options), StandardCharsets.UTF_8));
    }
}
