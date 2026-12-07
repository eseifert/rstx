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
        let path = adapt_path(path, &self.current_source(m));
        let Some(resolver) = self.host.files else {
            let error = FileError::Other("no file resolver is available".into());
            return (path, Err(ReadError::File(error)));
        };
        let request = FileRequest {
            path: &path,
            directive: &call.name,
        };
        let result = resolver.read(&request).map_err(ReadError::File);
        let encoding = match call.option("encoding") {
            Some(OptValue::Str(encoding)) => encoding.as_str(),
            _ => "utf-8",
        };
        let text = result
            .and_then(|data| crate::py::read_text(&data, encoding).map_err(ReadError::Decode));
        // What is read is input, for the node limit.
        if let Ok(text) = &text {
            self.doc.add_input_bytes(text.len());
        }
        (path, text)
    }
}
