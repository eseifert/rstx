// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx

/*
#include <rstx.h>
*/
import "C"

import (
	"bytes"
	"encoding/json"
	"fmt"
	"runtime"
	"sync"
	"unsafe"
)

// A Document is a parsed document. Its methods may be called from several
// goroutines at once.
type Document struct {
	// handle is the library's document; nil once closed.
	handle  *C.rstx_document
	cleanup runtime.Cleanup
	mu      sync.RWMutex

	diagnostics []Diagnostic

	// The tree, copied from the library on first use.
	once    sync.Once
	tree    *tree
	treeErr error
}

// Parse parses reStructuredText with the options given; without options,
// the defaults are safe for untrusted input.
//
// Problems in the document do not make it fail: they become system
// messages in the tree and [Diagnostic]s. Only input that is too large
// ([ErrTooLarge]) or not UTF-8 ([ErrInvalidUTF8]) is refused, and options
// with invalid values ([ErrInvalidArgument]).
func Parse(src []byte, opts ...ParseOption) (*Document, error) {
	ptr, n := cBytes(src)
	return parse(ptr, n, opts)
}

// ParseString is like [Parse] but takes a string.
func ParseString(src string, opts ...ParseOption) (*Document, error) {
	ptr, n := cString(src)
	return parse(ptr, n, opts)
}

func parse(ptr *C.char, n C.size_t, opts []ParseOption) (*Document, error) {
	options, err := newOptions(opts)
	if err != nil {
		return nil, err
	}
	defer options.free()
	var handle *C.rstx_document
	err = call(func() C.rstx_status { return C.rstx_parse(ptr, n, options.ptr, &handle) })
	options.raise()
	if err != nil {
		return nil, err
	}
	return newDocument(handle, options.sourceName)
}

// newDocument wraps a document of the library, which it frees when the
// Document is closed or collected; sourceName is the name of its source
// given with [SourceName], or "".
func newDocument(handle *C.rstx_document, sourceName string) (*Document, error) {
	diagnostics, err := readDiagnostics(handle, sourceName)
	if err != nil {
		C.rstx_document_free(handle)
		return nil, err
	}
	d := &Document{handle: handle, diagnostics: diagnostics}
	d.cleanup = runtime.AddCleanup(d, func(h *C.rstx_document) { C.rstx_document_free(h) }, handle)
	return d, nil
}

// Close frees the library's document. Afterwards [Document.Render] fails
// with [ErrClosed], and so do [Document.Root], [Document.Source] and
// [Document.TargetNames] unless they were called before; nodes stay valid.
// Closing a closed document does nothing. Without Close, the garbage
// collector frees the document some time after it is no longer used.
func (d *Document) Close() error {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.handle != nil {
		d.cleanup.Stop()
		C.rstx_document_free(d.handle)
		d.handle = nil
	}
	return nil
}

// use calls f with the library's document, which stays alive meanwhile.
func (d *Document) use(f func(*C.rstx_document) error) error {
	d.mu.RLock()
	defer d.mu.RUnlock()
	if d.handle == nil {
		return ErrClosed
	}
	err := f(d.handle)
	runtime.KeepAlive(d)
	return err
}

// A Level is the level of a system message, as docutils numbers them.
type Level int

// The levels, from the least to the most severe, and LevelNone, above
// them, for [ReportLevel].
const (
	LevelDebug Level = iota
	LevelInfo
	LevelWarning
	LevelError
	LevelSevere
	// LevelNone is no level of a message: as the ReportLevel, it keeps
	// none.
	LevelNone
)

// String returns the name docutils gives the level, such as "WARNING".
func (l Level) String() string {
	switch l {
	case LevelDebug:
		return "DEBUG"
	case LevelInfo:
		return "INFO"
	case LevelWarning:
		return "WARNING"
	case LevelError:
		return "ERROR"
	case LevelSevere:
		return "SEVERE"
	case LevelNone:
		return "NONE"
	}
	return fmt.Sprintf("Level(%d)", int(l))
}

