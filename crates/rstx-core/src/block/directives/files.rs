// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading files for directives, through the host's file resolver.

use super::{Call, OptValue};
use crate::block::{Machine, Parser};
use crate::host::{FileError, FileRequest, adapt_path};

/// Why a directive could not read its file.
pub(super) enum ReadError {
    /// The file could not be read (docutils: an `OSError`).
    File(FileError),
    /// The file could not be decoded; docutils' `error_string` of the
    /// `UnicodeError`.
    Decode(String),
    /// The file would make the input larger than
    /// [`crate::Limits::max_input_bytes`].
    TooLarge,
}

impl ReadError {
    /// docutils' message about the failure of directive `name` to read
    /// `path`. With `class`, the exception's class name comes before the
    /// description of an operating system error (docutils' `io.error_string`
    /// of an `InputError`); `csv-table` leaves it out.
    pub(super) fn message(&self, name: &str, path: &str, class: bool) -> String {
        match self {
            ReadError::File(error) => {
                let prefix = if class && error.is_os_error() {
                    "InputError: "
                } else {
                    ""
                };
                let detail = error.message(path);
                format!("Problems with \"{name}\" directive path:\n{prefix}{detail}.")
            }
            ReadError::Decode(detail) => format!("Problem with \"{name}\" directive:\n{detail}"),
            ReadError::TooLarge => {
                format!("\"{name}\" directive: \"{path}\" exceeds the input size limit.")
            }
        }
    }
}

impl<'s> Parser<'s, '_> {
    /// Reads the file `path` (as the directive gives it) through the host's
    /// resolver and decodes it with the `encoding` option (UTF-8 by
    /// default), as Python reads a text file. The path is relative to the
    /// directory of the source of `m`'s current line. Returns the adapted
    /// path in either case.
    pub(super) fn read_file(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        path: &str,
    ) -> (String, Result<String, ReadError>) {
        let encoding = match call.option("encoding") {
            Some(OptValue::Str(encoding)) => encoding.clone(),
            _ => "utf-8".to_owned(),
        };
        self.read_file_as(m, &call.name, path, &encoding)
    }

    /// Reads the file `path` for the directive `name`, as
    /// [`Parser::read_file`] does, decoded with `encoding`.
    pub(super) fn read_file_as(
        &mut self,
        m: &Machine<'s>,
        name: &str,
        path: &str,
        encoding: &str,
    ) -> (String, Result<String, ReadError>) {
        let path = self.file_path(m, path);
        let Some(resolver) = self.host.files else {
            let error = FileError::Other("no file resolver is available".into());
            return (path, Err(ReadError::File(error)));
        };
        let request = FileRequest {
            path: &path,
            directive: name,
            max_bytes: self
                .opts
                .limits
                .max_input_bytes
                .saturating_sub(self.doc.input_bytes()),
        };
        let result = resolver
            .read(&request)
            .map_err(|error| match error {
                FileError::TooLarge => ReadError::TooLarge,
                error => ReadError::File(error),
            })
            .and_then(|data| self.take_input(data.len()).map(|()| data));
        let text = result
            .and_then(|data| crate::py::read_text(&data, encoding).map_err(ReadError::Decode));
        (path, text)
    }

    /// The path a directive in `m` gives as `path`, as the host's resolver
    /// gets it: relative to the directory of the current source.
    pub(super) fn file_path(&self, m: &Machine<'s>, path: &str) -> String {
        adapt_path(path, &self.current_source(m))
    }

    /// Counts `len` more bytes of input, which the document and the files
    /// its directives read share, or fails if they would exceed
    /// [`crate::Limits::max_input_bytes`].
    pub(super) fn take_input(&mut self, len: usize) -> Result<(), ReadError> {
        let total = self.doc.input_bytes().saturating_add(len);
        if total > self.opts.limits.max_input_bytes {
            return Err(ReadError::TooLarge);
        }
        self.doc.add_input_bytes(len);
        Ok(())
    }
}
