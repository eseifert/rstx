// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The boundary: every function body runs in [`guard`], which catches
//! panics, turns errors into status codes and keeps the message of the last
//! error for `rstx_last_error`.

use std::cell::RefCell;
use std::ffi::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::{
    RSTX_ERROR_INTERNAL, RSTX_ERROR_INVALID_ARGUMENT, RSTX_ERROR_INVALID_UTF8,
    RSTX_ERROR_NOT_FOUND, RSTX_ERROR_NULL_POINTER, RSTX_ERROR_TOO_LARGE, RSTX_OK, rstx_status,
};

/// Why a call failed.
#[derive(Debug)]
pub(crate) enum Error {
    NullPointer,
    InvalidArgument(String),
    NotFound(String),
    TooLarge(String),
    Input(rstx::InputError),
}

impl Error {
    fn status(&self) -> rstx_status {
        match self {
            Error::NullPointer => RSTX_ERROR_NULL_POINTER,
            Error::InvalidArgument(_) => RSTX_ERROR_INVALID_ARGUMENT,
            Error::NotFound(_) => RSTX_ERROR_NOT_FOUND,
            Error::TooLarge(_) => RSTX_ERROR_TOO_LARGE,
            Error::Input(rstx::InputError::InvalidUtf8 { .. }) => RSTX_ERROR_INVALID_UTF8,
            Error::Input(_) => RSTX_ERROR_TOO_LARGE,
        }
    }

    fn message(&self) -> String {
        match self {
            Error::NullPointer => "a required pointer argument is NULL".to_owned(),
            Error::InvalidArgument(m) | Error::NotFound(m) | Error::TooLarge(m) => m.clone(),
            Error::Input(e) => e.to_string(),
        }
    }
}

thread_local! {
    /// The message of the last error on this thread.
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_last_error(message: String) {
    LAST_ERROR.with(|e| *e.borrow_mut() = message);
}

/// Runs `body`, catching panics, and returns its status; on failure the
/// message is kept for `rstx_last_error`.
pub(crate) fn guard(body: impl FnOnce() -> Result<(), Error>) -> rstx_status {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) => RSTX_OK,
        Ok(Err(e)) => {
            set_last_error(e.message());
            e.status()
        }
        Err(_) => {
            set_last_error("internal error (a bug in rstx)".to_owned());
            RSTX_ERROR_INTERNAL
        }
    }
}

/// Stores the message of the last call that failed on the calling thread in
/// `*ptr` and `*len` (an empty string if none failed); calls that succeed
/// leave it as it is. The message stays valid until the next call into the
/// library on this thread.
///
/// # Safety
///
/// `ptr` and `len` must be valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_last_error(ptr: *mut *const c_char, len: *mut usize) -> rstx_status {
    if ptr.is_null() || len.is_null() {
        return RSTX_ERROR_NULL_POINTER;
    }
    LAST_ERROR.with(|e| {
        let e = e.borrow();
        // SAFETY: both pointers are non-NULL and the caller guarantees
        // they are writable; the string lives in this thread's storage
        // until the next error replaces it.
        unsafe {
            ptr.write(e.as_ptr().cast());
            len.write(e.len());
        }
    });
    RSTX_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panics_become_internal_errors() {
        let status = guard(|| panic!("a bug"));
        assert_eq!(status, RSTX_ERROR_INTERNAL);
        let (mut ptr, mut len) = (std::ptr::null(), 0);
        // SAFETY: valid out-pointers.
        let status = unsafe { rstx_last_error(&raw mut ptr, &raw mut len) };
        assert_eq!(status, RSTX_OK);
        // SAFETY: the library guarantees `len` bytes at `ptr`.
        let message = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) };
        assert_eq!(message, b"internal error (a bug in rstx)");
    }
}
