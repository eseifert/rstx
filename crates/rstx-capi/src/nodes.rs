// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Navigating a document: nodes are `(document, node id)` pairs.

use std::ffi::c_char;

use rstx::{Node, NodeId, NodeKind};

use crate::guard::{Error, guard};
use crate::{rstx_document, rstx_status};

/// The node id that stands for "no node" (for example the parent of the
/// root, or the first child of a node without children).
pub const RSTX_NO_NODE: u32 = u32::MAX;

/// The document of a handle.
///
/// # Safety
///
/// `doc` must be `NULL` or a live document handle.
unsafe fn document<'a>(doc: *const rstx_document) -> Result<&'a rstx::Document, Error> {
    // SAFETY: the caller guarantees a live handle (or NULL).
    unsafe { doc.as_ref() }
        .map(|d| &d.doc)
        .ok_or(Error::NullPointer)
}

/// Node `id` of `doc`.
fn node(doc: &rstx::Document, id: u32) -> Result<&Node, Error> {
    doc.get(NodeId::from_u32(id))
        .ok_or_else(|| Error::NotFound(format!("no node {id}")))
}

/// Writes `value` to the out-pointer `out`.
///
/// # Safety
///
/// `out` must be `NULL` or valid for writing.
pub(crate) unsafe fn write<T>(out: *mut T, value: T) -> Result<(), Error> {
    if out.is_null() {
        return Err(Error::NullPointer);
    }
    // SAFETY: non-NULL, and the caller guarantees it is writable.
    unsafe { out.write(value) };
    Ok(())
}

/// Writes the string `s` to the out-pointers `ptr` and `len`.
///
/// # Safety
///
/// `ptr` and `len` must be `NULL` or valid for writing.
pub(crate) unsafe fn write_str(
    s: &str,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> Result<(), Error> {
    // SAFETY: guaranteed by the caller.
    unsafe { write_bytes(s.as_bytes(), ptr, len) }
}

/// Writes the bytes `s` to the out-pointers `ptr` and `len`.
///
/// # Safety
///
/// `ptr` and `len` must be `NULL` or valid for writing.
pub(crate) unsafe fn write_bytes(
    s: &[u8],
    ptr: *mut *const c_char,
    len: *mut usize,
) -> Result<(), Error> {
    if ptr.is_null() || len.is_null() {
        return Err(Error::NullPointer);
    }
    // SAFETY: both are non-NULL and the caller guarantees they are
    // writable.
    unsafe {
        ptr.write(s.as_ptr().cast());
        len.write(s.len());
    }
    Ok(())
}

/// Stores the id of the document's root node in `*out` (always 0).
///
/// # Safety
///
/// `doc` must be a live document and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_root(
    doc: *const rstx_document,
    out: *mut u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = unsafe { document(doc) }?;
        // SAFETY: guaranteed by the caller.
        unsafe { write(out, doc.root().as_u32()) }
    })
}

/// Stores the source the document was parsed from (as UTF-8) in `*ptr` and
/// `*len`; spans are byte offsets into it.
///
/// # Safety
///
/// `doc` must be a live document and `ptr` and `len` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_source(
    doc: *const rstx_document,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = unsafe { document(doc) }?;
        // SAFETY: guaranteed by the caller.
        unsafe { write_str(doc.source(), ptr, len) }
    })
}

/// Stores the kind of node `id` in `*kind`: one of the `RSTX_NODE_*`
/// values (the order of docutils' node classes in `rstx::NodeKind`; new
/// kinds are only appended, so callers must accept kinds they do not
/// know).
///
/// # Safety
///
/// `doc` must be a live document and `kind` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_kind(
    doc: *const rstx_document,
    id: u32,
    kind: *mut i32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = unsafe { document(doc) }?;
        let kind_value = i32::from(node(doc, id)?.kind() as u16);
        // SAFETY: guaranteed by the caller.
        unsafe { write(kind, kind_value) }
    })
}

/// Stores the docutils name of node kind `kind` (such as `paragraph`, or
/// `#text` for text) in `*ptr` and `*len`. The string is static.
///
/// # Safety
///
/// `ptr` and `len` must be valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_kind_name(
    kind: i32,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        let name = usize::try_from(kind)
            .ok()
            .and_then(|k| NodeKind::ALL.get(k))
            .ok_or_else(|| Error::NotFound(format!("no node kind {kind}")))?
            .name();
        // SAFETY: guaranteed by the caller.
        unsafe { write_str(name, ptr, len) }
    })
}

/// A relative of a node.
fn related(
    doc: *const rstx_document,
    id: u32,
    out: *mut u32,
    f: impl FnOnce(&Node) -> Option<NodeId>,
) -> rstx_status {
    guard(|| {
        // SAFETY: the callers' callers guarantee a live document.
        let doc = unsafe { document(doc) }?;
        let related = f(node(doc, id)?).map_or(RSTX_NO_NODE, NodeId::as_u32);
        // SAFETY: the callers' callers guarantee `out` is writable.
        unsafe { write(out, related) }
    })
}

