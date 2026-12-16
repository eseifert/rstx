// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <rstx.h>
*/
import "C"

import (
	"strings"
	"time"
)

// A ParseOption changes how [Parse] parses. Options apply in the order
// given; a later one overrides an earlier one of the same setting.
type ParseOption interface {
	applyParse(*parseConfig)
}

type parseConfig struct {
	settings   []setting
	files      *FileOption
	xrefs      XrefResolver
	extensions *Extensions
	// The docstring options, which only ParseDocstring uses.
	docstring []func(*C.rstx_docstring_options) C.rstx_status
}

// A setting is an integer or string option of the C library.
type setting struct {
	id     C.int32_t
	str    bool
	number int64
	text   string
}

type parseOptionFunc func(*parseConfig)

func (f parseOptionFunc) applyParse(c *parseConfig) { f(c) }

func intOption(id C.int32_t, value int64) ParseOption {
	return parseOptionFunc(func(c *parseConfig) {
		c.settings = append(c.settings, setting{id: id, number: value})
	})
}

func boolOption(id C.int32_t, value bool) ParseOption {
	return intOption(id, flag(value))
}

func strOption(id C.int32_t, value string) ParseOption {
	return parseOptionFunc(func(c *parseConfig) {
		c.settings = append(c.settings, setting{id: id, str: true, text: value})
	})
}

func flag(value bool) int64 {
	if value {
		return 1
	}
	return 0
}

// The library's options, and the Go values its callbacks use, which live
// until the options are freed.
type options struct {
	ptr *C.rstx_options
	callbacks
	docstring []func(*C.rstx_docstring_options) C.rstx_status
	// sourceName is the name of the source given with [SourceName], if
	// any, which diagnostics in the document itself print.
	sourceName string
}

func (o *options) free() {
	C.rstx_options_free(o.ptr)
	o.release()
}

// newOptions makes the library's options from opts (a nil pointer if
// there are none); the caller frees them.
func newOptions(opts []ParseOption) (*options, error) {
	o := &options{}
	if len(opts) == 0 {
		return o, nil
	}
	var cfg parseConfig
	for _, opt := range opts {
		if opt != nil {
			opt.applyParse(&cfg)
		}
	}
	if err := call(func() C.rstx_status { return C.rstx_options_new(&o.ptr) }); err != nil {
		return nil, err
	}
	err := o.apply(&cfg)
	if err != nil {
		o.free()
		return nil, err
	}
	o.docstring = cfg.docstring
	for _, s := range cfg.settings {
		if s.id == C.RSTX_OPT_SOURCE_NAME {
			o.sourceName = s.text
		}
	}
	return o, nil
}

func (o *options) apply(cfg *parseConfig) error {
	for _, s := range cfg.settings {
		err := call(func() C.rstx_status {
			if s.str {
				ptr, n := cString(s.text)
				return C.rstx_options_set_str(o.ptr, s.id, ptr, n)
			}
			return C.rstx_options_set_int(o.ptr, s.id, C.int64_t(s.number))
		})
		if err != nil {
			return err
		}
	}
	if cfg.files != nil {
		if err := cfg.files.setParse(o); err != nil {
			return err
		}
	}
	if cfg.xrefs != nil {
		if err := setXrefs(o, cfg.xrefs); err != nil {
			return err
		}
	}
	if cfg.extensions != nil {
		if err := setExtensions(o, cfg.extensions); err != nil {
			return err
		}
	}
	return nil
}

// RawEnabled allows the raw directive and role (default false).
func RawEnabled(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_RAW_ENABLED, enabled) }

// FileInsertionEnabled allows the directives that read files, such as
// include (default false). Files are read only from the file system of
// [Files] or below the directory of [FileRoot], which turn this on.
func FileInsertionEnabled(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_FILE_INSERTION_ENABLED, enabled)
}

// LossyUTF8 replaces invalid UTF-8 with U+FFFD instead of refusing the
// input with [ErrInvalidUTF8] (default false).
func LossyUTF8(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_LOSSY_UTF8, enabled) }

// StripBOM ignores a byte order mark at the start of the input (default
// false, as docutils keeps it).
func StripBOM(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_STRIP_BOM, enabled) }

