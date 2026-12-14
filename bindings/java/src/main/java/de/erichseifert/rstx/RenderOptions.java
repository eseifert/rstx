// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

import static java.lang.foreign.ValueLayout.ADDRESS;

import java.lang.foreign.Arena;
import java.lang.foreign.MemorySegment;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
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
 * <p>The defaults are safe for untrusted input: HTML only links to harmless URLs. The builder's methods throw an
 * {@link IllegalArgumentException} for values out of range.
 */
public final class RenderOptions {
    // The render option ids of rstx.h (RSTX_RENDER_*).
    private static final int SAFE = 1;
    private static final int INITIAL_HEADER_LEVEL = 2;
    private static final int COMPACT_LISTS = 3;
    private static final int COMPACT_FIELD_LISTS = 4;
    private static final int FOOTNOTE_BACKLINKS = 5;
    private static final int CONTENTS_TITLE_BACKLINK = 6;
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
    private static final int LATEX_DOCUMENTCLASS = 19;
    private static final int LATEX_DOCUMENTOPTIONS = 20;
    private static final int LATEX_PREAMBLE = 21;
    private static final int LATEX_STYLESHEETS = 22;
    private static final int LATEX_TABLE_STYLE = 23;
    private static final int LATEX_BIBTEX = 24;
    private static final int LATEX_DOCINFO = 25;
    private static final int LATEX_FOOTNOTES = 26;
    private static final int LATEX_CITATIONS = 27;
    private static final int ODT_STYLESHEET = 28;
    private static final int ODT_LINKS = 29;
    private static final int ODT_SECTIONS = 30;
    private static final int ODT_ENDNOTES = 31;
    private static final int ODT_NATIVE_TOC = 32;
    private static final int ODT_HEADER = 33;
    private static final int ODT_FOOTER = 34;
    private static final int ODT_CREATOR = 35;
    private static final int ODT_DATE = 36;
    private static final int TYPST_PREAMBLE = 37;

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
     * later value. Options not set keep the library's defaults. Methods throw an {@link IllegalArgumentException} for
     * a value out of range, and builders are not thread-safe.
     */
    public static final class Builder {
        /**
         * Returns {@code items} joined with commas, as the library reads such lists.
         *
         * @throws NullPointerException if an item is null
         * @throws IllegalArgumentException if an item contains a comma, which would split it
         */
        private static String commas(String option, Collection<String> items) {
            for (String item : List.copyOf(items)) {
                if (item.indexOf(',') >= 0) {
                    throw new IllegalArgumentException(option + ": an item contains a comma: \"" + item + "\"");
                }
            }
            return String.join(",", items);
        }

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
         * Lets HTML link only to relative URLs and harmless schemes, and leaves out {@code <meta http-equiv>}, and
         * LaTeX keep the document from making TeX read or write files or define commands (default true). Turned off, the
         * output is docutils'.
         */
        public Builder safe(boolean enabled) {
            settings.put(SAFE, enabled);
            return this;
        }

