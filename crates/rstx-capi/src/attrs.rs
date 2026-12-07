// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The attributes of a node, by index: names, types and values.

use std::ffi::c_char;

use rstx::{AttrValue, NodeId};

use crate::guard::{Error, guard};
use crate::nodes::{write, write_str};
use crate::{rstx_document, rstx_status};

/// An attribute type, as `rstx_node_attr` reports it.
pub type rstx_attr_type = i32;

/// A string (`rstx_node_attr_string`).
pub const RSTX_ATTR_STRING: rstx_attr_type = 0;
/// A list of strings, such as `ids` or `classes`
/// (`rstx_node_attr_list_len`, `rstx_node_attr_list_item`).
pub const RSTX_ATTR_LIST: rstx_attr_type = 1;
/// An integer (`rstx_node_attr_int`).
pub const RSTX_ATTR_INT: rstx_attr_type = 2;
/// A boolean, 0 or 1 (`rstx_node_attr_int`).
pub const RSTX_ATTR_BOOL: rstx_attr_type = 3;
/// No value (Python's `None`, as Sphinx gives the `label` of an equation
/// without one).
pub const RSTX_ATTR_NONE: rstx_attr_type = 4;

/// The attribute at `index` of node `id`.
///
/// # Safety
///
/// `doc` must be `NULL` or a live document handle.
unsafe fn attr<'a>(
    doc: *const rstx_document,
    id: u32,
    index: usize,
) -> Result<&'a rstx::Attr, Error> {
    // SAFETY: the caller guarantees a live handle (or NULL).
    let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
    let node = doc
        .get(NodeId::from_u32(id))
        .ok_or_else(|| Error::NotFound(format!("no node {id}")))?;
    node.attrs()
        .get(index)
        .ok_or_else(|| Error::NotFound(format!("node {id} has no attribute {index}")))
}

/// Stores the number of attributes of node `id` in `*count`. Empty lists
/// count; the order is the order they were set.
///
/// # Safety
///
/// `doc` must be a live document and `count` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr_count(
    doc: *const rstx_document,
    id: u32,
    count: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
        let node = doc
            .get(NodeId::from_u32(id))
            .ok_or_else(|| Error::NotFound(format!("no node {id}")))?;
        // SAFETY: guaranteed by the caller.
        unsafe { write(count, node.attrs().len()) }
    })
}

/// Stores the name of the attribute at `index` of node `id` in `*name` and
/// `*name_len`, and its type (`RSTX_ATTR_*`) in `*type`.
///
/// # Safety
///
/// `doc` must be a live document and the out-pointers valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr(
    doc: *const rstx_document,
    id: u32,
    index: usize,
    name: *mut *const c_char,
    name_len: *mut usize,
    r#type: *mut rstx_attr_type,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let attr = unsafe { attr(doc, id, index) }?;
        let kind = match attr.value {
            AttrValue::Str(_) => RSTX_ATTR_STRING,
            AttrValue::List(_) => RSTX_ATTR_LIST,
            AttrValue::Int(_) => RSTX_ATTR_INT,
            AttrValue::None => RSTX_ATTR_NONE,
            _ => RSTX_ATTR_BOOL,
        };
        // SAFETY: guaranteed by the caller.
        unsafe {
            write_str(&attr.name, name, name_len)?;
            write(r#type, kind)
        }
    })
}

/// Stores the index of the attribute named `name` (`name_len` bytes) of
/// node `id` in `*index`; fails with `RSTX_ERROR_NOT_FOUND` if the node has
/// no such attribute.
///
/// # Safety
///
/// `doc` must be a live document, `name` must point to `name_len` readable
/// bytes, and `index` must be valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr_find(
    doc: *const rstx_document,
    id: u32,
    name: *const c_char,
    name_len: usize,
    index: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?;
        let node = doc
            .get(NodeId::from_u32(id))
            .ok_or_else(|| Error::NotFound(format!("no node {id}")))?;
        let i = node
            .attrs()
            .iter()
            .position(|a| a.name == name)
            .ok_or_else(|| Error::NotFound(format!("node {id} has no attribute {name}")))?;
        // SAFETY: guaranteed by the caller.
        unsafe { write(index, i) }
    })
}

/// Stores the value of the string attribute at `index` of node `id` in
/// `*ptr` and `*len`. Fails with `RSTX_ERROR_INVALID_ARGUMENT` for other
/// types.
///
/// # Safety
///
/// `doc` must be a live document and the out-pointers valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr_string(
    doc: *const rstx_document,
    id: u32,
    index: usize,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        match &unsafe { attr(doc, id, index) }?.value {
            // SAFETY: guaranteed by the caller.
            AttrValue::Str(s) => unsafe { write_str(s, ptr, len) },
            _ => Err(Error::InvalidArgument(format!(
                "attribute {index} is not a string"
            ))),
        }
    })
}

