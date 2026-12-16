// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parser options, set one by one through option ids, so that new options
//! never change the ABI.

use std::ffi::c_char;

use crate::guard::{Error, guard};
use crate::rstx_status;

/// Parser options. Create them with `rstx_options_new` (which gives the
/// defaults, safe for untrusted input), free them with
/// `rstx_options_free`.
pub struct rstx_options {
    pub(crate) opts: rstx::ParseOptions,
    /// What directives read files with, if anything.
    pub(crate) files: Option<crate::files::Files>,
    /// What resolves cross-references the document cannot, if anything.
    pub(crate) xrefs: Option<crate::xrefs::Resolver>,
    /// The directives and roles the host defines.
    pub(crate) extensions: Option<rstx::Extensions>,
}

/// An option id, for `rstx_options_set_int` and `rstx_options_set_str`.
pub type rstx_option = i32;

/// Allow the `raw` directive and role (0 or 1; default 0).
pub const RSTX_OPT_RAW_ENABLED: rstx_option = 1;
/// Allow directives that read files (0 or 1; default 0).
pub const RSTX_OPT_FILE_INSERTION_ENABLED: rstx_option = 2;
/// Replace invalid UTF-8 with U+FFFD instead of refusing the input (0 or
/// 1; default 0).
pub const RSTX_OPT_LOSSY_UTF8: rstx_option = 3;
/// Ignore a byte order mark at the start of the input (0 or 1; default 0).
pub const RSTX_OPT_STRIP_BOM: rstx_option = 4;
/// The lowest level of system messages kept in the document: 0 (debug) to
/// 4 (severe), 5 for none (default 2, warnings).
pub const RSTX_OPT_REPORT_LEVEL: rstx_option = 5;
/// The column width of a tab stop (default 8).
pub const RSTX_OPT_TAB_WIDTH: rstx_option = 6;
/// The time the `date` directive formats, in seconds since the Unix epoch
/// (UTC). Without it, the directive reports an error.
pub const RSTX_OPT_DATE: rstx_option = 7;
/// The longest line, in characters, of a document that is parsed (default
/// 10000).
pub const RSTX_OPT_LINE_LENGTH_LIMIT: rstx_option = 8;
/// The title of a lone top-level section becomes the document title (0 or
/// 1; default 1).
pub const RSTX_OPT_DOCTITLE_XFORM: rstx_option = 9;
/// A field list at the start becomes the bibliographic information (0 or
/// 1; default 1).
pub const RSTX_OPT_DOCINFO_XFORM: rstx_option = 10;
/// The title of a section's lone subsection becomes its subtitle (0 or 1;
/// default 0).
pub const RSTX_OPT_SECTSUBTITLE_XFORM: rstx_option = 11;
/// Run the standard transforms after parsing (0 or 1; default 1).
pub const RSTX_OPT_APPLY_TRANSFORMS: rstx_option = 12;
/// Typographic quotes and dashes: one of the `RSTX_SMART_QUOTES_*` values
/// (default off).
pub const RSTX_OPT_SMART_QUOTES: rstx_option = 13;
/// Code highlighting: one of the `RSTX_SYNTAX_HIGHLIGHT_*` values (default
/// none).
pub const RSTX_OPT_SYNTAX_HIGHLIGHT: rstx_option = 14;
/// Implicit targets such as sections get ids while parsing, as docutils'
/// `legacy_ids` setting does (0 or 1; default 1).
pub const RSTX_OPT_LEGACY_IDS: rstx_option = 15;
/// Remove comments (0 or 1; default 0).
pub const RSTX_OPT_STRIP_COMMENTS: rstx_option = 16;
/// The largest input, in bytes, the parser accepts.
pub const RSTX_OPT_MAX_INPUT_BYTES: rstx_option = 17;
/// The deepest nesting of body elements.
pub const RSTX_OPT_MAX_NESTING_DEPTH: rstx_option = 18;
/// The most nodes of one document (default 2,000,000; every 256 bytes of
/// their text and attribute values count as a node too).
pub const RSTX_OPT_MAX_NODES: rstx_option = 19;
/// The deepest nesting of substitution references.
pub const RSTX_OPT_MAX_SUBSTITUTION_DEPTH: rstx_option = 20;
/// The most bytes substitution expansion may produce.
pub const RSTX_OPT_MAX_SUBSTITUTION_BYTES: rstx_option = 21;
/// The deepest nesting of `include` directives.
pub const RSTX_OPT_MAX_INCLUDE_DEPTH: rstx_option = 22;
/// The most cells of one table.
pub const RSTX_OPT_MAX_TABLE_CELLS: rstx_option = 23;
/// The document's language, a BCP 47 tag such as `de` (a string option;
/// default `en`).
pub const RSTX_OPT_LANGUAGE_CODE: rstx_option = 24;
/// The name of the source in messages (a string option; default
/// `<string>`).
pub const RSTX_OPT_SOURCE_NAME: rstx_option = 25;
/// The most nodes per byte of input (the document and the files directives
/// read), but at least 100,000; 0 turns this limit off (default 2).
pub const RSTX_OPT_MAX_NODES_PER_INPUT_BYTE: rstx_option = 26;
/// The prefix of automatic ids, `%` standing for the tag name at its end
/// (a string option; default `%`, Sphinx uses `id`).
pub const RSTX_OPT_AUTO_ID_PREFIX: rstx_option = 27;
/// The directives and roles: `RSTX_DIALECT_DOCUTILS` (the default) or
/// `RSTX_DIALECT_SPHINX`, which adds the single-document Sphinx subset.
pub const RSTX_OPT_DIALECT: rstx_option = 28;

