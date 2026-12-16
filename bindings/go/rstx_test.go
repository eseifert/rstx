// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"bytes"
	"errors"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	rstx "github.com/eseifert/rstx/bindings/go"
)

func mustParse(t *testing.T, src string, opts ...rstx.ParseOption) *rstx.Document {
	t.Helper()
	doc, err := rstx.ParseString(src, opts...)
	if err != nil {
		t.Fatalf("ParseString: %v", err)
	}
	t.Cleanup(func() { doc.Close() })
	return doc
}

func mustRoot(t *testing.T, doc *rstx.Document) *rstx.Node {
	t.Helper()
	root, err := doc.Root()
	if err != nil {
		t.Fatalf("Root: %v", err)
	}
	return root
}

func TestVersion(t *testing.T) {
	if v := rstx.Version(); strings.Count(v, ".") != 2 {
		t.Errorf("Version() = %q", v)
	}
}

func TestTree(t *testing.T) {
	doc := mustParse(t, "Title\n=====\n\nSome *text* and `a link <https://example.org>`_.\n")
	root := mustRoot(t, doc)
	if root.Kind != rstx.KindDocument || root.Parent != nil {
		t.Fatalf("root: %v, parent %v", root.Kind, root.Parent)
	}
	var kinds []string
	for n := range root.Descendants() {
		kinds = append(kinds, n.Kind.String())
	}
	want := []string{"title", "#text", "paragraph", "#text", "emphasis", "#text", "#text", "reference", "#text", "target", "#text"}
	if !slices.Equal(kinds, want) {
		t.Errorf("kinds = %v, want %v", kinds, want)
	}
	if got, _ := root.Attr("title"); got.String() != "Title" {
		t.Errorf(`root["title"] = %v`, got)
	}

	paragraph := root.FirstChild.NextSibling
	if paragraph.Kind != rstx.KindParagraph || paragraph.Parent != root || paragraph.PrevSibling != root.FirstChild {
		t.Fatalf("paragraph: %v", paragraph.Kind)
	}
	if got := paragraph.AsText(); got != "Some text and a link." {
		t.Errorf("AsText() = %q", got)
	}
	if paragraph.Span.Line != 4 || paragraph.Span.Column != 0 {
		t.Errorf("span = %+v", paragraph.Span)
	}
	source, err := doc.Source()
	if err != nil {
		t.Fatal(err)
	}
	if got := source[paragraph.Span.Start:paragraph.Span.End]; !strings.HasPrefix(got, "Some *text*") {
		t.Errorf("source of the paragraph = %q", got)
	}

	var children []rstx.Kind
	for c := range paragraph.ChildNodes() {
		children = append(children, c.Kind)
	}
	if len(children) != 6 || paragraph.LastChild.Kind != rstx.KindText || paragraph.LastChild.Text != "." {
		t.Errorf("children = %v, last %q", children, paragraph.LastChild.Text)
	}
	var reference *rstx.Node
	for n := range root.Descendants() {
		if n.Kind == rstx.KindReference {
			reference = n
			break
		}
	}
	if uri, ok := reference.Attr("refuri"); !ok || uri.Kind() != rstx.ValueString || uri.String() != "https://example.org" {
		t.Errorf("refuri = %v, %v", uri, ok)
	}
	var ancestors []rstx.Kind
	for a := range reference.FirstChild.Ancestors() {
		ancestors = append(ancestors, a.Kind)
	}
	if !slices.Equal(ancestors, []rstx.Kind{rstx.KindReference, rstx.KindParagraph, rstx.KindDocument}) {
		t.Errorf("ancestors = %v", ancestors)
	}
}

