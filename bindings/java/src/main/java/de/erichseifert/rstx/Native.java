// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.io.IOException;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemoryLayout;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Optional;

/**
 * The functions of the C library {@code librstx}, as {@code rstx.h} declares them, called through the Foreign Function
 * and Memory API.
 *
 * <p>The library is the file that the system property {@code rstx.library} or the environment variable
 * {@code RSTX_LIBRARY} names, or else the copy in the jar for the platform ({@link BundledLibrary}), or else the
 * library {@code rstx} found as {@link System#loadLibrary} finds it (in {@code java.library.path}) or as the operating
 * system finds it. It is refused if its ABI revision is not the one this package was written for.
 *
 * <p>The library keeps the message of its last error per thread. A virtual thread stays on its carrier thread from a
 * call to the {@code rstx_last_error} after it, as nothing between them blocks.
 */
final class Native {
    private Native() {}

    /** The ABI revision this package was written for ({@code RSTX_ABI_VERSION}). */
    static final int ABI_VERSION = 1;

    // Statuses (RSTX_OK, RSTX_ERROR_*).
    static final int OK = 0;
    static final int ERROR_INVALID_ARGUMENT = 2;
    static final int ERROR_INVALID_UTF8 = 3;
    static final int ERROR_TOO_LARGE = 4;
    static final int ERROR_NOT_FOUND = 5;

    // Formats that are not a Format (RSTX_FORMAT_HTML_PARTS) and serializations (RSTX_SERIAL_*).
    static final int FORMAT_HTML_PARTS = 8;
    static final int SERIAL_BINARY = 0;
    static final int SERIAL_BINARY_VERSION = 1;

    private static final Linker LINKER = Linker.nativeLinker();

    /**
     * The library, and where it was loaded from: {@code property}, {@code environment}, {@code bundled} or
     * {@code system}.
     */
    private record Loaded(SymbolLookup lookup, String from) {}

    private static final Loaded LOADED = load();
    private static final SymbolLookup LIBRARY = LOADED.lookup();

    /** Returns where the library was loaded from (for tests). */
    static String loadedFrom() {
        return LOADED.from();
    }

    private static Loaded load() {
        MemoryLayout sizeT = LINKER.canonicalLayouts().get("size_t");
        if (sizeT == null || sizeT.byteSize() != 8) {
            throw new UnsupportedOperationException("rstx needs a platform with 64-bit size_t");
        }
        String property = System.getProperty("rstx.library");
        String environment = System.getenv("RSTX_LIBRARY");
        if (property != null && !property.isEmpty()) {
            return new Loaded(SymbolLookup.libraryLookup(Path.of(property), Arena.global()), "property");
        }
        if (environment != null && !environment.isEmpty()) {
            return new Loaded(SymbolLookup.libraryLookup(Path.of(environment), Arena.global()), "environment");
        }
        Optional<BundledLibrary.Extracted> bundled;
        try {
            bundled = BundledLibrary.extract();
        } catch (IOException e) {
            UnsatisfiedLinkError error = new UnsatisfiedLinkError("cannot extract the bundled librstx: " + e);
            error.initCause(e);
            throw error;
        }
        if (bundled.isPresent()) {
            try {
                return new Loaded(SymbolLookup.libraryLookup(bundled.get().library(), Arena.global()), "bundled");
            } finally {
                BundledLibrary.delete(bundled.get());
            }
        }
        try {
            System.loadLibrary("rstx");
            return new Loaded(SymbolLookup.loaderLookup(), "system");
        } catch (UnsatisfiedLinkError notInLibraryPath) {
            try {
                return new Loaded(SymbolLookup.libraryLookup(System.mapLibraryName("rstx"), Arena.global()), "system");
            } catch (IllegalArgumentException notFound) {
                UnsatisfiedLinkError error = new UnsatisfiedLinkError("librstx not found: the jar has none for "
                        + BundledLibrary.platform().orElse("this platform") + "; set the system property "
                        + "rstx.library or the environment variable RSTX_LIBRARY to its path, add its directory to "
                        + "java.library.path, or install it");
                error.addSuppressed(notInLibraryPath);
                throw error;
            }
        }
    }

