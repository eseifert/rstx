// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package de.erichseifert.rstx;

/** An output format of {@link Document#render} and {@link Rstx#convert}. */
public enum Format {
    /** The body of an HTML page: a {@code <main>} element with the document, as docutils' HTML5 writer writes it. */
    HTML(0),
    /** A whole HTML page, by default with docutils' stylesheets. */
    HTML_PAGE(1),
    /** The document tree as JSON ({@code docs/json.md} in rstx's sources). */
    JSON(2),
    /** GitHub Flavored Markdown. */
    MARKDOWN(3),
    /** CommonMark. */
    COMMONMARK(4),
    /** MyST Markdown. */
    MYST(5),
    /** Plain text. */
    TEXT(6),
    /** docutils' pseudo-XML. */
    PSEUDO_XML(7),
    /**
     * docutils' XML (of the Docutils Generic DTD), with an XML declaration and the document type;
     * {@link RenderOptions.Builder#xmlIndents} indents it.
     */
    XML(9),
    /**
     * A manual page in roff with the man macros, as docutils' manpage writer writes it;
     * {@link RenderOptions.Builder#manMacroReferences} writes references with macros.
     */
    MAN(10),
    /**
     * A LaTeX document for pdfTeX, as docutils' latex writer writes it; parse with
     * {@link ParseOptions.Builder#tocByWriter} and {@link ParseOptions.Builder#trimFootnoteReferenceSpace} for docutils'
     * output, as {@link Rstx#convert} does.
     */
    LATEX(11),
    /** A LaTeX document for XeTeX and LuaTeX, as docutils' xetex writer writes it (see {@link #LATEX}). */
    XETEX(12),
    /**
     * OpenDocument text ({@code .odt}), as docutils' odf_odt writer writes it: a zip archive, which
     * {@link Document#renderBytes} and {@link Rstx#convertBytes} return. Its images are read as
     * {@link RenderOptions.Builder#files} and {@link RenderOptions.Builder#fileRoot} say, relative to the
     * document's source.
     */
    ODT(13),
    /**
     * Typst markup, by default with a preamble that defines the functions it calls
     * ({@link RenderOptions.Builder#typstPreamble}).
     */
    TYPST(14),
    /** A DocBook 5 article. */
    DOCBOOK(15);

    final int code;

    Format(int code) {
        this.code = code;
    }
}
