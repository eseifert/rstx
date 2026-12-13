// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Python docstrings (`rstx::docstring`): their options and parsing.

use std::ffi::c_char;

use rstx::docstring::{CustomSection, DocstringOptions, DocstringStyle};

use crate::guard::{Error, guard};
use crate::{rstx_document, rstx_options, rstx_status};

/// How docstrings are converted. Create it with
/// `rstx_docstring_options_new`, free it with `rstx_docstring_options_free`.
pub struct rstx_docstring_options {
    options: DocstringOptions,
}

/// An option of `rstx_docstring_options` (`RSTX_DOCSTRING_*`).
pub type rstx_docstring_option = i32;

/// The convention: `RSTX_DOCSTRING_STYLE_AUTO` (the default, Google's and
/// NumPy's), `_REST`, `_GOOGLE` or `_NUMPY`.
pub const RSTX_DOCSTRING_STYLE: rstx_docstring_option = 0;
/// What the docstring documents (a string: `function`, `class`, ...;
/// napoleon's `what`).
pub const RSTX_DOCSTRING_WHAT: rstx_docstring_option = 1;
/// The name of what it documents (a string).
pub const RSTX_DOCSTRING_NAME: rstx_docstring_option = 2;
/// `Examples` sections as admonitions (0 or 1; default 0).
pub const RSTX_DOCSTRING_USE_ADMONITION_FOR_EXAMPLES: rstx_docstring_option = 3;
/// `Notes` sections as admonitions (0 or 1; default 0).
pub const RSTX_DOCSTRING_USE_ADMONITION_FOR_NOTES: rstx_docstring_option = 4;
/// `References` sections as admonitions (0 or 1; default 0).
pub const RSTX_DOCSTRING_USE_ADMONITION_FOR_REFERENCES: rstx_docstring_option = 5;
/// Attributes as `:ivar:` fields (0 or 1; default 0).
pub const RSTX_DOCSTRING_USE_IVAR: rstx_docstring_option = 6;
/// Parameters as `:param:` fields (0 or 1; default 1).
pub const RSTX_DOCSTRING_USE_PARAM: rstx_docstring_option = 7;
/// Return types as `:rtype:` fields (0 or 1; default 1).
pub const RSTX_DOCSTRING_USE_RTYPE: rstx_docstring_option = 8;
/// Keyword arguments as `:keyword:` fields (0 or 1; default 1).
pub const RSTX_DOCSTRING_USE_KEYWORD: rstx_docstring_option = 9;
/// Types as cross-references (0 or 1; default 0).
pub const RSTX_DOCSTRING_PREPROCESS_TYPES: rstx_docstring_option = 10;
/// Markdown code fences as `code-block` directives (0 or 1; default 0).
pub const RSTX_DOCSTRING_MARKDOWN_FENCES: rstx_docstring_option = 11;

/// `RSTX_DOCSTRING_STYLE`: Google's and NumPy's conventions.
pub const RSTX_DOCSTRING_STYLE_AUTO: i64 = 0;
/// `RSTX_DOCSTRING_STYLE`: plain reStructuredText.
pub const RSTX_DOCSTRING_STYLE_REST: i64 = 1;
/// `RSTX_DOCSTRING_STYLE`: Google's convention.
pub const RSTX_DOCSTRING_STYLE_GOOGLE: i64 = 2;
/// `RSTX_DOCSTRING_STYLE`: NumPy's convention.
pub const RSTX_DOCSTRING_STYLE_NUMPY: i64 = 3;

/// Creates options with the defaults and stores them in `*out`.
///
/// # Safety
///
/// `out` must be valid for writing a pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_docstring_options_new(
    out: *mut *mut rstx_docstring_options,
) -> rstx_status {
    guard(|| {
        if out.is_null() {
            return Err(Error::NullPointer);
        }
        let handle = Box::into_raw(Box::new(rstx_docstring_options {
            options: DocstringOptions::default(),
        }));
        // SAFETY: `out` is non-NULL and the caller guarantees it is writable.
        unsafe { out.write(handle) };
        Ok(())
    })
}