// ReportLevel sets the lowest level of the system messages the document
// keeps (default [LevelWarning]); [Document.Diagnostics] has all of them.
// [LevelNone] keeps none.
func ReportLevel(level Level) ParseOption { return intOption(C.RSTX_OPT_REPORT_LEVEL, int64(level)) }

// TabWidth sets the column width of tab stops (default 8).
func TabWidth(width int) ParseOption { return intOption(C.RSTX_OPT_TAB_WIDTH, int64(width)) }

// Date sets the time the date directive formats; without it, the
// directive reports an error.
func Date(t time.Time) ParseOption { return intOption(C.RSTX_OPT_DATE, t.Unix()) }

// LineLengthLimit sets the longest line, in characters, of a document
// that is parsed (default 10,000).
func LineLengthLimit(n int) ParseOption { return intOption(C.RSTX_OPT_LINE_LENGTH_LIMIT, int64(n)) }

// DoctitleXform makes the title of a lone top-level section the document
// title (default true).
func DoctitleXform(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_DOCTITLE_XFORM, enabled)
}

// DocinfoXform makes a field list at the start the bibliographic
// information (default true).
func DocinfoXform(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_DOCINFO_XFORM, enabled) }

// SectsubtitleXform makes the title of a section's lone subsection its
// subtitle (default false).
func SectsubtitleXform(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_SECTSUBTITLE_XFORM, enabled)
}

// ApplyTransforms runs docutils' standard transforms after parsing
// (default true).
func ApplyTransforms(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_APPLY_TRANSFORMS, enabled)
}

// LegacyIDs gives implicit targets such as sections ids while parsing, as
// docutils' legacy_ids setting does (default true).
func LegacyIDs(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_LEGACY_IDS, enabled) }

// StripComments removes comments (default false).
func StripComments(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_STRIP_COMMENTS, enabled) }

// TrimFootnoteReferenceSpace removes the whitespace before footnote
// references (default false).
func TrimFootnoteReferenceSpace(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_TRIM_FOOTNOTE_REFERENCE_SPACE, enabled)
}

// TOCByWriter leaves tables of contents to the writer (docutils'
// use_latex_toc; default false): [FormatLaTeX] writes \tableofcontents.
func TOCByWriter(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_TOC_BY_WRITER, enabled) }

// SectnumByWriter leaves section numbers to the writer (docutils'
// sectnum_xform off; default false): LaTeX numbers the sections.
func SectnumByWriter(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_SECTNUM_BY_WRITER, enabled)
}

// CitationsByWriter leaves citation references without a citation to the
// writer (default false), for [LaTeXBibtex].
func CitationsByWriter(enabled bool) ParseOption {
	return boolOption(C.RSTX_OPT_CITATIONS_BY_WRITER, enabled)
}

// MaxInputBytes sets the largest input, in bytes, the parser accepts;
// larger input fails with [ErrTooLarge].
func MaxInputBytes(n int) ParseOption { return intOption(C.RSTX_OPT_MAX_INPUT_BYTES, int64(n)) }

// MaxNestingDepth sets the deepest nesting of body elements.
func MaxNestingDepth(n int) ParseOption { return intOption(C.RSTX_OPT_MAX_NESTING_DEPTH, int64(n)) }

// MaxNodes sets the most nodes of one document (default 2,000,000; every
// 256 bytes of their text and attribute values count as a node too).
func MaxNodes(n int) ParseOption { return intOption(C.RSTX_OPT_MAX_NODES, int64(n)) }

// MaxNodesPerInputByte sets the most nodes per byte of input (the
// document and the files directives read), but at least 100,000; 0 turns
// this limit off (default 2).
func MaxNodesPerInputByte(n int) ParseOption {
	return intOption(C.RSTX_OPT_MAX_NODES_PER_INPUT_BYTE, int64(n))
}

// MaxSubstitutionDepth sets the deepest nesting of substitution
// references.
func MaxSubstitutionDepth(n int) ParseOption {
	return intOption(C.RSTX_OPT_MAX_SUBSTITUTION_DEPTH, int64(n))
}

// MaxSubstitutionBytes sets the most bytes substitution expansion may
// produce.
func MaxSubstitutionBytes(n int) ParseOption {
	return intOption(C.RSTX_OPT_MAX_SUBSTITUTION_BYTES, int64(n))
}

// MaxIncludeDepth sets the deepest nesting of include directives.
func MaxIncludeDepth(n int) ParseOption { return intOption(C.RSTX_OPT_MAX_INCLUDE_DEPTH, int64(n)) }

