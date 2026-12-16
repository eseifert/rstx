// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.nio.file.Path;
import java.time.Instant;
import java.util.Collection;
import java.util.List;
import java.util.Objects;

/**
 * How documents are parsed: immutable options, made with a {@link Builder}.
 *
 * {@snippet :
 * ParseOptions options = ParseOptions.newBuilder()
 *         .dialect(Dialect.SPHINX)
 *         .languageCode("de")
 *         .smartQuotes(SmartQuotes.ON)
 *         .build();
 * }
 *
 * <p>The defaults are safe for untrusted input: no files are read, the {@code raw} directive is disabled, and
 * resources are limited. The builder's methods throw an {@link IllegalArgumentException} for values out of range,
 * such as a negative limit, as {@code java.net.http}'s builders do.
 */
public final class ParseOptions {
    // The option ids of rstx.h (RSTX_OPT_*).
    private static final int RAW_ENABLED = 1;
    private static final int FILE_INSERTION_ENABLED = 2;
    private static final int LOSSY_UTF8 = 3;
    private static final int STRIP_BOM = 4;
    private static final int REPORT_LEVEL = 5;
    private static final int TAB_WIDTH = 6;
    private static final int DATE = 7;
    private static final int LINE_LENGTH_LIMIT = 8;
    private static final int DOCTITLE_XFORM = 9;
    private static final int DOCINFO_XFORM = 10;
    private static final int SECTSUBTITLE_XFORM = 11;
    private static final int APPLY_TRANSFORMS = 12;
    private static final int SMART_QUOTES = 13;
    private static final int SYNTAX_HIGHLIGHT = 14;
    private static final int LEGACY_IDS = 15;
    private static final int STRIP_COMMENTS = 16;
    private static final int MAX_INPUT_BYTES = 17;
    private static final int MAX_NESTING_DEPTH = 18;
    private static final int MAX_NODES = 19;
    private static final int MAX_SUBSTITUTION_DEPTH = 20;
    private static final int MAX_SUBSTITUTION_BYTES = 21;
    private static final int MAX_INCLUDE_DEPTH = 22;
    private static final int MAX_TABLE_CELLS = 23;
    private static final int LANGUAGE_CODE = 24;
    private static final int SOURCE_NAME = 25;
    private static final int MAX_NODES_PER_INPUT_BYTE = 26;
    private static final int AUTO_ID_PREFIX = 27;
    private static final int DIALECT = 28;
    private static final int TAGS = 29;
    private static final int DEFAULT_ROLE = 30;
    private static final int TRIM_FOOTNOTE_REFERENCE_SPACE = 31;
    private static final int TOC_BACKLINKS = 32;
    private static final int TOC_BY_WRITER = 33;
    private static final int SECTNUM_BY_WRITER = 34;
    private static final int CITATIONS_BY_WRITER = 35;
    private static final int KEEP_WARNINGS = 36;

    /** The report level that keeps no system messages in the tree. */
    private static final int REPORT_NONE = 5;

    private static final ParseOptions DEFAULTS = newBuilder().build();

    private final Settings settings;
    private final FileReading files;
    private final XrefResolver xrefs;
    private final Extensions extensions;

    private ParseOptions(Builder builder) {
        settings = new Settings(builder.settings);
        files = builder.files;
        xrefs = builder.xrefs;
        extensions = builder.extensions;
    }

    /** Returns the default options, which are safe for untrusted input. */
    public static ParseOptions defaults() {
        return DEFAULTS;
    }

    /** Returns a builder with the default options. */
    public static Builder newBuilder() {
        return new Builder(new Settings());
    }

    /** Returns a builder with these options, to make options that differ from them. */
    public Builder toBuilder() {
        Builder builder = new Builder(new Settings(settings));
        builder.files = files;
        builder.xrefs = xrefs;
        builder.extensions = extensions;
        return builder;
    }

    /**
     * Makes the library's options, which the caller frees with {@link Native#optionsFree}; {@code callbacks} keeps what
     * their callbacks use.
     */
    MemorySegment toNative(Arena arena, Callbacks callbacks) {
        MemorySegment out = arena.allocate(ADDRESS);
        Native.check(Native.optionsNew(out));
        MemorySegment handle = out.get(ADDRESS, 0);
        try {
            settings.apply(handle, arena, Native::optionsSetInt, Native::optionsSetStr);
            if (files != null) {
                files.apply(handle, false, arena, callbacks);
            }
            if (xrefs != null) {
                XrefCallback.apply(handle, xrefs, callbacks);
            }
            if (extensions != null) {
                extensions.apply(handle, arena, callbacks);
            }
        } catch (RuntimeException e) {
            Native.optionsFree(handle);
            throw e;
        }
        return handle;
    }