        /**
         * Sets the HTML heading level of top-level sections, 1 to 6 (default 2).
         *
         * @throws IllegalArgumentException if {@code level} is not from 1 to 6
         */
        public Builder initialHeaderLevel(int level) {
            if (level < 1 || level > 6) {
                throw new IllegalArgumentException("initialHeaderLevel must be from 1 to 6: " + level);
            }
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
            settings.put(CONTENTS_TITLE_BACKLINK, enabled);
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

        /** Sets the LaTeX document class (default {@code article}). */
        public Builder latexDocumentClass(String documentClass) {
            settings.put(LATEX_DOCUMENTCLASS, Objects.requireNonNull(documentClass, "documentClass"));
            return this;
        }

        /** Sets the options of the LaTeX document class (default {@code a4paper}). */
        public Builder latexDocumentOptions(String options) {
            settings.put(LATEX_DOCUMENTOPTIONS, Objects.requireNonNull(options, "options"));
            return this;
        }

        /** Sets the LaTeX preamble, instead of docutils' default (PDF standard fonts). */
        public Builder latexPreamble(String preamble) {
            settings.put(LATEX_PREAMBLE, Objects.requireNonNull(preamble, "preamble"));
            return this;
        }

        /** Uses these LaTeX packages or {@code .tex} files, which are referred to, not embedded. */
        public Builder latexStylesheets(String... names) {
            return latexStylesheets(List.of(names));
        }

        /** Uses these LaTeX packages or files, as {@link #latexStylesheets(String...)}. */
        public Builder latexStylesheets(Collection<String> names) {
            settings.put(LATEX_STYLESHEETS, commas("latexStylesheets", names));
            return this;
        }

        /**
         * Sets the styles of LaTeX tables, such as {@code booktabs}, {@code borderless} or {@code colwidths-auto}
         * (default {@code standard}).
         */
        public Builder latexTableStyle(String... styles) {
            return latexTableStyle(List.of(styles));
        }

        /** Sets the styles of LaTeX tables, as {@link #latexTableStyle(String...)}. */
        public Builder latexTableStyle(Collection<String> styles) {
            settings.put(LATEX_TABLE_STYLE, commas("latexTableStyle", styles));
            return this;
        }

        /**
         * Cites citation references without a citation from BibTeX databases, with {@code style} (parse with
         * {@link ParseOptions.Builder#citationsByWriter}).
         */
        public Builder latexBibtex(String style, String... databases) {
            var list = new ArrayList<String>();
            list.add(Objects.requireNonNull(style, "style"));
            list.addAll(List.of(databases));
            settings.put(LATEX_BIBTEX, commas("latexBibtex", list));
            return this;
        }

        /**
         * Writes the authors, the date and the other bibliographic fields with {@code \maketitle}, docutils'
         * {@code use_latex_docinfo} (default false).
         */
        public Builder latexDocinfo(boolean enabled) {
            settings.put(LATEX_DOCINFO, enabled);
            return this;
        }

        /** Writes footnotes with LaTeX's {@code \footnote} (default false). */
        public Builder latexFootnotes(boolean enabled) {
            settings.put(LATEX_FOOTNOTES, enabled);
            return this;
        }

        /** Writes citations with LaTeX's {@code thebibliography}, docutils' {@code use_latex_citations} (default false). */
        public Builder latexCitations(boolean enabled) {
            settings.put(LATEX_CITATIONS, enabled);
            return this;
        }

        /** Uses the {@code styles.xml} of another stylesheet for {@link Format#ODT}; empty for docutils' default. */
        public Builder odtStylesheet(String stylesXml) {
            settings.put(ODT_STYLESHEET, Objects.requireNonNull(stylesXml, "stylesXml"));
            return this;
        }

        /** Writes links for references in {@link Format#ODT}, docutils' {@code create_links} (default false). */
        public Builder odtLinks(boolean enabled) {
            settings.put(ODT_LINKS, enabled);
            return this;
        }

        /** Writes sections for the document's sections in {@link Format#ODT} (default true). */
        public Builder odtSections(boolean enabled) {
            settings.put(ODT_SECTIONS, enabled);
            return this;
        }

        /** Writes endnotes instead of footnotes in {@link Format#ODT} (default false). */
        public Builder odtEndnotes(boolean enabled) {
            settings.put(ODT_ENDNOTES, enabled);
            return this;
        }

        /** Writes tables of contents in {@link Format#ODT} as ODF's own (default true), not as lists. */
        public Builder odtNativeToc(boolean enabled) {
            settings.put(ODT_NATIVE_TOC, enabled);
            return this;
        }

        /**
         * Sets a line in the header of each page of {@link Format#ODT}, with fields such as {@code %p%} (the page
         * number), docutils' {@code custom_header}.
         */
        public Builder odtHeader(String line) {
            settings.put(ODT_HEADER, Objects.requireNonNull(line, "line"));
            return this;
        }

        /** Sets a line in the footer of each page of {@link Format#ODT}, as {@link #odtHeader}. */
        public Builder odtFooter(String line) {
            settings.put(ODT_FOOTER, Objects.requireNonNull(line, "line"));
            return this;
        }

        /** Sets the author of comments and the creator of {@link Format#ODT} documents. */
        public Builder odtCreator(String name) {
            settings.put(ODT_CREATOR, Objects.requireNonNull(name, "name"));
            return this;
        }

        /**
         * Starts {@link Format#TYPST} with the preamble that defines the {@code rst-*} functions the body calls (default
         * true); without it, a template defines them.
         */
        public Builder typstPreamble(boolean enabled) {
            settings.put(TYPST_PREAMBLE, enabled);
            return this;
        }

        /** Sets the creation time of {@link Format#ODT} documents (default: none). */
        public Builder odtDate(Instant date) {
            settings.put(ODT_DATE, date.getEpochSecond());
            return this;
        }

        /**
         * Writes math for the MathJax script at {@code url}; an empty string writes math as LaTeX again. It replaces
         * {@link #mathOutput}, and the call made last decides.
         */
        public Builder mathJaxUrl(String url) {
            settings.remove(MATH_OUTPUT);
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
            settings.put(STYLESHEET_LINKS, commas("stylesheetLinks", urls));
            return this;
        }

        /**
         * Lets the HTML writer read the images it embeds ({@link #embedImages}), and the sizes of scaled images without
         * a width or height, and the ODT writer the images it stores, with {@code resolver}. Paths are those of the
         * images' URIs, relative to where the page goes (for ODT, to the document's source).
         */
        public Builder files(FileResolver resolver) {
            files = new FileReading.Resolver(resolver);
            return this;
        }

        /**
         * Lets the HTML writer read the images it embeds, and the sizes of scaled images, and the ODT writer the images
         * it stores, below the directory {@code
         * directory} itself (after resolving symbolic links), which must exist when the document is rendered; relative
         * paths are relative to the working directory. It replaces a resolver.
         */
        public Builder fileRoot(Path directory) {
            files = new FileReading.Root(directory);
            return this;
        }

        /** Lets the writers read no files (the default), undoing {@link #files} and {@link #fileRoot}. */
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
         * Sets how math is written (default {@link MathOutput#LATEX}); {@link #mathJaxUrl} selects MathJax. It replaces
         * {@link #mathJaxUrl}, and the call made last decides.
         */
        public Builder mathOutput(MathOutput output) {
            settings.remove(MATHJAX_URL);
            settings.put(MATH_OUTPUT, output.code);
            return this;
        }
    }
}
