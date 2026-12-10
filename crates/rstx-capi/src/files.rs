// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Files for directives such as `include`, and images the HTML writer
//! embeds: a host callback, or a directory the library may read below.

use std::ffi::{c_char, c_void};

use rstx::{FileError, FileRequest, FileResolver};

use crate::guard::{Error, guard};
use crate::{rstx_options, rstx_render_options, rstx_status};

/// Where the bytes of a file go: the callback of `rstx_options_set_file_reader`
/// writes them with `rstx_file_sink_write`.
pub struct rstx_file_sink {
    data: Vec<u8>,
    message: String,
    /// The most bytes the file may have (the input size limit's rest).
    limit: usize,
    /// Whether the reader tried to write more.
    too_large: bool,
}

/// The result of a file reader callback.
pub type rstx_file_result = i32;

/// The file was read into the sink.
pub const RSTX_FILE_OK: rstx_file_result = 0;
/// There is no such file.
pub const RSTX_FILE_NOT_FOUND: rstx_file_result = 1;
/// The operating system does not let the file be read.
pub const RSTX_FILE_PERMISSION_DENIED: rstx_file_result = 2;
/// The host does not allow the file to be read (for example, it is outside
/// the directory the host serves).
pub const RSTX_FILE_NOT_ALLOWED: rstx_file_result = 3;
/// Another problem, described by the message given with
/// `rstx_file_sink_set_error`.
pub const RSTX_FILE_ERROR: rstx_file_result = 4;

/// A file reader: reads the file at `path` (`path_len` bytes of UTF-8,
/// relative to the directory of the document as docutils resolves it, `/`
/// separated), which directive `directive` asks for, writes its bytes into
/// `sink` and returns `RSTX_FILE_OK`, or returns another `RSTX_FILE_*`
/// value. For an image the HTML writer embeds or reads the size of,
/// `directive` is `image` and `path` the path of the image's URI, relative
/// to where the page goes. It
/// is called on the thread that called `rstx_parse` or `rstx_render`,
/// during the call, and must not unwind (throw C++ exceptions) into the
/// library.
pub type rstx_file_reader = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        path: *const c_char,
        path_len: usize,
        directive: *const c_char,
        directive_len: usize,
        sink: *mut rstx_file_sink,
    ) -> rstx_file_result,
>;

/// What the options read files with.
pub(crate) enum Files {
    Reader(
        unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            usize,
            *const c_char,
            usize,
            *mut rstx_file_sink,
        ) -> i32,
        *mut c_void,
    ),
    Directory(rstx::fs::DirResolver),
}

impl FileResolver for Files {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        match self {
            Files::Directory(dir) => dir.read(request),
            Files::Reader(reader, user_data) => {
                let mut sink = rstx_file_sink {
                    data: Vec::new(),
                    message: String::new(),
                    limit: request.max_bytes,
                    too_large: false,
                };
                // SAFETY: the host guaranteed, when it set the reader, that
                // it can be called with its user data and these arguments,
                // which are valid for the duration of the call.
                let result = unsafe {
                    reader(
                        *user_data,
                        request.path.as_ptr().cast(),
                        request.path.len(),
                        request.directive.as_ptr().cast(),
                        request.directive.len(),
                        &raw mut sink,
                    )
                };
                match result {
                    _ if sink.too_large => Err(FileError::TooLarge),
                    RSTX_FILE_OK => Ok(sink.data),
                    RSTX_FILE_NOT_FOUND => Err(FileError::NotFound),
                    RSTX_FILE_PERMISSION_DENIED => Err(FileError::PermissionDenied),
                    RSTX_FILE_NOT_ALLOWED => Err(FileError::NotAllowed),
                    _ if sink.message.is_empty() => {
                        Err(FileError::Other("cannot read the file".to_owned()))
                    }
                    _ => Err(FileError::Other(sink.message)),
                }
            }
        }
    }
}

/// Lets directives read files with `reader`, which receives `user_data`
/// first, and turns `RSTX_OPT_FILE_INSERTION_ENABLED` on. `NULL` removes
/// the reader (and leaves file insertion as it is). The host decides which
/// files may be read.
///
/// # Safety
///
/// `options` must be live options; `reader` must be `NULL` or callable with
/// `user_data` for as long as documents are parsed with these options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_set_file_reader(
    options: *mut rstx_options,
    reader: rstx_file_reader,
    user_data: *mut c_void,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_mut() }.ok_or(Error::NullPointer)?;
        options.files = reader.map(|r| Files::Reader(r, user_data));
        if options.files.is_some() {
            options.opts.file_insertion_enabled = true;
        }
        Ok(())
    })
}

