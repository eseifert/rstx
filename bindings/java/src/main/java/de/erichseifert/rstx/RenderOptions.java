// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.nio.file.Path;
import java.util.Collection;
import java.util.List;
import java.util.Objects;

/**
 * How documents are written: immutable options of the writers, made with a {@link Builder}. Most concern HTML.
 *
 * {@snippet :
 * RenderOptions options = RenderOptions.newBuilder().initialHeaderLevel(1).mathOutput(MathOutput.MATHML).build();
 * }
 *
 * <p>The defaults are safe for untrusted input: HTML only links to harmless URLs. Values that the library refuses
 * make {@link Document#render} throw an {@link IllegalArgumentException}.
 */
public final class RenderOptions {
    // The render option ids of rstx.h (RSTX_RENDER_*).
    private static final int SAFE = 1;
    private static final int INITIAL_HEADER_LEVEL = 2;
    private static final int COMPACT_LISTS = 3;
    private static final int COMPACT_FIELD_LISTS = 4;
    private static final int FOOTNOTE_BACKLINKS = 5;
    private static final int TOC_BACKLINKS = 6;
    private static final int SECTION_SELF_LINK = 7;
    private static final int CLOAK_EMAIL_ADDRESSES = 8;
    private static final int LAZY_IMAGES = 9;
    private static final int XML_DECLARATION = 10;
    private static final int MATHJAX_URL = 11;
    private static final int STYLESHEET_LINKS = 12;
    private static final int FLAVOR = 13;
    private static final int PROFILE = 14;
    private static final int MATH_OUTPUT = 15;
    private static final int EMBED_IMAGES = 16;
    private static final int XML_INDENTS = 17;
    private static final int MAN_MACRO_REFERENCES = 18;

    private static final RenderOptions DEFAULTS = newBuilder().build();

    private final Settings settings;
    private final FileReading files;

    private RenderOptions(Builder builder) {
        settings = new Settings(builder.settings);
        files = builder.files;
    }

    /** Returns the default options, which are safe for untrusted input. */
    public static RenderOptions defaults() {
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
        return builder;
    }

    /**
     * Makes the library's options, which the caller frees with {@link Native#renderOptionsFree}; {@code callbacks}
     * keeps what their callbacks use.
     */
    MemorySegment toNative(Arena arena, Callbacks callbacks) {
        MemorySegment out = arena.allocate(ADDRESS);
        Native.check(Native.renderOptionsNew(out));
        MemorySegment handle = out.get(ADDRESS, 0);
        try {
            settings.apply(handle, arena, Native::renderOptionsSetInt, Native::renderOptionsSetStr);
            if (files != null) {
                files.apply(handle, true, arena, callbacks);
            }
        } catch (RuntimeException e) {
            Native.renderOptionsFree(handle);
            throw e;
        }
        return handle;
    }

    @Override
    public boolean equals(Object o) {
        return o instanceof RenderOptions r && settings.equals(r.settings) && Objects.equals(files, r.files);
    }

    @Override
    public int hashCode() {
        return Objects.hash(settings, files);
    }

    /**
     * Builds {@link RenderOptions}. Each method sets an option and returns the builder; an option set again takes the
     * later value. Options not set keep the library's defaults.
     */
    public static final class Builder {
        private final Settings settings;
        private FileReading files;

        private Builder(Settings settings) {
            this.settings = settings;
        }

        /** Returns the options. */
        public RenderOptions build() {
            return new RenderOptions(this);
        }

        /**
         * Lets HTML link only to relative URLs and harmless schemes, and leaves out {@code <meta http-equiv>} (default
         * true). Turned off, the output is docutils'.
         */
        public Builder safe(boolean enabled) {
            settings.put(SAFE, enabled);
            return this;
        }

        /** Sets the HTML heading level of top-level sections, 1 to 6 (default 2). */
        public Builder initialHeaderLevel(int level) {
            settings.put(INITIAL_HEADER_LEVEL, level);
            return this;
        }

        /** Marks simple bullet and enumerated lists as compact in HTML (default true). */
        public Builder compactLists(boolean enabled) {
            settings.put(COMPACT_LISTS, enabled);
            return this;
        }

        /** Marks simple field and definition lists as compact in HTML (default true). */
        public Builder compactFieldLists(boolean enabled) {
            settings.put(COMPACT_FIELD_LISTS, enabled);
            return this;
        }

        /** Links footnote labels back to the references in HTML (default true). */
        public Builder footnoteBacklinks(boolean enabled) {
            settings.put(FOOTNOTE_BACKLINKS, enabled);
            return this;
        }