// MaxTableCells sets the most cells of one table.
func MaxTableCells(n int) ParseOption { return intOption(C.RSTX_OPT_MAX_TABLE_CELLS, int64(n)) }

// LanguageCode sets the document's language, a BCP 47 tag such as "de"
// (default "en"): the names of directives and roles, labels and smart
// quotes.
func LanguageCode(code string) ParseOption { return strOption(C.RSTX_OPT_LANGUAGE_CODE, code) }

// SourceName sets the name of the source in messages (default
// "<string>").
func SourceName(name string) ParseOption { return strOption(C.RSTX_OPT_SOURCE_NAME, name) }

// AutoIDPrefix sets the prefix of automatic ids, "%" standing for the
// tag name at its end (default "%"; Sphinx uses "id").
func AutoIDPrefix(prefix string) ParseOption { return strOption(C.RSTX_OPT_AUTO_ID_PREFIX, prefix) }

// Tags sets Sphinx's tags for the only directive of [DialectSphinx]. By
// default none are set, and only keeps its content.
func Tags(tags ...string) ParseOption { return strOption(C.RSTX_OPT_TAGS, strings.Join(tags, " ")) }

// DefaultRole sets the role of interpreted text without one (Sphinx's
// default_role), such as "literal"; an empty string restores docutils'
// default.
func DefaultRole(role string) ParseOption { return strOption(C.RSTX_OPT_DEFAULT_ROLE, role) }

// KeepWarnings keeps system messages in the tree with [DialectSphinx],
// which removes them as Sphinx does (Sphinx's keep_warnings).
func KeepWarnings(enabled bool) ParseOption { return boolOption(C.RSTX_OPT_KEEP_WARNINGS, enabled) }

// A Dialect selects the directives and roles; it is a [ParseOption].
type Dialect int

const (
	// DialectDocutils knows docutils' directives and roles (the default).
	DialectDocutils Dialect = C.RSTX_DIALECT_DOCUTILS
	// DialectSphinx adds those of the single-document Sphinx subset.
	DialectSphinx Dialect = C.RSTX_DIALECT_SPHINX
)

func (d Dialect) applyParse(c *parseConfig) { intOption(C.RSTX_OPT_DIALECT, int64(d)).applyParse(c) }

// SmartQuotes selects typographic quotes and dashes; it is a
// [ParseOption].
type SmartQuotes int

const (
	// SmartQuotesOff keeps ASCII quotes and dashes (the default).
	SmartQuotesOff SmartQuotes = C.RSTX_SMART_QUOTES_OFF
	// SmartQuotesOn uses the quotes of the text's language.
	SmartQuotesOn SmartQuotes = C.RSTX_SMART_QUOTES_ON
	// SmartQuotesAlternative uses the language's alternative quotes.
	SmartQuotesAlternative SmartQuotes = C.RSTX_SMART_QUOTES_ALTERNATIVE
)

func (q SmartQuotes) applyParse(c *parseConfig) {
	intOption(C.RSTX_OPT_SMART_QUOTES, int64(q)).applyParse(c)
}

// SyntaxHighlight is docutils' syntax_highlight setting; it is a
// [ParseOption]. Highlighted code is split into tokens with the classes of
// Pygments' token types.
type SyntaxHighlight int

const (
	// SyntaxHighlightNone leaves code plain (the default).
	SyntaxHighlightNone SyntaxHighlight = C.RSTX_SYNTAX_HIGHLIGHT_NONE
	// SyntaxHighlightLong is docutils' default: tokens with the long names
	// of Pygments' token types as classes ("keyword constant").
	SyntaxHighlightLong SyntaxHighlight = C.RSTX_SYNTAX_HIGHLIGHT_LONG
	// SyntaxHighlightShort is docutils' short: Pygments' short class names ("kc").
	SyntaxHighlightShort SyntaxHighlight = C.RSTX_SYNTAX_HIGHLIGHT_SHORT
)

func (s SyntaxHighlight) applyParse(c *parseConfig) {
	intOption(C.RSTX_OPT_SYNTAX_HIGHLIGHT, int64(s)).applyParse(c)
}

// TOCBacklinks says where section titles link back to from a table of
// contents unless the contents directive says (docutils' toc_backlinks);
// it is a [ParseOption].
type TOCBacklinks int