/// Frees options. `NULL` is ignored.
///
/// # Safety
///
/// `options` must be `NULL` or options from `rstx_docstring_options_new`
/// that were not freed before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_docstring_options_free(options: *mut rstx_docstring_options) {
    if !options.is_null() {
        // SAFETY: the caller guarantees the handle came from `Box::into_raw`
        // and is freed once.
        drop(unsafe { Box::from_raw(options) });
    }
}

/// Sets the integer (or flag) option `option` to `value`. Fails with
/// `RSTX_ERROR_INVALID_ARGUMENT` for an unknown or string option, or a
/// value out of range.
///
/// # Safety
///
/// `options` must be live options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_docstring_options_set_int(
    options: *mut rstx_docstring_options,
    option: rstx_docstring_option,
    value: i64,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let o = &mut unsafe { options.as_mut() }
            .ok_or(Error::NullPointer)?
            .options;
        let invalid = || Error::InvalidArgument(format!("invalid value {value} for {option}"));
        let flag = || match value {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(invalid()),
        };
        match option {
            RSTX_DOCSTRING_STYLE => {
                o.style = match value {
                    RSTX_DOCSTRING_STYLE_AUTO => DocstringStyle::Auto,
                    RSTX_DOCSTRING_STYLE_REST => DocstringStyle::Rest,
                    RSTX_DOCSTRING_STYLE_GOOGLE => DocstringStyle::Google,
                    RSTX_DOCSTRING_STYLE_NUMPY => DocstringStyle::Numpy,
                    _ => return Err(invalid()),
                };
            }
            RSTX_DOCSTRING_USE_ADMONITION_FOR_EXAMPLES => o.use_admonition_for_examples = flag()?,
            RSTX_DOCSTRING_USE_ADMONITION_FOR_NOTES => o.use_admonition_for_notes = flag()?,
            RSTX_DOCSTRING_USE_ADMONITION_FOR_REFERENCES => {
                o.use_admonition_for_references = flag()?;
            }
            RSTX_DOCSTRING_USE_IVAR => o.use_ivar = flag()?,
            RSTX_DOCSTRING_USE_PARAM => o.use_param = flag()?,
            RSTX_DOCSTRING_USE_RTYPE => o.use_rtype = flag()?,
            RSTX_DOCSTRING_USE_KEYWORD => o.use_keyword = flag()?,
            RSTX_DOCSTRING_PREPROCESS_TYPES => o.preprocess_types = flag()?,
            RSTX_DOCSTRING_MARKDOWN_FENCES => o.markdown_fences = flag()?,
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "{option} is not an integer option"
                )));
            }
        }
        Ok(())
    })
}

/// Sets the string option `option` to the `len` bytes of UTF-8 at `value`.
/// Fails with `RSTX_ERROR_INVALID_ARGUMENT` for an unknown or integer
/// option, and `RSTX_ERROR_INVALID_UTF8` for a value that is not UTF-8.
///
/// # Safety
///
/// `options` must be live options and `value` must point to `len` readable
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_docstring_options_set_str(
    options: *mut rstx_docstring_options,
    option: rstx_docstring_option,
    value: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let o = &mut unsafe { options.as_mut() }
            .ok_or(Error::NullPointer)?
            .options;
        // SAFETY: guaranteed by the caller.
        let value = unsafe { crate::str_arg(value, len) }?;
        match option {
            RSTX_DOCSTRING_WHAT => value.clone_into(&mut o.what),
            RSTX_DOCSTRING_NAME => value.clone_into(&mut o.name),
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "{option} is not a string option"
                )));
            }
        }
        Ok(())
    })
}

/// Adds a type alias: `name` is written as `target` (napoleon's
/// `napoleon_type_aliases`).
///
/// # Safety
///
/// `options` must be live options; `name` and `target` must point to
/// readable bytes of their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_docstring_options_add_type_alias(
    options: *mut rstx_docstring_options,
    name: *const c_char,
    name_len: usize,
    target: *const c_char,
    target_len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let o = &mut unsafe { options.as_mut() }
            .ok_or(Error::NullPointer)?
            .options;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?.to_owned();
        // SAFETY: guaranteed by the caller.
        let target = unsafe { crate::str_arg(target, target_len) }?.to_owned();
        o.type_aliases.push((name, target));
        Ok(())
    })
}

