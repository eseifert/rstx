// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The problems found in a document, by index.

use std::ffi::c_char;

use crate::guard::{Error, guard};
use crate::nodes::{write, write_str};
use crate::{rstx_document, rstx_status};

/// The diagnostic at `index`.
///
/// # Safety
///
/// `doc` must be `NULL` or a live document handle.
unsafe fn diagnostic<'a>(
    doc: *const rstx_document,
    index: usize,
) -> Result<&'a rstx::Diagnostic, Error> {
    // SAFETY: guaranteed by the caller.
    let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
    doc.diagnostics()
        .get(index)
        .ok_or_else(|| Error::NotFound(format!("no diagnostic {index}")))
}

/// Stores the number of diagnostics of the document in `*count`: every
/// problem found, also those below the report level, which the tree leaves
/// out.
///
/// # Safety
///
/// `doc` must be a live document and `count` valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_diagnostic_count(
    doc: *const rstx_document,
    count: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let doc = &unsafe { doc.as_ref() }.ok_or(Error::NullPointer)?.doc;
        // SAFETY: guaranteed by the caller.
        unsafe { write(count, doc.diagnostics().len()) }
    })
}

/// Stores the diagnostic at `index`: its level (0 debug, 1 info, 2
/// warning, 3 error, 4 severe) in `*level`, its message in `*message` and
/// `*message_len`, the byte offsets of the source it is about in `*start`
/// and `*end`, and the line number docutils reports in `*line` (0 if
/// none).
///
/// # Safety
///
/// `doc` must be a live document and the out-pointers valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_diagnostic(
    doc: *const rstx_document,
    index: usize,
    level: *mut i32,
    message: *mut *const c_char,
    message_len: *mut usize,
    start: *mut usize,
    end: *mut usize,
    line: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let d = unsafe { diagnostic(doc, index) }?;
        // SAFETY: guaranteed by the caller.
        unsafe {
            write(level, i32::from(d.level as u8))?;
            write_str(&d.message, message, message_len)?;
            write(start, d.span.start)?;
            write(end, d.span.end)?;
            write(line, d.line.unwrap_or(0))
        }
    })
}

/// Stores the file the line of the diagnostic at `index` is in, if it is
/// not the document itself (a file the `include` directive inserted), in
/// `*ptr` and `*len`; fails with `RSTX_ERROR_NOT_FOUND` otherwise.
///
/// # Safety
///
/// `doc` must be a live document and the out-pointers valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_document_diagnostic_source(
    doc: *const rstx_document,
    index: usize,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let d = unsafe { diagnostic(doc, index) }?;
        let source = d
            .source
            .as_deref()
            .ok_or_else(|| Error::NotFound(format!("diagnostic {index} is about the document")))?;
        // SAFETY: guaranteed by the caller.
        unsafe { write_str(source, ptr, len) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_ERROR_NOT_FOUND, RSTX_OK, rstx_document_free, rstx_parse};
    use std::ptr;

    #[test]
    fn diagnostics() {
        let src = "*oops\n";
        let mut doc = ptr::null_mut();
        // SAFETY: valid arguments; the document is freed once at the end.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            let mut count = 0;
            assert_eq!(rstx_document_diagnostic_count(doc, &raw mut count), RSTX_OK);
            assert_eq!(count, 1);
            let (mut level, mut msg, mut len, mut start, mut end, mut line) =
                (0, ptr::null(), 0, 0, 0, 0);
            let status = rstx_document_diagnostic(
                doc,
                0,
                &raw mut level,
                &raw mut msg,
                &raw mut len,
                &raw mut start,
                &raw mut end,
                &raw mut line,
            );
            assert_eq!(status, RSTX_OK);
            let message = std::slice::from_raw_parts(msg.cast::<u8>(), len);
            assert_eq!(message, b"Inline emphasis start-string without end-string.");
            assert_eq!((level, line), (2, 1));
            assert_eq!(
                rstx_document_diagnostic_source(doc, 0, &raw mut msg, &raw mut len),
                RSTX_ERROR_NOT_FOUND
            );
            rstx_document_free(doc);
        }
    }
}