        /** Links the title of a table of contents to the top in HTML (default true). */
        public Builder contentsTitleBacklink(boolean enabled) {
            settings.put(TOC_BACKLINKS, enabled);
            return this;
        }

        /** Appends a link to itself to each section heading in HTML (default false). */
        public Builder sectionSelfLink(boolean enabled) {
            settings.put(SECTION_SELF_LINK, enabled);
            return this;
        }

        /** Obfuscates email addresses in HTML (default false). */
        public Builder cloakEmailAddresses(boolean enabled) {
            settings.put(CLOAK_EMAIL_ADDRESSES, enabled);
            return this;
        }

        /** Lets browsers load images lazily (default false). */
        public Builder lazyImages(boolean enabled) {
            settings.put(LAZY_IMAGES, enabled);
            return this;
        }

        /** Starts HTML pages with an XML declaration (default false). */
        public Builder xmlDeclaration(boolean enabled) {
            settings.put(XML_DECLARATION, enabled);
            return this;
        }

        /**
         * Puts the elements of {@link Format#XML} that are not inline on lines of their own, indented (docutils'
         * {@code indents}; default false).
         */
        public Builder xmlIndents(boolean enabled) {
            settings.put(XML_INDENTS, enabled);
            return this;
        }

        /**
         * Writes the references of {@link Format#MAN} with the macros UR and MT instead of as text (docutils'
         * {@code --macro-references}; default false).
         */
        public Builder manMacroReferences(boolean enabled) {
            settings.put(MAN_MACRO_REFERENCES, enabled);
            return this;
        }

        /** Writes math for the MathJax script at {@code url}; an empty string writes math as LaTeX again. */
        public Builder mathJaxUrl(String url) {
            settings.put(MATHJAX_URL, Objects.requireNonNull(url, "url"));
            return this;
        }

        /**
         * Links these stylesheets in HTML pages instead of embedding docutils' stylesheets; no URLs leave stylesheets
         * out.
         */
        public Builder stylesheetLinks(String... urls) {
            return stylesheetLinks(List.of(urls));
        }

        /** Links these stylesheets, as {@link #stylesheetLinks(String...)}. */
        public Builder stylesheetLinks(Collection<String> urls) {
            settings.put(STYLESHEET_LINKS, String.join(",", urls));
            return this;
        }

        /**
         * Lets the HTML writer read the images it embeds ({@link #embedImages}), and the sizes of scaled images without
         * a width or height, with {@code resolver}. Paths are those of the images' URIs, relative to where the page
         * goes.
         */
        public Builder files(FileResolver resolver) {
            files = new FileReading.Resolver(resolver);
            return this;
        }

        /**
         * Lets the HTML writer read the images it embeds, and the sizes of scaled images, below the directory {@code
         * directory} itself (after resolving symbolic links), which must exist when the document is rendered; relative
         * paths are relative to the working directory. It replaces a resolver.
         */
        public Builder fileRoot(Path directory) {
            files = new FileReading.Root(directory);
            return this;
        }

        /** Lets the HTML writer read no files (the default), undoing {@link #files} and {@link #fileRoot}. */
        public Builder noFiles() {
            files = null;
            return this;
        }

        /**
         * Embeds images in the page (default false; docutils' {@code image_loading} {@code embed}), as images with the
         * {@code loading} option {@code embed} always are: raster images as {@code data:} URLs, SVG images as {@code
         * <svg>} elements (in safe output as {@code data:} URLs too). The files are read with {@link #files} or
         * {@link #fileRoot}; without either, nothing is embedded.
         */
        public Builder embedImages(boolean enabled) {
            settings.put(EMBED_IMAGES, enabled);
            return this;
        }

        /** Sets whose HTML to write (default {@link HtmlFlavor#DOCUTILS}). */
        public Builder flavor(HtmlFlavor flavor) {
            settings.put(FLAVOR, flavor.code);
            return this;
        }

        /** Sets what renders the HTML (default {@link HtmlProfile#BROWSER}). */
        public Builder profile(HtmlProfile profile) {
            settings.put(PROFILE, profile.code);
            return this;
        }

        /**
         * Sets how math is written (default {@link MathOutput#LATEX}); {@link #mathJaxUrl} selects MathJax. The option
         * set last decides.
         */
        public Builder mathOutput(MathOutput output) {
            settings.put(MATH_OUTPUT, output.code);
            return this;
        }
    }
}