const (
	// TOCBacklinksEntry links to the title's entry in the table of
	// contents (the default).
	TOCBacklinksEntry TOCBacklinks = C.RSTX_TOC_BACKLINKS_ENTRY
	// TOCBacklinksTop links to the table of contents.
	TOCBacklinksTop TOCBacklinks = C.RSTX_TOC_BACKLINKS_TOP
	// TOCBacklinksNone links nowhere.
	TOCBacklinksNone TOCBacklinks = C.RSTX_TOC_BACKLINKS_NONE
)

func (t TOCBacklinks) applyParse(c *parseConfig) {
	intOption(C.RSTX_OPT_TOC_BACKLINKS, int64(t)).applyParse(c)
}

// A RenderOption changes how [Document.Render] writes. Options apply in
// the order given; a later one overrides an earlier one of the same
// setting.
type RenderOption interface {
	applyRender(*renderConfig)
}

type renderConfig struct {
	settings []setting
	files    *FileOption
}

type renderOptionFunc func(*renderConfig)

func (f renderOptionFunc) applyRender(c *renderConfig) { f(c) }

func renderInt(id C.int32_t, value int64) RenderOption {
	return renderOptionFunc(func(c *renderConfig) {
		c.settings = append(c.settings, setting{id: id, number: value})
	})
}

func renderBool(id C.int32_t, value bool) RenderOption { return renderInt(id, flag(value)) }

func renderStr(id C.int32_t, value string) RenderOption {
	return renderOptionFunc(func(c *renderConfig) {
		c.settings = append(c.settings, setting{id: id, str: true, text: value})
	})
}

// The library's render options, and the Go values its callbacks use,
// which live until the options are freed.
type renderOptions struct {
	ptr *C.rstx_render_options
	callbacks
}

func (o *renderOptions) free() {
	C.rstx_render_options_free(o.ptr)
	o.release()
}

// newRenderOptions makes the library's render options from opts (a nil
// pointer if there are none); the caller frees them.
func newRenderOptions(opts []RenderOption) (*renderOptions, error) {
	o := &renderOptions{}
	if len(opts) == 0 {
		return o, nil
	}
	var cfg renderConfig
	for _, opt := range opts {
		if opt != nil {
			opt.applyRender(&cfg)
		}
	}
	if err := call(func() C.rstx_status { return C.rstx_render_options_new(&o.ptr) }); err != nil {
		return nil, err
	}
	err := o.apply(&cfg)
	if err != nil {
		o.free()
		return nil, err
	}
	return o, nil
}

func (o *renderOptions) apply(cfg *renderConfig) error {
	for _, s := range cfg.settings {
		err := call(func() C.rstx_status {
			if s.str {
				ptr, n := cString(s.text)
				return C.rstx_render_options_set_str(o.ptr, s.id, ptr, n)
			}
			return C.rstx_render_options_set_int(o.ptr, s.id, C.int64_t(s.number))
		})
		if err != nil {
			return err
		}
	}
	if cfg.files != nil {
		if err := cfg.files.setRender(o); err != nil {
			return err
		}
	}
	return nil
}

// Safe makes HTML link only to harmless URLs and leaves out
// <meta http-equiv>, and LaTeX keep the document from making TeX read or
// write files or define commands (default true). Turn it off only for
// trusted input.
func Safe(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_SAFE, enabled) }

// InitialHeaderLevel sets the HTML heading level of top-level sections,
// 1 to 6 (default 2).
func InitialHeaderLevel(level int) RenderOption {
	return renderInt(C.RSTX_RENDER_INITIAL_HEADER_LEVEL, int64(level))
}

// CompactLists marks simple bullet and enumerated lists as compact in
// HTML (default true).
func CompactLists(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_COMPACT_LISTS, enabled)
}

// CompactFieldLists marks simple field and definition lists as compact in
// HTML (default true).
func CompactFieldLists(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_COMPACT_FIELD_LISTS, enabled)
}

// FootnoteBacklinks links footnote labels back to the references in HTML
// (default true).
func FootnoteBacklinks(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_FOOTNOTE_BACKLINKS, enabled)
}

// ContentsTitleBacklink links the title of a table of contents to the top
// in HTML (default true).
func ContentsTitleBacklink(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_CONTENTS_TITLE_BACKLINK, enabled)
}

