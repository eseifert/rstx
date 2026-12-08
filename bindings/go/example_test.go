// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

package rstx_test

import (
	"fmt"
	"log"

	rstx "github.com/eseifert/rstx/bindings/go"
)

func ExampleConvert() {
	html, err := rstx.Convert("Hello, *world*!\n", rstx.FormatHTML)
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