/// Adds a section (napoleon's `napoleon_custom_sections`): `name`, parsed
/// as the section `like` (a known section, `params_style` or
/// `returns_style`), or a generic section if `like_len` is 0.
///
/// # Safety
///
/// `options` must be live options; `name` and `like` must point to
/// readable bytes of their lengths (`like` may be `NULL` if `like_len` is
/// 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_docstring_options_add_section(
    options: *mut rstx_docstring_options,
    name: *const c_char,
    name_len: usize,
    like: *const c_char,
    like_len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let o = &mut unsafe { options.as_mut() }
            .ok_or(Error::NullPointer)?
            .options;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?.to_owned();
        // SAFETY: guaranteed by the caller.
        let like = unsafe { crate::str_arg(like, like_len) }?;
        o.custom_sections.push(if like.is_empty() {
            CustomSection::Generic(name)
        } else {
            CustomSection::Alias(name, like.to_owned())
        });
        Ok(())
    })
}

/// Parses the docstring of `len` bytes of UTF-8 at `src`, converted with
/// `docstring_options` and parsed with `options` (either `NULL` for the
/// defaults; set `RSTX_OPT_DIALECT` to `RSTX_DIALECT_SPHINX` for Sphinx's
/// fields and roles, as docstrings usually need), and stores the document
/// in `*out`. Its spans and diagnostics point into `src`.
///
/// # Safety
///
/// As `rstx_parse`; `docstring_options` must be `NULL` or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_parse_docstring(
    src: *const c_char,
    len: usize,
    docstring_options: *const rstx_docstring_options,
    options: *const rstx_options,
    out: *mut *mut rstx_document,
) -> rstx_status {
    guard(|| {
        if out.is_null() {
            return Err(Error::NullPointer);
        }
        // SAFETY: guaranteed by the caller.
        let src = unsafe { crate::str_arg(src, len) }?;
        let defaults = DocstringOptions::default();
        // SAFETY: guaranteed by the caller.
        let docstring = unsafe { docstring_options.as_ref() }.map_or(&defaults, |o| &o.options);
        let parse_defaults = rstx::ParseOptions::default();
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_ref() };
        let opts = options.map_or(&parse_defaults, |o| &o.opts);
        let host = crate::host_of(options);
        let doc = rstx::docstring::parse_with(src, docstring, opts, &host).map_err(Error::Input)?;
        let handle = Box::into_raw(Box::new(rstx_document { doc }));
        // SAFETY: `out` is non-NULL and the caller guarantees it is writable.
        unsafe { out.write(handle) };
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_ERROR_INVALID_ARGUMENT, RSTX_OK, rstx_document_free};
    use std::ptr;

    #[test]
    fn parses_docstrings() {
        let src = "Summary.\n\n    More *text*.\n";
        let (mut options, mut doc) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(rstx_docstring_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_docstring_options_set_int(
                    options,
                    RSTX_DOCSTRING_STYLE,
                    RSTX_DOCSTRING_STYLE_REST
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_docstring_options_set_int(options, RSTX_DOCSTRING_STYLE, 9),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            let what = "function";
            assert_eq!(
                rstx_docstring_options_set_str(
                    options,
                    RSTX_DOCSTRING_WHAT,
                    what.as_ptr().cast(),
                    what.len()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_parse_docstring(
                    src.as_ptr().cast(),
                    src.len(),
                    options,
                    ptr::null(),
                    &raw mut doc
                ),
                RSTX_OK
            );
            let document = &(*doc).doc;
            // The positions point into the docstring.
            assert_eq!(document.source(), src);
            let tree = rstx::pseudoxml::to_string(document);
            assert!(tree.contains("<emphasis>\n            text"), "{tree}");
            rstx_document_free(doc);
            rstx_docstring_options_free(options);
        }
    }
}