/// Stores the value of the integer or boolean attribute at `index` of node
/// `id` in `*value`. Fails with `RSTX_ERROR_INVALID_ARGUMENT` for other
/// types.
///
/// # Safety
///
/// `doc` must be a live document and `value` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr_int(
    doc: *const rstx_document,
    id: u32,
    index: usize,
    value: *mut i64,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let number = match &unsafe { attr(doc, id, index) }?.value {
            AttrValue::Int(n) => *n,
            AttrValue::Bool(b) => i64::from(*b),
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "attribute {index} is not a number"
                )));
            }
        };
        // SAFETY: guaranteed by the caller.
        unsafe { write(value, number) }
    })
}

/// The list value of an attribute.
///
/// # Safety
///
/// `doc` must be `NULL` or a live document handle.
unsafe fn list<'a>(
    doc: *const rstx_document,
    id: u32,
    index: usize,
) -> Result<&'a [String], Error> {
    // SAFETY: guaranteed by the caller.
    match &unsafe { attr(doc, id, index) }?.value {
        AttrValue::List(items) => Ok(items),
        _ => Err(Error::InvalidArgument(format!(
            "attribute {index} is not a list"
        ))),
    }
}

/// Stores the number of items of the list attribute at `index` of node `id`
/// in `*len`. Fails with `RSTX_ERROR_INVALID_ARGUMENT` for other types.
///
/// # Safety
///
/// `doc` must be a live document and `len` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr_list_len(
    doc: *const rstx_document,
    id: u32,
    index: usize,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let items = unsafe { list(doc, id, index) }?;
        // SAFETY: guaranteed by the caller.
        unsafe { write(len, items.len()) }
    })
}

/// Stores item `item` of the list attribute at `index` of node `id` in
/// `*ptr` and `*len`.
///
/// # Safety
///
/// `doc` must be a live document and the out-pointers valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_node_attr_list_item(
    doc: *const rstx_document,
    id: u32,
    index: usize,
    item: usize,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let items = unsafe { list(doc, id, index) }?;
        let value = items
            .get(item)
            .ok_or_else(|| Error::NotFound(format!("attribute {index} has no item {item}")))?;
        // SAFETY: guaranteed by the caller.
        unsafe { write_str(value, ptr, len) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        RSTX_ERROR_INVALID_ARGUMENT, RSTX_ERROR_NOT_FOUND, RSTX_OK, rstx_document_free, rstx_parse,
    };
    use std::ptr;

    fn text(ptr: *const c_char, len: usize) -> String {
        // SAFETY: the library guarantees `len` bytes at `ptr`.
        String::from_utf8(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }.to_vec())
            .unwrap()
    }

    #[test]
    fn attributes() {
        let src = ".. _target:\n\nPara\n\n#. one\n";
        let mut doc = ptr::null_mut();
        // SAFETY: valid arguments; the document is freed once at the end.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            // The paragraph after the target.
            let mut root = 0;
            crate::rstx_document_root(doc, &raw mut root);
            let mut target = 0;
            crate::rstx_node_first_child(doc, root, &raw mut target);
            let mut para = 0;
            crate::rstx_node_next_sibling(doc, target, &raw mut para);
            let name = "ids";
            let mut index = 0;
            assert_eq!(
                rstx_node_attr_find(doc, para, name.as_ptr().cast(), name.len(), &raw mut index),
                RSTX_OK
            );
            let (mut p, mut n, mut kind) = (ptr::null(), 0, -1);
            assert_eq!(
                rstx_node_attr(doc, para, index, &raw mut p, &raw mut n, &raw mut kind),
                RSTX_OK
            );
            assert_eq!((text(p, n).as_str(), kind), ("ids", RSTX_ATTR_LIST));
            let mut len = 0;
            assert_eq!(
                rstx_node_attr_list_len(doc, para, index, &raw mut len),
                RSTX_OK
            );
            assert_eq!(len, 1);
            assert_eq!(
                rstx_node_attr_list_item(doc, para, index, 0, &raw mut p, &raw mut n),
                RSTX_OK
            );
            assert_eq!(text(p, n), "target");
            assert_eq!(
                rstx_node_attr_list_item(doc, para, index, 1, &raw mut p, &raw mut n),
                RSTX_ERROR_NOT_FOUND
            );
            assert_eq!(
                rstx_node_attr_string(doc, para, index, &raw mut p, &raw mut n),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            let missing = "refuri";
            assert_eq!(
                rstx_node_attr_find(
                    doc,
                    para,
                    missing.as_ptr().cast(),
                    missing.len(),
                    &raw mut index
                ),
                RSTX_ERROR_NOT_FOUND
            );
            // The enumerated list has a string `enumtype`.
            let mut list = 0;
            crate::rstx_node_next_sibling(doc, para, &raw mut list);
            let name = "enumtype";
            assert_eq!(
                rstx_node_attr_find(doc, list, name.as_ptr().cast(), name.len(), &raw mut index),
                RSTX_OK
            );
            assert_eq!(
                rstx_node_attr_string(doc, list, index, &raw mut p, &raw mut n),
                RSTX_OK
            );
            assert_eq!(text(p, n), "arabic");
            let mut count = 0;
            assert_eq!(rstx_node_attr_count(doc, list, &raw mut count), RSTX_OK);
            assert!(count >= 3);
            rstx_document_free(doc);
        }
    }
}