func TestAttributeValues(t *testing.T) {
	doc := mustParse(t, ".. _label:\n\nText\n\n.. image:: a.png\n   :width: 20\n   :class: one two\n\n3. three\n")
	root := mustRoot(t, doc)
	values := map[string]rstx.Value{}
	for n := range root.Descendants() {
		for _, a := range n.Attrs {
			values[n.Kind.String()+"."+a.Name] = a.Value
		}
	}
	if v := values["image.classes"]; v.Kind() != rstx.ValueList || !slices.Equal(v.List(), []string{"one", "two"}) {
		t.Errorf("classes = %v", v)
	}
	if v := values["enumerated_list.start"]; v.Kind() != rstx.ValueInt || v.Int64() != 3 {
		t.Errorf("start = %v", v)
	}
	if v := values["image.width"]; v.String() != "20" {
		t.Errorf("width = %v", v)
	}
	if v := values["paragraph.ids"]; !slices.Equal(v.List(), []string{"label"}) {
		t.Errorf("ids = %v", v.Any())
	}
	if (rstx.Value{}).Kind() != rstx.ValueNone || (rstx.Value{}).Any() != nil {
		t.Error("the zero Value is not ValueNone")
	}
	if v := rstx.BoolValue(true); v.Kind() != rstx.ValueBool || !v.Bool() || v.String() != "true" {
		t.Errorf("BoolValue(true) = %v", v)
	}
	names, err := doc.TargetNames()
	if err != nil {
		t.Fatal(err)
	}
	if want := []rstx.TargetName{{Name: "label", Explicit: true, ID: "label"}}; !slices.Equal(names, want) {
		t.Errorf("TargetNames() = %+v", names)
	}
}

func TestDiagnostics(t *testing.T) {
	doc := mustParse(t, "Some *emphasis.\n\n.. unknown:: x\n", rstx.ReportLevel(rstx.LevelInfo))
	diagnostics := doc.Diagnostics()
	if len(diagnostics) < 2 {
		t.Fatalf("diagnostics = %v", diagnostics)
	}
	first := diagnostics[0]
	if first.Level != rstx.LevelWarning || first.Line != 1 || !strings.Contains(first.Message, "Inline emphasis") {
		t.Errorf("first = %+v", first)
	}
	if got := first.String(); !strings.HasPrefix(got, "<string>:1: (WARNING) ") {
		t.Errorf("String() = %q", got)
	}
	named := mustParse(t, "Some *emphasis.\n", rstx.SourceName("a.rst"))
	if got := named.Diagnostics()[0].String(); !strings.HasPrefix(got, "a.rst:1: (WARNING) ") {
		t.Errorf("String() with a source name = %q", got)
	}
	if rstx.LevelSevere.String() != "SEVERE" || rstx.Level(9).String() != "Level(9)" {
		t.Error("Level.String")
	}
	quiet := mustParse(t, "Some *emphasis.\n", rstx.ReportLevel(rstx.LevelNone))
	if html, err := quiet.Render(rstx.FormatHTML); err != nil || strings.Contains(html, "system-message") {
		t.Errorf("LevelNone: %q, %v", html, err)
	}
}

func TestErrors(t *testing.T) {
	_, err := rstx.Parse([]byte("caf\xe9\n"))
	if !errors.Is(err, rstx.ErrInvalidUTF8) {
		t.Errorf("invalid UTF-8: %v", err)
	}
	var e *rstx.Error
	if !errors.As(err, &e) || e.Message == "" {
		t.Errorf("no message: %#v", err)
	}
	if _, err := rstx.Parse([]byte("caf\xe9\n"), rstx.LossyUTF8(true)); err != nil {
		t.Errorf("lossy: %v", err)
	}
	if _, err := rstx.ParseString(strings.Repeat("x", 100), rstx.MaxInputBytes(10)); !errors.Is(err, rstx.ErrTooLarge) {
		t.Errorf("too large: %v", err)
	}
	if _, err := rstx.ParseString("x\n", rstx.TabWidth(-1)); !errors.Is(err, rstx.ErrInvalidArgument) {
		t.Errorf("invalid option: %v", err)
	}
}