/// Sphinx's tags for the Sphinx subset's `only` directive, separated by
/// whitespace (a string option; by default none are set, and `only`
/// keeps its content).
pub const RSTX_OPT_TAGS: rstx_option = 29;
/// The role of interpreted text without one (a string option; Sphinx's
/// `default_role`), such as `literal`; an empty string restores docutils'
/// default.
pub const RSTX_OPT_DEFAULT_ROLE: rstx_option = 30;
/// Remove the whitespace before footnote references (0 or 1; default 0),
/// docutils' `trim_footnote_reference_space`.
pub const RSTX_OPT_TRIM_FOOTNOTE_REFERENCE_SPACE: rstx_option = 31;
/// Where section titles link back to from a table of contents, unless the
/// `contents` directive says (docutils' `toc_backlinks`):
/// `RSTX_TOC_BACKLINKS_ENTRY` (the default), `RSTX_TOC_BACKLINKS_TOP` or
/// `RSTX_TOC_BACKLINKS_NONE`.
pub const RSTX_OPT_TOC_BACKLINKS: rstx_option = 32;
/// Leave tables of contents to the writer (0 or 1; default 0), docutils'
/// `use_latex_toc`: the LaTeX writer then writes `\tableofcontents`.
/// `rstx_convert` sets it for LaTeX.
pub const RSTX_OPT_TOC_BY_WRITER: rstx_option = 33;
/// Leave section numbers to the writer (0 or 1; default 0), docutils'
/// `sectnum_xform` off: LaTeX numbers the sections.
pub const RSTX_OPT_SECTNUM_BY_WRITER: rstx_option = 34;
/// Leave citation references without a citation to the writer (0 or 1;
/// default 0), for the LaTeX writer's `RSTX_RENDER_LATEX_BIBTEX`.
pub const RSTX_OPT_CITATIONS_BY_WRITER: rstx_option = 35;
/// Keep system messages in the document with `RSTX_DIALECT_SPHINX` (0 or
/// 1; default 0), Sphinx's `keep_warnings`; Sphinx removes them.
pub const RSTX_OPT_KEEP_WARNINGS: rstx_option = 36;

/// `RSTX_OPT_TOC_BACKLINKS`: to the title's entry in the table of contents.
pub const RSTX_TOC_BACKLINKS_ENTRY: i64 = 0;
/// `RSTX_OPT_TOC_BACKLINKS`: to the table of contents.
pub const RSTX_TOC_BACKLINKS_TOP: i64 = 1;
/// `RSTX_OPT_TOC_BACKLINKS`: nowhere.
pub const RSTX_TOC_BACKLINKS_NONE: i64 = 2;