/// Lets directives read the files below the directory `path` (`len` bytes
/// of UTF-8), which must exist, and turns `RSTX_OPT_FILE_INSERTION_ENABLED`
/// on: the library reads them itself, refusing paths outside the directory.
/// It replaces a file reader.
///
/// # Safety
///
/// `options` must be live options and `path` must point to `len` readable
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_set_file_root(
    options: *mut rstx_options,
    path: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        let path = unsafe { crate::str_arg(path, len) }?;
        let dir = rstx::fs::DirResolver::new(path)
            .map_err(|e| Error::NotFound(format!("cannot use {path} as file root: {e}")))?;
        options.files = Some(Files::Directory(dir));
        options.opts.file_insertion_enabled = true;
        Ok(())
    })
}

/// Lets the HTML writer read the images it embeds (see
/// `RSTX_RENDER_EMBED_IMAGES`), and the sizes of scaled images without a
/// width or height, and the ODT writer the images it stores, with
/// `reader`, which receives `user_data` first.
/// `NULL` removes the reader.
///
/// # Safety
///
/// `options` must be live render options; `reader` must be `NULL` or
/// callable with `user_data` for as long as documents are rendered with
/// these options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render_options_set_file_reader(
    options: *mut rstx_render_options,
    reader: rstx_file_reader,
    user_data: *mut c_void,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_mut() }.ok_or(Error::NullPointer)?;
        options.files = reader.map(|r| Files::Reader(r, user_data));
        Ok(())
    })
}

/// Lets the HTML writer read the images it embeds (see
/// `RSTX_RENDER_EMBED_IMAGES`), and the sizes of scaled images without a
/// width or height, and the ODT writer the images it stores, below the
/// directory `path` (`len` bytes of
/// UTF-8), which must exist: the library reads them itself, refusing paths
/// outside the directory, and takes relative paths relative to the working
/// directory. It replaces a file reader.
///
/// # Safety
///
/// `options` must be live render options and `path` must point to `len`
/// readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_render_options_set_file_root(
    options: *mut rstx_render_options,
    path: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        let path = unsafe { crate::str_arg(path, len) }?;
        let dir = rstx::fs::DirResolver::new(path)
            .map_err(|e| Error::NotFound(format!("cannot use {path} as file root: {e}")))?;
        options.files = Some(Files::Directory(dir));
        Ok(())
    })
}

/// Appends the `len` bytes at `data` to the file being read. Call it from
/// a file reader, once or more. Fails with `RSTX_ERROR_TOO_LARGE` if the
/// file becomes larger than the `RSTX_OPT_MAX_INPUT_BYTES` limit leaves for
/// it; the reader should stop then, as the file is not used.
///
/// # Safety
///
/// `sink` must be the sink the reader was called with, and `data` must
/// point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_file_sink_write(
    sink: *mut rstx_file_sink,
    data: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let sink = unsafe { sink.as_mut() }.ok_or(Error::NullPointer)?;
        if len > 0 {
            if data.is_null() {
                return Err(Error::NullPointer);
            }
            let size = sink.data.len().saturating_add(len);
            if size > sink.limit {
                sink.too_large = true;
                return Err(Error::Input(rstx::InputError::TooLarge {
                    size,
                    limit: sink.limit,
                }));
            }
            // SAFETY: the caller guarantees `len` readable bytes at `data`.
            sink.data
                .extend_from_slice(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) });
        }
        Ok(())
    })
}