    /** Returns these options with {@code dialect} if they do not set one. */
    ParseOptions withDefaultDialect(Dialect dialect) {
        return settings.contains(DIALECT) ? this : toBuilder().dialect(dialect).build();
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof ParseOptions p && settings.equals(p.settings) && Objects.equals(files, p.files)
                && Objects.equals(xrefs, p.xrefs) && Objects.equals(extensions, p.extensions);
    }

    @Override
    public int hashCode() {
        return Objects.hash(settings, files, xrefs, extensions);
    }

    /** Returns the name of the source set with {@link Builder#sourceName}, or null. */
    String sourceName() {
        return settings.string(SOURCE_NAME);
    }

    /**
     * Builds {@link ParseOptions}. Each method sets an option and returns the builder; an option set again takes the
     * later value. Options not set keep the library's defaults. Methods throw an {@link IllegalArgumentException} for
     * a value out of range, and builders are not thread-safe.
     */
    public static final class Builder {
        /** The largest value of an option that the library keeps in 32 bits. */
        private static final long U32 = 0xFFFF_FFFFL;

        /** Returns {@code value}, an option's number, if it is from 0 to {@code max}. */
        private static long count(String option, long value, long max) {
            if (value < 0 || value > max) {
                throw new IllegalArgumentException(option + " must be from 0 to " + max + ": " + value);
            }
            return value;
        }

        private final Settings settings;
        private FileReading files;
        private XrefResolver xrefs;
        private Extensions extensions;

        private Builder(Settings settings) {
            this.settings = settings;
        }

        /** Returns the options. */
        public ParseOptions build() {
            return new ParseOptions(this);
        }

        /** Allows the {@code raw} directive and role (default false). */
        public Builder rawEnabled(boolean enabled) {
            settings.put(RAW_ENABLED, enabled);
            return this;
        }

        /**
         * Allows directives that read files (default false). Without a way to read files that the host gives, they
         * report that the files cannot be read.
         */
        public Builder fileInsertionEnabled(boolean enabled) {
            settings.put(FILE_INSERTION_ENABLED, enabled);
            return this;
        }

        /**
         * Lets directives such as {@code include}, {@code csv-table} and {@code literalinclude} read files with {@code
         * resolver}, and turns {@link #fileInsertionEnabled} on.
         */
        public Builder files(FileResolver resolver) {
            files = new FileReading.Resolver(resolver);
            settings.put(FILE_INSERTION_ENABLED, true);
            return this;
        }

        /**
         * Lets directives read the files below the directory {@code directory} (after resolving symbolic links), which
         * the library reads itself, and turns {@link #fileInsertionEnabled} on. The directory must exist when a
         * document is parsed. As docutils opens files, paths are relative to the working directory, as is a relative
         * {@code directory}. It replaces a resolver.
         */
        public Builder fileRoot(Path directory) {
            files = new FileReading.Root(directory);
            settings.put(FILE_INSERTION_ENABLED, true);
            return this;
        }

        /**
         * Lets directives read no files (the default), undoing {@link #files} and {@link #fileRoot}; file insertion
         * stays as it is.
         */
        public Builder noFiles() {
            files = null;
            return this;
        }

        /**
         * Lets {@code resolver} resolve the cross-references that the document cannot resolve itself (in the Sphinx
         * dialect).
         */
        public Builder xrefs(XrefResolver resolver) {
            xrefs = Objects.requireNonNull(resolver, "resolver");
            return this;
        }

        /** Resolves no cross-references outside the document (the default), undoing {@link #xrefs}. */
        public Builder noXrefs() {
            xrefs = null;
            return this;
        }

        /** Lets documents use the directives and roles of {@code extensions}, which are written in Java. */
        public Builder extensions(Extensions extensions) {
            this.extensions = Objects.requireNonNull(extensions, "extensions");
            return this;
        }

        /** Uses no directives and roles written in Java (the default), undoing {@link #extensions}. */
        public Builder noExtensions() {
            extensions = null;
            return this;
        }

        /** Replaces invalid UTF-8 with U+FFFD instead of refusing the input (default false). */
        public Builder lossyUtf8(boolean enabled) {
            settings.put(LOSSY_UTF8, enabled);
            return this;
        }

