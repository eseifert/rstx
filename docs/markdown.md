# Markdown output

rstx writes documents as GitHub Flavored Markdown (GFM, the default) or as plain CommonMark (`rstx::markdown`, `rstx convert --to markdown` or `--to commonmark`). Markdown has no syntax for much of what reStructuredText can express. Where it has none, the writer uses HTML, which Markdown allows, or the closest Markdown, and reports a loss (`Markdown::losses`; `rstx::convert` turns them into warnings, the CLI prints them).

## Mapping

| reStructuredText | GFM | CommonMark |
|---|---|---|
| Document title, section titles | `#` headings: the title is level 1, sections follow (from level 1 without a title); below level 6, a bold paragraph (loss) | same |
| Subtitle, rubric, topic and sidebar titles | Bold paragraph | same |
| Bibliographic fields, field lists | `**Name:** value` paragraphs | same |
| Paragraphs | Paragraphs, with the source's line breaks | same |
| Bullet and enumerated lists | `-` and `1.` lists, tight if every item is a paragraph (with an optional nested list); letters and Roman numerals become numbers (loss); an HTML comment separates two lists of the same type | same |
| Definition lists | The term in bold (classifiers in italics), then the definition | same |
| Option lists | A list of the options in code spans and their descriptions | same |
| Literal and code blocks | Fenced code blocks with the language of `code` blocks; markup in parsed literals is lost (loss) | same |
| Doctest blocks | ```` ```pycon ```` blocks | same |
| Line blocks | Lines with backslash line breaks; nested ones indented with no-break spaces | same |
| Block quotes, attributions | `>` quotes, the attribution after an em dash | same |
| Admonitions | Alerts (`> [!NOTE]`, ...): `hint` becomes `TIP`, `attention` `IMPORTANT`, `danger` and `error` `CAUTION`; generic ones are quotes with a bold title | Quotes with a bold title |
| Footnotes | Footnotes (`[^id]`) | Paragraphs starting with the label and an anchor; references link to them (loss) |
| Citations | Paragraphs starting with the label and an anchor; references link to them | same |
| Tables | Pipe tables, if they have one table group, at most one header row, no spanning cells and at most one paragraph per cell (else HTML, a loss); without a header row the header is empty | HTML (loss) |
| Images, figures | `![alt](uri)`; size and alignment are lost (loss); captions in italics | same |
| Math | `$`…`$` and ```` ```math ```` | Code spans and ```` ```latex ```` blocks (loss) |
| Comments | HTML comments | same |
| Raw HTML | As it is; other raw formats are left out (loss) | same |
| System messages | Quotes with the message type, level and line | same |
| Emphasis, strong, title references | `*`, `**`, `*`; HTML if the content starts or ends with whitespace | same |
| Inline literals | Code spans | same |
| Subscript, superscript | `<sub>`, `<sup>` | same |
| References | Links; standalone URLs and email addresses become autolinks; internal references link to docutils' ids | same |
| Targets, substitution definitions, `meta` | Left out (their text, for inline targets, is kept) | same |
| Header, footer | Paragraphs at the start and the end | same |

## Escaping

Text escapes the ASCII punctuation that could start markup (backslash, backtick, `*`, `_`, `[`, `]`, `<`, `>`, `&` and `#`, in GFM also `~` and `$`, in table cells `|`) with backslashes, and the start of a line that would start a block (`+`, `-`, `=`, `1.`). `scripts/check_markdown.py` checks the escaping: it renders the CommonMark of every test document with `cmark` and compares the special characters in its text with rstx's HTML.

## Limits

- Links to sections use docutils' ids, which Markdown renderers do not give their headings unless they happen to make the same ones.
- Classes, ids and names of elements are lost; there is no attribute syntax in GFM or CommonMark.