/// Sets the message (UTF-8) for a reader that returns `RSTX_FILE_ERROR`;
/// the directive reports it in the document.
///
/// # Safety
///
/// `sink` must be the sink the reader was called with, and `message` must
/// point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_file_sink_set_error(
    sink: *mut rstx_file_sink,
    message: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let sink = unsafe { sink.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        unsafe { crate::str_arg(message, len) }?.clone_into(&mut sink.message);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_OK, rstx_document_free, rstx_options_free, rstx_options_new, rstx_parse};
    use std::ptr;

    unsafe extern "C" fn reader(
        user_data: *mut c_void,
        path: *const c_char,
        path_len: usize,
        _directive: *const c_char,
        _directive_len: usize,
        sink: *mut rstx_file_sink,
    ) -> rstx_file_result {
        // SAFETY: the library passes `path_len` bytes at `path`, and the
        // user data is the counter the test set.
        unsafe {
            *user_data.cast::<u32>() += 1;
            let path = std::slice::from_raw_parts(path.cast::<u8>(), path_len);
            if path == b"part.rst" {
                let text = "Included *text*.\n";
                rstx_file_sink_write(sink, text.as_ptr().cast(), text.len());
                RSTX_FILE_OK
            } else if path == b"large.rst" {
                // Larger than the input limit leaves: the write fails, and
                // the reader stops.
                let text = "x".repeat(100);
                let status = rstx_file_sink_write(sink, text.as_ptr().cast(), text.len());
                assert_eq!(status, crate::RSTX_ERROR_TOO_LARGE);
                RSTX_FILE_OK
            } else {
                let message = "no access";
                rstx_file_sink_set_error(sink, message.as_ptr().cast(), message.len());
                RSTX_FILE_ERROR
            }
        }
    }

    #[test]
    fn refuses_files_beyond_the_input_limit() {
        let src = ".. include:: large.rst\n";
        let mut calls = 0u32;
        let (mut options, mut doc) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; the counter outlives the parse; every
        // handle is freed once.
        unsafe {
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            let user_data = (&raw mut calls).cast::<c_void>();
            assert_eq!(
                rstx_options_set_file_reader(options, Some(reader), user_data),
                RSTX_OK
            );
            assert_eq!(
                crate::rstx_options_set_int(options, crate::RSTX_OPT_MAX_INPUT_BYTES, 50),
                RSTX_OK
            );
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), options, &raw mut doc),
                RSTX_OK
            );
            let tree = rstx::pseudoxml::to_string(&(*doc).doc);
            assert!(tree.contains("exceeds the input size limit"), "{tree}");
            rstx_document_free(doc);
            rstx_options_free(options);
        }
        assert_eq!(calls, 1);
    }

    #[test]
    fn reads_files_through_the_host() {
        let src = ".. include:: part.rst\n\n.. include:: other.rst\n";
        let mut calls = 0u32;
        let (mut options, mut doc) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; the counter outlives the parse; every
        // handle is freed once.
        unsafe {
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            let user_data = (&raw mut calls).cast::<c_void>();
            assert_eq!(
                rstx_options_set_file_reader(options, Some(reader), user_data),
                RSTX_OK
            );
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), options, &raw mut doc),
                RSTX_OK
            );
            let tree = rstx::pseudoxml::to_string(&(*doc).doc);
            assert!(tree.contains("<emphasis>"), "{tree}");
            assert!(tree.contains("no access"), "{tree}");
            rstx_document_free(doc);
            rstx_options_free(options);
        }
        assert_eq!(calls, 2);
    }

    #[test]
    fn embeds_images_read_through_the_host() {
        let src = ".. image:: part.rst\n";
        let mut calls = 0u32;
        let (mut doc, mut options, mut buffer) =
            (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        let (mut data, mut len) = (ptr::null(), 0);
        // SAFETY: valid arguments; the counter outlives the rendering;
        // every handle is freed once.
        unsafe {
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), ptr::null(), &raw mut doc),
                RSTX_OK
            );
            assert_eq!(crate::rstx_render_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                crate::rstx_render_options_set_int(options, crate::RSTX_RENDER_EMBED_IMAGES, 1),
                RSTX_OK
            );
            let user_data = (&raw mut calls).cast::<c_void>();
            assert_eq!(
                rstx_render_options_set_file_reader(options, Some(reader), user_data),
                RSTX_OK
            );
            assert_eq!(
                crate::rstx_render(doc, crate::RSTX_FORMAT_HTML, options, &raw mut buffer),
                RSTX_OK
            );
            assert_eq!(
                crate::rstx_buffer_data(buffer, &raw mut data, &raw mut len),
                RSTX_OK
            );
            let html = std::str::from_utf8(std::slice::from_raw_parts(data.cast::<u8>(), len));
            // The bytes of `part.rst`, with the MIME type Python gives it.
            assert!(
                html.unwrap()
                    .contains("src=\"data:None;base64,SW5jbHVkZWQgKnRleHQqLgo=\""),
                "{html:?}"
            );
            crate::rstx_buffer_free(buffer);
            crate::rstx_render_options_free(options);
            rstx_document_free(doc);
        }
        assert_eq!(calls, 1);
    }
}
