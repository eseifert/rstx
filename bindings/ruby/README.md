# rstx for Ruby

Fast, safe reStructuredText parsing and conversion: Ruby bindings of [rstx](https://github.com/eseifert/rstx), whose Rust core parses reStructuredText into the same document tree as docutils and writes HTML (like docutils' HTML5 writer), Markdown (GitHub Flavored Markdown, CommonMark or MyST), LaTeX, Typst, DocBook, OpenDocument text, manual pages, plain text, JSON, docutils' XML and pseudo-XML. It also reads a single-document subset of Sphinx and Python docstrings.

> **Preview:** this package is released with rstx's version, but its API may still change in a minor release, also after rstx 1.0, until it has users outside the project. Feedback on it is welcome.

```ruby
require "rstx"

html = Rstx.to_html("Hello, *world*!\n")
markdown = Rstx.to_markdown("Hello, *world*!\n")

Rstx.parse(text, language_code: "de", smart_quotes: true) do |doc|
  doc.diagnostics.each { |diagnostic| warn "#{diagnostic.line}: #{diagnostic.message}" }
  doc.root.each { |node| puts "#{node.name} #{node['ids']}" }
  links = doc.root.each_node(:reference).filter_map { |reference| reference["refuri"] }
  words = doc.root.text.split.size
  page = doc.render(:html_page, initial_header_level: 2)
end
```

`Rstx.parse` returns a `Rstx::Document`; with a block, it closes the document when the block returns, as `File.open` closes its file (otherwise the garbage collector frees it). A node is `Enumerable` over its children and reads attributes with `[]`, `fetch` and `key?`, like a `Hash`; `each_node`, `each_descendant` and `each_ancestor` filter by kind and return an `Enumerator` without a block. Spans are byte ranges of the source, for `String#byteslice`. `render` writes `:html`, `:html_page`, `:markdown`, `:commonmark`, `:myst`, `:text`, `:json`, `:xml`, `:pseudoxml`, `:man`, `:latex`, `:xetex`, `:typst`, `:docbook` and `:odt` (a binary string); keyword arguments set the options of the parser and the writers, and an unknown one raises an `ArgumentError`, as unknown keywords do.

In the Sphinx dialect, rstx knows Sphinx's directives and roles (`code-block`, `versionadded`, `glossary`, `only`, Python object descriptions, `:ref:`, ...). It never reads `conf.py`: tags are an option, and references to other documents go to a callable of yours:

```ruby
resolve = lambda do |domain, kind, target, title|
  "#{target}.html" if kind == "doc"   # or a [uri, title] pair; nil is shown as text
end

doc = Rstx.parse(text, dialect: :sphinx, tags: %w[html], xrefs: resolve)
```

Python docstrings in reStructuredText or in the Google and NumPy conventions are converted as Sphinx's napoleon converts them:

```ruby
doc = Rstx.parse_docstring(docstring, style: :google)
html = doc.render
```

Directives and roles can be written in Ruby, as blocks that return the ids of the nodes they build:

```ruby
extensions = Rstx::Extensions.new
extensions.role("shout") do |cx|
  cx.append_text(cx.new_element(:literal), cx.text.upcase)
end

doc = Rstx.parse("Say :shout:`hello`.\n", extensions: extensions)
```

A block that raises `Rstx::ExtensionError` gets a system message of its level in its place, and other `StandardError`s become error messages. As nothing may unwind through the library, the blocks run in a fiber of their own: give their result as their last expression or with `next`, as `return`, `break` and `throw` become errors there. Exceptions that are not `StandardError`s, such as `Interrupt`, are raised again once the library returns.

The defaults are safe for untrusted input: no files are read (pass `files:` or `file_root:` to `parse` for `include`, and to `render` for the images it embeds with `embed_images: true` and the sizes of scaled images), `raw` is disabled, resources are limited, and HTML only links to harmless URLs. `files:` is a callable `(path, directive)` that returns a `String`, an `IO` (read in pieces, so that the size limit stops large files early) or `nil`, and refuses files with `Errno::ENOENT`, `Errno::EACCES` or `Rstx::FileNotAllowedError`.

The gem calls the C library `librstx` through the [ffi](https://github.com/ffi/ffi) gem, and supports every maintained Ruby (3.3 or later; CRuby, with or without YJIT and ZJIT; other implementations are not tested). The platform gems (Linux with glibc or musl on x86_64 and aarch64, macOS on x86_64 and arm64, Windows on x64) bundle the library; elsewhere, the gem loads the system's `librstx`, or the library `RSTX_LIBRARY` names. Parsing, rendering and converting release Ruby's global VM lock, so other threads run meanwhile, and a document can be used from several threads.
