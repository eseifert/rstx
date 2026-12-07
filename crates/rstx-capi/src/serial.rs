// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bulk export of a document tree in one call: the binary format of
//! `docs/serialization.md`, or JSON.

use std::collections::HashMap;

use rstx::{AttrValue, Document, NodeId};

use crate::attrs::{
    RSTX_ATTR_BOOL, RSTX_ATTR_INT, RSTX_ATTR_LIST, RSTX_ATTR_NONE, RSTX_ATTR_STRING,
};
use crate::guard::{Error, guard};
use crate::render::{new_buffer, rstx_buffer};
use crate::{rstx_document, rstx_status};

/// A serialization format, for `rstx_document_serialize`.
pub type rstx_serial_format = i32;

/// The binary format of `docs/serialization.md`: flat little-endian arrays
/// of nodes, attributes and strings, for bindings that read the whole tree
/// at once.
pub const RSTX_SERIAL_BINARY: rstx_serial_format = 0;
/// The JSON of `docs/json.md` (the same as `rstx_render` with
/// `RSTX_FORMAT_JSON`).
pub const RSTX_SERIAL_JSON: rstx_serial_format = 1;

/// The version of the binary format, the `uint32_t` after its magic bytes.
/// A reader of one version reads every later one with the same number;
/// later versions of the library may append fields to the records (see the
/// record sizes in the header).
pub const RSTX_SERIAL_BINARY_VERSION: u32 = 1;

/// The magic bytes at the start of the binary format.
const MAGIC: &[u8; 8] = b"RSTXTREE";
/// "No record" in the node and string indexes of the binary format.
const NONE: u32 = u32::MAX;
/// The sizes of the header and the records, in bytes.
const HEADER_SIZE: u32 = 48;
const NODE_SIZE: u32 = 48;
const ATTR_SIZE: u32 = 16;

/// The attribute types of the binary format: the `RSTX_ATTR_*` values.
const ATTR_STRING: u32 = RSTX_ATTR_STRING.unsigned_abs();
const ATTR_LIST: u32 = RSTX_ATTR_LIST.unsigned_abs();
const ATTR_INT: u32 = RSTX_ATTR_INT.unsigned_abs();
const ATTR_BOOL: u32 = RSTX_ATTR_BOOL.unsigned_abs();
const ATTR_NONE: u32 = RSTX_ATTR_NONE.unsigned_abs();

fn too_large() -> Error {
    Error::TooLarge("the document is too large for the binary format (over 4 GiB)".to_owned())
}

/// `n` as a `u32` of the format.
fn u32_of(n: usize) -> Result<u32, Error> {
    u32::try_from(n).map_err(|_| too_large())
}

/// The strings of the format: each distinct string once.
#[derive(Default)]
struct Strings<'a> {
    index: HashMap<&'a str, u32>,
    /// `(offset, length)` of each string in `data`.
    table: Vec<[u32; 2]>,
    data: Vec<u8>,
}

impl<'a> Strings<'a> {
    fn add(&mut self, s: &'a str) -> Result<u32, Error> {
        if let Some(&i) = self.index.get(s) {
            return Ok(i);
        }
        let i = u32_of(self.table.len())?;
        self.table
            .push([u32_of(self.data.len())?, u32_of(s.len())?]);
        self.data.extend_from_slice(s.as_bytes());
        u32_of(self.data.len())?;
        self.index.insert(s, i);
        Ok(i)
    }
}

/// The nodes of the tree below `root` in document order (pre-order),
/// walked without recursion.
fn preorder(doc: &Document) -> Vec<NodeId> {
    let root = doc.root();
    let mut order = Vec::new();
    let mut next = Some(root);
    while let Some(id) = next {
        order.push(id);
        let Some(node) = doc.get(id) else { break };
        next = node.first_child();
        let mut up = id;
        while next.is_none() && up != root {
            let Some(n) = doc.get(up) else { break };
            next = n.next_sibling();
            match n.parent() {
                Some(parent) => up = parent,
                None => break,
            }
        }
    }
    order
}

