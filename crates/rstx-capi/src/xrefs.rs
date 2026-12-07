// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cross-references that the document cannot resolve itself: a host
//! callback resolves them (in the Sphinx subset).

use std::ffi::{c_char, c_void};

use rstx::{Xref, XrefRequest, XrefResolver};

use crate::guard::{Error, guard};
use crate::{rstx_options, rstx_status};

/// Where a cross-reference resolver writes what it found:
/// `rstx_xref_sink_set_uri` and `rstx_xref_sink_set_title`.
pub struct rstx_xref_sink {
    uri: Option<String>,
    title: Option<String>,
}

/// The result of a cross-reference resolver.
pub type rstx_xref_result = i32;

/// The resolver does not know the target.
pub const RSTX_XREF_NOT_FOUND: rstx_xref_result = 0;
/// The resolver set the target's URI (and maybe a title) in the sink.
pub const RSTX_XREF_FOUND: rstx_xref_result = 1;

/// A cross-reference resolver: where the reference of type `kind` (such as
/// `ref` or `func`) in `domain` (such as `std` or `py`; empty for `any`) to
/// `target` leads. `title` is the title written with the reference, or
/// `NULL` (with length 0) if there is none; all strings are UTF-8 and not
/// NUL-terminated. It sets the URI with `rstx_xref_sink_set_uri` (and a
/// title to show instead of the target with `rstx_xref_sink_set_title`)
/// and returns `RSTX_XREF_FOUND`, or returns `RSTX_XREF_NOT_FOUND`. It is
/// called on the thread that called `rstx_parse`, during the call, and
/// must not unwind (throw C++ exceptions) into the library.
pub type rstx_xref_resolver = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        domain: *const c_char,
        domain_len: usize,
        kind: *const c_char,
        kind_len: usize,
        target: *const c_char,
        target_len: usize,
        title: *const c_char,
        title_len: usize,
        sink: *mut rstx_xref_sink,
    ) -> rstx_xref_result,
>;

/// The type of the callback, without `Option`.
type Callback = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    usize,
    *const c_char,
    usize,
    *const c_char,
    usize,
    *const c_char,
    usize,
    *mut rstx_xref_sink,
) -> i32;

/// A host's resolver and its user data.
pub(crate) struct Resolver(Callback, *mut c_void);

impl XrefResolver for Resolver {
    fn resolve(&self, request: &XrefRequest<'_>) -> Option<Xref> {
        let mut sink = rstx_xref_sink {
            uri: None,
            title: None,
        };
        let (title, title_len) = request
            .title
            .map_or((std::ptr::null(), 0), |t| (t.as_ptr().cast(), t.len()));
        let Resolver(callback, user_data) = *self;
        // SAFETY: the host guaranteed, when it set the resolver, that it can
        // be called with its user data and these arguments, which are valid
        // for the duration of the call.
        let result = unsafe {
            callback(
                user_data,
                request.domain.as_ptr().cast(),
                request.domain.len(),
                request.kind.as_ptr().cast(),
                request.kind.len(),
                request.target.as_ptr().cast(),
                request.target.len(),
                title,
                title_len,
                &raw mut sink,
            )
        };
        if result != RSTX_XREF_FOUND {
            return None;
        }
        let mut xref = Xref::new(sink.uri?);
        xref.title = sink.title;
        Some(xref)
    }
}

/// Lets `resolver`, which receives `user_data` first, resolve the
/// cross-references the document cannot resolve itself (in the Sphinx
/// dialect, `RSTX_OPT_DIALECT`). `NULL` removes the resolver.
///
/// # Safety
///
/// `options` must be live options; `resolver` must be `NULL` or callable
/// with `user_data` for as long as documents are parsed with these options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_set_xref_resolver(
    options: *mut rstx_options,
    resolver: rstx_xref_resolver,
    user_data: *mut c_void,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_mut() }.ok_or(Error::NullPointer)?;
        options.xrefs = resolver.map(|r| Resolver(r, user_data));
        Ok(())
    })
}

/// Sets the URI (`len` bytes of UTF-8) a cross-reference leads to. Call it
/// from a resolver before it returns `RSTX_XREF_FOUND`.
///
/// # Safety
///
/// `sink` must be the sink the resolver was called with, and `uri` must
/// point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_xref_sink_set_uri(
    sink: *mut rstx_xref_sink,
    uri: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let sink = unsafe { sink.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        sink.uri = Some(unsafe { crate::str_arg(uri, len) }?.to_owned());
        Ok(())
    })
}

/// Sets the text (`len` bytes of UTF-8) a cross-reference without a title
/// of its own shows, such as the title of the section it refers to.
///
/// # Safety
///
/// `sink` must be the sink the resolver was called with, and `title` must
/// point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_xref_sink_set_title(
    sink: *mut rstx_xref_sink,
    title: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let sink = unsafe { sink.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        sink.title = Some(unsafe { crate::str_arg(title, len) }?.to_owned());
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        RSTX_DIALECT_SPHINX, RSTX_OK, RSTX_OPT_DIALECT, rstx_document_free, rstx_options_free,
        rstx_options_new, rstx_options_set_int, rstx_parse,
    };
    use std::ptr;

    /// Resolves `:ref:` to `elsewhere`, counting its calls.
    unsafe extern "C" fn resolver(
        user_data: *mut c_void,
        _domain: *const c_char,
        _domain_len: usize,
        kind: *const c_char,
        kind_len: usize,
        target: *const c_char,
        target_len: usize,
        title: *const c_char,
        _title_len: usize,
        sink: *mut rstx_xref_sink,
    ) -> rstx_xref_result {
        // SAFETY: the library passes the lengths of the strings, and the
        // user data is the counter the test set.
        unsafe {
            *user_data.cast::<u32>() += 1;
            assert!(title.is_null());
            let kind = std::slice::from_raw_parts(kind.cast::<u8>(), kind_len);
            let target = std::slice::from_raw_parts(target.cast::<u8>(), target_len);
            if kind != b"ref" || target != b"elsewhere" {
                return RSTX_XREF_NOT_FOUND;
            }
            let uri = "other.html#elsewhere";
            rstx_xref_sink_set_uri(sink, uri.as_ptr().cast(), uri.len());
            let title = "Elsewhere";
            rstx_xref_sink_set_title(sink, title.as_ptr().cast(), title.len());
            RSTX_XREF_FOUND
        }
    }

    #[test]
    fn resolves_references_through_the_host() {
        let src = ":ref:`elsewhere` and :ref:`missing`\n";
        let mut calls = 0u32;
        let (mut options, mut doc) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; the counter outlives the parse; every
        // handle is freed once.
        unsafe {
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_DIALECT, RSTX_DIALECT_SPHINX),
                RSTX_OK
            );
            let user_data = (&raw mut calls).cast::<c_void>();
            assert_eq!(
                rstx_options_set_xref_resolver(options, Some(resolver), user_data),
                RSTX_OK
            );
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), options, &raw mut doc),
                RSTX_OK
            );
            let tree = rstx::pseudoxml::to_string(&(*doc).doc);
            assert!(tree.contains("refuri=\"other.html#elsewhere\""), "{tree}");
            assert!(tree.contains("Elsewhere"), "{tree}");
            rstx_document_free(doc);
            rstx_options_free(options);
        }
        assert_eq!(calls, 2);
    }
}
