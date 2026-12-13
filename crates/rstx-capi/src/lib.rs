// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stable C ABI of rstx (`librstx`, `rstx.h`).
//!
//! The API works with opaque handles (`rstx_options`, `rstx_document`)
//! that the library allocates and the caller frees with the matching
//! `*_free` function. Rules every function follows:
//!
//! * no structs passed or returned by value; only fixed-width integers,
//!   `size_t` and pointers;
//! * functions that can fail return an `rstx_status` (`RSTX_OK` is 0) and
//!   write their results through out-pointers; `rstx_last_error` describes
//!   the last failure on the calling thread;
//! * strings are UTF-8 `(const char *ptr, size_t len)` pairs, not
//!   necessarily NUL-terminated; strings the library returns stay valid as
//!   long as the handle they come from;
//! * every callback receives a `void *user_data` first;
//! * enumerations are `int32_t` constants, and new values are only ever
//!   appended;
//! * no panic crosses the boundary: each body runs in `catch_unwind`, which
//!   turns a panic (a bug) into `RSTX_ERROR_INTERNAL`, and a panic that
//!   escaped an `extern "C"` function would abort the process.
//!
//! Build and install with cargo-c:
//! `cargo cinstall -p rstx-capi --profile release-capi --prefix /usr/local`.

#![allow(non_camel_case_types)]

mod attrs;
mod diagnostics;
mod docstring;
mod extensions;
mod files;
mod guard;
mod kinds;
mod nodes;
mod options;
mod render;
mod serial;
mod xrefs;

pub use attrs::*;
pub use diagnostics::*;
pub use docstring::*;
pub use extensions::*;
pub use files::*;
pub use guard::rstx_last_error;
pub use kinds::*;
pub use nodes::*;
pub use options::*;
pub use render::*;
pub use serial::*;
pub use xrefs::*;

use std::ffi::c_char;

use guard::{Error, guard};

/// ABI revision, incremented on every incompatible ABI change.
///
/// The SONAME follows semver as cargo-c sets it: `librstx.so.0.<minor>` before
/// 1.0 (every 0.x release may break the ABI), `librstx.so.<major>` from 1.0 on.
pub const RSTX_ABI_VERSION: u32 = 1;

/// The result of a function that can fail.
pub type rstx_status = i32;

/// Success.
pub const RSTX_OK: rstx_status = 0;
/// A required pointer argument was `NULL`.
pub const RSTX_ERROR_NULL_POINTER: rstx_status = 1;
/// An argument is out of range or unknown (such as an option id).
pub const RSTX_ERROR_INVALID_ARGUMENT: rstx_status = 2;
/// The input is not valid UTF-8 (and lossy decoding is off).
pub const RSTX_ERROR_INVALID_UTF8: rstx_status = 3;
/// The input is larger than the `RSTX_OPT_MAX_INPUT_BYTES` limit, or, in an
/// extension's callback, the document reached its node limit
/// (`RSTX_OPT_MAX_NODES`), so that nothing more can be built.
pub const RSTX_ERROR_TOO_LARGE: rstx_status = 4;
/// What was asked for does not exist (such as a node id or attribute).
pub const RSTX_ERROR_NOT_FOUND: rstx_status = 5;
/// An internal error: a bug in rstx. The handles involved remain valid.
pub const RSTX_ERROR_INTERNAL: rstx_status = 6;

/// The UTF-8 string of `len` bytes at `ptr` (`NULL` is allowed if `len`
/// is 0).
///
/// # Safety
///
/// `ptr` must point to `len` readable bytes that stay unchanged while the
/// result is used.
pub(crate) unsafe fn str_arg<'a>(ptr: *const c_char, len: usize) -> Result<&'a str, Error> {
    if len == 0 {
        return Ok("");
    }
    if ptr.is_null() {
        return Err(Error::NullPointer);
    }
    // SAFETY: the caller guarantees `len` readable bytes at `ptr`.
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) };
    std::str::from_utf8(bytes).map_err(|e| {
        Error::Input(rstx::InputError::InvalidUtf8 {
            offset: e.valid_up_to(),
        })
    })
}

/// A parsed document. Create it with `rstx_parse`, free it with
/// `rstx_document_free`.
pub struct rstx_document {
    pub(crate) doc: rstx::Document,
}

/// Returns the library version packed as `major << 16 | minor << 8 | patch`.
#[unsafe(no_mangle)]
pub extern "C" fn rstx_version() -> u32 {
    let part = |s: &str| s.parse::<u32>().unwrap_or(0) & 0xff;
    (part(env!("CARGO_PKG_VERSION_MAJOR")) << 16)
        | (part(env!("CARGO_PKG_VERSION_MINOR")) << 8)
        | part(env!("CARGO_PKG_VERSION_PATCH"))
}