func TestOptions(t *testing.T) {
	doc := mustParse(t, "\"Hello\" -- |today|\n\n.. |today| date:: %Y\n\n:sub:`x`\n",
		rstx.SmartQuotesOn, rstx.Date(time.Date(2024, 5, 6, 0, 0, 0, 0, time.UTC)), rstx.LanguageCode("de"),
		rstx.DefaultRole("literal"))
	text := mustRoot(t, doc).AsText()
	if !strings.Contains(text, "„Hello“ – 2024") {
		t.Errorf("text = %q", text)
	}

	doc = mustParse(t, ".. only:: html\n\n   HTML\n\n.. only:: latex\n\n   LaTeX\n", rstx.DialectSphinx, rstx.Tags("html"))
	if text := mustRoot(t, doc).AsText(); !strings.Contains(text, "HTML") || strings.Contains(text, "LaTeX") {
		t.Errorf("only: %q", text)
	}
	for _, keep := range []bool{false, true} {
		html, err := mustParse(t, "A `b\n", rstx.DialectSphinx, rstx.KeepWarnings(keep)).Render(rstx.FormatHTML)
		if err != nil || strings.Contains(html, `class="system-message"`) != keep {
			t.Errorf("KeepWarnings(%v): %q, %v", keep, html, err)
		}
	}

	doc = mustParse(t, ".. raw:: html\n\n   <b>x</b>\n", rstx.RawEnabled(true))
	if html, _ := doc.Render(rstx.FormatHTML); !strings.Contains(html, "<b>x</b>") {
		t.Errorf("raw: %q", html)
	}
}

func TestRender(t *testing.T) {
	doc := mustParse(t, "Title\n=====\n\nText with $x$ :math:`x^2`.\n\nSection\n-------\n\nMore.\n")
	html, err := doc.Render(rstx.FormatHTML, rstx.InitialHeaderLevel(3), rstx.MathOutputMathML)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(html, "<h3") || !strings.Contains(html, "<math") {
		t.Errorf("html = %q", html)
	}
	page, err := doc.Render(rstx.FormatHTMLPage, rstx.StylesheetLinks("a.css", "b.css"))
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(page, `href="a.css"`) || !strings.Contains(page, `href="b.css"`) {
		t.Errorf("page has no stylesheet links: %q", page)
	}
	parts, err := doc.HTMLParts()
	if err != nil {
		t.Fatal(err)
	}
	if parts["title"] != "Title" || !strings.Contains(parts["body"], "More.") {
		t.Errorf("parts = %v", parts)
	}
	markdown, err := doc.Render(rstx.FormatMarkdown)
	if err != nil || !strings.HasPrefix(markdown, "# Title") {
		t.Errorf("markdown = %q, %v", markdown, err)
	}
	if _, err := doc.Render(rstx.FormatHTML, rstx.InitialHeaderLevel(9)); !errors.Is(err, rstx.ErrInvalidArgument) {
		t.Errorf("invalid render option: %v", err)
	}
}

