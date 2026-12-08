// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"slices"
	"strings"
	"testing"

	rstx "github.com/eseifert/rstx/bindings/go"
)

func TestXrefs(t *testing.T) {
	var asked []rstx.Xref
	resolver := rstx.XrefResolverFunc(func(ref rstx.Xref) (string, string, bool) {
		asked = append(asked, ref)
		switch ref.Kind {
		case "doc":
			return ref.Target + ".html", "The Guide", true
		case "func":
			return "api.html#" + ref.Target, "", true
		}
		return "", "", false
	})
	src := "See :doc:`guide`, :doc:`Mine <other>`, :py:func:`spam.eggs` and :ref:`nowhere`.\n"
	doc := mustParse(t, src, rstx.DialectSphinx, rstx.Xrefs(resolver))
	want := []rstx.Xref{
		{Domain: "std", Kind: "doc", Target: "guide"},
		{Domain: "std", Kind: "doc", Target: "other", Title: "Mine"},
		{Domain: "py", Kind: "func", Target: "spam.eggs"},
		{Domain: "std", Kind: "ref", Target: "nowhere"},
	}
	if !slices.Equal(asked, want) {
		t.Errorf("asked %+v\nwant %+v", asked, want)
	}
	html, err := doc.Render(rstx.FormatHTML)
	if err != nil {
		t.Fatal(err)
	}
	for _, part := range []string{`href="guide.html"`, "The Guide", `href="other.html"`, "Mine", `href="api.html#spam.eggs"`} {
		if !strings.Contains(html, part) {
			t.Errorf("no %q in %s", part, html)
		}
	}
	if strings.Contains(html, "nowhere.html") {
		t.Errorf("an unknown reference was resolved: %s", html)
	}

	asked = nil
	mustParse(t, src, rstx.DialectSphinx, rstx.Xrefs(resolver), rstx.Xrefs(nil))
	if len(asked) != 0 {
		t.Errorf("Xrefs(nil) still resolves: %v", asked)
	}
}

func TestXrefsPanic(t *testing.T) {
	defer func() {
		if r := recover(); r != "resolver" {
			t.Errorf("recovered %v", r)
		}
	}()
	rstx.ParseString(":doc:`a`\n", rstx.DialectSphinx, rstx.Xrefs(rstx.XrefResolverFunc(func(rstx.Xref) (string, string, bool) {
		panic("resolver")
	})))
	t.Error("no panic")
}