/// Returns the ABI version (see `RSTX_ABI_VERSION`). Bindings loaded at run
/// time, such as the Python package, check this before using the library.
#[unsafe(no_mangle)]
pub extern "C" fn rstx_abi_version() -> u32 {
    RSTX_ABI_VERSION
}

/// Parses the `len` bytes of reStructuredText at `src` with `options`
/// (`NULL` for the defaults, which are safe for untrusted input) and stores
/// the new document in `*out`. `src` may be `NULL` if `len` is 0.
///
/// Problems in the document do not make this fail: they become system
/// messages and diagnostics of the document. Only input that is too large
/// or not UTF-8 (unless `RSTX_OPT_LOSSY_UTF8` is set) is refused.
///
/// # Safety
///
/// `src` must point to `len` readable bytes, `options` must be `NULL` or a
/// live options handle, and `out` must be valid for writing a pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_parse(
    src: *const c_char,
    len: usize,
    options: *const rstx_options,
    out: *mut *mut rstx_document,
) -> rstx_status {
    guard(|| {
        if out.is_null() || (src.is_null() && len > 0) {
            return Err(Error::NullPointer);
        }
        let input: &[u8] = if len == 0 {
            &[]
        } else {
            // SAFETY: the caller guarantees `len` readable bytes at `src`.
            unsafe { std::slice::from_raw_parts(src.cast::<u8>(), len) }
        };
        let defaults = rstx::ParseOptions::default();
        // SAFETY: the caller guarantees `options` is NULL or live.
        let options = unsafe { options.as_ref() };
        let opts = options.map_or(&defaults, |o| &o.opts);
        let host = host_of(options);
        let doc = rstx::parse_bytes_with(input, opts, &host).map_err(Error::Input)?;
        let handle = Box::into_raw(Box::new(rstx_document { doc }));
        // SAFETY: `out` is non-NULL and valid for writing (checked above
        // and guaranteed by the caller).
        unsafe { out.write(handle) };
        Ok(())
    })
}

/// What the options supply to the parser: files, cross-references and
/// extensions.
pub(crate) fn host_of(options: Option<&rstx_options>) -> rstx::Host<'_> {
    let mut host = rstx::Host::default();
    if let Some(files) = options.and_then(|o| o.files.as_ref()) {
        host.files = Some(files);
    }
    if let Some(xrefs) = options.and_then(|o| o.xrefs.as_ref()) {
        host.xrefs = Some(xrefs);
    }
    if let Some(extensions) = options.and_then(|o| o.extensions.as_ref()) {
        host.extensions = Some(extensions);
    }
    host
}

/// Frees a document. `NULL` is ignored.
///
/// # Safety
///
/// `doc` must be `NULL` or a document from `rstx_parse` that was not freed
/// before; strings borrowed from it become invalid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_free(doc: *mut rstx_document) {
    if !doc.is_null() {
        // SAFETY: the caller guarantees the handle came from `Box::into_raw`
        // in `rstx_parse` and is freed only once.
        drop(unsafe { Box::from_raw(doc) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    #[test]
    fn versions() {
        assert_eq!(rstx_abi_version(), RSTX_ABI_VERSION);
        let major: u32 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
        assert_eq!(rstx_version() >> 16, major);
    }

    #[test]
    fn parse_and_free() {
        let src = b"Hello, *world*!\n";
        let mut doc = ptr::null_mut();
        // SAFETY: valid buffer, NULL options, valid out-pointer.
        let status =
            unsafe { rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc) };
        assert_eq!(status, RSTX_OK);
        assert!(!doc.is_null());
        // SAFETY: `doc` came from rstx_parse.
        unsafe { rstx_document_free(doc) };
    }

    #[test]
    fn errors() {
        let mut doc = ptr::null_mut();
        // SAFETY: NULL source with a length is reported, not read.
        let status = unsafe { rstx_parse(ptr::null(), 3, ptr::null(), &raw mut doc) };
        assert_eq!(status, RSTX_ERROR_NULL_POINTER);
        let src = b"ok\xff";
        // SAFETY: valid buffer and out-pointer.
        let status =
            unsafe { rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc) };
        assert_eq!(status, RSTX_ERROR_INVALID_UTF8);
        let (mut msg, mut len) = (ptr::null(), 0);
        // SAFETY: valid out-pointers.
        let status = unsafe { rstx_last_error(&raw mut msg, &raw mut len) };
        assert_eq!(status, RSTX_OK);
        // SAFETY: the library guarantees `len` bytes at `msg`.
        let text = unsafe { std::slice::from_raw_parts(msg.cast::<u8>(), len) };
        assert_eq!(text, b"input is not valid UTF-8 (first error at byte 2)");
        // An empty input needs no buffer.
        // SAFETY: NULL with length 0 is allowed.
        let status = unsafe { rstx_parse(ptr::null(), 0, ptr::null(), &raw mut doc) };
        assert_eq!(status, RSTX_OK);
        // SAFETY: `doc` came from rstx_parse.
        unsafe { rstx_document_free(doc) };
    }
}