/// The binary serialization of `doc` (`docs/serialization.md`).
pub(crate) fn binary(doc: &Document) -> Result<Vec<u8>, Error> {
    let order = preorder(doc);
    // The record index of each node id.
    let mut index = vec![NONE; doc.len()];
    for (i, id) in order.iter().enumerate() {
        if let Some(slot) = index.get_mut(id.as_u32() as usize) {
            *slot = u32_of(i)?;
        }
    }
    let record = |id: Option<NodeId>| {
        id.and_then(|id| index.get(id.as_u32() as usize).copied())
            .unwrap_or(NONE)
    };
    let mut strings = Strings::default();
    let mut nodes: Vec<[u32; 12]> = Vec::with_capacity(order.len());
    let mut attrs: Vec<[u32; 4]> = Vec::new();
    let mut items: Vec<u32> = Vec::new();
    for &id in &order {
        let Some(node) = doc.get(id) else { continue };
        let text = node.text().map(|t| strings.add(t)).transpose()?;
        let attr_start = u32_of(attrs.len())?;
        for attr in node.attrs() {
            let name = strings.add(&attr.name)?;
            let (kind, a, b) = match &attr.value {
                AttrValue::Str(s) => (ATTR_STRING, strings.add(s)?, 0),
                AttrValue::List(list) => {
                    let start = u32_of(items.len())?;
                    for item in list {
                        items.push(strings.add(item)?);
                    }
                    (ATTR_LIST, start, u32_of(list.len())?)
                }
                AttrValue::Int(n) => {
                    // Two's complement, low half first.
                    let bits = u64::from_ne_bytes(n.to_ne_bytes());
                    #[allow(clippy::cast_possible_truncation)]
                    let low = bits as u32;
                    #[allow(clippy::cast_possible_truncation)]
                    let high = (bits >> 32) as u32;
                    (ATTR_INT, low, high)
                }
                AttrValue::Bool(v) => (ATTR_BOOL, u32::from(*v), 0),
                // `AttrValue::None`, and types of later versions.
                _ => (ATTR_NONE, 0, 0),
            };
            attrs.push([name, kind, a, b]);
        }
        let span = node.span();
        let (line, column) = doc.line_col(span.start);
        nodes.push([
            id.as_u32(),
            u32::from(node.kind() as u16),
            record(node.parent()),
            record(node.first_child()),
            record(node.next_sibling()),
            text.unwrap_or(NONE),
            attr_start,
            u32_of(node.attrs().len())?,
            u32_of(span.start)?,
            u32_of(span.end)?,
            u32_of(line)?,
            u32_of(column)?,
        ]);
    }
    // The root's siblings and parent are outside the tree.
    if let Some(root) = nodes.first_mut() {
        root[2] = NONE;
        root[4] = NONE;
    }
    // docutils' `nametypes` and `nameids`: name, explicit, id.
    let mut names: Vec<[u32; 3]> = Vec::new();
    for target in doc.target_names() {
        let id = target.id.map(|id| strings.add(id)).transpose()?;
        names.push([
            strings.add(target.name)?,
            u32::from(target.explicit),
            id.unwrap_or(NONE),
        ]);
    }
    let header = [
        RSTX_SERIAL_BINARY_VERSION,
        HEADER_SIZE,
        NODE_SIZE,
        ATTR_SIZE,
        u32_of(nodes.len())?,
        u32_of(attrs.len())?,
        u32_of(items.len())?,
        u32_of(strings.table.len())?,
        u32_of(strings.data.len())?,
        u32_of(names.len())?,
    ];
    let size = HEADER_SIZE as usize
        + nodes.len() * NODE_SIZE as usize
        + attrs.len() * ATTR_SIZE as usize
        + items.len() * 4
        + names.len() * 12
        + strings.table.len() * 8
        + strings.data.len();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(MAGIC);
    let words = header
        .iter()
        .chain(nodes.iter().flatten())
        .chain(attrs.iter().flatten())
        .chain(&items)
        .chain(names.iter().flatten())
        .chain(strings.table.iter().flatten());
    for word in words {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&strings.data);
    Ok(out)
}

