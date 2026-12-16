# Using rstx-lsp in editors

`rstx-lsp` is a language server for reStructuredText. It speaks the Language Server Protocol over standard input and output, so any editor with an LSP client can use it. Install it with `cargo install rstx-lsp` (or from a release archive) so that `rstx-lsp` is on the `PATH`.

It offers:

- diagnostics: docutils' errors and warnings, and its infos as hints;
- the outline (document symbols): the document title and the sections;
- folding of sections, lists, literal blocks, tables, admonitions and other blocks;
- go to definition and hover for hyperlink references (`name_`, `` `phrase`_ ``), footnote and citation references (`[label]_`) and substitution references (`|name|`);
- find references: from a reference, a target, a section title, a footnote or a citation, the references to it;
- links: external URLs can be opened from the document;
- semantic tokens, for highlighting what the parser recognised: directive names (`macro`) and options (`property`), role names (`function`), references, targets, labels and substitution definitions (`variable`, with `declaration` where they are defined), inline literals (`string`), comments (`comment`) and field names (`property`); and in code blocks (`code-block`, `code`, `::` after `highlight`) and doctest blocks the tokens of rstx's lexer for the language (the most used languages, as rubricator builds them in by default), as `keyword`, `string`, `number`, `comment`, `operator`, `function`, `type`, `class`, `namespace`, `decorator`, `variable`, `property`, `macro` and `regexp` (Kate colours only some of these: functions, types, classes, namespaces, macros and comments);
- rename of labels: an explicit target's name where it is defined, in the hyperlink references and indirect targets of that document, and in the `:ref:` and `:numref:` cross-references of all documents (with the workspace index, those of the workspace too); names that need backquotes get them;
- formatting: section titles' adornments as long as their titles, no whitespace at the ends of lines and one line end at the end of the document (the editor's `trimTrailingWhitespace`, `insertFinalNewline` and `trimFinalNewlines` options are followed when they are `false`); the server refuses if the result would not parse to the same document;
- completion: directive names after `..`, the options of the directive being written, role names after `:`, labels in `` :ref:`...` `` and `` :numref:`...` ``, the workspace's documents in `` :doc:`...` ``, glossary terms in `` :term:`...` `` and substitution names after `|`; the names are those of the dialect and the document's language, in English too.

Directives such as `include` read files below the first workspace folder, and no others.

## Settings

The client may pass initialization options:

| Option | Meaning |
|---|---|
| `languageCode` | The documents' language, a BCP 47 tag such as `de` (default `en`): localised directive names and labels. |
| `tags` | Sphinx's tags (a list of names, such as `["html"]`) for `only` in the Sphinx dialect; without them the content of every `only` is shown. |
| `dialect` | `sphinx` (the default): docutils' directives and roles and a single-document subset of Sphinx's, and directives of other extensions are kept without an error; the first section stays a section, as in Sphinx (docutils makes a document's only top section its title); `docutils`: docutils' only. |
| `workspaceIndex` | Whether, in the Sphinx dialect, the server indexes the labels and titles of the `.rst` files below the workspace folder (default `true`; hidden directories and `_build` are left out), so that `:ref:` and `:doc:` to other documents resolve and go-to-definition leads there, as in a Sphinx project. The index follows the open documents as they change; other documents are re-checked when they change. |
| `defaultRole` | The role of interpreted text without one, such as `literal` or `py:obj` (Sphinx's `default_role`); docutils' `title-reference` by default. |
| `maxDiagnostics` | The most diagnostics shown for a document (default 1000; 0 shows all): the most severe ones, and then one that says how many more there are, which `rstx check` lists. |

## Docstrings

Besides the standard requests, the server answers `rstx/docstring` with a Python docstring as Markdown, for a client that shows hovers over Python code: the parameters are `docstring` (the text, as in the source or cleaned) and `style` (`auto`, the default, for the Google and NumPy conventions as Sphinx's napoleon converts them, `google`, `numpy` or `rest`); the result is `{"markdown": "..."}`. The docstring is read in the Sphinx dialect with the server's `languageCode` and `defaultRole`.

## Kate

In *Settings → Configure Kate → LSP Client → User Server Settings* (the LSP Client plugin must be enabled under *Plugins*), add for Kate 26.12 and later:

```json
{
    "servers": {
        "rst": {
            "servers": {
                "rstx": {
                    "command": ["rstx-lsp"],
                    "priority": 10,
                    "initializationOptions": {"languageCode": "en", "dialect": "sphinx"},
                    "url": "https://github.com/eseifert/rstx"
                },
                "esbonio": {"disabled": true}
            }
        }
    }
}
```

Since 26.12, Kate lists the servers of a language under `servers` and starts the one of highest `priority` (then by name), merging these settings into its defaults, which offer esbonio for reStructuredText: the priority puts rstx-lsp first, and disabling esbonio keeps Kate from falling back to it. Kate 26.08 and earlier take one server per language:

```json
{
    "servers": {
        "rst": {
            "command": ["rstx-lsp"],
            "highlightingModeRegex": "^reStructuredText$",
            "initializationOptions": {"languageCode": "en", "dialect": "sphinx"}
        }
    }
}
```

Open an `.rst` file: diagnostics appear in the *Diagnostics* tab, the outline in the *Symbols* view, and *Go to Definition* (F12 by default) follows references.

## Neovim (0.11 and later)

```lua
vim.lsp.config('rstx', {
  cmd = { 'rstx-lsp' },
  filetypes = { 'rst' },
  root_markers = { '.git' },
})
vim.lsp.enable('rstx')
```

## Helix

In `languages.toml`:

```toml
[language-server.rstx-lsp]
command = "rstx-lsp"

[[language]]
name = "rst"
language-servers = ["rstx-lsp"]
```

## Emacs (Eglot)

```elisp
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(rst-mode "rstx-lsp")))
```
