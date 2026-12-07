# Markdown output

rstx writes documents as GitHub Flavored Markdown (GFM, the default), as plain CommonMark, or as MyST Markdown for Sphinx with `myst-parser` (`rstx::markdown`, `rstx convert --to markdown`, `--to commonmark` or `--to myst`). Markdown has no syntax for much of what reStructuredText can express. Where it has none, the writer uses HTML, which Markdown allows, or the closest Markdown, and reports a loss (`Markdown::losses`; `rstx::convert` turns them into warnings, the CLI prints them).

## Mapping

MyST is written like GFM except where the last column says otherwise (— means like GFM). It uses MyST's directive fences and roles where Markdown has no syntax, which keeps those elements as they are for Sphinx, and the `deflist` and `fieldlist` extensions of `myst-parser`, which a project must enable. Before every element that a reference in the document points to, MyST gets a `(id)=` label, so that `[text](#id)` links resolve.

| reStructuredText | GFM | CommonMark | MyST |
|---|---|---|---|
| Document title, section titles | `#` headings: the title is level 1, sections follow (from level 1 without a title); below level 6, a bold paragraph (loss) | same | — |
| Subtitle, rubric, topic and sidebar titles | Bold paragraph | same | Topics, sidebars and rubrics as `{topic}`, `{sidebar}`, `{rubric}`; a table of contents as `{contents}` |
| Bibliographic fields, field lists | `**Name:** value` paragraphs | same | Field lists in `fieldlist` syntax (`:name: body`) |
| Paragraphs | Paragraphs, with the source's line breaks | same | — |
| Bullet and enumerated lists | `-` and `1.` lists, tight if every item is a paragraph (with an optional nested list); letters and Roman numerals become numbers (loss); an HTML comment separates two lists of the same type | same | — |
| Definition lists | The term in bold (classifiers in italics), then the definition | same | `deflist` syntax (the term, then `: definition`) |
| Option lists | A list of the options in code spans and their descriptions | same | — |
| Literal and code blocks | Fenced code blocks with the language of `code` blocks; markup in parsed literals is lost (loss) | same | — |
| Doctest blocks | ```` ```pycon ```` blocks | same | — |
| Line blocks | Lines with backslash line breaks; nested ones indented with no-break spaces | same | `{line-block}` |
| Block quotes, attributions | `>` quotes, the attribution after an em dash | same | Epigraphs, highlights and pull quotes as directives; attributions after `--` |
| Admonitions | Alerts (`> [!NOTE]`, ...): `hint` becomes `TIP`, `attention` `IMPORTANT`, `danger` and `error` `CAUTION`; generic ones are quotes with a bold title | Quotes with a bold title | `{note}`, `{warning}`, ...; generic ones as `{admonition}` with the title |
| Sphinx's `seealso` | A quote with the bold title "See also" | — | `{seealso}` |
| Sphinx's version directives (`versionadded`, ...) | Their content, with the label ("Added in version 1.2: ") before it | — | `{versionadded}` and so on, with the version |
| Sphinx's `centered` | A bold paragraph | — | — |
| Directives of extensions the Sphinx subset does not know | A code block of their content | — | The directive with its argument, options and content |
| Roles of extensions the Sphinx subset does not know | Their text | same | The role with its text |
| Sphinx's object descriptions (`py:function`, `option`, ...) | The signature as a bold code span, then the content | same | — |
| Sphinx's `productionlist` | A code block; links to the productions are lost (loss) | same | — |
| Containers, compound paragraphs | Their content | same | `{container}` with its classes, `{compound}` |
| Sphinx's code blocks (`code-block`, and literal blocks after `highlight`) | Fenced code blocks with the language as info string (none for Sphinx's `default`) | — | — |
| Footnotes | Footnotes (`[^id]`) | Paragraphs starting with the label and an anchor; references link to them (loss) | Footnotes (`[^id]`) |
| Citations | Paragraphs starting with the label and an anchor; references link to them | same | — |
| Tables | Pipe tables, if they have one table group, at most one header row, no spanning cells and at most one paragraph per cell (else HTML, a loss); without a header row the header is empty | HTML (loss) | Pipe tables; else `{list-table}` (cells may hold any blocks), or for spanning cells `{eval-rst}` with the table's source |
| Images, figures | `![alt](uri)`; size and alignment are lost (loss); captions in italics | same | `{image}` and `{figure}` with all their options |
| Math | `$`…`$` and ```` ```math ```` | Code spans and ```` ```latex ```` blocks (loss) | The `{math}` role and directive |
| Comments | HTML comments | same | `%` comments |
| Raw HTML | As it is; other raw formats are left out (loss) | same | `{raw}` |
| System messages | Quotes with the message type, level and line | same | — |
| Emphasis, strong, title references | `*`, `**`, `*`; HTML if the content starts or ends with whitespace | same | — |
| Inline literals | Code spans | same | — |
| Subscript, superscript | `<sub>`, `<sup>` | same | `{sub}` and `{sup}` roles |
| References | Links; standalone URLs and email addresses become autolinks; internal references link to docutils' ids | same | — |
| Targets, substitution definitions, `meta`, and Sphinx's `index`, `toctree` and `tabularcolumns` | Left out (their text, for inline targets, is kept) | same | — |
| Header, footer | Paragraphs at the start and the end | same | — |

## Escaping

Text escapes the ASCII punctuation that could start markup (backslash, backtick, `*`, `_`, `[`, `]`, `<`, `>`, `&` and `#`, in GFM and MyST also `~` and `$`, in MyST `{` and `%`, in table cells `|`) with backslashes, and the start of a line that would start a block (`+`, `-`, `=`, `1.`). `scripts/check_markdown.py` checks the escaping: it renders the CommonMark of every test document with `cmark` and compares the special characters in its text with rstx's HTML.

## Limits

- Links to sections use docutils' ids, which Markdown renderers do not give their headings unless they happen to make the same ones.
- Classes, ids and names of elements are lost; there is no attribute syntax in GFM or CommonMark. MyST keeps the classes of the elements it writes as directives.
- MyST output is checked against rstx's own expectations, not yet with `myst-parser`.