/// `RSTX_OPT_DIALECT`: docutils' directives and roles.
pub const RSTX_DIALECT_DOCUTILS: i64 = 0;
/// `RSTX_OPT_DIALECT`: docutils' and those of the Sphinx subset.
pub const RSTX_DIALECT_SPHINX: i64 = 1;

/// `RSTX_OPT_SMART_QUOTES`: ASCII quotes and dashes stay.
pub const RSTX_SMART_QUOTES_OFF: i64 = 0;
/// `RSTX_OPT_SMART_QUOTES`: the quotes of the text's language.
pub const RSTX_SMART_QUOTES_ON: i64 = 1;
/// `RSTX_OPT_SMART_QUOTES`: the language's alternative quotes.
pub const RSTX_SMART_QUOTES_ALTERNATIVE: i64 = 2;

/// `RSTX_OPT_SYNTAX_HIGHLIGHT`: code stays plain text (the default).
pub const RSTX_SYNTAX_HIGHLIGHT_NONE: i64 = 0;
/// `RSTX_OPT_SYNTAX_HIGHLIGHT`: docutils' default `long`: code is split
/// into tokens with the long names of Pygments' token types as classes
/// (`keyword constant`).
pub const RSTX_SYNTAX_HIGHLIGHT_LONG: i64 = 1;
/// `RSTX_OPT_SYNTAX_HIGHLIGHT`: docutils' `short`: tokens with Pygments'
/// short class names (`kc`).
pub const RSTX_SYNTAX_HIGHLIGHT_SHORT: i64 = 2;

/// Creates options with the defaults and stores them in `*out`.
///
/// # Safety
///
/// `out` must be valid for writing a pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_new(out: *mut *mut rstx_options) -> rstx_status {
    guard(|| {
        if out.is_null() {
            return Err(Error::NullPointer);
        }
        let handle = Box::into_raw(Box::new(rstx_options {
            opts: rstx::ParseOptions::default(),
            files: None,
            xrefs: None,
            extensions: None,
        }));
        // SAFETY: `out` is non-NULL and the caller guarantees it is
        // writable.
        unsafe { out.write(handle) };
        Ok(())
    })
}

/// Frees options. `NULL` is ignored.
///
/// # Safety
///
/// `options` must be `NULL` or options from `rstx_options_new` that were
/// not freed before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_free(options: *mut rstx_options) {
    if !options.is_null() {
        // SAFETY: the caller guarantees the handle came from
        // `Box::into_raw` in `rstx_options_new` and is freed only once.
        drop(unsafe { Box::from_raw(options) });
    }
}

/// Sets the integer (or flag) option `option` to `value`. Fails with
/// `RSTX_ERROR_INVALID_ARGUMENT` for an unknown or string option, or a
/// value out of range.
///
/// # Safety
///
/// `options` must be a live options handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_set_int(
    options: *mut rstx_options,
    option: rstx_option,
    value: i64,
) -> rstx_status {
    guard(|| {
        // SAFETY: the caller guarantees a live handle (or NULL).
        let opts = &mut unsafe { options.as_mut() }.ok_or(Error::NullPointer)?.opts;
        set_int(opts, option, value)
    })
}

