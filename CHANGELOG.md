# Changelog

All notable changes to rstx are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crates, the C library, the C++ header and the Python package share one version, which follows [Semantic Versioning](https://semver.org/) (before 1.0, a minor version may break compatibility).

## [Unreleased]

### Added

- `DirectiveContext::content_system_message` and `content_diagnostic`, about a line of a directive's content.
- The node kinds `desc`, `desc_signature` and `desc_content` (C: `RSTX_NODE_DESC`, ...), Sphinx's descriptions of objects; the HTML writer writes them as Sphinx's description lists with a permalink after each signature.
- `RoleContext::note_explicit_target`, and the node kind `download_reference` (C: `RSTX_NODE_DOWNLOAD_REFERENCE`).
- `FinishContext::discard` and `FinishContext::diagnostic`: a directive's finishing function can leave its nodes out and report problems. The node kinds `hlist`, `hlistcol`, `acks` and `tabular_col_spec` (C: `RSTX_NODE_HLIST`, ...), which the HTML writer renders as Sphinx's does.
- `DirectiveContext::note_explicit_target`, which registers the names and ids of an element as those of an explicit target.
- `DirectiveContext::set_id`, which registers the ids of an element a directive made, and the node kinds `glossary` and `index` (C: `RSTX_NODE_GLOSSARY`, `RSTX_NODE_INDEX`), Sphinx's index entries, which the writers do not show.
- `XrefResolver`, which a host passes in `Host::xrefs` (or `Parser::xrefs`) to resolve the cross-references a document cannot resolve itself: it gets an `XrefRequest` (domain, type, target and title) and returns an `Xref` (a URI and a title). Transforms ask it with `TransformContext::resolve_xref`. In C, `rstx_options_set_xref_resolver` sets a callback that writes the URI and title with `rstx_xref_sink_set_uri` and `rstx_xref_sink_set_title`; in Python, `parse(..., xrefs=function)` takes a function that returns a URI, a `(uri, title)` pair or `None`.
- `Document::target_names` and `Document::element_with_id`: the names of a document's targets, whether they are explicit and the ids they name, and the element with an id (docutils' `nametypes`, `nameids` and `ids`). The node kind `pending_xref` (C: `RSTX_NODE_PENDING_XREF`), Sphinx's cross-reference before it is resolved.
- The parser option `tags` (C: `RSTX_OPT_TAGS`, whitespace-separated; Python: `tags=[...]`), Sphinx's tags for the Sphinx subset's `only`, and the node kind `only` (C: `RSTX_NODE_ONLY`).
- The dialect in the C API (`RSTX_OPT_DIALECT` with `RSTX_DIALECT_DOCUTILS` or `RSTX_DIALECT_SPHINX`) and the Python package (`dialect="docutils"` or `"sphinx"`).
- The parser option `auto_id_prefix` (C: `RSTX_OPT_AUTO_ID_PREFIX`, Python: `auto_id_prefix`), docutils' setting of the same name: the prefix of automatic ids, `%` by default (ids such as `footnote-1`); Sphinx uses `id` (ids such as `id1`).
- Sphinx's `pep`, `rfc`, `cve` and `cwe` roles in the Sphinx subset (with anchors, titles and index entries; they replace docutils' `pep` and `rfc`), `envvar` (with index entries) and `download` (a `download_reference`, which rstx does not resolve).
- Sphinx's `only` in the Sphinx subset: its content is kept if its expression (names, `not`, `and`, `or`, parentheses, `a if b else c`) holds for the `tags` option, else an empty comment; without tags the content is kept, with an info diagnostic. Sections in the content are not lifted into the surrounding sections as Sphinx does.
- Sphinx's `hlist`, `acks` and `tabularcolumns` in the Sphinx subset.
- Sphinx's `index` directive and role in the Sphinx subset: `index` elements with Sphinx's entries (`single`, `pair`, `triple`, `see`, `seealso`, the shorthand, `!` for main entries) and targets for them, which Sphinx's transform moves after the entries so that docutils' `PropagateTargets` combines them.
- Sphinx's `glossary` in the Sphinx subset, with the targets of `:term:` (exact, then in any case), index entries, sorted glossaries and Sphinx's warnings; the HTML writer gives glossary terms a permalink, as Sphinx's does.
- Cross-references in the Sphinx subset: the roles of Sphinx's standard domain (`ref`, `doc`, `term`, `numref`, `keyword`, `option`, `token`, `confval`), Python domain (`func`, `class`, `meth`, ... with and without `py:`) and C domain (`c:func`, `c:type`, ...), and `any`. As in Sphinx, `:ref:` and `:any:` resolve to the labels of the document's sections and titled elements; what the document lacks goes to the host's `XrefResolver`, and the rest is shown as text, with Sphinx's warnings for the roles that warn.
- In the Sphinx subset, directives of extensions the subset does not know are kept as `generic` elements with their name, argument, options and unparsed content (in a literal block), and roles as `inline` elements with their name (`role`) and text, with an info diagnostic, instead of docutils' errors; the MyST writer writes them back as they were.
- Sphinx's text roles that do not refer to anything in the Sphinx subset: `abbr`, `kbd`, `guilabel`, `menuselection`, `file`, `samp`, `command`, `dfn`, `mailheader`, `makevar`, `mimetype`, `newsgroup`, `program`, `regexp` and `manpage`, with the new node kinds `literal_emphasis`, `literal_strong` and `manpage` (C: `RSTX_NODE_LITERAL_EMPHASIS`, `RSTX_NODE_LITERAL_STRONG`, `RSTX_NODE_MANPAGE`), which the writers show as emphasis and strong emphasis; the HTML writer gives abbreviations their explanation as title.
- `code-block` (also `sourcecode`) and `highlight` in the Sphinx subset, with Sphinx's transforms that give every literal block a language and figures, tables and code blocks with a caption an id. rstx does not highlight code: the HTML writer writes code blocks in Sphinx's markup (`highlight-LANGUAGE` containers, line numbers, emphasised lines and captions with a permalink) as Pygments does for code without tokens; the Markdown writer gives their fences the language.
- The first directives of the Sphinx subset (`Dialect::SphinxSubset`): `versionadded`, `versionchanged`, `deprecated` and `versionremoved` (also spelt `version-added` and so on), `seealso` and `centered`, which make the same document tree as Sphinx 9.2, with the new node kinds `versionmodified`, `seealso` and `centered` (C: `RSTX_NODE_VERSIONMODIFIED`, `RSTX_NODE_SEEALSO`, `RSTX_NODE_CENTERED`). The HTML writer renders these elements as Sphinx's HTML5 writer does; the Markdown writer as quotes, MyST directives and bold paragraphs, the text writer with "See also" before `seealso`.
- Directives defined by the host: `rstx::extension::Extensions` holds implementations of the `Directive` trait, passed in `Host::extensions` (or `Parser::extensions`). The parser splits a directive's block into arguments, options and content by the directive's `DirectiveSpec`, with docutils' option conversions and error messages, and the directive builds its nodes through a `DirectiveContext`: it can parse text for inline markup, and have its content, or parts of it with their indentation removed, parsed into its nodes, and change the nodes those parses made in a function given to `DirectiveContext::then`. A registered directive takes precedence over a standard one of the same name.
- Roles defined by the host: implementations of the `Role` trait in `Extensions` get the interpreted text, unescaped and as written, and build inline nodes through a `RoleContext`; an error makes the text `problematic`. Like the standard roles, they can be the base of roles defined with the `role` directive, whose classes they get as docutils' role functions do (`RoleContext::classes`), and the default role.
- Transforms defined by the host: implementations of the `DocumentTransform` trait in `Extensions` run after parsing in the order of their priorities among docutils' standard transforms, and change the document through a `TransformContext`, which keeps the tree a tree and bounds its depth. Registries are cheap to clone, and `Extensions::extend` combines them. Directives, roles and transforms can keep state while a document is parsed and transformed (`with_data` of their contexts), and transforms can give elements ids (`TransformContext::set_id`). A fallback directive (`Extensions::set_fallback_directive`, with `DirectiveSpec::any_options`) and a fallback role (`Extensions::set_fallback_role`) can take the directives and roles that are neither registered nor standard; roles can record diagnostics without a node (`RoleContext::diagnostic`). Directives and transforms can also record diagnostics that are not system messages in the document, as Sphinx's logged warnings are (`diagnostic`).
- `Node::prev_sibling`, the previous sibling of a node.
- The language server's setting `maxDiagnostics` (default 1000; 0 for all): it publishes at most that many diagnostics for a document, the most severe ones, and then one that says how many more there are. A hostile document of 2.6 MB had 660,000, a message of 115 MB.
- `FileRequest::max_bytes`, what is left of the input size limit for the file, and `FileError::TooLarge` for resolvers that refuse a larger file.
- The limit `max_nodes_per_input_byte` (C: `RSTX_OPT_MAX_NODES_PER_INPUT_BYTE`, Python: `max_nodes_per_input_byte`), 2 by default and at least 100,000 nodes: a document's nodes are limited by the size of its input too (the document and the files its directives read), not only by `max_nodes`. Documents of 25 KB or more in the documentation of CPython, Linux, Sphinx and docutils need at most 0.2 nodes per byte, but transforms can make many more, such as a table of contents of all sections for each of many `contents` directives: 54 KB of them took 14 seconds and 3.4 GB of memory, now 0.2 seconds and 40 MB.