// A Diagnostic is a problem found in a document.
type Diagnostic struct {
	Level   Level
	Message string
	// Start and End are the byte offsets of the source it is about in
	// [Document.Source].
	Start, End int
	// Line is the line number docutils reports, 0 if none.
	Line int
	// Source is the file the line is in if it is not the document
	// itself (a file the include directive inserted), else "".
	Source string
	// document is the document's name given with [SourceName], for
	// String.
	document string
}

// String formats the diagnostic as docutils reports system messages:
// "source:line: (LEVEL) message".
func (d Diagnostic) String() string {
	if d.Line == 0 {
		return fmt.Sprintf("(%v) %s", d.Level, d.Message)
	}
	source := d.Source
	if source == "" {
		source = d.document
	}
	if source == "" {
		source = "<string>"
	}
	return fmt.Sprintf("%s:%d: (%v) %s", source, d.Line, d.Level, d.Message)
}

func readDiagnostics(handle *C.rstx_document, sourceName string) ([]Diagnostic, error) {
	var count C.size_t
	if err := call(func() C.rstx_status { return C.rstx_document_diagnostic_count(handle, &count) }); err != nil {
		return nil, err
	}
	diagnostics := make([]Diagnostic, 0, int(count))
	for i := range count {
		var level C.int32_t
		var message *C.char
		var length, start, end, line C.size_t
		err := call(func() C.rstx_status {
			return C.rstx_document_diagnostic(handle, i, &level, &message, &length, &start, &end, &line)
		})
		if err != nil {
			return nil, err
		}
		diagnostic := Diagnostic{
			Level:    Level(level),
			Message:  goString(message, length),
			Start:    int(start),
			End:      int(end),
			Line:     int(line),
			document: sourceName,
		}
		var source *C.char
		if C.rstx_document_diagnostic_source(handle, i, &source, &length) == C.RSTX_OK {
			diagnostic.Source = goString(source, length)
		}
		diagnostics = append(diagnostics, diagnostic)
	}
	return diagnostics, nil
}

// Diagnostics returns every problem found, also those below the report
// level, which the tree leaves out. The slice is the document's own and
// must not be modified.
func (d *Document) Diagnostics() []Diagnostic {
	return d.diagnostics
}

// A Format is an output format of [Document.Render] and [Convert].
type Format int

const (
	// FormatHTML is the body of an HTML page: a <main> element with the
	// document, as docutils' HTML5 writer writes it.
	FormatHTML Format = C.RSTX_FORMAT_HTML
	// FormatHTMLPage is a whole HTML page, by default with docutils'
	// stylesheets.
	FormatHTMLPage Format = C.RSTX_FORMAT_HTML_PAGE
	// FormatJSON is the document tree as JSON (docs/json.md in rstx's
	// sources).
	FormatJSON Format = C.RSTX_FORMAT_JSON
	// FormatMarkdown is GitHub Flavored Markdown.
	FormatMarkdown Format = C.RSTX_FORMAT_MARKDOWN
	// FormatCommonMark is CommonMark.
	FormatCommonMark Format = C.RSTX_FORMAT_COMMONMARK
	// FormatMyST is MyST Markdown.
	FormatMyST Format = C.RSTX_FORMAT_MYST
	// FormatText is plain text.
	FormatText Format = C.RSTX_FORMAT_TEXT
	// FormatPseudoXML is docutils' pseudo-XML.
	FormatPseudoXML Format = C.RSTX_FORMAT_PSEUDOXML
	// FormatXML is docutils' XML (of the Docutils Generic DTD), with an XML
	// declaration and the document type; [XMLIndents] indents it.
	FormatXML Format = C.RSTX_FORMAT_XML
	// FormatMan is a manual page in roff with the man macros, as docutils'
	// manpage writer writes it; [ManMacroReferences] writes references with
	// macros.
	FormatMan Format = C.RSTX_FORMAT_MAN
	// FormatLaTeX is a LaTeX document for pdfTeX, as docutils' latex
	// writer writes it; parse with [TOCByWriter] and
	// [TrimFootnoteReferenceSpace] for docutils' output, as [Convert]
	// does.
	FormatLaTeX Format = C.RSTX_FORMAT_LATEX
	// FormatXeTeX is a LaTeX document for XeTeX and LuaTeX, as docutils'
	// xetex writer writes it (see [FormatLaTeX]).
	FormatXeTeX Format = C.RSTX_FORMAT_XETEX
	// FormatODT is OpenDocument text (.odt), as docutils' odf_odt writer
	// writes it: a zip archive, which [Document.RenderBytes] and
	// [Convert] return. Its images are read as [Files] and
	// [FileRoot] say, relative to the document's source.
	FormatODT Format = C.RSTX_FORMAT_ODT
	// FormatTypst is Typst markup, by default with a preamble that defines
	// the functions it calls ([TypstPreamble]).
	FormatTypst Format = C.RSTX_FORMAT_TYPST
	// FormatDocBook is a DocBook 5 article.
	FormatDocBook Format = C.RSTX_FORMAT_DOCBOOK
)