    private static MethodHandle function(String name, MemoryLayout result, MemoryLayout... arguments) {
        MemorySegment symbol = LIBRARY.find(name)
                .orElseThrow(() -> new UnsatisfiedLinkError("librstx has no function " + name));
        FunctionDescriptor descriptor = result == null
                ? FunctionDescriptor.ofVoid(arguments)
                : FunctionDescriptor.of(result, arguments);
        return LINKER.downcallHandle(symbol, descriptor);
    }

    private static final MethodHandle VERSION = function("rstx_version", JAVA_INT);
    private static final MethodHandle ABI = function("rstx_abi_version", JAVA_INT);
    private static final MethodHandle LAST_ERROR = function("rstx_last_error", JAVA_INT, ADDRESS, ADDRESS);

    static {
        int abi = abiVersion();
        if (abi != ABI_VERSION) {
            throw new UnsatisfiedLinkError("librstx has ABI " + abi + ", this package needs " + ABI_VERSION);
        }
    }

    private static final MethodHandle PARSE =
            function("rstx_parse", JAVA_INT, ADDRESS, JAVA_LONG, ADDRESS, ADDRESS);
    private static final MethodHandle DOCUMENT_FREE = function("rstx_document_free", null, ADDRESS);
    private static final MethodHandle DOCUMENT_SOURCE =
            function("rstx_document_source", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle DIAGNOSTIC_COUNT =
            function("rstx_document_diagnostic_count", JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle DIAGNOSTIC = function("rstx_document_diagnostic", JAVA_INT,
                    ADDRESS, JAVA_LONG, ADDRESS, ADDRESS, ADDRESS, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle DIAGNOSTIC_SOURCE =
            function("rstx_document_diagnostic_source", JAVA_INT, ADDRESS, JAVA_LONG, ADDRESS, ADDRESS);
    private static final MethodHandle NODE_KIND_NAME =
            function("rstx_node_kind_name", JAVA_INT, JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle OPTIONS_NEW = function("rstx_options_new", JAVA_INT, ADDRESS);
    private static final MethodHandle OPTIONS_FREE = function("rstx_options_free", null, ADDRESS);
    private static final MethodHandle OPTIONS_SET_INT =
            function("rstx_options_set_int", JAVA_INT, ADDRESS, JAVA_INT, JAVA_LONG);
    private static final MethodHandle OPTIONS_SET_STR =
            function("rstx_options_set_str", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle RENDER =
            function("rstx_render", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle CONVERT =
            function("rstx_convert", JAVA_INT, ADDRESS, JAVA_LONG, JAVA_INT, ADDRESS);
    private static final MethodHandle BUFFER_DATA =
            function("rstx_buffer_data", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle BUFFER_FREE = function("rstx_buffer_free", null, ADDRESS);
    private static final MethodHandle RENDER_OPTIONS_NEW = function("rstx_render_options_new", JAVA_INT, ADDRESS);
    private static final MethodHandle RENDER_OPTIONS_FREE = function("rstx_render_options_free", null, ADDRESS);
    private static final MethodHandle RENDER_OPTIONS_SET_INT =
            function("rstx_render_options_set_int", JAVA_INT, ADDRESS, JAVA_INT, JAVA_LONG);
    private static final MethodHandle RENDER_OPTIONS_SET_STR =
            function("rstx_render_options_set_str", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle DOCUMENT_SERIALIZE =
            function("rstx_document_serialize", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS);
    private static final MethodHandle OPTIONS_SET_FILE_READER =
            function("rstx_options_set_file_reader", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle OPTIONS_SET_FILE_ROOT =
            function("rstx_options_set_file_root", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG);
    private static final MethodHandle RENDER_OPTIONS_SET_FILE_READER =
            function("rstx_render_options_set_file_reader", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle RENDER_OPTIONS_SET_FILE_ROOT =
            function("rstx_render_options_set_file_root", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG);
    private static final MethodHandle FILE_SINK_WRITE =
            function("rstx_file_sink_write", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG);
    private static final MethodHandle OPTIONS_SET_XREF_RESOLVER =
            function("rstx_options_set_xref_resolver", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle XREF_SINK_SET_URI =
            function("rstx_xref_sink_set_uri", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG);
    private static final MethodHandle XREF_SINK_SET_TITLE =
            function("rstx_xref_sink_set_title", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG);
    private static final MethodHandle DOCSTRING_OPTIONS_NEW =
            function("rstx_docstring_options_new", JAVA_INT, ADDRESS);
    private static final MethodHandle DOCSTRING_OPTIONS_FREE =
            function("rstx_docstring_options_free", null, ADDRESS);
    private static final MethodHandle DOCSTRING_OPTIONS_SET_INT =
            function("rstx_docstring_options_set_int", JAVA_INT, ADDRESS, JAVA_INT, JAVA_LONG);
    private static final MethodHandle DOCSTRING_OPTIONS_SET_STR =
            function("rstx_docstring_options_set_str", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle DOCSTRING_OPTIONS_ADD_TYPE_ALIAS =
            function("rstx_docstring_options_add_type_alias", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, ADDRESS,
                    JAVA_LONG);
    private static final MethodHandle DOCSTRING_OPTIONS_ADD_SECTION =
            function("rstx_docstring_options_add_section", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, ADDRESS, JAVA_LONG);
    private static final MethodHandle PARSE_DOCSTRING =
            function("rstx_parse_docstring", JAVA_INT, ADDRESS, JAVA_LONG, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle EXTENSIONS_NEW =
            function("rstx_extensions_new", JAVA_INT, ADDRESS);
    private static final MethodHandle EXTENSIONS_FREE =
            function("rstx_extensions_free", null, ADDRESS);
    private static final MethodHandle EXTENSIONS_ADD_DIRECTIVE =
            function("rstx_extensions_add_directive", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, JAVA_INT, JAVA_INT,
                    JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle EXTENSIONS_ADD_ROLE =
            function("rstx_extensions_add_role", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, ADDRESS, ADDRESS);
    private static final MethodHandle OPTIONS_SET_EXTENSIONS =
            function("rstx_options_set_extensions", JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_NAME =
            function("rstx_context_name", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_ARGUMENT_COUNT =
            function("rstx_context_argument_count", JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_ARGUMENT =
            function("rstx_context_argument", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_OPTION =
            function("rstx_context_option", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_CONTENT =
            function("rstx_context_content", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_TEXT =
            function("rstx_context_text", JAVA_INT, ADDRESS, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_REMAINING_BYTES =
            function("rstx_context_remaining_bytes", JAVA_INT, ADDRESS, ADDRESS);
    private static final MethodHandle CONTEXT_NEW_ELEMENT =
            function("rstx_context_new_element", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS);
    private static final MethodHandle CONTEXT_APPEND_TEXT =
            function("rstx_context_append_text", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle CONTEXT_APPEND_CHILD =
            function("rstx_context_append_child", JAVA_INT, ADDRESS, JAVA_INT, JAVA_INT);
    private static final MethodHandle CONTEXT_SET_ATTRIBUTE =
            function("rstx_context_set_attribute", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG, ADDRESS, JAVA_LONG);
    private static final MethodHandle CONTEXT_ADD_CLASS =
            function("rstx_context_add_class", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle CONTEXT_PARSE_INLINE =
            function("rstx_context_parse_inline", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle CONTEXT_PARSE_CONTENT =
            function("rstx_context_parse_content", JAVA_INT, ADDRESS, JAVA_INT);
    private static final MethodHandle CONTEXT_ADD_NAME =
            function("rstx_context_add_name", JAVA_INT, ADDRESS, JAVA_INT);
    private static final MethodHandle CONTEXT_EMIT =
            function("rstx_context_emit", JAVA_INT, ADDRESS, JAVA_INT);
    private static final MethodHandle CONTEXT_SET_ERROR =
            function("rstx_context_set_error", JAVA_INT, ADDRESS, JAVA_INT, ADDRESS, JAVA_LONG);
    private static final MethodHandle FILE_SINK_SET_ERROR =
            function("rstx_file_sink_set_error", JAVA_INT, ADDRESS, ADDRESS, JAVA_LONG);

    /**
     * Returns a function pointer that calls the static method {@code name} of {@code owner}, which has the Java types
     * of {@code descriptor} and which {@code lookup} can access. The method must not throw: an exception that leaves an
     * upcall ends the JVM.
     */
    static MemorySegment upcall(MethodHandles.Lookup lookup, Class<?> owner, String name,
            FunctionDescriptor descriptor) {
        try {
            MethodHandle target = lookup.findStatic(owner, name, descriptor.toMethodType());
            return LINKER.upcallStub(target, descriptor, Arena.global());
        } catch (ReflectiveOperationException e) {
            throw new LinkageError("no upcall target " + name, e);
        }
    }

    /** Rethrows what a method handle threw: the functions of the library throw nothing themselves. */
    private static RuntimeException rethrow(Throwable t) {
        if (t instanceof RuntimeException e) {
            throw e;
        }
        if (t instanceof Error e) {
            throw e;
        }
        throw new IllegalStateException(t);
    }

    static int version() {
        try {
            return (int) VERSION.invokeExact();
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int abiVersion() {
        try {
            return (int) ABI.invokeExact();
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    /**
     * Throws the exception for a status other than {@code RSTX_OK}, with the library's message: an
     * {@link IllegalArgumentException} for an invalid argument, an {@link RstxException} otherwise.
     */
    static void check(int status) {
        if (status == OK) {
            return;
        }
        String message;
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment ptr = arena.allocate(ADDRESS);
            MemorySegment len = arena.allocate(JAVA_LONG);
            int ignored = (int) LAST_ERROR.invokeExact(ptr, len);
            message = string(ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
        if (status == ERROR_INVALID_ARGUMENT) {
            throw new IllegalArgumentException(message);
        }
        throw new RstxException(RstxException.Code.of(status), message);
    }

    /** Copies the UTF-8 string that the library stored in {@code ptr} (a {@code const char *}) and {@code len}. */
    static String string(MemorySegment ptr, MemorySegment len) {
        return new String(bytes(ptr, len), StandardCharsets.UTF_8);
    }

    /** Copies the bytes that the library stored in {@code ptr} (a {@code const char *}) and {@code len}. */
    static byte[] bytes(MemorySegment ptr, MemorySegment len) {
        long n = len.get(JAVA_LONG, 0);
        if (n == 0) {
            return new byte[0];
        }
        return ptr.get(ADDRESS, 0).reinterpret(n).toArray(JAVA_BYTE);
    }

    /** Copies the UTF-8 string of {@code n} bytes at {@code address}, a pointer from the library. */
    static String string(MemorySegment address, long n) {
        if (n == 0) {
            return "";
        }
        return new String(address.reinterpret(n).toArray(JAVA_BYTE), StandardCharsets.UTF_8);
    }

    /** The UTF-8 bytes of {@code s} in {@code arena}; their length is the segment's size. */
    static MemorySegment utf8(Arena arena, String s) {
        byte[] bytes = s.getBytes(StandardCharsets.UTF_8);
        return bytes.length == 0 ? MemorySegment.NULL : arena.allocateFrom(JAVA_BYTE, bytes);
    }

    static int parse(MemorySegment src, long len, MemorySegment options, MemorySegment out) {
        try {
            return (int) PARSE.invokeExact(src, len, options, out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static void documentFree(MemorySegment doc) {
        try {
            DOCUMENT_FREE.invokeExact(doc);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int documentSource(MemorySegment doc, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) DOCUMENT_SOURCE.invokeExact(doc, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int diagnosticCount(MemorySegment doc, MemorySegment count) {
        try {
            return (int) DIAGNOSTIC_COUNT.invokeExact(doc, count);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int diagnostic(MemorySegment doc, long index, MemorySegment level, MemorySegment message,
            MemorySegment messageLen, MemorySegment start, MemorySegment end, MemorySegment line) {
        try {
            return (int) DIAGNOSTIC.invokeExact(doc, index, level, message, messageLen, start, end, line);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int diagnosticSource(MemorySegment doc, long index, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) DIAGNOSTIC_SOURCE.invokeExact(doc, index, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int nodeKindName(int kind, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) NODE_KIND_NAME.invokeExact(kind, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsNew(MemorySegment out) {
        try {
            return (int) OPTIONS_NEW.invokeExact(out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static void optionsFree(MemorySegment options) {
        try {
            OPTIONS_FREE.invokeExact(options);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsSetInt(MemorySegment options, int option, long value) {
        try {
            return (int) OPTIONS_SET_INT.invokeExact(options, option, value);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsSetStr(MemorySegment options, int option, MemorySegment value, long len) {
        try {
            return (int) OPTIONS_SET_STR.invokeExact(options, option, value, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int render(MemorySegment doc, int format, MemorySegment options, MemorySegment out) {
        try {
            return (int) RENDER.invokeExact(doc, format, options, out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int convert(MemorySegment src, long len, int format, MemorySegment out) {
        try {
            return (int) CONVERT.invokeExact(src, len, format, out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int bufferData(MemorySegment buffer, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) BUFFER_DATA.invokeExact(buffer, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static void bufferFree(MemorySegment buffer) {
        try {
            BUFFER_FREE.invokeExact(buffer);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int renderOptionsNew(MemorySegment out) {
        try {
            return (int) RENDER_OPTIONS_NEW.invokeExact(out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static void renderOptionsFree(MemorySegment options) {
        try {
            RENDER_OPTIONS_FREE.invokeExact(options);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int renderOptionsSetInt(MemorySegment options, int option, long value) {
        try {
            return (int) RENDER_OPTIONS_SET_INT.invokeExact(options, option, value);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int renderOptionsSetStr(MemorySegment options, int option, MemorySegment value, long len) {
        try {
            return (int) RENDER_OPTIONS_SET_STR.invokeExact(options, option, value, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int documentSerialize(MemorySegment doc, int format, MemorySegment out) {
        try {
            return (int) DOCUMENT_SERIALIZE.invokeExact(doc, format, out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsSetFileReader(MemorySegment options, MemorySegment reader, MemorySegment userData) {
        try {
            return (int) OPTIONS_SET_FILE_READER.invokeExact(options, reader, userData);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsSetFileRoot(MemorySegment options, MemorySegment path, long len) {
        try {
            return (int) OPTIONS_SET_FILE_ROOT.invokeExact(options, path, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int renderOptionsSetFileReader(MemorySegment options, MemorySegment reader, MemorySegment userData) {
        try {
            return (int) RENDER_OPTIONS_SET_FILE_READER.invokeExact(options, reader, userData);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int renderOptionsSetFileRoot(MemorySegment options, MemorySegment path, long len) {
        try {
            return (int) RENDER_OPTIONS_SET_FILE_ROOT.invokeExact(options, path, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int fileSinkWrite(MemorySegment sink, MemorySegment data, long len) {
        try {
            return (int) FILE_SINK_WRITE.invokeExact(sink, data, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int fileSinkSetError(MemorySegment sink, MemorySegment message, long len) {
        try {
            return (int) FILE_SINK_SET_ERROR.invokeExact(sink, message, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsSetXrefResolver(MemorySegment options, MemorySegment resolver, MemorySegment userData) {
        try {
            return (int) OPTIONS_SET_XREF_RESOLVER.invokeExact(options, resolver, userData);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int xrefSinkSetUri(MemorySegment sink, MemorySegment uri, long len) {
        try {
            return (int) XREF_SINK_SET_URI.invokeExact(sink, uri, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int xrefSinkSetTitle(MemorySegment sink, MemorySegment title, long len) {
        try {
            return (int) XREF_SINK_SET_TITLE.invokeExact(sink, title, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int docstringOptionsNew(MemorySegment out) {
        try {
            return (int) DOCSTRING_OPTIONS_NEW.invokeExact(out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static void docstringOptionsFree(MemorySegment options) {
        try {
            DOCSTRING_OPTIONS_FREE.invokeExact(options);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int docstringOptionsSetInt(MemorySegment options, int option, long value) {
        try {
            return (int) DOCSTRING_OPTIONS_SET_INT.invokeExact(options, option, value);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int docstringOptionsSetStr(MemorySegment options, int option, MemorySegment value, long len) {
        try {
            return (int) DOCSTRING_OPTIONS_SET_STR.invokeExact(options, option, value, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int docstringOptionsAddTypeAlias(MemorySegment options, MemorySegment name, long nameLen,
            MemorySegment target, long targetLen) {
        try {
            return (int) DOCSTRING_OPTIONS_ADD_TYPE_ALIAS.invokeExact(options, name, nameLen, target, targetLen);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int docstringOptionsAddSection(MemorySegment options, MemorySegment name, long nameLen,
            MemorySegment like, long likeLen) {
        try {
            return (int) DOCSTRING_OPTIONS_ADD_SECTION.invokeExact(options, name, nameLen, like, likeLen);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int parseDocstring(MemorySegment src, long len, MemorySegment docstringOptions, MemorySegment options,
            MemorySegment out) {
        try {
            return (int) PARSE_DOCSTRING.invokeExact(src, len, docstringOptions, options, out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int extensionsNew(MemorySegment out) {
        try {
            return (int) EXTENSIONS_NEW.invokeExact(out);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static void extensionsFree(MemorySegment ext) {
        try {
            EXTENSIONS_FREE.invokeExact(ext);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int extensionsAddDirective(
            MemorySegment ext, MemorySegment name, long len, int required, int optional, int flags,
            MemorySegment run, MemorySegment userData) {
        try {
            return (int) EXTENSIONS_ADD_DIRECTIVE.invokeExact(ext, name, len, required, optional, flags, run, userData);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int extensionsAddRole(
            MemorySegment ext, MemorySegment name, long len, MemorySegment run, MemorySegment userData) {
        try {
            return (int) EXTENSIONS_ADD_ROLE.invokeExact(ext, name, len, run, userData);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int optionsSetExtensions(MemorySegment options, MemorySegment ext) {
        try {
            return (int) OPTIONS_SET_EXTENSIONS.invokeExact(options, ext);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextName(MemorySegment cx, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) CONTEXT_NAME.invokeExact(cx, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextArgumentCount(MemorySegment cx, MemorySegment count) {
        try {
            return (int) CONTEXT_ARGUMENT_COUNT.invokeExact(cx, count);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextArgument(MemorySegment cx, int index, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) CONTEXT_ARGUMENT.invokeExact(cx, index, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextOption(MemorySegment cx, MemorySegment name, long nameLen, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) CONTEXT_OPTION.invokeExact(cx, name, nameLen, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextContent(MemorySegment cx, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) CONTEXT_CONTENT.invokeExact(cx, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextText(MemorySegment cx, MemorySegment ptr, MemorySegment len) {
        try {
            return (int) CONTEXT_TEXT.invokeExact(cx, ptr, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextRemainingBytes(MemorySegment cx, MemorySegment bytes) {
        try {
            return (int) CONTEXT_REMAINING_BYTES.invokeExact(cx, bytes);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextNewElement(MemorySegment cx, int kind, MemorySegment id) {
        try {
            return (int) CONTEXT_NEW_ELEMENT.invokeExact(cx, kind, id);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextAppendText(MemorySegment cx, int parent, MemorySegment text, long len) {
        try {
            return (int) CONTEXT_APPEND_TEXT.invokeExact(cx, parent, text, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextAppendChild(MemorySegment cx, int parent, int child) {
        try {
            return (int) CONTEXT_APPEND_CHILD.invokeExact(cx, parent, child);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextSetAttribute(
            MemorySegment cx, int node, MemorySegment name, long nameLen, MemorySegment value, long valueLen) {
        try {
            return (int) CONTEXT_SET_ATTRIBUTE.invokeExact(cx, node, name, nameLen, value, valueLen);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextAddClass(MemorySegment cx, int node, MemorySegment cls, long len) {
        try {
            return (int) CONTEXT_ADD_CLASS.invokeExact(cx, node, cls, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextParseInline(MemorySegment cx, int parent, MemorySegment text, long len) {
        try {
            return (int) CONTEXT_PARSE_INLINE.invokeExact(cx, parent, text, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextParseContent(MemorySegment cx, int node) {
        try {
            return (int) CONTEXT_PARSE_CONTENT.invokeExact(cx, node);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextAddName(MemorySegment cx, int node) {
        try {
            return (int) CONTEXT_ADD_NAME.invokeExact(cx, node);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextEmit(MemorySegment cx, int node) {
        try {
            return (int) CONTEXT_EMIT.invokeExact(cx, node);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    static int contextSetError(MemorySegment cx, int level, MemorySegment message, long len) {
        try {
            return (int) CONTEXT_SET_ERROR.invokeExact(cx, level, message, len);
        } catch (Throwable t) {
            throw rethrow(t);
        }
    }

    /** Copies the data of {@code buffer}, a {@code rstx_buffer *}, and frees it. */
    static byte[] takeBuffer(MemorySegment buffer) {
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment ptr = arena.allocate(ADDRESS);
            MemorySegment len = arena.allocate(JAVA_LONG);
            check(bufferData(buffer, ptr, len));
            return bytes(ptr, len);
        } finally {
            bufferFree(buffer);
        }
    }
}
