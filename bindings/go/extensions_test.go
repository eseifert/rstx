// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"errors"
	"strings"
	"testing"

	rstx "github.com/eseifert/rstx/bindings/go"
)

func testExtensions() *rstx.Extensions {
	var ext rstx.Extensions
	ext.AddDirective("aside", rstx.Directive{
		RequiredArguments:       1,
		FinalArgumentWhitespace: true,
		HasContent:              true,
		Run: func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
			box := cx.NewElement(rstx.KindContainer)
			cx.AddClass(box, "aside")
			if tone, ok := cx.Option("tone"); ok {
				cx.SetAttr(box, "tone", tone)
			}
			title := cx.NewElement(rstx.KindParagraph)
			cx.ParseInline(title, cx.Arguments()[0])
			cx.AppendChild(box, title)
			cx.ParseContent(box)
			cx.AddName(box)
			return []rstx.NodeID{box}, nil
		},
	})
	ext.AddRole("shout", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		if len(cx.Text()) > 10 {
			return nil, &rstx.ExtensionError{Level: rstx.LevelWarning, Message: "Too loud."}
		}
		literal := cx.NewElement(rstx.KindLiteral)
		cx.AppendText(literal, strings.ToUpper(cx.Text())+" ("+cx.Name()+")")
		return []rstx.NodeID{literal}, nil
	})
	ext.AddRole("broken", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		return nil, errors.New("it broke")
	})
	ext.AddRole("misuse", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		cx.AppendText(12345, "nowhere")
		cx.NewElement(rstx.KindLiteral) // ignored after the error
		return nil, nil
	})
	return &ext
}

func TestExtensions(t *testing.T) {
	src := ".. aside:: A *note*\n   :tone: calm\n   :name: the-aside\n\n   Say :shout:`hello`.\n"
	doc := mustParse(t, src, testExtensions())
	xml, err := doc.Render(rstx.FormatPseudoXML)
	if err != nil {
		t.Fatal(err)
	}
	for _, part := range []string{`<container classes="aside" ids="the-aside" names="the-aside" tone="calm">`, "<emphasis>", "HELLO (shout)", "Say "} {
		if !strings.Contains(xml, part) {
			t.Errorf("no %q in\n%s", part, xml)
		}
	}
}

func TestExtensionErrors(t *testing.T) {
	cases := []struct {
		src     string
		level   rstx.Level
		message string
	}{
		{":shout:`much too loud`\n", rstx.LevelWarning, "Too loud."},
		{":broken:`x`\n", rstx.LevelError, "it broke"},
		{":misuse:`x`\n", rstx.LevelError, "rstx: "},
	}
	for _, c := range cases {
		doc := mustParse(t, c.src, testExtensions())
		d := doc.Diagnostics()
		if len(d) != 1 || d[0].Level != c.level || !strings.HasPrefix(d[0].Message, c.message) {
			t.Errorf("%q: diagnostics %v", c.src, d)
		}
	}
}

func TestRemainingBytes(t *testing.T) {
	var seen []int
	var ext rstx.Extensions
	ext.AddDirective("budget", rstx.Directive{Run: func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		seen = append(seen, cx.RemainingBytes())
		return nil, nil
	}})
	ext.AddRole("budget", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		seen = append(seen, cx.RemainingBytes())
		return nil, nil
	})
	mustParse(t, ".. budget::\n\n:budget:`x`\n", &ext, rstx.MaxNodes(1000))
	// At most 256 bytes for each of the 1000 nodes, less those made.
	if len(seen) != 2 {
		t.Fatalf("remaining bytes %v", seen)
	}
	for _, n := range seen {
		if n <= 900*256 || n > 1000*256 {
			t.Errorf("remaining bytes %d", n)
		}
	}
}

func TestExtensionArgumentsAndNil(t *testing.T) {
	var got []string
	var ext rstx.Extensions
	ext.AddDirective("args", rstx.Directive{
		RequiredArguments: 1,
		OptionalArguments: 1,
		Run: func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
			got = cx.Arguments()
			return nil, nil
		},
	})
	mustParse(t, ".. args:: one two\n", &ext)
	if len(got) != 2 || got[0] != "one" || got[1] != "two" {
		t.Errorf("arguments = %q", got)
	}
	ext.AddRole("nothing", nil)
	if _, err := rstx.ParseString("x\n", &ext); !errors.Is(err, rstx.ErrInvalidArgument) {
		t.Errorf("a role without a function: %v", err)
	}
}

func TestExtensionPanic(t *testing.T) {
	var ext rstx.Extensions
	ext.AddRole("boom", func(*rstx.ExtensionContext) ([]rstx.NodeID, error) { panic("boom") })
	defer func() {
		if r := recover(); r != "boom" {
			t.Errorf("recovered %v", r)
		}
	}()
	rstx.ParseString(":boom:`x`\n", &ext)
	t.Error("no panic")
}

func TestContextAfterCall(t *testing.T) {
	var kept *rstx.ExtensionContext
	var ext rstx.Extensions
	ext.AddRole("keep", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		kept = cx
		return nil, nil
	})
	mustParse(t, ":keep:`x`\n", &ext)
	kept.NewElement(rstx.KindLiteral)
	if kept.Err() == nil || kept.Text() != "" || kept.RemainingBytes() != 0 {
		t.Error("a ExtensionContext works after its call")
	}
}