### Changed

- In the Sphinx dialect, system messages are removed from the document after the transforms, as Sphinx does by default (`keep_warnings = False`); they remain diagnostics.
- The command-line tool and the language server parse in the Sphinx dialect by default; `rstx --dialect docutils` and the language server's setting `"dialect": "docutils"` choose docutils' directives and roles only.
- `rstx::parse` and the other parse functions of the `rstx` crate add the directives, roles and transforms of the Sphinx subset (the crate `rstx-sphinx`, behind the new default feature `sphinx`) when `ParseOptions::dialect` is `Dialect::SphinxSubset`, below the host's own extensions. The subset is still empty.
- The default of `max_nodes` is 2 million instead of 10 million, about 0.5 to 0.9 GB of memory instead of 2.5 to 4.5 GB: no document of the documentation of CPython, Linux, Sphinx or docutils needs more than 17,000 nodes, and 2 million is about 15 MB of such text. Hosts that parse larger documents can raise it.
- Every 256 bytes of the text and attribute values of a document's nodes count as a node toward the node limits. Transforms copy strings that docutils shares, such as the URL of a target into each reference to it and the section titles into each table of contents, which the node limits did not bound: 300 KB of references to a URL of 9,000 bytes took 970 MB of memory, now 180 MB (with the new default limits), and larger documents end at the limit.
- `max_input_bytes` limits the document and all files its directives read together. Before, only the text `include` inserted counted, separately from the document, and files read by `raw`, `csv-table` and literal `include` did not count at all. Files are counted as read, before `start-line` and similar options select a part of them.
- The labels of symbol footnotes stop growing after the 100th symbol footnote, at ten symbols. docutils repeats the symbol once more for every ten footnotes, so their text grew with the square of their number: 3 MB of symbol footnotes would have made terabytes of labels.
- `DirResolver` (also behind `--root` and the C API's `rstx_options_set_file_root`) reads only regular files, and no more than the input size limit leaves: a named pipe below the root made the parser wait forever. In the C API, `rstx_file_sink_write` fails with `RSTX_ERROR_TOO_LARGE` once a file is larger than the limit leaves.

- Parsing is about 10% faster: text without inline markup is not scanned for it, and standalone hyperlinks are looked for only in text that may have one.

### Fixed

- The limit `max_substitution_depth` is enforced; it was ignored. Substitution definitions that refer to each other and are given more than once, which docutils' check for circular definitions misses, expanded until the node limit was reached: 12 seconds and over a gigabyte of memory for a document of 120 bytes. Such expansions now end at the limit with an error.

- The contents of table cells have the spans of their columns instead of whole table lines, and those of CSV tables the spans of their fields instead of the whole directive.
- Finding the spans of inline nodes no longer takes time quadratic in the length of a paragraph, line block or parsed literal whose lines had tabs, or in the number of cells of a CSV table. Inline nodes in such blocks, and in the last column of tables, no longer get the span of an earlier occurrence of their text.
- The language server skips a change of a document when the next message is another change of it, waiting up to 10 ms for that. It parsed every change an editor sent, so on a document that takes long to parse it fell further and further behind while the user typed: 20 quick changes of a document that takes half a second to parse took 9.4 seconds, now 0.6.
- Finding references in the language server no longer takes time quadratic in the number of references: it looked through all nodes for the target of each one, which took 8 minutes for 50,000 references to a link, during which the server answered nothing else.
- The language server converts byte offsets to UTF-16 positions in constant time; counting from the start of the line for each position took time quadratic in the length of lines that are not ASCII, for clients that use UTF-16 (the default of the protocol).
- Finding the spans of inline nodes no longer takes time quadratic in the length of lines that are not ASCII: a paragraph of 200 lines, each with 3,300 unmatched `*` after a non-ASCII letter, took 29 seconds.
- Replacing substitution references no longer takes time quadratic in their number: a paragraph that used a nested substitution 8,000 times took 35 seconds.
- The transforms of the `class`, `contents` and `sectnum` directives, and the order in which the transforms of such directives run, no longer take time quadratic in the number of these directives.
- A chain of targets, each giving its names and ids to the next, no longer takes time quadratic in its length: 8,000 targets took a minute.
- `meta` directives no longer take time quadratic in their number.
- Checking where transitions are no longer takes time quadratic in their number.
- The HTML writer no longer takes time quadratic in the number of consecutive footnotes or citations.
- Simple tables no longer take time quadratic in their number: each copied the rest of the document's lines.
- Tables with many cells per line, such as 50 rows of 2,000 columns, are no longer cut off by the parser's step limit.
- Line blocks count against the nesting depth limit, each nested line block as a level. Indenting each line of a line block further than the last nested them without a limit, into a tree as deep as the block had lines, which crashed programs that walk the tree recursively (such as `serde` serialization with 2 MB of stack) with a stack overflow. Lines beyond the limit stay in the deepest block, with a warning.
- The nesting depth limit counts the nesting of documents that `include` parses separately (with a `parser` option) too: each of up to eight nested includes could nest as deeply as the limit allows.

## [0.1.0] - 2026-12-06

The first release. rstx is licensed under MIT OR Apache-2.0; code ported from docutils and tables generated from Unicode data are also under BSD-2-Clause and Unicode-3.0 (see `COPYRIGHT.md`).

### Added

- A reStructuredText parser that builds docutils' document tree: all body elements, all inline markup, all of docutils' standard directives and roles, and its standard transforms. Its output matches docutils' on docutils' own parser, directive and transform tests.
- Parser options for docutils' settings, including `language_code` (docutils' 29 languages), `smart_quotes`, `syntax_highlight` and resource limits. Defaults are safe for untrusted input: no files are read, `raw` is disabled, resources are bounded.
- Files for directives such as `include` come from a resolver the host supplies, or from a directory (`rstx::fs::DirResolver`).
- Writers: HTML5 like docutils' `html5_polyglot` writer (body or whole page, with a `safe` option on by default), JSON (a versioned format, see `docs/json.md`), Markdown (GitHub Flavored Markdown, CommonMark and MyST, see `docs/markdown.md`), plain text, and docutils' pseudo-XML.
- The convenience API: `rstx::to_html`, `to_markdown`, `to_text`, `to_json`, `convert` and the `Parser` builder; `serde` support behind a feature.
- The `rstx` command-line tool: `convert`, `tree` and `check`.
- The C library `librstx` with `rstx.h`: parsing, navigation, attributes, diagnostics, rendering and file readers; the header-only C++17 API `rstx.hpp`.
- The Python package `rstx` for Python 3.11 and later, pure Python over `librstx` with `ctypes`.
- The language server `rstx-lsp`: diagnostics, the outline, folding, go to definition, find references, hover and document links (see `docs/editors.md`).

[Unreleased]: https://github.com/eseifert/rstx/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/eseifert/rstx/releases/tag/v0.1.0
