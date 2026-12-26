# Changelog

All notable changes to rstx are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crates, the C library, the C++ header, the Python package, the Java package, the Ruby gem, the Go module and the JavaScript package share one version, which follows [Semantic Versioning](https://semver.org/) (before 1.0, a minor version may break compatibility; the Go, Java and Ruby packages are previews, which may also after 1.0).

## [Unreleased]

### Fixed

- Windows: the programs, the C library and the Ruby gem no longer need the Visual C++ runtime, which a fresh Windows does not have.

## [0.4.2] - 2026-12-17

Sphinx's `keep_warnings`, semantic tokens for code in the language server, rubricator 0.7, and fixes of the Qt profile for dark palettes, images and code. The Rust API only gained items and the C API one constant (`RSTX_ABI_VERSION` is still 1, the SONAME still `librstx.so.0.4`), so programs written for 0.4.0 need neither changes nor linking again; the packages of 0.4.2 load an older librstx, which refuses `keep_warnings` as an unknown option.

### Added

- The language server gives semantic tokens for code in code blocks and doctest blocks, from rubricator's default lexers.
- `keep_warnings` (C `RSTX_OPT_KEEP_WARNINGS`, and in every package), as Sphinx's: system messages stay in the tree with the Sphinx subset, which removes them otherwise.

### Changed

- Highlights code with rubricator 0.7, which guesses the lexer for Sphinx's `guess` 3 to 4 times as fast and lexes Makefiles faster.

### Fixed

- The language server's semantic tokens mark the names and options of directives that make literal blocks, such as `code-block`.
- The Qt profile's stylesheet tints boxes and code with translucent colours, so that light text stays readable with dark palettes.
- The Qt profile puts images between blocks into blocks of their own, which Qt showed on the line before, and gives aligned images Qt's alignment.
- The Qt profile puts code, literal and doctest blocks and math into padded boxes, as Qt cannot pad a `<pre>` and drew their text on the edge of the tint.

## [0.4.1] - 2026-12-16

Highlights code with rubricator 0.6, in all 600 of Pygments' languages that have a name, with Terraform, BibTeX and HTTP among the lexers built in by default. The Sphinx subset highlights code in `guess` with the lexer Pygments guesses, as Sphinx does. The APIs and the C ABI are those of 0.4.0.

### Added

- The Sphinx subset highlights code in the language `guess` with the lexer Pygments guesses from the code, as Sphinx does.

### Changed

- Highlights code with rubricator 0.6, in about 600 languages (78 more) and with Terraform, BibTeX and HTTP built in by default too.

## [0.4.0] - 2026-12-14

Prepares the interfaces for 1.0: the Rust API, the C API and the APIs of every package were reviewed against the conventions of their languages, and this release makes the renames and removals the reviews found, so code written for 0.3 needs changes (listed below). What 1.0 will keep stable is written down: the Rust crate, the C and C++ APIs, and the Python and JavaScript packages; the Go, Java and Ruby packages stay previews until they have users. The Python package supports every maintained CPython, free-threaded builds and CPython's JIT, the Ruby gem every maintained Ruby with YJIT and ZJIT, and CI tests all of them. New are `rstx fmt` and the formatter as `rstx::formatter`.

No C function was renamed or removed, so `RSTX_ABI_VERSION` stays 1; the SONAME is `librstx.so.0.4`, as for every 0.x minor release. The C library returns `RSTX_ERROR_INTERNAL` for a bug instead of ending the process, and the header states its rules of ownership, lifetimes and threads.

### Added

- `Parser::to_text`, as `rstx::to_text` with the parser's options.
- `rstx fmt`: formats files in place, or lists those it would change with `--check` (exit status 1), as the language server formats.
- `rstx::formatter`: the language server's formatter as public API (`format`, `edits`, `apply`, `same_tree`), and `Parser::format`.
- `Parser::markdown_options`, `man_options`, `typst_options` and `xml_options`, so `Parser::convert` writes Markdown in any flavor and the other formats with options.
- `rstx::set_hash_seed`, which seeds the hash maps on `wasm32-unknown-unknown` (was `rstx::hash::set_hash_seed`).
- `latex::Attribution` and `latex::FootnoteReferences`, which `LatexOptions` uses (the HTML writer's types).

### Changed

- `Pending`, `Transform` and `Detail` are in `rstx::pending`, no longer at the crate's top, where `Transform` read like a document transform.
- `html::Parts` is `html::HtmlParts`, as the other writers' `LatexParts` and `OdtParts`.
- `odt::convert` and `odt::parts` read no images; `odt::convert_with` and `odt::parts_with` take the file resolver, as `html::parts_with` does.
- `Attr` and `Pending` are `#[non_exhaustive]`.
- `rstx::hash` is hidden: its maps are for rstx's own crates.
- `rstx-core`, `rstx-render`, `rstx-sphinx` and `rstx-docstring` are implementation details of `rstx`, which requires them at exactly its version.
- The Go, Java and Ruby packages are previews: their APIs may change in minor releases until they have outside users ([docs/design.md](docs/design.md#what-is-stable)).
- The JSON and binary tree formats stay at version 1 through 1.x; node kinds are only appended, attributes follow docutils and Sphinx ([docs/design.md](docs/design.md#what-is-stable)).
- Highlights code with rubricator 0.5, which builds in PowerShell, Dart, R, Nix, Perl, VB.NET, GDScript and MATLAB by default too (also in the JavaScript package).
- All lexers add 6.3 MB to a binary instead of 11.4 (the CLI 12.7 MB instead of 18.0), and the WebAssembly module is 5.3 MB instead of 5.5.
- The HTML writer's `toc_backlinks` is `contents_title_backlink` (C `RSTX_RENDER_CONTENTS_TITLE_BACKLINK`, Python, Ruby; JavaScript `contentsTitleBacklink`), apart from the parser's `toc_backlinks`.
- Directives in Python, Ruby, JavaScript, Go and C++ take docutils' `required_arguments` and `has_content` (in their languages' case) instead of `arguments` and `content`.
- Java: `Directive` is made with a builder (`Directive.newBuilder(function).requiredArguments(1).hasContent(true).build()`) or `Directive.of(function)`, no longer as a record of positional values.
- JavaScript: unknown keys and values of the wrong type in a directive's description throw `TypeError`s.
- JavaScript: text nodes have unist's type `"text"` (was `"#text"`), and `Node` is typed as `Text | Element`.
- JavaScript: diagnostics have `severity` (`"warning"`, ...) and `file` instead of `type` (`"WARNING"`) and `source`.
- JavaScript: `htmlParts()` returns the typed `HtmlParts` with camelCase names (`htmlBody`, ...); `version` is a constant.
- JavaScript: refused input throws a `RangeError` (`ERR_INPUT_TOO_LARGE`) or `TypeError` (`ERR_ENCODING_INVALID_ENCODED_DATA`) instead of an `InputError`.
- JavaScript: an extension's `Context` has `createElement` (was `newElement`), no `free`, and throws `ERR_INVALID_STATE` after its call.
- Ruby: every error of the gem is an `Rstx::Error`, `FileNotAllowedError` replaces `FileNotAllowed`, and `Error#status` is a symbol (`:too_large`, ...).
- Ruby: levels may be names (`level: :warning`, `report_level: :none`); an unknown level raises `ArgumentError`.
- Ruby: `Node#kind`, a number without public constants, is gone (`name` is docutils' name); `key?` and `attributes` include an element's five list attributes, as `node["ids"]` and docutils do.
- Ruby: the gem's glue (`ABI`, `Native`, `Calls`, `Options`, `Kinds`, `Tree`) is private; `Rstx.library_path` says which library was loaded.
- Ruby: text may be any object with `to_str`, as in core methods, and no longer a symbol.
- Go: `Error` holds the sentinel error in `Err` instead of the C status in `Code`, as `os.PathError` does.
- Go: `LevelNone` is the `ReportLevel` that keeps no messages; `Diagnostic.String` names the `SourceName`.
- Go: `Convert([]byte)` and `ConvertString(string)` replace `Convert(string)` and `ConvertBytes`.
- Go: `LaTeX*`, `TOCByWriter`, `MathOutput*`, `DocstringStyle*`, `HTMLFlavor`, `HTMLProfile` and `HTMLXMLDeclaration` replace `Latex*`, `TocByWriter`, ...
- Go: `ExtensionContext` (was `Context`), its `SetAttr`, `Extensions.AddDirective` and `AddRole`, and slog's `Int64Value` and `Value.Int64`.
- Java: the builders refuse values out of range where they are set, and list items that contain their separator.
- Java: `Format.PSEUDO_XML` (was `PSEUDOXML`); `AttributeValue.None` is an enum; `Diagnostic.file` names the `sourceName`.
- Python, Ruby and JavaScript refuse `math_output` together with `mathjax_url`, where the one given last decided; in Java, the builder's call made last replaces the other.
- Python: the ctypes internals are private (`rstx.lib`, `Extensions.handle`, `Document.handle`, `Attribute`), and a node's `document` and `id` are read-only.
- Python: `AttributeValue` and `ExtensionFunction` are exported.
- Python: `Node.tagname`, docutils' name, replaces `kind` (a number without constants) and `kind_name`, also in `iter(tagname)` and `new_element(tagname)`.
- Python: `"ids" in node` and `Node.attributes` include an element's five list attributes, as `node["ids"]` and docutils do.
- Python: `Diagnostic.span` replaces `start` and `end`, as nodes have it.
- Python: `FileNotAllowedError`, a `PermissionError`, replaces `FileNotAllowed`; `library_version()` replaces `version()`; `render("html-parts")` is gone (`html_parts()` remains).
- Python: `docutils_compat.publish_parts` and `publish_doctree` take the arguments after `source_path` by keyword only, as docutils' third is `source_class`.
- Python: exceptions of `xrefs`, and `KeyboardInterrupt` or `SystemExit` in any callback, are raised by `parse` and `render` instead of being swallowed.

### Removed

- Ruby: `Rstx.to_json(text)` is gone, as it broke the json gem's `to_json(state)` for the module; use `Rstx.convert(text, :json)`.

### Fixed

- The C library returns `RSTX_ERROR_INTERNAL` for a bug, as `rstx.h` says, instead of ending the process: it is built to unwind on panic.
- Python: closing a document while another thread renders it no longer frees it under that call; the last running call frees it.
- C: an extension's building functions fail with `RSTX_ERROR_TOO_LARGE`, not `RSTX_ERROR_INVALID_ARGUMENT`, once the document reached its node limit.
- Java: an extension that reaches the node limit becomes a system message instead of making `Document.parse` throw.
- JavaScript: the package no longer tells bundlers that its entry points have no side effects, which let webpack skip the module's initialisation.

## [0.3.8] - 2026-12-12

Writes LaTeX (for pdfTeX, XeTeX and LuaTeX), manual pages, OpenDocument text and docutils' XML as docutils' writers write them, the same on docutils' test cases, and Typst and DocBook 5, which docutils does not write; all of them are in every package and the CLI. Code is highlighted in 522 languages with rubricator 0.4. A Ruby gem joins the packages, with the library bundled for Linux, macOS and Windows. The writers keep untrusted documents from becoming markup of their formats, also where docutils' writers do not: LaTeX's `safe` option, on by default, keeps math, links and literal blocks from making TeX read or write files, and no text becomes a roff request in a manual page.

The Rust API only gained items (cargo-semver-checks finds no change that needs a new version) and the C API only constants (`RSTX_ABI_VERSION` is still 1, the SONAME still `librstx.so.0.3`), so programs written for 0.3.5 need neither changes nor linking again. Two changes of behaviour: builds of `rstx` without its default features no longer highlight code, and the Sphinx subset keeps the options of unknown directives as `option-NAME`. The packages of 0.3.8 load a librstx of 0.3.5, which does not know the new formats.

### Added

- `rstx::xml`: docutils' XML, the same as docutils' on its test cases, with its settings `newlines`, `indents` and the declarations; attribute names are XML names.
- docutils' XML in `convert` (`Format::Xml`), the CLI (`--to xml`), C (`RSTX_FORMAT_XML`) and the Python, Go, Java and JavaScript packages.
- `rstx::man`: manual pages as docutils' manpage writer writes them, the same on its test cases, but no text can become roff's requests or escapes.
- Manual pages in `convert` (`Format::Man`), the CLI (`--to man`), C (`RSTX_FORMAT_MAN`) and the Python, Go, Java and JavaScript packages.
- `rstx::latex`: LaTeX as docutils' `latex` and `xetex` writers write it, the same on their test cases and functional tests, with their settings and templates.
- LaTeX in `convert` (`Format::Latex`, `Format::XeTex`), the CLI (`--to latex`, `xetex`), C (`RSTX_FORMAT_LATEX`, `_XETEX`) and the Python, Go, Java and JavaScript packages.
- `ParseOptions::toc_by_writer`, `sectnum_by_writer` and `citations_by_writer` leave tables of contents, section numbers and BibTeX citations to the LaTeX writer.
- `rstx::odt`: OpenDocument text as docutils' `odf_odt` writer writes it, the same `content.xml` on its test cases, with its settings.
- ODT in `Parser::to_odt`, the CLI (`--to odt`), C (`RSTX_FORMAT_ODT`) and the Python, Go, Java and JavaScript packages, as bytes.
- `rstx::typst`: Typst that compiles with Typst's built-in functions alone, with math converted from LaTeX and a preamble templates can replace.
- Typst in `convert` (`Format::Typst`), the CLI (`--to typst`), C (`RSTX_FORMAT_TYPST`) and the Python, Go, Java and JavaScript packages.
- `rstx::docbook`: DocBook 5 articles, valid against DocBook 5.2's schema, with math as MathML.
- DocBook in `convert` (`Format::DocBook`), the CLI (`--to docbook`), C (`RSTX_FORMAT_DOCBOOK`) and the Python, Go, Java and JavaScript packages.
- The feature `highlighting` of `rstx` (on by default) builds in rubricator's lexers; without it, code in a language is reported as docutils reports it without Pygments.
- The Rust crates' feature `all-lexers` builds in rubricator's lexers for all its 522 languages, not only the 47 most used (about 11.5 MB more).
- `LatexOptions::safe` (on; the render option `safe`): no math, link or literal block can make TeX read or write files or define commands; such math is written as text.
- A Ruby gem (`bindings/ruby`) over the C library with the ffi gem: parsing, the tree, every format, files, cross-references, docstrings, extensions.

### Changed

- The Sphinx subset keeps the options of unknown directives as attributes `option-NAME`, not `option:NAME`, whose prefix XML parsers refuse.
- Parsing is about 15% faster and writing HTML about 8% faster on the Linux kernel's documentation, with the same output.
- Writing Markdown is about 10% faster and JSON about 12% faster, with the same output.
- The language server leaves out the lexers, as it never highlights code: its binary is 5.7 MB instead of about 19.
- Builds of `rstx` without its default features no longer highlight code unless they turn on `highlighting`.
- Highlights code with rubricator 0.4, which lexes in linear time with a third of the memory, in 474 more languages in the CLI, the C library and the Python, Go and Java packages.

### Fixed

- The Python package's extension contexts raise `RuntimeError` once their call is over, instead of using the library's freed context.
- The footnote references of `target-notes` get no space before them when `trim_footnote_reference_space` is on, as in docutils.

## [0.3.7] - 2026-12-12

Tagged but not published: the release workflow's tests of the Ruby gems failed on Alpine Linux, where the container could not build a dependency of RuboCop, and on Windows, where a check compared paths with different slashes, so nothing was published. 0.3.8 contains its changes and the fix.

## [0.3.6] - 2026-12-12

Tagged but not published: the release workflow could not install cargo-c on Windows, as the runner image no longer has the `unzip` its installer needs, so nothing was published. 0.3.8 contains its changes and the fix.

## [0.3.5] - 2026-12-10

Highlights the Sphinx subset's code as Sphinx writes it: with `syntax_highlight` `long` or `short`, code blocks and code roles with a language get the markup of Sphinx's HTML with Pygments, and all HTML bodies of the Sphinx corpus match Sphinx 9.2's. Extensions in every language can see how many more bytes the document can store, and long `emphasize-lines` and `literalinclude` `lines` specs no longer take time and memory of their items times the lines.

The Rust API only gained items (cargo-semver-checks finds no change that needs a new version) and the C API one function (`RSTX_ABI_VERSION` is still 1, the SONAME still `librstx.so.0.3`), so programs written for 0.3.4 need neither changes nor linking again. The C++ header and the Python, Go, Java and JavaScript packages only gained a method each; the packages of 0.3.5 need the library of 0.3.5, and the Python package now says so when it loads an older one.

### Added

- With `syntax_highlight` `long` or `short`, the HTML of the Sphinx subset's code blocks (`code-block`, `sourcecode`, Sphinx's `code`, literal blocks) is highlighted as Sphinx writes it, with Pygments' short classes, line numbers and emphasised lines; the tree stays as Sphinx's.
- The same for the Sphinx subset's code roles with a language (`.. role:: py(code)` with `:language: python`).
- Sphinx's warnings about unknown languages and code its lexer does not accept are diagnostics when highlighting is on.
- `Role::options` and `RoleContext::option`: roles of the host can take options of the `role` directive besides `class`.
- `Document::syntax_highlight`: the `syntax_highlight` the document was parsed with.
- `Document::remaining_bytes`: how many more bytes of text and attribute values fit into the node limit, for extensions that build large text.
- The same in the extension contexts of C (`rstx_context_remaining_bytes`), C++, Python, Go (`RemainingBytes`), Java and JavaScript (`remainingBytes`).

### Fixed

- The Sphinx subset's `literalinclude` stops taking the lines that `lines` lists over and over (`1-,1-,…`) once they outgrow the node limit, instead of first building gigabytes of them.
- A Sphinx `emphasize-lines` spec of many items over a long block (`1-,1-,…`) took time and memory of its items times the lines; past a linear bound, rstx lists each line once.
- The Python package refuses a librstx older than itself with an `ImportError` that names the missing function, instead of an `AttributeError` on import.
- In the Sphinx subset, the `role` directive takes `language` for roles based on `code`, as Sphinx's does, instead of reporting an unknown option.

## [0.3.4] - 2026-12-10

Highlights code as docutils does with Pygments: with `syntax_highlight` `long` or `short`, the `code` directive and role split code into tokens with Pygments' classes, from the lexers of rubricator, which compiles Pygments' lexers to Rust. Parsing and writing HTML are faster.

The Rust API, the C API (`RSTX_ABI_VERSION` is still 1, the SONAME still `librstx.so.0.3`), the C++ header and the Python, Go, Java and JavaScript packages are those of 0.3.3, so programs need neither changes nor linking again. The C library and the WebAssembly module are larger, as they contain the lexers; the Java package's jar now contains `COPYRIGHT.md` and the license texts.

### Added

- Syntax highlighting with `syntax_highlight` `long` or `short`: `code` directives and roles get Pygments' token classes, from the lexers of rubricator 0.1 for Pygments' most used languages.

### Changed

- With `syntax_highlight` `long` or `short`, code is highlighted instead of reported as "Pygments package not found". The default stays `none`.

- Parsing is about 11% and writing HTML about 75% faster on the Linux kernel's documentation, with the same output.

## [0.3.3] - 2026-12-09

Adds a Java package, `de.erichseifert.rstx:rstx` on Maven Central, over the C library with Java's Foreign Function and Memory API, with the C library bundled for Linux, macOS and Windows. It offers what the Go package does: parsing and rendering with all options, the document tree, diagnostics, files and cross-references through Java functions, Python docstrings, and directives and roles written in Java. (0.3.2 was tagged but not published.)

Nothing else changed: the Rust API, the C API (`RSTX_ABI_VERSION` is still 1, the SONAME still `librstx.so.0.3`), the C++ header and the Python, Go and JavaScript packages are those of 0.3.1, so programs need neither changes nor linking again.

### Added

- A Java package, `de.erichseifert.rstx:rstx` on Maven Central, over the C library (Java 22 or later), with the C library bundled for Linux, macOS and Windows.

## [0.3.2] - 2026-12-09

Tagged but not published: the release workflow's tests of the Java package failed on Alpine Linux, as the jar lacked the `libgcc_s` that the musl library needs, so nothing was published. 0.3.3 contains its changes and the fix.

## [0.3.1] - 2026-12-08

The third release (0.3.0 was tagged but not published). It adds packages for Go (over the C library, with cgo) and JavaScript (WebAssembly, for browsers, Node.js, Deno and bundlers; `@rstx/rstx` on npm), both with directives and roles of their own, file reading, cross-reference resolution and Python docstrings; images embedded in HTML and the sizes of scaled images read from their files, as docutils does; Sphinx's JavaScript and C++ domains, and C object descriptions as Sphinx makes them; docutils' `toc_backlinks` setting; and a conformance corpus of docutils' functional tests, which rstx passes. In WebAssembly, the parser's hash maps now get random seeds, as they do natively.

The C API only gained functions and constants (`RSTX_ABI_VERSION` is still 1), so C and C++ programs written for 0.2 build against 0.3.1 unchanged; as before 1.0 each minor version has its own SONAME (`librstx.so.0.3`), so they need to be linked again. The Rust API only gained items (cargo-semver-checks finds no breaking change), and the Python package only options. The Go module and the JavaScript package are released for the first time.

### Added

- `rstx::hash`: hash maps with unpredictable seeds on every target; on WebAssembly, the host sets the seed with `set_hash_seed`.
- A JavaScript package, `@rstx/rstx` on npm: rstx compiled to WebAssembly for browsers, Node.js, Deno and bundlers, with TypeScript types.
- A Go package, `github.com/eseifert/rstx/bindings/go`, over the C library with cgo: parsing, rendering, the tree, files, cross-references, extensions and docstrings.
- Images embedded in HTML as docutils embeds them (`HtmlOptions::embed_images` or `:loading: embed`), with files read only through the host's resolver.
- Embedded images in C, C++, Python (`embed_images=True`) and on the command line (`convert --embed-images`).

- Scaled images without a width or height get it from the image file (PNG, GIF, JPEG, BMP, WebP, TIFF, PNM, ICO), as docutils does with Pillow.
- The parser option `toc_backlinks` (C: `RSTX_OPT_TOC_BACKLINKS`, Python: `toc_backlinks`), docutils' setting of the same name.
- A conformance corpus of docutils' functional tests with an HTML5 or pseudo-XML writer (whole documents with the files they read and docutils' settings); rstx gives docutils' output on all seven.

- Sphinx's JavaScript domain in the Sphinx subset: its object directives and roles, with Sphinx's signatures, nesting, index entries and doc fields.
- Sphinx's C++ domain in the Sphinx subset, with signatures kept as text: object directives, namespaces and roles, with Sphinx's ids and index entries.
- C object descriptions in the Sphinx subset as Sphinx makes them: index entries, nested members, TOC entries, duplicate warnings and doc fields.

### Fixed

- Images given as `file:` URIs with a drive letter are read on Windows (this broke 0.3.0's Windows wheels).
- Roles derived from `raw` with a `format` option (`.. role:: html(raw)`) make raw nodes when `raw_enabled` is on, as in docutils.
- System messages about targets, parsed literals and doctest blocks in included files have docutils' source and line.

## [0.3.0] - 2026-12-08

Tagged but not published: the release workflow's tests of the Windows wheels failed (images from `file:` URIs with drive letters), so nothing was published. 0.3.1 contains its changes and the fix.

## [0.2.0] - 2026-12-07

The second release. It adds the single-document Sphinx subset (Sphinx's directives and roles, and the object descriptions of its Python, C, standard and reStructuredText domains, with cross-references resolved within the document or through a resolver of the host), Python docstrings in the Google and NumPy conventions, `MathML` output, a Sphinx flavour and a Qt rich-text profile of the HTML writer, directives, roles and transforms defined by the host (in Rust, C, C++ and Python), and completion, semantic tokens, renaming and formatting in the language server. The command-line tool and the language server now parse in the Sphinx dialect by default.

The C API only gained functions and constants (`RSTX_ABI_VERSION` is still 1), so C and C++ programs written for 0.1 build against 0.2 unchanged; as before 1.0 each minor version has its own SONAME (`librstx.so.0.2`), they need to be linked again. The Python package's API changed in ways that need changes to code that uses it, and the default resource limits are lower (see "Changed"). Code ported from Python's `difflib` is under the PSF-2.0 license, which the `rstx-sphinx` crate and the Python package's wheels now name too (see `COPYRIGHT.md`).

### Added

- `literalinclude`'s `pyobject` option in the Sphinx subset: a Python class, function or method, found as Sphinx's analyzer finds it (without a syntax check).
- `literalinclude`'s `diff` option in the Sphinx subset, as `difflib.unified_diff` writes it (ported under PSF-2.0); too costly differences get a warning.
- `MathML` output for math in HTML (`MathOutput::MathMl`; C, Python, `convert --math mathml`), ported from docutils' converter and identical on its tests.
- A Qt rich-text profile of the HTML writer (`HtmlProfile::QtRichText`; C, Python, `convert --profile qt`), for previews in Qt's `QTextBrowser`.
- Formatting in the language server: adornments as long as their titles, no trailing whitespace, one final line end; applied only if the tree stays the same.
- `rstx::column_width`, docutils' width of text in columns, by which section titles and tables are measured.
- Renaming labels in the language server: the target, its references and indirect targets, and the workspace's `:ref:` and `:numref:` references.
- Semantic tokens in the language server: directives, options, roles, references, targets, labels, substitutions, literals, comments and field names.
- Completion in the language server: directive names, the options of the directive being written, role names, labels, documents and glossary terms in cross-references, and substitution names.
- `rstx::catalog`: the directives (with arguments, options and content) and roles a document can use with given options and host, for editors that complete them.
- The parser option `trim_footnote_reference_space` (C, Python), docutils' setting of the same name; `rstx.docutils_compat` turns it on where docutils does.
- `rstx.docutils_compat` in the Python package: `to_docutils`, `publish_doctree` and `publish_parts`, so that docutils' writers and tools can use rstx's parser.
- `rstx_document_serialize`: a document's whole tree in one call, as JSON or in a versioned binary format (`docs/serialization.md`), for bindings where a call per node is slow.
- In the Python package, nodes read the tree from one `rstx_document_serialize` call; `Document.target_names` lists the document's targets.
- The parts of an HTML page as docutils' `publish_parts` returns them, as JSON: `rstx::html::Parts::to_json`, C's `RSTX_FORMAT_HTML_PARTS`, Python's `Document.html_parts()`.
- Python docstrings (`rstx::docstring`, C, Python, CLI, language server): dedented, Google and NumPy sections converted as napoleon converts them, positions mapped back.
- The parser option `default_role` (C, Python, CLI `--default-role`, LSP `defaultRole`), Sphinx's setting: the role of interpreted text without one.
- Sphinx's doc fields in the Python domain (`:param:`, `:type:`, `:raises:`, `:returns:`, ...) become Sphinx's grouped fields, with types as cross-references.
- Sphinx's Python domain in the Sphinx subset: signatures parsed as Sphinx parses them, options, index entries, nesting and `py:module`; identical on CPython's library reference.
- The node kinds of Sphinx's signatures (`desc_parameterlist`, `desc_parameter`, `desc_sig_*`, ...), written by the HTML, Markdown and text writers as Sphinx writes them.
- `FinishContext::unwrap`: a directive's finishing function can put the children of one of its nodes in its place, as Sphinx's `py:module` places the nodes of its content.
- A workspace index in the language server (setting `workspaceIndex`): in the Sphinx dialect, `:ref:` and `:doc:` to other documents resolve, link and go to their targets.
- Callbacks in the C++ header: `Options::file_reader`, `xref_resolver` and `extensions`, with directives and roles written as C++ functions (`examples/cpp/extensions.cpp`).
- `TransformContext::move_ids`, which moves the ids and names of an element to another, as Sphinx's `figure` takes its image's name.
- `AttrValue::None` (C: `RSTX_ATTR_NONE`; Python: `None`), Python's `None` as an attribute value, which Sphinx gives some attributes.
- `Extensions::add_directive_alias`: another name of a standard directive, such as Sphinx's `rst-class` of `class`.
- `DirectiveContext::read_file` and `file_path`: the host's directives can read files through its `FileResolver`, as `include` does; the option kind `OptionKind::Encoding`.
- Directives and roles defined in C (`rstx_extensions_*`, `examples/c/extension.c`) and in Python (`rstx.Extensions` with the `directive` and `role` decorators).
- The docutils directives and roles that Sphinx replaces, in the Sphinx subset: `math` with labels and numbers, `rubric`, `code`, the `code` role and `figure`.
- The C domain's `c:namespace`, `c:namespace-push` and `c:namespace-pop`, and `:c:expr:` and `:c:texpr:` (the node kind `desc_inline`).
- Sphinx's reStructuredText domain in the Sphinx subset: `rst:directive`, `rst:directive:option` and `rst:role`, with `:rst:dir:` and `:rst:role:`.
- In the Sphinx subset: `sectionauthor`, `moduleauthor` and `codeauthor` (shown as nothing, as by default in Sphinx), `rst-class`, `cssclass` and the `:deco:` role.
- The object directives of Sphinx's standard domain in the Sphinx subset (`program`, `option`, `envvar`, `confval`, `describe`), with the roles that refer to them.
- Sphinx's `literalinclude` in the Sphinx subset, reading files through the host's `FileResolver` (only with file insertion), with Sphinx's options and warnings.
- Sphinx's `productionlist` in the Sphinx subset, with targets for productions and cross-references for tokens and `:token:`.
- A Sphinx flavour of the HTML writer (`HtmlFlavor::Sphinx`; C, Python, `--flavor sphinx`), which writes elements as Sphinx's HTML writer does, for Sphinx's themes.
- `DirectiveContext::parse_content_with_sections`, a parse of a directive's content with section titles, whose sections join the document's of their level, as in Sphinx's `only`.
- `DirectiveContext::content_system_message` and `content_diagnostic`, about a line of a directive's content.
- The node kinds `toctree` and `compact_paragraph`; the HTML writer writes the Sphinx subset's internal references and table-of-contents captions as Sphinx does.
- The node kinds `desc`, `desc_signature` and `desc_content`, Sphinx's object descriptions, which the HTML writer writes as Sphinx's description lists.
- `RoleContext::note_explicit_target`, and the node kind `download_reference` (C: `RSTX_NODE_DOWNLOAD_REFERENCE`).
- `FinishContext::discard` and `diagnostic` for directives' finishing functions; the node kinds `hlist`, `hlistcol`, `acks` and `tabular_col_spec`.
- `DirectiveContext::note_explicit_target`, which registers the names and ids of an element as those of an explicit target.
- `DirectiveContext::set_id` registers the ids of a directive's elements; the node kinds `glossary` and `index` (Sphinx's index entries, not shown by the writers).
- `XrefResolver` (Rust, C callback, Python function): the host resolves the cross-references a document cannot resolve itself.
- `Document::target_names` and `element_with_id` (docutils' `nametypes`, `nameids` and `ids`); the node kind `pending_xref`, Sphinx's unresolved cross-reference.
- The parser option `tags` (C: `RSTX_OPT_TAGS`, whitespace-separated; Python: `tags=[...]`), Sphinx's tags for the Sphinx subset's `only`, and the node kind `only` (C: `RSTX_NODE_ONLY`).
- The dialect in the C API (`RSTX_OPT_DIALECT` with `RSTX_DIALECT_DOCUTILS` or `RSTX_DIALECT_SPHINX`) and the Python package (`dialect="docutils"` or `"sphinx"`).
- The parser option `auto_id_prefix` (C, Python), docutils' setting: the prefix of automatic ids, `%` by default (`footnote-1`); Sphinx uses `id` (`id1`).
- Sphinx's `toctree` in the Sphinx subset: URLs and `self` directly, other documents through the host's `XrefResolver`, else left out with Sphinx's warning.
- Sphinx's default substitutions in the Sphinx subset: `|version|`, `|release|`, `|today|` (from `ParseOptions::date`) and `|translation progress|`.
- The object directives of Sphinx's Python and C domains in the Sphinx subset, with signatures as text, ids and the targets of `:py:func:`, `:c:func:` and the like.
- Sphinx's `pep`, `rfc`, `cve`, `cwe`, `envvar` and `download` roles in the Sphinx subset (`download` is not resolved).
- Sphinx's `only` in the Sphinx subset: its content stays if its expression holds for the `tags` option; without tags it stays, with an info diagnostic.
- Sphinx's `hlist`, `acks` and `tabularcolumns` in the Sphinx subset.
- Sphinx's `index` directive and role in the Sphinx subset, with Sphinx's entry types and targets.
- Sphinx's `glossary` in the Sphinx subset, with the targets of `:term:`, index entries, sorting and Sphinx's warnings.
- Cross-reference roles of Sphinx's standard, Python and C domains and `any` in the Sphinx subset, resolved within the document or by the host's `XrefResolver`.
- In the Sphinx subset, unknown extensions' directives and roles are kept as `generic` and `inline` elements with an info diagnostic, instead of docutils' errors.
- Sphinx's text roles in the Sphinx subset (`abbr`, `kbd`, `guilabel`, `menuselection`, `file`, `samp`, ...), with the node kinds `literal_emphasis`, `literal_strong`, `manpage`.
- `code-block` (also `sourcecode`) and `highlight` in the Sphinx subset, with Sphinx's transforms; the HTML writer writes code blocks in Sphinx's markup.
- The first directives of the Sphinx subset (`Dialect::SphinxSubset`): `versionadded`, `versionchanged`, `deprecated`, `versionremoved`, `seealso` and `centered`.
- Directives defined by the host (`rstx::extension`, `Directive` trait): split by their `DirectiveSpec`, built through a `DirectiveContext`, before the standard ones.
- Roles defined by the host (`Role` trait), which build inline nodes through a `RoleContext` and can be the base of roles of the `role` directive.
- Transforms defined by the host (`DocumentTransform`), run by priority among docutils' transforms; fallback directives and roles; state and diagnostics for extensions.
- `Node::prev_sibling`, the previous sibling of a node.
- The language server's setting `maxDiagnostics` (default 1000; 0 for all): only the most severe diagnostics of a document, and how many more there are.
- `FileRequest::max_bytes`, what is left of the input size limit for the file, and `FileError::TooLarge` for resolvers that refuse a larger file.
- The limit `max_nodes_per_input_byte` (C, Python), 2 by default: nodes are also limited by the input's size, which stops transforms from blowing up memory.

### Changed

- The Python package raises `rstx.InputError` (a `ValueError`) for input that is not UTF-8 or too large, and `ValueError` for refused option values.
- In the Python package, a `Node` is a container of its children, as `ElementTree` elements are (`len`, indexing, iteration, `iter`, `itertext`); `iter_children` is gone.
- The Python package's options are typed (`TypedDict`s, `Literal` strings), and wrong ones raise `TypeError` or `ValueError`; `rstx.FORMATS` is gone, `rstx.Format` replaces it.
- In the Sphinx dialect, system messages are removed from the document after the transforms, as Sphinx does by default (`keep_warnings = False`); they remain diagnostics.
- The command-line tool and the language server parse in the Sphinx dialect by default; `--dialect docutils` and `"dialect": "docutils"` choose docutils'.
- The `rstx` crate's parse functions add the Sphinx subset (crate `rstx-sphinx`, default feature `sphinx`) with `Dialect::SphinxSubset`. The subset is still empty.
- The default of `max_nodes` is 2 million instead of 10 million (0.5 to 0.9 GB instead of 2.5 to 4.5 GB); real documentation needs at most 17,000 nodes.
- Every 256 bytes of text and attribute values count as a node toward the node limits, which bounds the strings transforms copy.
- `max_input_bytes` limits the document and all files its directives read together; before, only text `include` inserted counted, and separately.
- The labels of symbol footnotes stop growing after the 100th, at ten symbols; docutils' grow with the square of their number.
- `DirResolver` (and `--root`, `rstx_options_set_file_root`) reads only regular files within the size limit; a named pipe made the parser wait forever.

- Parsing is about 10% faster: text without inline markup is not scanned for it, and standalone hyperlinks are looked for only in text that may have one.

### Fixed

- The language server no longer exits when the workspace root a client sends is not a URI (such as `file://C:\dir`); it runs without a workspace instead.
- `max_substitution_depth` is enforced; it was ignored, and substitutions defined more than once could expand until the node limit (12 s for 120 bytes).

- The contents of table cells have the spans of their columns instead of whole table lines, and those of CSV tables the spans of their fields instead of the whole directive.
- Finding the spans of inline nodes is no longer quadratic for blocks with tabs or CSV tables, and nodes no longer get the span of an earlier occurrence.
- The language server skips a change when another one follows within 10 ms, so it no longer falls behind while the user types.
- Finding references in the language server is no longer quadratic in the number of references (8 minutes for 50,000).
- The language server converts byte offsets to UTF-16 positions in constant time; it was quadratic in the length of lines that are not ASCII.
- Finding the spans of inline nodes is no longer quadratic in the length of lines that are not ASCII.
- Replacing substitution references no longer takes time quadratic in their number: a paragraph that used a nested substitution 8,000 times took 35 seconds.
- The transforms of the `class`, `contents` and `sectnum` directives, and the order in which the transforms of such directives run, no longer take time quadratic in the number of these directives.
- A chain of targets, each giving its names and ids to the next, no longer takes time quadratic in its length: 8,000 targets took a minute.
- `meta` directives no longer take time quadratic in their number.
- Checking where transitions are no longer takes time quadratic in their number.
- The HTML writer no longer takes time quadratic in the number of consecutive footnotes or citations.
- Simple tables no longer take time quadratic in their number: each copied the rest of the document's lines.
- Tables with many cells per line, such as 50 rows of 2,000 columns, are no longer cut off by the parser's step limit.
- Line blocks count against the nesting depth limit; ever deeper indented lines could build a tree deep enough to overflow the stack of recursive walkers.
- The nesting depth limit counts the nesting of documents that `include` parses separately (with a `parser` option) too: each of up to eight nested includes could nest as deeply as the limit allows.

## [0.1.0] - 2026-12-06

The first release. rstx is licensed under MIT OR Apache-2.0; code ported from docutils and tables generated from Unicode data are also under BSD-2-Clause and Unicode-3.0 (see `COPYRIGHT.md`).

### Added

- A reStructuredText parser that builds docutils' document tree, with all of docutils' markup, standard directives, roles and transforms, matching docutils on its tests.
- Parser options for docutils' settings, including `language_code`, `smart_quotes`, `syntax_highlight` and resource limits, with defaults safe for untrusted input.
- Files for directives such as `include` come from a resolver the host supplies, or from a directory (`rstx::fs::DirResolver`).
- Writers: HTML5 like docutils' `html5_polyglot`, JSON (`docs/json.md`), Markdown (GFM, CommonMark and MyST, `docs/markdown.md`), plain text and pseudo-XML.
- The convenience API: `rstx::to_html`, `to_markdown`, `to_text`, `to_json`, `convert` and the `Parser` builder; `serde` support behind a feature.
- The `rstx` command-line tool: `convert`, `tree` and `check`.
- The C library `librstx` with `rstx.h`: parsing, navigation, attributes, diagnostics, rendering and file readers; the header-only C++17 API `rstx.hpp`.
- The Python package `rstx` for Python 3.11 and later, pure Python over `librstx` with `ctypes`.
- The language server `rstx-lsp`: diagnostics, the outline, folding, go to definition, find references, hover and document links (see `docs/editors.md`).

[Unreleased]: https://github.com/eseifert/rstx/compare/v0.4.2...HEAD
[0.4.2]: https://github.com/eseifert/rstx/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/eseifert/rstx/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/eseifert/rstx/compare/v0.3.8...v0.4.0
[0.3.8]: https://github.com/eseifert/rstx/compare/v0.3.5...v0.3.8
[0.3.7]: https://github.com/eseifert/rstx/compare/v0.3.5...v0.3.7
[0.3.6]: https://github.com/eseifert/rstx/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/eseifert/rstx/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/eseifert/rstx/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/eseifert/rstx/compare/v0.3.1...v0.3.3
[0.3.2]: https://github.com/eseifert/rstx/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/eseifert/rstx/compare/v0.2.0...v0.3.1
[0.3.0]: https://github.com/eseifert/rstx/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/eseifert/rstx/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/eseifert/rstx/releases/tag/v0.1.0
