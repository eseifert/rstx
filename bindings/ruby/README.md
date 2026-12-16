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

`Rstx.parse` returns a `Rstx::Document`; with a block, it closes the document when the block returns, as `File.open` closes its file (otherwise the garbage collector frees it). A node is `Enumerable` over its children and reads attributes with `[]`, `fetch` and `key?`, like a `Hash`; `each_node`, `each_descendant` and `each_ancestor` filter by kind and return an `Enumerator` without a block. Spans are byte ranges of the source, for `String#byteslice`. `render` writes `:html`, `:html_page`, `:markdown`, `:commonmark`, `:myst`, `:text`, `:json`, `:xml`, `:pseudoxml`, `:man`, `:latex`, `:xetex`, `:typst`, `:docbook` and `:odt` (a binary string). Keyword arguments set the options of the parser (`parse`) and of the writers (`render`), listed [below](#options); an unknown one raises an `ArgumentError`, as unknown keywords do.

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

## Options

The keyword arguments of `Rstx.parse` (and of `Rstx.parse_docstring`, besides napoleon's settings) are the parser options, docutils' settings of the same names where docutils has them. Flags take `true` or `false`, choices symbols (or strings):

- Safety and limits: `raw_enabled`, `file_insertion_enabled` (or `files:`/`file_root:`), `max_input_bytes`, `max_nesting_depth`, `max_nodes`, `max_nodes_per_input_byte`, `max_substitution_depth`, `max_substitution_bytes`, `max_include_depth`, `max_table_cells`, `line_length_limit`.
- The input: `lossy_utf8`, `strip_bom`, `tab_width`, `source_name`.
- Messages: `report_level` (a level's number or name, or `:none`).
- The dialect and language: `dialect` (`:docutils`, or `:sphinx` for the single-document Sphinx subset), `tags` (for `only`), `default_role`, `keep_warnings` (system messages stay in the tree with `:sphinx`, which removes them as Sphinx does), `language_code`, `smart_quotes` (`true`, `false` or `:alternative`), `syntax_highlight` (`:none`, `:long`, `:short`).
- The transforms: `apply_transforms`, `doctitle_xform`, `docinfo_xform`, `sectsubtitle_xform`, `legacy_ids`, `auto_id_prefix`, `strip_comments`, `trim_footnote_reference_space`, `toc_backlinks` (`:entry`, `:top`, `:none`), `toc_by_writer`, `sectnum_by_writer`, `citations_by_writer`, and `date` (a `Time` or seconds, for the `date` directive).

The keyword arguments of `Document#render` and `#html_parts` are the writers' options; each writer ignores those of the others:

- HTML: `safe` (also LaTeX's), `initial_header_level`, `compact_lists`, `compact_field_lists`, `footnote_backlinks`, `contents_title_backlink`, `section_self_link`, `cloak_email_addresses`, `lazy_images`, `embed_images`, `xml_declaration`, `stylesheet_links`, `flavor` (`:docutils`, `:sphinx`), `profile` (`:browser`, `:qt`), and either `math_output` (`:latex`, `:mathml`) or `mathjax_url`.
- docutils' XML: `xml_indents`; manual pages: `man_macro_references`; Typst: `typst_preamble`.
- LaTeX: `latex_documentclass`, `latex_documentoptions`, `latex_preamble`, `latex_stylesheets`, `latex_table_style`, `latex_bibtex`, `latex_docinfo`, `latex_footnotes`, `latex_citations`.
- OpenDocument text: `odt_stylesheet`, `odt_links`, `odt_sections`, `odt_endnotes`, `odt_native_toc`, `odt_header`, `odt_footer`, `odt_creator`, `odt_date`.

Strings the gem returns are UTF-8 (ODT binary) and not frozen, except the text of text nodes and the strings of attribute values, which nodes share and freeze.
