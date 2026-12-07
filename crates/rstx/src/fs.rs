// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A [`FileResolver`] that reads files below one directory.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use rstx_core::{FileError, FileRequest, FileResolver};

/// Reads the files directives ask for from the file system, but only files
/// inside a root directory (after resolving symbolic links). It reads only
/// regular files, not named pipes or devices, and no more than the input
/// size limit leaves ([`FileRequest::max_bytes`]).
///
/// Relative paths are relative to the working directory at the time the
/// resolver was made, like the paths docutils opens.
///
/// ```no_run
/// let files = rstx::fs::DirResolver::new("docs")?;
/// let mut host = rstx::Host::default();
/// host.files = Some(&files);
/// let mut opts = rstx::ParseOptions::default();
/// opts.file_insertion_enabled = true;
/// let doc = rstx::parse_with(".. include:: docs/part.rst\n", &opts, &host);
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct DirResolver {
    root: PathBuf,
    base: PathBuf,
}

impl DirResolver {
    /// A resolver for the files below `root`.
    ///
    /// # Errors
    ///
    /// If `root` or the working directory cannot be resolved.
    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        Ok(DirResolver {
            root: root.as_ref().canonicalize()?,
            base: std::env::current_dir()?,
        })
    }
}

impl FileResolver for DirResolver {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        let path = self.base.join(request.path);
        let path = path.canonicalize().map_err(|e| file_error(&e))?;
        if !path.starts_with(&self.root) {
            return Err(FileError::NotAllowed);
        }
        let metadata = std::fs::metadata(&path).map_err(|e| file_error(&e))?;
        if !metadata.is_file() && !metadata.is_dir() {
            // A named pipe or a device could block or never end.
            return Err(FileError::Other("not a regular file".to_owned()));
        }
        let max = u64::try_from(request.max_bytes).unwrap_or(u64::MAX);
        if metadata.len() > max {
            return Err(FileError::TooLarge);
        }
        // At most one byte more than allowed, in case the file grew.
        let mut data = Vec::new();
        std::fs::File::open(&path)
            .and_then(|file| file.take(max.saturating_add(1)).read_to_end(&mut data))
            .map_err(|e| file_error(&e))?;
        if data.len() > request.max_bytes {
            return Err(FileError::TooLarge);
        }
        Ok(data)
    }
}

fn file_error(error: &io::Error) -> FileError {
    match error.kind() {
        io::ErrorKind::NotFound => FileError::NotFound,
        io::ErrorKind::PermissionDenied => FileError::PermissionDenied,
        _ => FileError::Other(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn stays_inside_root() {
        let dir = std::env::temp_dir().join(format!("rstx-fs-test-{}", std::process::id()));
        let inner = dir.join("root");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("a.rst"), "A\n").unwrap();
        std::fs::write(dir.join("secret.rst"), "S\n").unwrap();
        let files = DirResolver::new(&inner).unwrap();
        let request = |path: &str| {
            let path = inner.join(path);
            let path = path.to_str().unwrap().to_owned();
            files.read(&FileRequest::new(&path, "include"))
        };
        assert_eq!(request("a.rst"), Ok(b"A\n".to_vec()));
        assert_eq!(request("../secret.rst"), Err(FileError::NotAllowed));
        assert_eq!(request("missing.rst"), Err(FileError::NotFound));

        // Files larger than the request allows are not read.
        let path = inner.join("a.rst");
        let path = path.to_str().unwrap();
        let mut sized = FileRequest::new(path, "include");
        sized.max_bytes = 2;
        assert_eq!(files.read(&sized), Ok(b"A\n".to_vec()));
        sized.max_bytes = 1;
        assert_eq!(files.read(&sized), Err(FileError::TooLarge));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn reads_only_regular_files() {
        // Reading a device could block or never end.
        let files = DirResolver::new("/dev").unwrap();
        assert_eq!(
            files.read(&FileRequest::new("/dev/zero", "include")),
            Err(FileError::Other("not a regular file".to_owned()))
        );
    }
}