/// Serializes the tree of `doc` in `format` (`RSTX_SERIAL_BINARY` or
/// `RSTX_SERIAL_JSON`) and stores the new buffer in `*out`: the whole tree
/// in one call, for bindings for which a call per node is slow. Read the
/// bytes with `rstx_buffer_data`. The binary format is described in
/// `docs/serialization.md` of rstx's sources; it fails with
/// `RSTX_ERROR_TOO_LARGE` for a document whose source or strings exceed
/// 4 GiB.
///
/// # Safety
///
/// `doc` must be a live document and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_serialize(
    doc: *const rstx_document,
    format: rstx_serial_format,
    out: *mut *mut rstx_buffer,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
        let data = match format {
            RSTX_SERIAL_BINARY => binary(doc)?,
            RSTX_SERIAL_JSON => rstx::json::to_string(doc).into_bytes(),
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "unknown serialization format {format}"
                )));
            }
        };
        // SAFETY: guaranteed by the caller.
        unsafe { new_buffer(data, out) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_OK, rstx_buffer_data, rstx_buffer_free, rstx_document_free, rstx_parse};
    use std::ptr;

    fn word(data: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
    }

    /// A reader of the format as `docs/serialization.md` describes it.
    struct Reader<'a> {
        data: &'a [u8],
        nodes: usize,
        attrs: usize,
        items: usize,
        names: usize,
        name_count: usize,
        table: usize,
        strings: usize,
    }

    impl<'a> Reader<'a> {
        fn new(data: &'a [u8]) -> Self {
            assert_eq!(&data[..8], MAGIC);
            assert_eq!(word(data, 8), 1);
            let header = word(data, 12) as usize;
            let (node_size, attr_size) = (word(data, 16) as usize, word(data, 20) as usize);
            let (n, a, i, s) = (
                word(data, 24) as usize,
                word(data, 28) as usize,
                word(data, 32) as usize,
                word(data, 36) as usize,
            );
            let attrs = header + n * node_size;
            let name_count = word(data, 44) as usize;
            let items = attrs + a * attr_size;
            let names = items + i * 4;
            let table = names + name_count * 12;
            let strings = table + s * 8;
            assert_eq!(data.len(), strings + word(data, 40) as usize);
            Reader {
                data,
                nodes: header,
                attrs,
                items,
                names,
                name_count,
                table,
                strings,
            }
        }

        fn node(&self, i: u32) -> [u32; 12] {
            std::array::from_fn(|k| word(self.data, self.nodes + i as usize * 48 + k * 4))
        }

        fn names(&self) -> Vec<(&str, u32, Option<&str>)> {
            (0..self.name_count)
                .map(|k| {
                    let at = |f: usize| word(self.data, self.names + k * 12 + f * 4);
                    let id = (at(2) != NONE).then(|| self.string(at(2)));
                    (self.string(at(0)), at(1), id)
                })
                .collect()
        }

        fn string(&self, i: u32) -> &str {
            let entry = self.table + i as usize * 8;
            let (offset, len) = (word(self.data, entry), word(self.data, entry + 4));
            let start = self.strings + offset as usize;
            std::str::from_utf8(&self.data[start..start + len as usize]).unwrap()
        }

        fn attr(&self, i: u32) -> (String, String) {
            let at = |k: usize| word(self.data, self.attrs + i as usize * 16 + k * 4);
            let value = match at(1) {
                ATTR_STRING => self.string(at(2)).to_owned(),
                ATTR_LIST => (0..at(3))
                    .map(|k| self.string(word(self.data, self.items + (at(2) + k) as usize * 4)))
                    .collect::<Vec<_>>()
                    .join(","),
                ATTR_INT => (u64::from(at(2)) | u64::from(at(3)) << 32).to_string(),
                ATTR_BOOL => (at(2) == 1).to_string(),
                _ => "None".to_owned(),
            };
            (self.string(at(0)).to_owned(), value)
        }

        /// The tree in a pseudo-XML-like form, walked through the links.
        fn dump(&self, i: u32, depth: usize, out: &mut String) {
            let n = self.node(i);
            let indent = "  ".repeat(depth);
            if n[5] == NONE {
                let attrs: Vec<String> = (n[6]..n[6] + n[7])
                    .map(|a| {
                        let (k, v) = self.attr(a);
                        format!(" {k}={v}")
                    })
                    .collect();
                let name = rstx::NodeKind::ALL[n[1] as usize].name();
                out.push_str(&format!(
                    "{indent}<{name}{}> {}-{} {}:{}\n",
                    attrs.concat(),
                    n[8],
                    n[9],
                    n[10],
                    n[11]
                ));
            } else {
                out.push_str(&format!("{indent}{:?}\n", self.string(n[5])));
            }
            let mut child = n[3];
            while child != NONE {
                assert_eq!(self.node(child)[2], i);
                self.dump(child, depth + 1, out);
                child = self.node(child)[4];
            }
        }
    }

    fn serialize(src: &str, format: rstx_serial_format) -> Vec<u8> {
        let mut doc = ptr::null_mut();
        let mut buffer = ptr::null_mut();
        let (mut p, mut n) = (ptr::null(), 0);
        // SAFETY: valid arguments; the document and buffer are freed once.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(
                rstx_document_serialize(doc, format, &raw mut buffer),
                RSTX_OK
            );
            assert_eq!(rstx_buffer_data(buffer, &raw mut p, &raw mut n), RSTX_OK);
            let data = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
            rstx_buffer_free(buffer);
            rstx_document_free(doc);
            data
        }
    }

    #[test]
    fn binary_tree() {
        let src = "Title\n=====\n\nSome *text*.\n\n.. note:: Hi\n";
        let data = serialize(src, RSTX_SERIAL_BINARY);
        let reader = Reader::new(&data);
        let mut out = String::new();
        reader.dump(0, 0, &mut out);
        assert_eq!(
            out,
            "<document source=<string> names=title ids=title title=Title> 0-40 1:0\n\
             \x20 <title> 0-11 1:0\n\
             \x20   \"Title\"\n\
             \x20 <paragraph> 13-25 4:0\n\
             \x20   \"Some \"\n\
             \x20   <emphasis> 18-24 4:5\n\
             \x20     \"text\"\n\
             \x20   \".\"\n\
             \x20 <note> 27-39 6:0\n\
             \x20   <paragraph> 37-39 6:10\n\
             \x20     \"Hi\"\n"
        );
        assert_eq!(reader.names(), [("title", 0, Some("title"))]);
        // The root has no relatives outside the tree; ids are the C API's.
        let root = reader.node(0);
        assert_eq!((root[0], root[2], root[4]), (0, NONE, NONE));
    }

    #[test]
    fn target_names() {
        let src = ".. _a:\n\nSection\n=======\n\nText\n-----\n\n`Text`_\n\nText\n----\n";
        let data = serialize(src, RSTX_SERIAL_BINARY);
        let reader = Reader::new(&data);
        assert_eq!(
            reader.names(),
            [
                ("a", 1, Some("a")),
                ("section", 0, Some("section")),
                ("text", 0, None)
            ]
        );
    }

    #[test]
    fn attribute_types() {
        let src = ".. image:: a.png\n   :width: 10\n\n3. one\n";
        let data = serialize(src, RSTX_SERIAL_BINARY);
        let reader = Reader::new(&data);
        let mut out = String::new();
        reader.dump(0, 0, &mut out);
        assert!(out.contains("<image width=10 uri=a.png>"), "{out}");
        assert!(
            out.contains("<enumerated_list enumtype=arabic prefix= suffix=. start=3>"),
            "{out}"
        );
    }

    #[test]
    fn json_and_errors() {
        let json = serialize("Hi\n", RSTX_SERIAL_JSON);
        assert_eq!(json, rstx::to_json("Hi\n").unwrap().into_bytes());
        let mut buffer = ptr::null_mut();
        // SAFETY: NULL documents are reported, not read.
        let status = unsafe { rstx_document_serialize(ptr::null(), 0, &raw mut buffer) };
        assert_eq!(status, crate::RSTX_ERROR_NULL_POINTER);
    }
}