fn set_int(opts: &mut rstx::ParseOptions, option: rstx_option, value: i64) -> Result<(), Error> {
    let invalid =
        || Error::InvalidArgument(format!("value {value} out of range for option {option}"));
    let flag = || match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(invalid()),
    };
    let count = || usize::try_from(value).map_err(|_| invalid());
    let count32 = || u32::try_from(value).map_err(|_| invalid());
    match option {
        RSTX_OPT_RAW_ENABLED => opts.raw_enabled = flag()?,
        RSTX_OPT_FILE_INSERTION_ENABLED => opts.file_insertion_enabled = flag()?,
        RSTX_OPT_LOSSY_UTF8 => opts.lossy_utf8 = flag()?,
        RSTX_OPT_STRIP_BOM => opts.strip_bom = flag()?,
        RSTX_OPT_REPORT_LEVEL => {
            opts.report_level = u8::try_from(value)
                .ok()
                .filter(|&l| l <= 5)
                .ok_or_else(invalid)?;
        }
        RSTX_OPT_TAB_WIDTH => {
            opts.tab_width = count32().ok().filter(|&w| w <= 64).ok_or_else(invalid)?
        }
        RSTX_OPT_DATE => opts.date = Some(value),
        RSTX_OPT_LINE_LENGTH_LIMIT => opts.line_length_limit = count()?,
        RSTX_OPT_DOCTITLE_XFORM => opts.doctitle_xform = flag()?,
        RSTX_OPT_DOCINFO_XFORM => opts.docinfo_xform = flag()?,
        RSTX_OPT_SECTSUBTITLE_XFORM => opts.sectsubtitle_xform = flag()?,
        RSTX_OPT_APPLY_TRANSFORMS => opts.apply_transforms = flag()?,
        RSTX_OPT_SMART_QUOTES => {
            opts.smart_quotes = match value {
                RSTX_SMART_QUOTES_OFF => rstx::SmartQuotes::Off,
                RSTX_SMART_QUOTES_ON => rstx::SmartQuotes::On,
                RSTX_SMART_QUOTES_ALTERNATIVE => rstx::SmartQuotes::Alternative,
                _ => return Err(invalid()),
            };
        }
        RSTX_OPT_SYNTAX_HIGHLIGHT => {
            opts.syntax_highlight = match value {
                RSTX_SYNTAX_HIGHLIGHT_NONE => rstx::SyntaxHighlight::None,
                RSTX_SYNTAX_HIGHLIGHT_LONG => rstx::SyntaxHighlight::Long,
                RSTX_SYNTAX_HIGHLIGHT_SHORT => rstx::SyntaxHighlight::Short,
                _ => return Err(invalid()),
            };
        }
        RSTX_OPT_LEGACY_IDS => opts.legacy_ids = flag()?,
        RSTX_OPT_STRIP_COMMENTS => opts.strip_comments = flag()?,
        RSTX_OPT_TRIM_FOOTNOTE_REFERENCE_SPACE => opts.trim_footnote_reference_space = flag()?,
        RSTX_OPT_TOC_BY_WRITER => opts.toc_by_writer = flag()?,
        RSTX_OPT_SECTNUM_BY_WRITER => opts.sectnum_by_writer = flag()?,
        RSTX_OPT_CITATIONS_BY_WRITER => opts.citations_by_writer = flag()?,
        RSTX_OPT_KEEP_WARNINGS => opts.keep_warnings = flag()?,
        RSTX_OPT_TOC_BACKLINKS => {
            opts.toc_backlinks = match value {
                RSTX_TOC_BACKLINKS_ENTRY => rstx::TocBacklinks::Entry,
                RSTX_TOC_BACKLINKS_TOP => rstx::TocBacklinks::Top,
                RSTX_TOC_BACKLINKS_NONE => rstx::TocBacklinks::None,
                _ => return Err(invalid()),
            };
        }
        RSTX_OPT_MAX_INPUT_BYTES => opts.limits.max_input_bytes = count()?,
        RSTX_OPT_MAX_NESTING_DEPTH => opts.limits.max_nesting_depth = count32()?,
        RSTX_OPT_MAX_NODES => opts.limits.max_nodes = count32()?,
        RSTX_OPT_MAX_SUBSTITUTION_DEPTH => opts.limits.max_substitution_depth = count32()?,
        RSTX_OPT_MAX_SUBSTITUTION_BYTES => opts.limits.max_substitution_bytes = count()?,
        RSTX_OPT_MAX_INCLUDE_DEPTH => opts.limits.max_include_depth = count32()?,
        RSTX_OPT_MAX_TABLE_CELLS => opts.limits.max_table_cells = count32()?,
        RSTX_OPT_MAX_NODES_PER_INPUT_BYTE => {
            opts.limits.max_nodes_per_input_byte = count32()?;
        }
        RSTX_OPT_DIALECT => {
            opts.dialect = match value {
                RSTX_DIALECT_DOCUTILS => rstx::Dialect::Docutils,
                RSTX_DIALECT_SPHINX => rstx::Dialect::SphinxSubset,
                _ => return Err(invalid()),
            };
        }
        _ => {
            return Err(Error::InvalidArgument(format!(
                "{option} is not an integer option"
            )));
        }
    }
    Ok(())
}