// SectionSelfLink appends a link to itself to each section heading in
// HTML (default false).
func SectionSelfLink(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_SECTION_SELF_LINK, enabled)
}

// CloakEmailAddresses obfuscates email addresses in HTML (default false).
func CloakEmailAddresses(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_CLOAK_EMAIL_ADDRESSES, enabled)
}

// EmbedImages embeds images in HTML (docutils' image_loading "embed";
// default false), as images with the loading option "embed" always are:
// raster images as data: URLs, SVG images as <svg> elements (with [Safe]
// output, as data: URLs too). The files are read from the file system of
// [Files] or below the directory of [FileRoot]; without either, nothing
// is embedded.
func EmbedImages(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_EMBED_IMAGES, enabled) }

// XMLIndents puts the elements of [FormatXML] that are not inline on lines
// of their own, indented (docutils' indents; default false).
func XMLIndents(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_XML_INDENTS, enabled) }

// ManMacroReferences writes the references of [FormatMan] with the macros
// UR and MT instead of as text (docutils' --macro-references; default
// false).
func ManMacroReferences(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_MAN_MACRO_REFERENCES, enabled)
}

// LaTeXDocumentClass sets the LaTeX document class (default "article").
func LaTeXDocumentClass(class string) RenderOption {
	return renderStr(C.RSTX_RENDER_LATEX_DOCUMENTCLASS, class)
}

// LaTeXDocumentOptions sets the options of the LaTeX document class
// (default "a4paper").
func LaTeXDocumentOptions(options string) RenderOption {
	return renderStr(C.RSTX_RENDER_LATEX_DOCUMENTOPTIONS, options)
}

// LaTeXPreamble sets the LaTeX preamble, instead of docutils' default (PDF
// standard fonts).
func LaTeXPreamble(preamble string) RenderOption {
	return renderStr(C.RSTX_RENDER_LATEX_PREAMBLE, preamble)
}

// LaTeXStylesheets sets the LaTeX packages or .tex files to use, which are
// referred to, not embedded.
func LaTeXStylesheets(names ...string) RenderOption {
	return renderStr(C.RSTX_RENDER_LATEX_STYLESHEETS, strings.Join(names, ","))
}

// LaTeXTableStyle sets the styles of LaTeX tables, such as "booktabs",
// "borderless" or "colwidths-auto" (default "standard").
func LaTeXTableStyle(styles ...string) RenderOption {
	return renderStr(C.RSTX_RENDER_LATEX_TABLE_STYLE, strings.Join(styles, ","))
}

// LaTeXBibtex sets the BibTeX style and databases, for citation references
// without a citation (parse with [CitationsByWriter]).
func LaTeXBibtex(style string, databases ...string) RenderOption {
	return renderStr(C.RSTX_RENDER_LATEX_BIBTEX, strings.Join(append([]string{style}, databases...), ","))
}

// LaTeXDocinfo writes the authors, the date and the other bibliographic
// fields with \maketitle (docutils' use_latex_docinfo; default false).
func LaTeXDocinfo(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_LATEX_DOCINFO, enabled)
}

// LaTeXFootnotes writes footnotes with LaTeX's \footnote (default false).
func LaTeXFootnotes(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_LATEX_FOOTNOTES, enabled)
}

// LaTeXCitations writes citations with LaTeX's thebibliography (docutils'
// use_latex_citations; default false).
func LaTeXCitations(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_LATEX_CITATIONS, enabled)
}

// ODTStylesheet uses the styles.xml of another stylesheet for
// [FormatODT] (an empty one restores docutils' default stylesheet).
func ODTStylesheet(stylesXML string) RenderOption {
	return renderStr(C.RSTX_RENDER_ODT_STYLESHEET, stylesXML)
}

// ODTLinks writes links for references in [FormatODT] (docutils'
// create_links; default false).
func ODTLinks(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_ODT_LINKS, enabled) }

// ODTSections writes sections for the document's sections in [FormatODT]
// (default true).
func ODTSections(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_ODT_SECTIONS, enabled) }

// ODTEndnotes writes endnotes instead of footnotes in [FormatODT].
func ODTEndnotes(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_ODT_ENDNOTES, enabled) }

