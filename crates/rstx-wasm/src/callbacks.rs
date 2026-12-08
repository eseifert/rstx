// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! JavaScript functions the library calls during a parse or render: the
//! `files` function, which reads files for directives and the images the
//! HTML writer embeds, and the `xrefs` function, which resolves
//! cross-references.

use std::cell::RefCell;

use js_sys::{Function, Object, Reflect, Uint8Array};
use rstx::{FileError, FileRequest, FileResolver, Xref, XrefRequest, XrefResolver};
use wasm_bindgen::{JsCast, JsValue};

/// The first exception of a function that is not an expected failure,
/// thrown again once the library returns.
#[derive(Default)]
pub(crate) struct Thrown(RefCell<Option<JsValue>>);

impl Thrown {
    fn keep(&self, error: JsValue) {
        self.0.borrow_mut().get_or_insert(error);
    }

    /// The exception kept, if any.
    pub(crate) fn take(&self) -> Result<(), JsValue> {
        self.0.borrow_mut().take().map_or(Ok(()), Err)
    }
}

/// A `files(path, directive)` function, which returns the file as a
/// string or bytes, or `null` or `undefined` if there is no such file.
pub(crate) struct Files(pub(crate) Function);

impl FileResolver for Files {
    fn read(&self, request: &FileRequest<'_>) -> Result<Vec<u8>, FileError> {
        let result = self.0.call2(
            &JsValue::UNDEFINED,
            &JsValue::from_str(request.path),
            &JsValue::from_str(request.directive),
        );
        let data = match result {
            Ok(value) if value.is_null() || value.is_undefined() => {
                return Err(FileError::NotFound);
            }
            Ok(value) => {
                if let Some(text) = value.as_string() {
                    text.into_bytes()
                } else if let Some(bytes) = value.dyn_ref::<Uint8Array>() {
                    bytes.to_vec()
                } else {
                    return Err(FileError::Other(
                        "the files function returned neither a string nor a Uint8Array".to_owned(),
                    ));
                }
            }
            Err(error) => return Err(file_error(&error)),
        };
        if data.len() > request.max_bytes {
            return Err(FileError::TooLarge);
        }
        Ok(data)
    }
}

/// The error for an exception of the files function: by the `code` of
/// Node.js's errors, else its message.
fn file_error(error: &JsValue) -> FileError {
    let code = Reflect::get(error, &JsValue::from_str("code"))
        .ok()
        .and_then(|c| c.as_string());
    match code.as_deref() {
        Some("ENOENT" | "ENOTDIR") => FileError::NotFound,
        Some("EACCES" | "EPERM") => FileError::PermissionDenied,
        Some("ERR_ACCESS_DENIED") => FileError::NotAllowed,
        _ => FileError::Other(message(error)),
    }
}

/// The message of an exception: `message` of an `Error`, or the value as
/// a string.
fn message(error: &JsValue) -> String {
    if let Some(e) = error.dyn_ref::<js_sys::Error>() {
        return String::from(e.message());
    }
    error
        .as_string()
        .unwrap_or_else(|| "the files function failed".to_owned())
}

/// An `xrefs(ref)` function: `ref` has `domain`, `kind`, `target` and, if
/// the reference has one, `title`; it returns a URI, an object with `uri`
/// and maybe `title`, or `null` or `undefined` for references it does not
/// know.
pub(crate) struct Xrefs {
    pub(crate) function: Function,
    pub(crate) thrown: Thrown,
}

impl XrefResolver for Xrefs {
    fn resolve(&self, request: &XrefRequest<'_>) -> Option<Xref> {
        let reference = Object::new();
        for (key, value) in [
            ("domain", Some(request.domain)),
            ("kind", Some(request.kind)),
            ("target", Some(request.target)),
            ("title", request.title),
        ] {
            if let Some(value) = value {
                let _ = Reflect::set(
                    &reference,
                    &JsValue::from_str(key),
                    &JsValue::from_str(value),
                );
            }
        }
        let value = match self.function.call1(&JsValue::UNDEFINED, &reference) {
            Ok(value) => value,
            Err(error) => {
                self.thrown.keep(error);
                return None;
            }
        };
        if let Some(uri) = value.as_string() {
            return Some(Xref::new(uri));
        }
        if value.is_null() || value.is_undefined() {
            return None;
        }
        let field = |key: &str| {
            Reflect::get(&value, &JsValue::from_str(key))
                .ok()
                .and_then(|v| v.as_string())
        };
        let Some(uri) = field("uri") else {
            self.thrown.keep(
                js_sys::TypeError::new(
                    "the xrefs function must return a string, an object with a uri, or null",
                )
                .into(),
            );
            return None;
        };
        Some(match field("title") {
            Some(title) => Xref::with_title(uri, title),
            None => Xref::new(uri),
        })
    }
}
