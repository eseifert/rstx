// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * How Python docstrings are converted to reStructuredText for {@link Document#parseDocstring}: the settings of
 * Sphinx's napoleon that apply to a single docstring. Immutable, made with a {@link Builder}.
 *
 * {@snippet :
 * DocstringOptions options = DocstringOptions.newBuilder()
 *         .style(DocstringStyle.GOOGLE)
 *         .useRtype(false)
 *         .customSection("Side Effects")
 *         .build();
 * }
 */
public final class DocstringOptions {
    // The option ids of rstx.h (RSTX_DOCSTRING_*).
    private static final int STYLE = 0;
    private static final int WHAT = 1;
    private static final int NAME = 2;
    private static final int USE_ADMONITION_FOR_EXAMPLES = 3;
    private static final int USE_ADMONITION_FOR_NOTES = 4;
    private static final int USE_ADMONITION_FOR_REFERENCES = 5;
    private static final int USE_IVAR = 6;
    private static final int USE_PARAM = 7;
    private static final int USE_RTYPE = 8;
    private static final int USE_KEYWORD = 9;
    private static final int PREPROCESS_TYPES = 10;
    private static final int MARKDOWN_FENCES = 11;

    /** A type alias or a custom section: a name and what it stands for. */
    private record Pair(String name, String value) {}

    private static final DocstringOptions DEFAULTS = newBuilder().build();

    private final Settings settings;
    private final List<Pair> typeAliases;
    private final List<Pair> sections;

    private DocstringOptions(Builder builder) {
        settings = new Settings(builder.settings);
        typeAliases = List.copyOf(builder.typeAliases);
        sections = List.copyOf(builder.sections);
    }

    /** Returns the default options. */
    public static DocstringOptions defaults() {
        return DEFAULTS;
    }

    /** Returns a builder with the default options. */
    public static Builder newBuilder() {
        return new Builder(new Settings());
    }

    /** Returns a builder with these options, to make options that differ from them. */
    public Builder toBuilder() {
        Builder builder = new Builder(new Settings(settings));
        builder.typeAliases.addAll(typeAliases);
        builder.sections.addAll(sections);
        return builder;
    }

    /** Makes the library's options, which the caller frees with {@link Native#docstringOptionsFree}. */
    MemorySegment toNative(Arena arena) {
        MemorySegment out = arena.allocate(ADDRESS);
        Native.check(Native.docstringOptionsNew(out));
        MemorySegment handle = out.get(ADDRESS, 0);
        try {
            settings.apply(handle, arena, Native::docstringOptionsSetInt, Native::docstringOptionsSetStr);
            for (Pair alias : typeAliases) {
                MemorySegment name = Native.utf8(arena, alias.name());
                MemorySegment target = Native.utf8(arena, alias.value());
                Native.check(Native.docstringOptionsAddTypeAlias(handle, name, name.byteSize(), target,
                        target.byteSize()));
            }
            for (Pair section : sections) {
                MemorySegment name = Native.utf8(arena, section.name());
                MemorySegment like = Native.utf8(arena, section.value());
                Native.check(Native.docstringOptionsAddSection(handle, name, name.byteSize(), like, like.byteSize()));
            }
        } catch (RuntimeException e) {
            Native.docstringOptionsFree(handle);
            throw e;
        }
        return handle;
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof DocstringOptions d && settings.equals(d.settings) && typeAliases.equals(d.typeAliases)
                && sections.equals(d.sections);
    }

    @Override
    public int hashCode() {
        return Objects.hash(settings, typeAliases, sections);
    }

    /**
     * Builds {@link DocstringOptions}. Each method sets an option and returns the builder; an option set again takes
     * the later value, except type aliases and sections, which are added. Options not set keep napoleon's defaults.
     */
    public static final class Builder {
        private final Settings settings;
        private final List<Pair> typeAliases = new ArrayList<>();
        private final List<Pair> sections = new ArrayList<>();

        private Builder(Settings settings) {
            this.settings = settings;
        }

        /** Returns the options. */
        public DocstringOptions build() {
            return new DocstringOptions(this);
        }

        /** Sets the docstring's convention (default {@link DocstringStyle#AUTO}). */
        public Builder style(DocstringStyle style) {
            settings.put(STYLE, style.code);
            return this;
        }

        /** Says what the docstring documents, such as {@code function} or {@code class} (napoleon's {@code what}). */
        public Builder what(String what) {
            settings.put(WHAT, Objects.requireNonNull(what, "what"));
            return this;
        }

        /** Sets the name of what the docstring documents. */
        public Builder name(String name) {
            settings.put(NAME, Objects.requireNonNull(name, "name"));
            return this;
        }

        /** Writes {@code Examples} sections as admonitions (default false). */
        public Builder useAdmonitionForExamples(boolean enabled) {
            settings.put(USE_ADMONITION_FOR_EXAMPLES, enabled);
            return this;
        }

        /** Writes {@code Notes} sections as admonitions (default false). */
        public Builder useAdmonitionForNotes(boolean enabled) {
            settings.put(USE_ADMONITION_FOR_NOTES, enabled);
            return this;
        }

        /** Writes {@code References} sections as admonitions (default false). */
        public Builder useAdmonitionForReferences(boolean enabled) {
            settings.put(USE_ADMONITION_FOR_REFERENCES, enabled);
            return this;
        }

        /** Writes attributes as {@code :ivar:} fields (default false). */
        public Builder useIvar(boolean enabled) {
            settings.put(USE_IVAR, enabled);
            return this;
        }

        /** Writes parameters as {@code :param:} fields (default true). */
        public Builder useParam(boolean enabled) {
            settings.put(USE_PARAM, enabled);
            return this;
        }

        /** Writes return types as {@code :rtype:} fields (default true). */
        public Builder useRtype(boolean enabled) {
            settings.put(USE_RTYPE, enabled);
            return this;
        }

        /** Writes keyword arguments as {@code :keyword:} fields (default true). */
        public Builder useKeyword(boolean enabled) {
            settings.put(USE_KEYWORD, enabled);
            return this;
        }

        /** Writes types as cross-references (default false). */
        public Builder preprocessTypes(boolean enabled) {
            settings.put(PREPROCESS_TYPES, enabled);
            return this;
        }

        /** Turns Markdown code fences into {@code code-block} directives (default false). */
        public Builder markdownFences(boolean enabled) {
            settings.put(MARKDOWN_FENCES, enabled);
            return this;
        }

        /**
         * Adds a type alias: the type {@code name} is written as {@code target} when types are preprocessed
         * ({@link #preprocessTypes}; napoleon's {@code napoleon_type_aliases}).
         */
        public Builder typeAlias(String name, String target) {
            typeAliases.add(new Pair(Objects.requireNonNull(name, "name"), Objects.requireNonNull(target, "target")));
            return this;
        }

        /** Adds the generic section {@code name} (napoleon's {@code napoleon_custom_sections}). */
        public Builder customSection(String name) {
            return customSection(name, "");
        }

        /**
         * Adds the section {@code name}, parsed as the section {@code like}: a known section, {@code params_style} or
         * {@code returns_style} (napoleon's {@code napoleon_custom_sections}).
         */
        public Builder customSection(String name, String like) {
            sections.add(new Pair(Objects.requireNonNull(name, "name"), Objects.requireNonNull(like, "like")));
            return this;
        }
    }
}