func TestConvert(t *testing.T) {
	text, err := rstx.ConvertString("Hello, *world*!\n", rstx.FormatText)
	if err != nil || text != "Hello, world!\n" {
		t.Errorf("Convert = %q, %v", text, err)
	}
	xml, err := rstx.ConvertString("Hello\n", rstx.FormatPseudoXML)
	if err != nil || !strings.HasPrefix(xml, "<document source=\"<string>\">") {
		t.Errorf("pseudo-XML = %q, %v", xml, err)
	}
	xml, err = rstx.ConvertString("Hello\n", rstx.FormatXML)
	if err != nil || !strings.HasSuffix(xml, "<paragraph>Hello</paragraph></document>") {
		t.Errorf("XML = %q, %v", xml, err)
	}
	doc := mustParse(t, "Hello\n")
	xml, err = doc.Render(rstx.FormatXML, rstx.XMLIndents(true))
	if err != nil || !strings.HasSuffix(xml, "\n    <paragraph>Hello</paragraph>\n</document>\n") {
		t.Errorf("indented XML = %q, %v", xml, err)
	}
	page, err := rstx.ConvertString("Name\n====\n\nSee https://example.org.\n", rstx.FormatMan)
	if err != nil || !strings.Contains(page, `\%<https://\:example\:.org>`) {
		t.Errorf("man page = %q, %v", page, err)
	}
	doc = mustParse(t, "See https://example.org.\n")
	page, err = doc.Render(rstx.FormatMan, rstx.ManMacroReferences(true))
	if err != nil || !strings.Contains(page, ".UR \\%https://\\:example\\:.org\n") {
		t.Errorf("man page with macros = %q, %v", page, err)
	}
	src := "Title\n=====\n\n.. contents::\n\nSection\n-------\n\nText [Knuth84]_.\n"
	latex, err := rstx.ConvertString(src, rstx.FormatLaTeX)
	if err != nil || !strings.HasPrefix(latex, "\\documentclass[a4paper]{article}\n") ||
		!strings.Contains(latex, "\n\\tableofcontents\n") {
		t.Errorf("LaTeX = %q, %v", latex, err)
	}
	doc = mustParse(t, src, rstx.CitationsByWriter(true))
	latex, err = doc.Render(rstx.FormatXeTeX, rstx.LaTeXDocumentClass("report"), rstx.LaTeXBibtex("alpha", "refs"))
	if err != nil || !strings.HasPrefix(latex, "\\documentclass[a4paper]{report}\n") ||
		!strings.Contains(latex, "\\cite{Knuth84}") ||
		!strings.Contains(latex, "\\bibliographystyle{alpha}\n\\bibliography{refs}") {
		t.Errorf("XeTeX = %q, %v", latex, err)
	}
	typst, err := mustParse(t, "Hi *there*\n").Render(rstx.FormatTypst, rstx.TypstPreamble(false))
	if err != nil || typst != "Hi #emph[there]\n" {
		t.Errorf("Typst = %q, %v", typst, err)
	}
	docbook, err := rstx.ConvertString("Hi\n", rstx.FormatDocBook)
	if err != nil || !strings.Contains(docbook, "<para>Hi</para>") {
		t.Errorf("DocBook = %q, %v", docbook, err)
	}
	pkg, err := rstx.Convert([]byte("Hi\n"), rstx.FormatODT)
	if err != nil || !bytes.HasPrefix(pkg, []byte("PK\x03\x04")) {
		t.Errorf("ODT = %q, %v", pkg, err)
	}
	doc = mustParse(t, "Hi\n\n.. comment\n")
	pkg, err = doc.RenderBytes(rstx.FormatODT, rstx.ODTCreator("Me"), rstx.ODTDate(time.Unix(0, 0)))
	if err != nil || !bytes.Contains(pkg, []byte("<dc:creator>Me</dc:creator><text:p>comment")) {
		t.Errorf("ODT with options = %q, %v", pkg, err)
	}
}

func TestClose(t *testing.T) {
	doc := mustParse(t, "Text\n")
	root := mustRoot(t, doc)
	if err := doc.Close(); err != nil {
		t.Fatal(err)
	}
	if err := doc.Close(); err != nil {
		t.Fatal(err)
	}
	if _, err := doc.Render(rstx.FormatHTML); !errors.Is(err, rstx.ErrClosed) {
		t.Errorf("Render after Close: %v", err)
	}
	if again, err := doc.Root(); err != nil || again != root || root.AsText() != "Text" {
		t.Errorf("Root after Close: %v", err)
	}

	unread := mustParse(t, "Text\n")
	unread.Close()
	if _, err := unread.Root(); !errors.Is(err, rstx.ErrClosed) {
		t.Errorf("Root of a closed document: %v", err)
	}
}

func TestConcurrentUse(t *testing.T) {
	doc := mustParse(t, "Title\n=====\n\nText.\n")
	var wg sync.WaitGroup
	for range 8 {
		wg.Go(func() {
			if _, err := doc.Render(rstx.FormatHTML); err != nil {
				t.Error(err)
			}
			if _, err := doc.Root(); err != nil {
				t.Error(err)
			}
			if _, err := rstx.ParseString("*x*\n"); err != nil {
				t.Error(err)
			}
		})
	}
	wg.Wait()
}

func TestKindString(t *testing.T) {
	if rstx.KindPendingXref.String() != "pending_xref" || rstx.KindText.String() != "#text" {
		t.Error("names")
	}
	if got := rstx.Kind(100000).String(); got != "Kind(100000)" {
		t.Errorf("unknown kind: %q", got)
	}
}
