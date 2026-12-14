# rstx for Go

Fast, safe reStructuredText parsing and conversion: the Go binding of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown (GitHub Flavored Markdown, CommonMark or MyST), LaTeX, Typst, DocBook, OpenDocument text, manual pages, plain text, JSON, docutils' XML and pseudo-XML. It also reads a single-document subset of Sphinx.

> **Preview:** this package is released with rstx's version, but its API may still change in a minor release, also after rstx 1.0, until it has users outside the project. Feedback on it is welcome.

```go
import rstx "github.com/eseifert/rstx/bindings/go"

html, err := rstx.ConvertString("Hello, *world*!\n", rstx.FormatHTML)

doc, err := rstx.ParseString(text, rstx.LanguageCode("de"), rstx.SmartQuotesOn)
if err != nil {
	return err
}
defer doc.Close()
for _, d := range doc.Diagnostics() {
	fmt.Println(d.Line, d.Message)
}
root, err := doc.Root()
if err != nil {
	return err
}
for n := range root.Descendants() {
	if uri, ok := n.Attr("refuri"); ok {
		fmt.Println(n.AsText(), uri)
	}
}
page, err := doc.Render(rstx.FormatHTMLPage, rstx.InitialHeaderLevel(2))
```

Options are values passed to `Parse`, `ParseString` and `Document.Render`, such as `rstx.RawEnabled(true)`, `rstx.MaxNodes(10_000)`, `rstx.DialectSphinx` (the single-document Sphinx subset), `rstx.Tags("html")` or `rstx.MathOutputMathML`; a later option overrides an earlier one. Failures are `*rstx.Error`s, which wrap `rstx.ErrInvalidUTF8`, `rstx.ErrTooLarge` and the other `Err*` values for `errors.Is`. Problems in the document itself are no errors: they are system messages in the tree and `Diagnostic`s.

`Document.Root` copies the tree from the library into Go values once (`*rstx.Node`, linked as in `golang.org/x/net/html`, with the iterators `ChildNodes`, `Descendants` and `Ancestors`); they stay valid after `Document.Close`, which frees the library's document. Without `Close`, the garbage collector frees it later. A `Document` may be used from several goroutines at once.

The defaults are safe for untrusted input: no files are read, `raw` is disabled, resources are limited, and HTML only links to harmless URLs. To let directives such as `include` read files, and the HTML writer embed images (`rstx.EmbedImages(true)`), pass a file system; paths that lead out of it are refused:

```go
root, err := os.OpenRoot("docs") // refuses symbolic links that lead out, too
doc, err := rstx.Parse(src, rstx.Files(root.FS()))
html, err := doc.Render(rstx.FormatHTML, rstx.Files(root.FS()), rstx.EmbedImages(true))
```

`rstx.FileRoot(dir)` instead lets the library read the files below a directory itself, with paths relative to the working directory, as docutils opens them.

In the Sphinx dialect, rstx knows Sphinx's directives and roles (`code-block`, `versionadded`, `glossary`, `only`, Python object descriptions, `:ref:`, ...). It never reads `conf.py`: tags are an option, and references to other documents go to a resolver of yours, an `rstx.XrefResolver` or a function:

```go
resolve := rstx.XrefResolverFunc(func(ref rstx.Xref) (uri, title string, ok bool) {
	if ref.Kind == "doc" {
		return ref.Target + ".html", "", true
	}
	return "", "", false // shown as text
})
doc, err := rstx.ParseString(text, rstx.DialectSphinx, rstx.Tags("html"), rstx.Xrefs(resolve))
```

Python docstrings in reStructuredText or in the Google and NumPy conventions are converted as Sphinx's napoleon converts them, and parsed in the Sphinx dialect; spans and diagnostics point into the docstring:

```go
doc, err := rstx.ParseDocstring(docstring, rstx.DocstringStyleGoogle, rstx.UseRtype(false))
```

Directives and roles can be written in Go. A function builds nodes with its `*rstx.ExtensionContext` and returns those that take the place of the directive or role; an error becomes a system message (`*rstx.ExtensionError` chooses its level). An `*rstx.Extensions` is a parse option:

```go
var ext rstx.Extensions
ext.AddRole("shout", func(cx *rstx.ExtensionContext) ([]rstx.NodeID, error) {
	node := cx.NewElement(rstx.KindLiteral)
	cx.AppendText(node, strings.ToUpper(cx.Text()))
	return []rstx.NodeID{node}, nil
})
ext.AddDirective("aside", rstx.Directive{RequiredArguments: 1, HasContent: true, Run: aside})
doc, err := rstx.ParseString("Say :shout:`hello`.\n", &ext)
```

The context's methods that build nodes keep the first error, as `bufio.Writer` does, so a function checks `cx.Err()` only if it needs to; that error makes the directive or role fail.

Callbacks run on the goroutine that parses or renders, during the call. If one panics, the library call ends normally and the panic continues in `Parse` or `Render`.

## Requirements

The package calls the C library `librstx` through cgo and finds it with pkg-config, so the library must be installed, for example with [cargo-c](https://github.com/lu-zero/cargo-c) from rstx's sources:

```sh
cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local
go get github.com/eseifert/rstx/bindings/go
```

With the library in another prefix, set `PKG_CONFIG_PATH` to its `lib/pkgconfig` when building, and `LD_LIBRARY_PATH` (or an rpath) when running. The package needs Go 1.25 or later and the library of the same version: the module's versions are those of rstx's releases (`go get github.com/eseifert/rstx/bindings/go@v0.4.0` for rstx 0.4.0).

## Tests

```sh
PKG_CONFIG_PATH=/usr/local/lib/pkgconfig go test ./...
```