// ODTNativeTOC writes tables of contents as ODF's own (default true), not
// as lists.
func ODTNativeTOC(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_ODT_NATIVE_TOC, enabled)
}

// ODTHeader sets a line in the header of each page of [FormatODT], with
// fields such as %p% (the page number; docutils' custom_header).
func ODTHeader(line string) RenderOption { return renderStr(C.RSTX_RENDER_ODT_HEADER, line) }

// ODTFooter sets a line in the footer of each page of [FormatODT].
func ODTFooter(line string) RenderOption { return renderStr(C.RSTX_RENDER_ODT_FOOTER, line) }

// ODTCreator sets the author of comments and the creator of [FormatODT]
// documents.
func ODTCreator(name string) RenderOption { return renderStr(C.RSTX_RENDER_ODT_CREATOR, name) }

// ODTDate sets the creation time of [FormatODT] documents (default: none).
func ODTDate(t time.Time) RenderOption { return renderInt(C.RSTX_RENDER_ODT_DATE, t.Unix()) }

// TypstPreamble starts [FormatTypst] with the preamble that defines the
// rst-* functions the body calls (default true); without it, a template
// defines them.
func TypstPreamble(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_TYPST_PREAMBLE, enabled)
}

// LazyImages lets browsers load images lazily (default false).
func LazyImages(enabled bool) RenderOption { return renderBool(C.RSTX_RENDER_LAZY_IMAGES, enabled) }

// HTMLXMLDeclaration starts HTML pages with an XML declaration (default
// false).
func HTMLXMLDeclaration(enabled bool) RenderOption {
	return renderBool(C.RSTX_RENDER_XML_DECLARATION, enabled)
}

// MathJaxURL writes math in HTML for the MathJax script at url; an empty
// string writes math as LaTeX again (the default).
func MathJaxURL(url string) RenderOption { return renderStr(C.RSTX_RENDER_MATHJAX_URL, url) }

// StylesheetLinks makes HTML pages link the stylesheets at urls instead of
// embedding docutils' stylesheets; without urls, pages have no
// stylesheets.
func StylesheetLinks(urls ...string) RenderOption {
	return renderStr(C.RSTX_RENDER_STYLESHEET_LINKS, strings.Join(urls, ","))
}

// An HTMLFlavor selects whose HTML to write; it is a [RenderOption].
type HTMLFlavor int

const (
	// HTMLFlavorDocutils writes docutils' HTML (the default).
	HTMLFlavorDocutils HTMLFlavor = C.RSTX_HTML_FLAVOR_DOCUTILS
	// HTMLFlavorSphinx writes Sphinx's HTML, for its themes.
	HTMLFlavorSphinx HTMLFlavor = C.RSTX_HTML_FLAVOR_SPHINX
)

func (f HTMLFlavor) applyRender(c *renderConfig) {
	renderInt(C.RSTX_RENDER_FLAVOR, int64(f)).applyRender(c)
}

// An HTMLProfile selects what renders the HTML; it is a [RenderOption].
type HTMLProfile int

const (
	// HTMLProfileBrowser writes HTML for web browsers (the default).
	HTMLProfileBrowser HTMLProfile = C.RSTX_HTML_PROFILE_BROWSER
	// HTMLProfileQt writes Qt's rich text, as QTextBrowser shows it: HTML 4,
	// with admonitions, field lists and footnotes as tables; whole pages
	// embed a stylesheet for Qt instead of docutils'.
	HTMLProfileQt HTMLProfile = C.RSTX_HTML_PROFILE_QT
)

func (p HTMLProfile) applyRender(c *renderConfig) {
	renderInt(C.RSTX_RENDER_PROFILE, int64(p)).applyRender(c)
}

// MathOutput selects how HTML writes math; it is a [RenderOption]. Of it
// and [MathJaxURL], the option given last decides.
type MathOutput int

const (
	// MathOutputLaTeX writes the LaTeX source (the default).
	MathOutputLaTeX MathOutput = C.RSTX_MATH_OUTPUT_LATEX
	// MathOutputMathML writes MathML, converted from LaTeX as docutils
	// converts it.
	MathOutputMathML MathOutput = C.RSTX_MATH_OUTPUT_MATHML
)

func (m MathOutput) applyRender(c *renderConfig) {
	renderInt(C.RSTX_RENDER_MATH_OUTPUT, int64(m)).applyRender(c)
}