// Render writes the document in format with the options given; without
// options, the defaults are safe for untrusted input. Binary formats
// ([FormatODT]) come as a string of their bytes; [Document.RenderBytes]
// returns them as a slice.
func (d *Document) Render(format Format, opts ...RenderOption) (string, error) {
	return d.render(C.rstx_format(format), opts)
}

// RenderBytes writes the document in format with the options given, as
// [Document.Render] does, into a byte slice.
func (d *Document) RenderBytes(format Format, opts ...RenderOption) ([]byte, error) {
	return d.renderBytes(C.rstx_format(format), opts)
}

func (d *Document) render(format C.rstx_format, opts []RenderOption) (string, error) {
	data, err := d.renderBytes(format, opts)
	// The slice is not used elsewhere.
	return unsafe.String(unsafe.SliceData(data), len(data)), err
}

func (d *Document) renderBytes(format C.rstx_format, opts []RenderOption) ([]byte, error) {
	options, err := newRenderOptions(opts)
	if err != nil {
		return nil, err
	}
	defer options.free()
	var out []byte
	err = d.use(func(handle *C.rstx_document) error {
		var buffer *C.rstx_buffer
		err := call(func() C.rstx_status { return C.rstx_render(handle, format, options.ptr, &buffer) })
		if err == nil {
			out, err = takeBytes(buffer)
		}
		options.raise()
		return err
	})
	return out, err
}

// HTMLParts returns the parts of the document's HTML page, as docutils'
// publish_parts returns them: "whole", "head", "stylesheet", "body",
// "html_body", "title", "docinfo" and the others (more may be added).
func (d *Document) HTMLParts(opts ...RenderOption) (map[string]string, error) {
	text, err := d.render(C.RSTX_FORMAT_HTML_PARTS, opts)
	if err != nil {
		return nil, err
	}
	var parts map[string]string
	if err := json.Unmarshal([]byte(text), &parts); err != nil {
		return nil, fmt.Errorf("rstx: reading the HTML parts: %w", err)
	}
	return parts, nil
}

// Convert parses src with the default options, which are safe for
// untrusted input, and writes the document in format: a conversion in
// one call.
func Convert(src []byte, format Format) ([]byte, error) {
	ptr, n := cBytes(src)
	return convert(ptr, n, format)
}

// ConvertString is like [Convert] but takes and returns strings.
func ConvertString(src string, format Format) (string, error) {
	ptr, n := cString(src)
	data, err := convert(ptr, n, format)
	// The slice is not used elsewhere.
	return unsafe.String(unsafe.SliceData(data), len(data)), err
}

func convert(ptr *C.char, n C.size_t, format Format) ([]byte, error) {
	var buffer *C.rstx_buffer
	if err := call(func() C.rstx_status { return C.rstx_convert(ptr, n, C.rstx_format(format), &buffer) }); err != nil {
		return nil, err
	}
	return takeBytes(buffer)
}

// takeBytes copies the data of buffer and frees it.
func takeBytes(buffer *C.rstx_buffer) ([]byte, error) {
	defer C.rstx_buffer_free(buffer)
	var ptr *C.char
	var n C.size_t
	if err := call(func() C.rstx_status { return C.rstx_buffer_data(buffer, &ptr, &n) }); err != nil {
		return nil, err
	}
	return bytes.Clone(unsafe.Slice((*byte)(unsafe.Pointer(ptr)), n)), nil
}
