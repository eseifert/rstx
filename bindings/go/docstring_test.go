// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"strings"
	"testing"

	rstx "github.com/eseifert/rstx/bindings/go"
)

const googleDocstring = `Fetch rows.

    Args:
        table (Table): The table.
        keys: The *keys*.

    Returns:
        dict: The rows.
    `

func TestParseDocstring(t *testing.T) {
	doc, err := rstx.ParseDocstring(googleDocstring)
	if err != nil {
		t.Fatal(err)
	}
	defer doc.Close()
	xml, err := doc.Render(rstx.FormatPseudoXML)
	if err != nil {
		t.Fatal(err)
	}
	for _, part := range []string{"Parameters", "table", "Returns", "The rows.", "<emphasis>"} {
		if !strings.Contains(xml, part) {
			t.Errorf("no %q in\n%s", part, xml)
		}
	}
	// Spans point into the docstring.
	root := mustRoot(t, doc)
	for n := range root.Descendants() {
		if n.Kind == rstx.KindEmphasis {
			if got := googleDocstring[n.Span.Start:n.Span.End]; got != "*keys*" {
				t.Errorf("span of the emphasis: %q", got)
			}
		}
	}
	source, _ := doc.Source()
	if source != googleDocstring {
		t.Errorf("source = %q", source)
	}
}

func TestDocstringOptions(t *testing.T) {
	doc, err := rstx.ParseDocstring(googleDocstring, rstx.DocstringStyleReST)
	if err != nil {
		t.Fatal(err)
	}
	defer doc.Close()
	if text := mustRoot(t, doc).AsText(); !strings.Contains(text, "Args:") {
		t.Errorf("not read as plain reStructuredText: %q", text)
	}

	doc, err = rstx.ParseDocstring("Summary.\n\nArgs:\n    x (Table): An x.\n\nSide Effects:\n    Many.\n",
		rstx.UseParam(false), rstx.PreprocessTypes(true), rstx.TypeAlias("Table", "mod.Table"), rstx.CustomSection("Side Effects", ""),
		rstx.DialectDocutils)
	if err != nil {
		t.Fatal(err)
	}
	defer doc.Close()
	xml, _ := doc.Render(rstx.FormatPseudoXML)
	for _, part := range []string{"mod.Table", "Side Effects", "Many."} {
		if !strings.Contains(xml, part) {
			t.Errorf("no %q in\n%s", part, xml)
		}
	}

	// Parse ignores docstring options.
	if _, err := rstx.ParseString("x\n", rstx.DocstringStyleGoogle, rstx.UseParam(false)); err != nil {
		t.Error(err)
	}
}
