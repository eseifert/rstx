// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"fmt"
	"log"
	"strings"

	rstx "github.com/eseifert/rstx/bindings/go"
)

func ExampleConvertString() {
	html, err := rstx.ConvertString("Hello, *world*!\n", rstx.FormatHTML)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Print(html)
	// Output:
	// <main>
	// <p>Hello, <em>world</em>!</p>
	// </main>
}

func ExampleParseString() {
	doc, err := rstx.ParseString("See `rstx <https://github.com/eseifert/rstx>`_ and *more*.\n")
	if err != nil {
		log.Fatal(err)
	}
	defer doc.Close()
	root, err := doc.Root()
	if err != nil {
		log.Fatal(err)
	}
	for n := range root.Descendants() {
		if uri, ok := n.Attr("refuri"); ok && n.Kind == rstx.KindReference {
			fmt.Println(n.AsText(), uri)
		}
	}
	// Output:
	// rstx https://github.com/eseifert/rstx
}

func ExampleDocument_Diagnostics() {
	doc, err := rstx.ParseString("Some *emphasis.\n")
	if err != nil {
		log.Fatal(err)
	}
	defer doc.Close()
	for _, d := range doc.Diagnostics() {
		fmt.Println(d)
	}
	// Output:
	// <string>:1: (WARNING) Inline emphasis start-string without end-string.
}

func ExampleDocument_Render() {
	doc, err := rstx.ParseString("Title\n=====\n\nText.\n", rstx.DialectSphinx)
	if err != nil {
		log.Fatal(err)
	}
	defer doc.Close()
	markdown, err := doc.Render(rstx.FormatMarkdown)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Print(markdown)
	// Output:
	// # Title
	//
	// Text.
}

func ExampleExtensions() {
	var ext rstx.Extensions
	ext.AddRole("shout", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
		node := cx.NewElement(rstx.KindLiteral)
		cx.AppendText(node, strings.ToUpper(cx.Text()))
		return []rstx.NodeID{node}, nil
	})
	doc, err := rstx.ParseString("Say :shout:`hello`.\n", &ext)
	if err != nil {
		log.Fatal(err)
	}
	defer doc.Close()
	html, err := doc.Render(rstx.FormatHTML)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Print(html)
	// Output:
	// <main>
	// <p>Say <span class="docutils literal">HELLO</span>.</p>
	// </main>
}