        /** Ignores a byte order mark at the start of the input (default false, as docutils keeps it). */
        public Builder stripBom(boolean enabled) {
            settings.put(STRIP_BOM, enabled);
            return this;
        }

        /** Keeps the system messages of {@code level} and above in the tree (default {@link Level#WARNING}). */
        public Builder reportLevel(Level level) {
            settings.put(REPORT_LEVEL, level.ordinal());
            return this;
        }

        /** Keeps no system messages in the tree; the document's {@link Diagnostic}s still have them. */
        public Builder reportNone() {
            settings.put(REPORT_LEVEL, REPORT_NONE);
            return this;
        }

        /**
         * Sets the column width of a tab stop (default 8).
         *
         * @throws IllegalArgumentException if {@code width} is not from 0 to 64
         */
        public Builder tabWidth(int width) {
            settings.put(TAB_WIDTH, count("tabWidth", width, 64));
            return this;
        }

        /** Sets the time the {@code date} directive formats (in UTC). Without it, the directive reports an error. */
        public Builder date(Instant date) {
            settings.put(DATE, date.getEpochSecond());
            return this;
        }

        /** Sets the longest line, in characters, of a document that is parsed (default 10,000). */
        public Builder lineLengthLimit(int limit) {
            settings.put(LINE_LENGTH_LIMIT, count("lineLengthLimit", limit, Long.MAX_VALUE));
            return this;
        }

        /** Makes the title of a lone top-level section the document title (default true). */
        public Builder doctitleXform(boolean enabled) {
            settings.put(DOCTITLE_XFORM, enabled);
            return this;
        }

        /** Makes a field list at the start the bibliographic information (default true). */
        public Builder docinfoXform(boolean enabled) {
            settings.put(DOCINFO_XFORM, enabled);
            return this;
        }

        /** Makes the title of a section's lone subsection its subtitle (default false). */
        public Builder sectsubtitleXform(boolean enabled) {
            settings.put(SECTSUBTITLE_XFORM, enabled);
            return this;
        }

        /** Runs the standard transforms after parsing (default true). */
        public Builder applyTransforms(boolean enabled) {
            settings.put(APPLY_TRANSFORMS, enabled);
            return this;
        }

        /** Sets typographic quotes and dashes (default {@link SmartQuotes#OFF}). */
        public Builder smartQuotes(SmartQuotes quotes) {
            settings.put(SMART_QUOTES, quotes.code);
            return this;
        }

        /** Sets code highlighting (default {@link SyntaxHighlight#NONE}). */
        public Builder syntaxHighlight(SyntaxHighlight highlight) {
            settings.put(SYNTAX_HIGHLIGHT, highlight.code);
            return this;
        }

        /** Gives implicit targets such as sections ids while parsing, docutils' {@code legacy_ids} (default true). */
        public Builder legacyIds(boolean enabled) {
            settings.put(LEGACY_IDS, enabled);
            return this;
        }

        /** Removes comments (default false). */
        public Builder stripComments(boolean enabled) {
            settings.put(STRIP_COMMENTS, enabled);
            return this;
        }

        /** Removes the whitespace before footnote references, docutils' {@code trim_footnote_reference_space}. */
        public Builder trimFootnoteReferenceSpace(boolean enabled) {
            settings.put(TRIM_FOOTNOTE_REFERENCE_SPACE, enabled);
            return this;
        }

        /**
         * Leaves tables of contents to the writer, docutils' {@code use_latex_toc} (default false): {@link Format#LATEX}
         * writes {@code \tableofcontents}.
         */
        public Builder tocByWriter(boolean enabled) {
            settings.put(TOC_BY_WRITER, enabled);
            return this;
        }

        /** Leaves section numbers to the writer, docutils' {@code sectnum_xform} off (default false). */
        public Builder sectnumByWriter(boolean enabled) {
            settings.put(SECTNUM_BY_WRITER, enabled);
            return this;
        }

        /**
         * Leaves citation references without a citation to the writer (default false), for
         * {@link RenderOptions.Builder#latexBibtex}.
         */
        public Builder citationsByWriter(boolean enabled) {
            settings.put(CITATIONS_BY_WRITER, enabled);
            return this;
        }

        /** Sets the largest input, in bytes of UTF-8, the parser accepts (the document and the files it reads). */
        public Builder maxInputBytes(long bytes) {
            settings.put(MAX_INPUT_BYTES, count("maxInputBytes", bytes, Long.MAX_VALUE));
            return this;
        }

