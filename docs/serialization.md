# The binary format of rstx documents

`rstx_document_serialize(doc, RSTX_SERIAL_BINARY, &buffer)` exports the whole tree of a document in one call, as flat arrays that a binding reads without a call per node: the Python package decodes it with `struct` and builds its nodes from it, and the Go and Java packages copy it into nodes of their languages. `RSTX_SERIAL_JSON` gives the same tree as JSON instead (see [json.md](json.md)).

The tree is the one the C API's node functions walk: the nodes below the root, with the same kinds, attributes, text and spans. With it come the names of the document's targets, docutils' `nameids` and `nametypes`. Diagnostics and the source are not part of it (`rstx_document_diagnostic`, `rstx_document_source`), nor are the details of `pending` nodes (the JSON has them).

## Versions

The format is versioned. Version 1 is described here. Later versions of the library may append fields to the node and attribute records and add sections after the string data without changing the version: readers step through the records by the sizes given in the header, ignore what follows the fields they know, and take the sections' offsets from the header's counts. A change that breaks readers of version 1 gets a new version, which only a major release of rstx brings (every 1.x release writes version 1), and readers refuse versions they do not know. The node kinds and attributes inside are docutils' and Sphinx's, and follow them in minor releases ([what is stable](design.md#what-is-stable)).

## Layout

All integers are unsigned 32-bit little-endian (`uint32_t`) unless said otherwise. Byte offsets and lengths are at most 2^32 − 1: `rstx_document_serialize` fails with `RSTX_ERROR_TOO_LARGE` for larger documents. "None" is `0xFFFFFFFF` in the fields that refer to a node or a string.

The buffer consists of these parts, one after the other, with no padding:

| Part | Size in bytes |
|---|---|
| Header | `header_size` |
| Nodes | `node_count × node_size` |
| Attributes | `attr_count × attr_size` |
| List items | `list_item_count × 4` |
| Names | `name_count × 12` |
| String table | `string_count × 8` |
| String data | `string_bytes` |

### Header

| Offset | Field | Value |
|---|---|---|
| 0 | magic | The 8 bytes `RSTXTREE` |
| 8 | `version` | `1` (`RSTX_SERIAL_BINARY_VERSION`) |
| 12 | `header_size` | `48` in version 1 |
| 16 | `node_size` | `48` in version 1 |
| 20 | `attr_size` | `16` in version 1 |
| 24 | `node_count` | The number of nodes |
| 28 | `attr_count` | The number of attributes of all nodes |
| 32 | `list_item_count` | The number of items of all list attributes |
| 36 | `string_count` | The number of strings |
| 40 | `string_bytes` | The size of the string data |
| 44 | `name_count` | The number of names |

### Nodes

The nodes in document order (pre-order): the root first, every node before its children, and children in order. A node's *index* is its position in this array; the links between nodes are indexes.

| Offset | Field | Value |
|---|---|---|
| 0 | `id` | The node's id in the C API (`rstx_node_*` functions); the root's is 0 |
| 4 | `kind` | An `RSTX_NODE_*` value; readers must accept kinds they do not know |
| 8 | `parent` | The index of the parent, or none for the root |
| 12 | `first_child` | The index of the first child, or none |
| 16 | `next_sibling` | The index of the next sibling, or none |
| 20 | `text` | Text nodes (`RSTX_NODE_TEXT`): the index of their text in the string table; none for elements |
| 24 | `attr_start` | The index of the node's first attribute |
| 28 | `attr_count` | The number of its attributes, which follow each other |
| 32 | `span_start` | The byte offset of the start of the node's source (as `rstx_node_span`) |
| 36 | `span_end` | The byte offset of its end |
| 40 | `line` | The 1-based line of `span_start` |
| 44 | `column` | The 0-based byte column of `span_start` |

### Attributes

A node's attributes in the order they were set, as `rstx_node_attr` lists them (empty lists included).

| Offset | Field | Value |
|---|---|---|
| 0 | `name` | The index of the name in the string table |
| 4 | `type` | An `RSTX_ATTR_*` value; readers must skip types they do not know |
| 8 | `a` | See below |
| 12 | `b` | See below |

| Type | `a` | `b` |
|---|---|---|
| `RSTX_ATTR_STRING` (0) | The index of the string | 0 |
| `RSTX_ATTR_LIST` (1) | The index of the first item in the list items | The number of items |
| `RSTX_ATTR_INT` (2) | The low 32 bits of the signed 64-bit value (two's complement) | The high 32 bits |
| `RSTX_ATTR_BOOL` (3) | 0 or 1 | 0 |
| `RSTX_ATTR_NONE` (4) | 0 | 0 |

### List items

Each item is the index of a string in the string table. The items of a list follow each other.

### Names

The names of the document's targets, sorted by their bytes, as docutils' `document.nameids` and `document.nametypes` hold them: names of explicit targets (`.. _name:`, footnotes, citations) and implicit ones (section titles), normalised (lowercase, whitespace collapsed).

| Offset | Field | Value |
|---|---|---|
| 0 | `name` | The index of the name in the string table |
| 4 | `explicit` | 1 for the name of an explicit target, 0 for an implicit one |
| 8 | `id` | The index of the id of the element it names in the string table, or none if several elements have the name |

### Strings

The string table has one entry per string, two integers: the byte offset of the string in the string data and its length. The strings are UTF-8 and are not NUL-terminated. Each distinct string appears once, so equal strings (attribute names, for example) have the same index, and a reader can decode each string once.