/// Sets the string option `option` to the `len` bytes of UTF-8 at `value`.
/// Fails with `RSTX_ERROR_INVALID_ARGUMENT` for an unknown or integer
/// option, and `RSTX_ERROR_INVALID_UTF8` for a value that is not UTF-8.
///
/// # Safety
///
/// `options` must be a live options handle and `value` must point to `len`
/// readable bytes (it may be `NULL` if `len` is 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_set_str(
    options: *mut rstx_options,
    option: rstx_option,
    value: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: the caller guarantees a live handle (or NULL).
        let opts = &mut unsafe { options.as_mut() }.ok_or(Error::NullPointer)?.opts;
        // SAFETY: the caller guarantees `len` readable bytes at `value`.
        let value = unsafe { crate::str_arg(value, len) }?;
        match option {
            RSTX_OPT_LANGUAGE_CODE => value.clone_into(&mut opts.language_code),
            RSTX_OPT_SOURCE_NAME => value.clone_into(&mut opts.source_name),
            RSTX_OPT_AUTO_ID_PREFIX => value.clone_into(&mut opts.auto_id_prefix),
            RSTX_OPT_TAGS => {
                opts.tags = Some(value.split_whitespace().map(str::to_owned).collect());
            }
            RSTX_OPT_DEFAULT_ROLE => {
                opts.default_role = (!value.is_empty()).then(|| value.to_owned());
            }
            _ => {
                return Err(Error::InvalidArgument(format!(
                    "{option} is not a string option"
                )));
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RSTX_ERROR_INVALID_ARGUMENT, RSTX_OK};
    use std::ptr;

    #[test]
    fn options() {
        let mut options = ptr::null_mut();
        // SAFETY: valid out-pointer; the handle is used while live and
        // freed once.
        unsafe {
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_RAW_ENABLED, 1),
                RSTX_OK
            );
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_RAW_ENABLED, 2),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_REPORT_LEVEL, 6),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_LANGUAGE_CODE, 1),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            assert_eq!(
                rstx_options_set_int(options, 999, 1),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            let de = "de";
            assert_eq!(
                rstx_options_set_str(
                    options,
                    RSTX_OPT_LANGUAGE_CODE,
                    de.as_ptr().cast(),
                    de.len()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_MAX_NODES_PER_INPUT_BYTE, 0),
                RSTX_OK
            );
            let prefix = "id";
            assert_eq!(
                rstx_options_set_str(
                    options,
                    RSTX_OPT_AUTO_ID_PREFIX,
                    prefix.as_ptr().cast(),
                    prefix.len()
                ),
                RSTX_OK
            );
            assert_eq!((*options).opts.auto_id_prefix, "id");
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_DIALECT, RSTX_DIALECT_SPHINX),
                RSTX_OK
            );
            assert_eq!((*options).opts.dialect, rstx::Dialect::SphinxSubset);
            let tags = " html  draft ";
            assert_eq!(
                rstx_options_set_str(options, RSTX_OPT_TAGS, tags.as_ptr().cast(), tags.len()),
                RSTX_OK
            );
            assert_eq!(
                (*options).opts.tags,
                Some(vec!["html".to_owned(), "draft".to_owned()])
            );
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_DIALECT, 2),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            assert_eq!(
                rstx_options_set_int(options, RSTX_OPT_KEEP_WARNINGS, 1),
                RSTX_OK
            );
            assert!((*options).opts.keep_warnings);
            assert!((*options).opts.raw_enabled);
            assert_eq!((*options).opts.language_code, "de");
            assert_eq!((*options).opts.limits.max_nodes_per_input_byte, 0);
            rstx_options_free(options);
        }
    }
}
