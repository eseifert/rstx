# The JSON format of rstx documents

rstx writes a document tree as JSON (`rstx::json`, `rstx convert --to json`, and `serde` serialization of `Document` with the crate feature `serde`). The format is meant for programs in languages without bindings: it holds the whole tree that the parser and transforms produced, with the source location of every node, and the problems found.

The format is versioned. Version 1 is described here. A later release may add keys and node types without changing the version; a change that breaks readers of version 1 gets a new version, which only a major release of rstx brings: every 1.x release writes version 1. The node types and attributes inside are docutils' and Sphinx's, and follow them in minor releases ([what is stable](design.md#what-is-stable)).

## The document

The output is one object:

```json
{"schema_version":1,"document":{...},"diagnostics":[...]}
```

| Key | Value |
|---|---|
| `schema_version` | `1` |
| `document` | The root node, of type `document` |
| `diagnostics` | Every problem found, in the order found, as objects described below; also those below the report level, which the tree leaves out |

## Nodes

A node is an object with these keys, in this order:

| Key | Value |
|---|---|
| `type` | The docutils element name, such as `paragraph` or `bullet_list`, or `#text` for text |
| `span` | `[start, end]`: the byte offsets (UTF-8) of the node's source in the input. The children of an inline element have its span; text and elements that the transforms made (such as the contents of a substitution) have the span of their source, and inline text that cannot be found in the source (for example after tabs were expanded) the span of its block |
| `text` | Text nodes only: the text |
| `attributes` | An object with the node's attributes, sorted by name; left out if there are none |
| `pending` | `pending` nodes only: the transform they wait for (see below) |
| `children` | The child nodes; left out if there are none |

Element names and attributes are docutils' (see the [Docutils Document Tree](https://docutils.sourceforge.io/docs/ref/doctree.html)), so the tree is the one docutils' parser builds; in the Sphinx dialect, it also has Sphinx's node types (such as `desc` and `pending_xref`). Attribute values are strings, arrays of strings (`ids`, `names`, `classes`, `backrefs`, `dupnames` and others), integers, booleans, or `null` (Python's `None`, which the Sphinx subset gives some attributes); empty arrays are left out. Readers must accept node types and attributes they do not know.

A `pending` value is an object with `transform`, docutils' name of the transform (such as `docutils.transforms.parts.Contents`), and `details`, an object whose values are `null`, strings, integers or arrays of strings. Pending nodes remain only when the transforms do not run.

## Diagnostics

| Key | Value |
|---|---|
| `level` | docutils' level: 0 debug, 1 info, 2 warning, 3 error, 4 severe |
| `type` | The level's name: `DEBUG`, `INFO`, `WARNING`, `ERROR` or `SEVERE` |
| `message` | The message |
| `span` | `[start, end]`: the byte offsets of the source the problem is about |
| `line` | The line number docutils reports; left out if there is none |
| `source` | The file the line is in, if not the document itself (a file the `include` directive inserted); left out otherwise |

## Strings

Strings are escaped as `serde_json` escapes them: `"`, `\`, and the control characters below U+0020 (`\b`, `\t`, `\n`, `\f` and `\r`, the others as `\u00XX` with lowercase hex digits). Other characters are written as they are, in UTF-8. There is no whitespace between tokens.