/// Stores the id of the parent of node `id` in `*out`, or `RSTX_NO_NODE`.
///
/// # Safety
///
/// `doc` must be a live document and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_parent(
    doc: *const rstx_document,
    id: u32,
    out: *mut u32,
) -> rstx_status {
    related(doc, id, out, Node::parent)
}

/// Stores the id of the first child of node `id` in `*out`, or
/// `RSTX_NO_NODE`.
///
/// # Safety
///
/// `doc` must be a live document and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_first_child(
    doc: *const rstx_document,
    id: u32,
    out: *mut u32,
) -> rstx_status {
    related(doc, id, out, Node::first_child)
}

/// Stores the id of the last child of node `id` in `*out`, or
/// `RSTX_NO_NODE`.
///
/// # Safety
///
/// `doc` must be a live document and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_last_child(
    doc: *const rstx_document,
    id: u32,
    out: *mut u32,
) -> rstx_status {
    related(doc, id, out, Node::last_child)
}

/// Stores the id of the next sibling of node `id` in `*out`, or
/// `RSTX_NO_NODE`.
///
/// # Safety
///
/// `doc` must be a live document and `out` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_next_sibling(
    doc: *const rstx_document,
    id: u32,
    out: *mut u32,
) -> rstx_status {
    related(doc, id, out, Node::next_sibling)
}

/// Stores the text of text node `id` in `*ptr` and `*len`. Fails with
/// `RSTX_ERROR_NOT_FOUND` for other nodes.
///
/// # Safety
///
/// `doc` must be a live document and `ptr` and `len` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_text(
    doc: *const rstx_document,
    id: u32,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = unsafe { document(doc) }?;
        let text = node(doc, id)?
            .text()
            .ok_or_else(|| Error::NotFound(format!("node {id} is not text")))?;
        // SAFETY: guaranteed by the caller.
        unsafe { write_str(text, ptr, len) }
    })
}

/// Stores the source span of node `id`: its byte offsets `*start` and
/// `*end` in the source, and the 1-based line and 0-based byte column of
/// its start. The children of an inline element have its span.
///
/// # Safety
///
/// `doc` must be a live document and the out-pointers valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_span(
    doc: *const rstx_document,
    id: u32,
    start: *mut usize,
    end: *mut usize,
    line: *mut usize,
    column: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = unsafe { document(doc) }?;
        let span = node(doc, id)?.span();
        let (l, c) = doc.line_col(span.start);
        // SAFETY: guaranteed by the caller.
        unsafe {
            write(start, span.start)?;
            write(end, span.end)?;
            write(line, l)?;
            write(column, c)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_ERROR_NOT_FOUND, RSTX_OK, rstx_document_free, rstx_parse};
    use std::ptr;

    fn text(ptr: *const c_char, len: usize) -> String {
        // SAFETY: the library guarantees `len` bytes at `ptr`.
        String::from_utf8(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }.to_vec())
            .unwrap()
    }

    #[test]
    fn walks_the_tree() {
        let src = "Hi *there*\n";
        let mut doc = ptr::null_mut();
        // SAFETY: valid arguments; the document is freed once at the end.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            let mut root = RSTX_NO_NODE;
            assert_eq!(rstx_document_root(doc, &raw mut root), RSTX_OK);
            let mut para = RSTX_NO_NODE;
            assert_eq!(rstx_node_first_child(doc, root, &raw mut para), RSTX_OK);
            let mut kind = -1;
            assert_eq!(rstx_node_kind(doc, para, &raw mut kind), RSTX_OK);
            let (mut p, mut n) = (ptr::null(), 0);
            assert_eq!(rstx_node_kind_name(kind, &raw mut p, &raw mut n), RSTX_OK);
            assert_eq!(text(p, n), "paragraph");
            let mut first = RSTX_NO_NODE;
            assert_eq!(rstx_node_first_child(doc, para, &raw mut first), RSTX_OK);
            assert_eq!(rstx_node_text(doc, first, &raw mut p, &raw mut n), RSTX_OK);
            assert_eq!(text(p, n), "Hi ");
            let mut emphasis = RSTX_NO_NODE;
            assert_eq!(
                rstx_node_next_sibling(doc, first, &raw mut emphasis),
                RSTX_OK
            );
            assert_eq!(
                rstx_node_text(doc, emphasis, &raw mut p, &raw mut n),
                RSTX_ERROR_NOT_FOUND
            );
            let mut parent = RSTX_NO_NODE;
            assert_eq!(rstx_node_parent(doc, emphasis, &raw mut parent), RSTX_OK);
            assert_eq!(parent, para);
            let mut none = 0;
            assert_eq!(rstx_node_parent(doc, root, &raw mut none), RSTX_OK);
            assert_eq!(none, RSTX_NO_NODE);
            let (mut s, mut e, mut l, mut c) = (0, 0, 0, 0);
            assert_eq!(
                rstx_node_span(doc, para, &raw mut s, &raw mut e, &raw mut l, &raw mut c),
                RSTX_OK
            );
            assert_eq!((s, e, l, c), (0, 10, 1, 0));
            assert_eq!(
                rstx_node_kind(doc, 12345, &raw mut kind),
                RSTX_ERROR_NOT_FOUND
            );
            rstx_document_free(doc);
        }
    }
}