        /** Sets the deepest nesting of body elements. */
        public Builder maxNestingDepth(int depth) {
            settings.put(MAX_NESTING_DEPTH, count("maxNestingDepth", depth, U32));
            return this;
        }

        /**
         * Sets the most nodes of one document (default 2,000,000; every 256 bytes of their text and attribute values
         * count as a node too).
         */
        public Builder maxNodes(long nodes) {
            settings.put(MAX_NODES, count("maxNodes", nodes, U32));
            return this;
        }

        /**
         * Sets the most nodes per byte of input (the document and the files directives read), but at least 100,000;
         * 0 turns this limit off (default 2).
         */
        public Builder maxNodesPerInputByte(int nodes) {
            settings.put(MAX_NODES_PER_INPUT_BYTE, count("maxNodesPerInputByte", nodes, U32));
            return this;
        }

        /** Sets the deepest nesting of substitution references. */
        public Builder maxSubstitutionDepth(int depth) {
            settings.put(MAX_SUBSTITUTION_DEPTH, count("maxSubstitutionDepth", depth, U32));
            return this;
        }

        /** Sets the most bytes substitution expansion may produce. */
        public Builder maxSubstitutionBytes(long bytes) {
            settings.put(MAX_SUBSTITUTION_BYTES, count("maxSubstitutionBytes", bytes, Long.MAX_VALUE));
            return this;
        }

        /** Sets the deepest nesting of {@code include} directives. */
        public Builder maxIncludeDepth(int depth) {
            settings.put(MAX_INCLUDE_DEPTH, count("maxIncludeDepth", depth, U32));
            return this;
        }

        /** Sets the most cells of one table. */
        public Builder maxTableCells(long cells) {
            settings.put(MAX_TABLE_CELLS, count("maxTableCells", cells, U32));
            return this;
        }

        /** Sets the document's language, a BCP 47 tag such as {@code de} (default {@code en}). */
        public Builder languageCode(String code) {
            settings.put(LANGUAGE_CODE, Objects.requireNonNull(code, "code"));
            return this;
        }

        /** Sets the name of the source in messages (default {@code <string>}). */
        public Builder sourceName(String name) {
            settings.put(SOURCE_NAME, Objects.requireNonNull(name, "name"));
            return this;
        }

        /**
         * Sets the prefix of automatic ids, {@code %} standing for the tag name at its end (default {@code %}; Sphinx
         * uses {@code id}).
         */
        public Builder autoIdPrefix(String prefix) {
            settings.put(AUTO_ID_PREFIX, Objects.requireNonNull(prefix, "prefix"));
            return this;
        }

        /** Sets the directives and roles the document can use (default {@link Dialect#DOCUTILS}). */
        public Builder dialect(Dialect dialect) {
            settings.put(DIALECT, dialect.code);
            return this;
        }

        /**
         * Sets Sphinx's tags for the Sphinx subset's {@code only} directive. By default none are set, and {@code only}
         * keeps its content.
         */
        public Builder tags(String... tags) {
            return tags(List.of(tags));
        }

        /**
         * Sets Sphinx's tags, as {@link #tags(String...)}.
         *
         * @throws IllegalArgumentException if a tag is empty or contains whitespace
         */
        public Builder tags(Collection<String> tags) {
            for (String tag : List.copyOf(tags)) {
                if (tag.isEmpty() || tag.chars().anyMatch(Character::isWhitespace)) {
                    throw new IllegalArgumentException("not a tag: \"" + tag + "\"");
                }
            }
            settings.put(TAGS, String.join(" ", tags));
            return this;
        }

        /**
         * Sets the role of interpreted text without one (Sphinx's {@code default_role}), such as {@code literal}; an
         * empty string restores docutils' default.
         */
        public Builder defaultRole(String role) {
            settings.put(DEFAULT_ROLE, Objects.requireNonNull(role, "role"));
            return this;
        }

        /**
         * Keeps system messages in the tree with {@link Dialect#SPHINX}, which removes them as Sphinx does (Sphinx's
         * {@code keep_warnings}; default off).
         */
        public Builder keepWarnings(boolean enabled) {
            settings.put(KEEP_WARNINGS, enabled);
            return this;
        }

        /**
         * Sets where section titles link back to from a table of contents, unless the {@code contents} directive says
         * (default {@link TocBacklinks#ENTRY}).
         */
        public Builder tocBacklinks(TocBacklinks backlinks) {
            settings.put(TOC_BACKLINKS, backlinks.code);
            return this;
        }
    }
}
