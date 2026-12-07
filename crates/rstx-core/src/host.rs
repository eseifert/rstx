// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the host application supplies to a parse: access to files, and
//! directives of its own ([`crate::extension`]).
//!
//! rstx does no I/O itself. Directives that read files (`include`, and the
//! `file` option of `raw` and `csv-table`) ask a [`FileResolver`] from the
//! [`Host`], and only if [`ParseOptions::file_insertion_enabled`] is set.
//! The resolver decides what may be read, for example only files below one
//! directory.
//!
//! [`ParseOptions::file_insertion_enabled`]: crate::ParseOptions::file_insertion_enabled

use std::fmt;

/// A file a directive asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileRequest<'a> {
    /// The path: the directive's path, relative to the directory of the
    /// source that contains the directive (as docutils' `adapt_path` makes
    /// it). Absolute paths stay absolute; `/` is the separator.
    pub path: &'a str,
    /// The name of the directive asking (`include`, `raw` or `csv-table`,
    /// as written).
    pub directive: &'a str,
    /// The most bytes the file may have: what is left of
    /// [`crate::Limits::max_input_bytes`]. A longer file is not used, so a
    /// resolver should not read more than one byte beyond this; it can
    /// return [`FileError::TooLarge`] instead.
    pub max_bytes: usize,
}

impl<'a> FileRequest<'a> {
    /// A request for `path` by `directive`, of any size (for testing
    /// resolvers).
    pub fn new(path: &'a str, directive: &'a str) -> Self {
        FileRequest {
            path,
            directive,
            max_bytes: usize::MAX,
        }
    }
}

/// Why a file could not be read.
///
/// The variants that correspond to operating system errors are shown with
/// Python's wording, so messages match docutils'.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileError {
    /// There is no such file.
    NotFound,
    /// The file may not be read (by the operating system).
    PermissionDenied,
    /// The resolver does not allow access to the file, for example because
    /// it is outside the directory it serves.
    NotAllowed,
    /// The file is larger than [`FileRequest::max_bytes`].
    TooLarge,
    /// Any other problem, described by the message.
    Other(String),
}

impl FileError {
    /// The message for the file at `path`, like Python's `str()` of the
    /// corresponding `OSError`.
    pub(crate) fn message(&self, path: &str) -> String {
        let path = crate::py::repr(path);
        match self {
            FileError::NotFound => format!("[Errno 2] No such file or directory: {path}"),
            FileError::PermissionDenied => format!("[Errno 13] Permission denied: {path}"),
            FileError::NotAllowed => format!("Access not allowed: {path}"),
            FileError::TooLarge => format!("File too large: {path}"),
            FileError::Other(message) => message.clone(),
        }
    }

    /// Whether the error stands for a Python `OSError` (whose class name
    /// docutils puts in front of some messages).
    pub(crate) fn is_os_error(&self) -> bool {
        matches!(self, FileError::NotFound | FileError::PermissionDenied)
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::NotFound => f.write_str("no such file or directory"),
            FileError::PermissionDenied => f.write_str("permission denied"),
            FileError::NotAllowed => f.write_str("access not allowed"),
            FileError::TooLarge => f.write_str("file too large"),
            FileError::Other(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for FileError {}

/// Reads the files directives ask for.
pub trait FileResolver {
    /// The bytes of the requested file.
    ///
    /// # Errors
    ///
    /// A [`FileError`] if the file cannot or may not be read; the directive
    /// then reports it in the document.
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError>;
}

/// Everything the host supplies to [`crate::parse_with`].
///
/// Set the fields on `Host::default()`, which supplies nothing.
#[derive(Clone, Copy, Default)]
#[non_exhaustive]
pub struct Host<'a> {
    /// Reads files for directives, if file insertion is enabled.
    pub files: Option<&'a dyn FileResolver>,
    /// Directives the host defines, in addition to the standard ones.
    pub extensions: Option<&'a crate::extension::Extensions>,
}

impl fmt::Debug for Host<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host")
            .field("files", &self.files.map(|_| "FileResolver"))
            .field("extensions", &self.extensions)
            .finish()
    }
}

/// docutils' `adapt_path` without a `root_prefix`: `path` relative to the
/// directory of `source`, normalised like `os.path.normpath`. The source names
/// docutils uses for strings (`<string>`, `<stdin>`) have no directory.
pub(crate) fn adapt_path(path: &str, source: &str) -> String {
    let dir = if path.starts_with('/') || source.starts_with('<') {
        ""
    } else {
        source
            .rfind('/')
            .map_or("", |i| source.get(..=i).unwrap_or(""))
    };
    let joined = format!("{dir}{path}");
    let absolute = joined.starts_with('/');
    // `os.path.normpath`: empty and `.` segments go, `..` removes the
    // segment before it.
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            _ => parts.push(part),
        }
    }
    let rest = parts.join("/");
    if absolute {
        format!("/{rest}")
    } else if rest.is_empty() {
        ".".into()
    } else {
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapted_paths() {
        assert_eq!(adapt_path("a.rst", "<string>"), "a.rst");
        assert_eq!(adapt_path("/include 11.rst", "<string>"), "/include 11.rst");
        assert_eq!(adapt_path("a.rst", "docs/index.rst"), "docs/a.rst");
        assert_eq!(
            adapt_path("./sub//a.rst", "docs/index.rst"),
            "docs/sub/a.rst"
        );
        assert_eq!(adapt_path("../a.rst", "docs/index.rst"), "a.rst");
        assert_eq!(adapt_path("../../a.rst", "docs/index.rst"), "../a.rst");
        assert_eq!(adapt_path("/../a.rst", "<string>"), "/a.rst");
        assert_eq!(adapt_path("/x/a.rst", "docs/index.rst"), "/x/a.rst");
        assert_eq!(adapt_path("a.rst", "index.rst"), "a.rst");
    }

    #[test]
    fn messages() {
        let error = FileError::NotFound;
        assert_eq!(
            error.message("/include 11.rst"),
            "[Errno 2] No such file or directory: '/include 11.rst'"
        );
        assert!(error.is_os_error());
        assert!(!FileError::NotAllowed.is_os_error());
    }
}
