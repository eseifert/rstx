// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives and roles the host defines with callbacks
//! (`rstx::extension`): a registry, and the context a callback builds its
//! nodes with.

use std::ffi::{c_char, c_void};

use rstx::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionValue, Role,
    RoleContext, RoleError,
};
use rstx::{AttrValue, Level, NodeId, NodeKind};

use crate::guard::{Error, guard};
use crate::{rstx_options, rstx_status};

/// Directives and roles defined by callbacks. Create it with
/// `rstx_extensions_new`, free it with `rstx_extensions_free`; options
/// take a copy with `rstx_options_set_extensions`.
pub struct rstx_extensions {
    ext: Extensions,
}

/// What a directive or role callback runs with: its parts and the means to
/// build its nodes. It is valid only during the callback.
pub struct rstx_extension_context {
    kind: Context,
    /// The nodes that take the place of the directive or role.
    nodes: Vec<NodeId>,
    /// The error the callback set, with its level.
    error: Option<(Level, String)>,
    /// The content of a directive, its lines joined.
    content: Option<String>,
}

/// The context of the running callback.
enum Context {
    Directive(*mut DirectiveContext<'static>),
    Role(*mut RoleContext<'static>),
}

/// A directive or role callback: builds its nodes with the functions
/// `rstx_context_*` on `cx` and returns `RSTX_OK`, or returns another
/// status after `rstx_context_set_error` (or without it, for a generic
/// error). It is called on the thread that parses, during
/// `rstx_parse`, possibly on several threads at once if documents are
/// parsed in parallel, and must not unwind (throw C++ exceptions) into the
/// library.
pub type rstx_extension_fn = Option<
    unsafe extern "C" fn(user_data: *mut c_void, cx: *mut rstx_extension_context) -> rstx_status,
>;

/// The callback without `Option`.
type Callback = unsafe extern "C" fn(*mut c_void, *mut rstx_extension_context) -> rstx_status;

/// `rstx_extensions_add_directive` flags: the final argument may contain
/// whitespace.
pub const RSTX_DIRECTIVE_FINAL_ARGUMENT_WHITESPACE: u32 = 1;
/// `rstx_extensions_add_directive` flags: the directive takes content.
pub const RSTX_DIRECTIVE_CONTENT: u32 = 2;

/// A callback and its user data, which the host lets run on any thread.
#[derive(Clone, Copy)]
struct Hook(Callback, *mut c_void);

// SAFETY: `rstx_extensions_add_directive` and `_add_role` document that
// callbacks may run on any thread that parses; the host guarantees that
// the callback and its user data allow that.
unsafe impl Send for Hook {}
// SAFETY: as for `Send`.
unsafe impl Sync for Hook {}

impl Hook {
    /// Runs the callback with `kind`; its nodes, or its error.
    fn call(self, kind: Context) -> Result<Vec<NodeId>, (Level, String)> {
        let mut cx = rstx_extension_context {
            kind,
            nodes: Vec::new(),
            error: None,
            content: None,
        };
        let Hook(callback, user_data) = self;
        // SAFETY: the host guaranteed, when it added the callback, that it
        // can be called with its user data; `cx` is valid for the call.
        let status = unsafe { callback(user_data, &raw mut cx) };
        match (status, cx.error) {
            (crate::RSTX_OK, None) => Ok(cx.nodes),
            (_, Some(error)) => Err(error),
            (status, None) => Err((Level::Error, format!("the callback failed ({status})"))),
        }
    }
}

/// A directive defined by a callback.
struct CDirective {
    hook: Hook,
    spec: DirectiveSpec,
}

impl Directive for CDirective {
    fn spec(&self) -> DirectiveSpec {
        self.spec.clone()
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        // The lifetime is erased for the callback, during which `cx` lives.
        let cx: *mut DirectiveContext<'_> = cx;
        self.hook
            .call(Context::Directive(cx.cast()))
            .map_err(|(level, message)| DirectiveError::new(level, message))
    }
}

/// A role defined by a callback.
struct CRole {
    hook: Hook,
}

impl Role for CRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let cx: *mut RoleContext<'_> = cx;
        self.hook
            .call(Context::Role(cx.cast()))
            .map_err(|(level, message)| RoleError::new(level, message))
    }
}

/// Creates an empty registry and stores it in `*out`.
///
/// # Safety
///
/// `out` must be valid for writing a pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_extensions_new(out: *mut *mut rstx_extensions) -> rstx_status {
    guard(|| {
        if out.is_null() {
            return Err(Error::NullPointer);
        }
        let handle = Box::into_raw(Box::new(rstx_extensions {
            ext: Extensions::new(),
        }));
        // SAFETY: `out` is non-NULL and the caller guarantees it is writable.
        unsafe { out.write(handle) };
        Ok(())
    })
}

/// Frees a registry. `NULL` is ignored.
///
/// # Safety
///
/// `ext` must be `NULL` or a registry from `rstx_extensions_new` that was
/// not freed before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_extensions_free(ext: *mut rstx_extensions) {
    if !ext.is_null() {
        // SAFETY: the caller guarantees the handle came from `Box::into_raw`
        // and is freed once.
        drop(unsafe { Box::from_raw(ext) });
    }
}

/// Adds the directive `name` (`name_len` bytes of UTF-8), which takes
/// `required` and `optional` arguments, any options (as text), and
/// content if `flags` has `RSTX_DIRECTIVE_CONTENT`; `run` builds its nodes.
/// A directive registered under a name takes precedence over a standard
/// one.
///
/// # Safety
///
/// `ext` must be a live registry and `name` must point to `name_len`
/// readable bytes; `run` must be callable with `user_data`, on any thread
/// that parses, for as long as options or documents use the registry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_extensions_add_directive(
    ext: *mut rstx_extensions,
    name: *const c_char,
    name_len: usize,
    required: u32,
    optional: u32,
    flags: u32,
    run: rstx_extension_fn,
    user_data: *mut c_void,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let ext = unsafe { ext.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?;
        let run = run.ok_or(Error::NullPointer)?;
        let spec = DirectiveSpec::new()
            .arguments(required as usize, optional as usize)
            .final_argument_whitespace(flags & RSTX_DIRECTIVE_FINAL_ARGUMENT_WHITESPACE != 0)
            .any_options(true)
            .content(flags & RSTX_DIRECTIVE_CONTENT != 0);
        let hook = Hook(run, user_data);
        ext.ext.add_directive(name, CDirective { hook, spec });
        Ok(())
    })
}

/// Adds the role `name` (`name_len` bytes of UTF-8); `run` builds its
/// nodes.
///
/// # Safety
///
/// As `rstx_extensions_add_directive`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_extensions_add_role(
    ext: *mut rstx_extensions,
    name: *const c_char,
    name_len: usize,
    run: rstx_extension_fn,
    user_data: *mut c_void,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let ext = unsafe { ext.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?;
        let run = run.ok_or(Error::NullPointer)?;
        let hook = Hook(run, user_data);
        ext.ext.add_role(name, CRole { hook });
        Ok(())
    })
}

/// Parses with the directives and roles of `ext` (a copy: `ext` can be
/// changed or freed afterwards); `NULL` removes them.
///
/// # Safety
///
/// `options` must be live options and `ext` `NULL` or a live registry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_options_set_extensions(
    options: *mut rstx_options,
    ext: *const rstx_extensions,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let options = unsafe { options.as_mut() }.ok_or(Error::NullPointer)?;
        // SAFETY: guaranteed by the caller.
        options.extensions = unsafe { ext.as_ref() }.map(|e| e.ext.clone());
        Ok(())
    })
}

/// The running context of `cx`.
///
/// # Safety
///
/// `cx` must be `NULL` or the context a callback was called with, during
/// the callback.
unsafe fn context<'a>(
    cx: *mut rstx_extension_context,
) -> Result<&'a mut rstx_extension_context, Error> {
    // SAFETY: guaranteed by the caller.
    unsafe { cx.as_mut() }.ok_or(Error::NullPointer)
}

/// Runs `f` with the directive context of `cx`.
fn directive<T>(
    cx: &mut rstx_extension_context,
    f: impl FnOnce(&mut DirectiveContext<'static>) -> T,
) -> Result<T, Error> {
    match cx.kind {
        // SAFETY: the pointer is the context of the running callback (the
        // caller of the public function guarantees that `cx` is used during
        // it), which outlives this call.
        Context::Directive(d) => Ok(f(unsafe { &mut *d })),
        Context::Role(_) => Err(Error::InvalidArgument("not a directive".into())),
    }
}

/// Runs `f` with the role context of `cx`.
fn role<T>(
    cx: &mut rstx_extension_context,
    f: impl FnOnce(&mut RoleContext<'static>) -> T,
) -> Result<T, Error> {
    match cx.kind {
        // SAFETY: as in `directive`.
        Context::Role(r) => Ok(f(unsafe { &mut *r })),
        Context::Directive(_) => Err(Error::InvalidArgument("not a role".into())),
    }
}

/// Writes `text` to `*ptr` and `*len`.
///
/// # Safety
///
/// `ptr` and `len` must be valid for writing.
unsafe fn write_str(text: &str, ptr: *mut *const c_char, len: *mut usize) -> Result<(), Error> {
    if ptr.is_null() || len.is_null() {
        return Err(Error::NullPointer);
    }
    // SAFETY: both are non-NULL and the caller guarantees they are writable.
    unsafe {
        ptr.write(text.as_ptr().cast());
        len.write(text.len());
    }
    Ok(())
}

/// Stores the name of the directive or role, as written, in `*ptr` and
/// `*len` (valid during the callback).
///
/// # Safety
///
/// `cx` must be the context of the running callback; `ptr` and `len` must
/// be valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_name(
    cx: *mut rstx_extension_context,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let name: *const str = match cx.kind {
            Context::Directive(_) => directive(cx, |d| std::ptr::from_ref(d.name()))?,
            Context::Role(_) => role(cx, |r| std::ptr::from_ref(r.name()))?,
        };
        // SAFETY: the name lives as long as the callback's context, and the
        // caller is guaranteed to use it only during the callback.
        unsafe { write_str(&*name, ptr, len) }
    })
}

/// Stores the number of a directive's arguments in `*count`.
///
/// # Safety
///
/// `cx` must be the context of a running directive callback and `count`
/// valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_argument_count(
    cx: *mut rstx_extension_context,
    count: *mut u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let n = directive(cx, |d| d.arguments().len())?;
        if count.is_null() {
            return Err(Error::NullPointer);
        }
        // SAFETY: non-NULL and guaranteed writable.
        unsafe { count.write(u32::try_from(n).unwrap_or(u32::MAX)) };
        Ok(())
    })
}

/// Stores argument `index` of a directive in `*ptr` and `*len`.
///
/// # Safety
///
/// As `rstx_context_name`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_argument(
    cx: *mut rstx_extension_context,
    index: u32,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let argument = directive(cx, |d| {
            d.arguments()
                .get(index as usize)
                .map(|a| std::ptr::from_ref(a.as_str()))
        })?
        .ok_or_else(|| Error::NotFound(format!("no argument {index}")))?;
        // SAFETY: as in `rstx_context_name`.
        unsafe { write_str(&*argument, ptr, len) }
    })
}

/// Stores the value of a directive's option `name` (`name_len` bytes,
/// lowercase) in `*ptr` and `*len`: empty for an option without a value.
/// Fails with `RSTX_ERROR_NOT_FOUND` if the option was not given.
///
/// # Safety
///
/// As `rstx_context_name`; `name` must point to `name_len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_option(
    cx: *mut rstx_extension_context,
    name: *const c_char,
    name_len: usize,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?;
        let value = directive(cx, |d| match d.option(name) {
            Some(OptionValue::Str(s)) => Some(std::ptr::from_ref(s.as_str())),
            Some(_) => Some(std::ptr::from_ref("")),
            None => None,
        })?
        .ok_or_else(|| Error::NotFound(format!("no option {name}")))?;
        // SAFETY: as in `rstx_context_name`.
        unsafe { write_str(&*value, ptr, len) }
    })
}

/// Stores the content of a directive, its lines joined with `\n`, in
/// `*ptr` and `*len`.
///
/// # Safety
///
/// As `rstx_context_name`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_content(
    cx: *mut rstx_extension_context,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        if cx.content.is_none() {
            let content = directive(cx, |d| d.content().join("\n"))?;
            cx.content = Some(content);
        }
        let content = cx.content.as_deref().unwrap_or_default();
        // SAFETY: the content lives in the context, during the callback.
        unsafe { write_str(content, ptr, len) }
    })
}

/// Stores the text of a role, backslash escapes resolved, in `*ptr` and
/// `*len`.
///
/// # Safety
///
/// `cx` must be the context of a running role callback; `ptr` and `len`
/// must be valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_text(
    cx: *mut rstx_extension_context,
    ptr: *mut *const c_char,
    len: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let text = role(cx, |r| std::ptr::from_ref(r.text()))?;
        // SAFETY: as in `rstx_context_name`.
        unsafe { write_str(&*text, ptr, len) }
    })
}

/// Stores in `*bytes` how many more bytes of text and attribute values the
/// document can store before it reaches the node limit (`RSTX_OPT_MAX_NODES`
/// and `RSTX_OPT_MAX_NODES_PER_INPUT_BYTE`), if it gets no more nodes; 0 once
/// the limit was reached. A callback that builds large text, such as one
/// that repeats the lines of a file, can stop once it outgrows this:
/// appending it would fail anyway.
///
/// # Safety
///
/// `cx` must be the context of the running callback and `bytes` valid for
/// writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_remaining_bytes(
    cx: *mut rstx_extension_context,
    bytes: *mut usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let n = match cx.kind {
            Context::Directive(_) => directive(cx, |d| d.document().remaining_bytes())?,
            Context::Role(_) => role(cx, |r| r.document().remaining_bytes())?,
        };
        if bytes.is_null() {
            return Err(Error::NullPointer);
        }
        // SAFETY: non-NULL and guaranteed writable.
        unsafe { bytes.write(n) };
        Ok(())
    })
}

/// Makes a new element of `kind` (an `RSTX_NODE_*` value), not attached to
/// the tree yet, and stores its id in `*id`. Fails with
/// `RSTX_ERROR_TOO_LARGE` once the document reached its node limit (as the
/// building functions below do), which a callback should pass on by
/// returning, and with `RSTX_ERROR_INVALID_ARGUMENT` for a kind that is no
/// element.
///
/// # Safety
///
/// `cx` must be the context of the running callback and `id` valid for
/// writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_new_element(
    cx: *mut rstx_extension_context,
    kind: i32,
    id: *mut u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let kind = usize::try_from(kind)
            .ok()
            .and_then(|k| NodeKind::ALL.get(k))
            .copied()
            .ok_or_else(|| Error::InvalidArgument(format!("no node kind {kind}")))?;
        let node = match cx.kind {
            Context::Directive(_) => directive(cx, |d| d.new_element(kind))?,
            Context::Role(_) => role(cx, |r| r.new_element(kind))?,
        }
        .ok_or_else(|| refused(cx, "making the element"))?;
        if id.is_null() {
            return Err(Error::NullPointer);
        }
        // SAFETY: non-NULL and guaranteed writable.
        unsafe { id.write(node.as_u32()) };
        Ok(())
    })
}

/// The node id `id` of the context's document.
fn node(cx: &mut rstx_extension_context, id: u32) -> Result<NodeId, Error> {
    let doc = match cx.kind {
        Context::Directive(_) => directive(cx, |d| std::ptr::from_ref(d.document()))?,
        Context::Role(_) => role(cx, |r| std::ptr::from_ref(r.document()))?,
    };
    // SAFETY: the document outlives the callback's context.
    let doc = unsafe { &*doc };
    let node = NodeId::from_u32(id);
    doc.get(node)
        .map(|_| node)
        .ok_or_else(|| Error::NotFound(format!("no node {id}")))
}

/// Why the context refused `what`: the document reached its node limit,
/// which is no fault of the callback, or the callback used it wrongly.
fn refused(cx: &mut rstx_extension_context, what: &str) -> Error {
    let remaining = match cx.kind {
        Context::Directive(_) => directive(cx, |d| d.document().remaining_bytes()),
        Context::Role(_) => role(cx, |r| r.document().remaining_bytes()),
    };
    if matches!(remaining, Ok(0)) {
        Error::TooLarge(format!(
            "{what} refused: the document reached its node limit"
        ))
    } else {
        Error::InvalidArgument(format!("{what} refused"))
    }
}

/// Fails unless `done`, with what was refused.
fn check(cx: &mut rstx_extension_context, done: bool, what: &str) -> Result<(), Error> {
    if done { Ok(()) } else { Err(refused(cx, what)) }
}

/// Appends a new text node with `text` (`len` bytes of UTF-8) to the
/// element `parent`, which the callback made.
///
/// # Safety
///
/// `cx` must be the context of the running callback and `text` must point
/// to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_append_text(
    cx: *mut rstx_extension_context,
    parent: u32,
    text: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        // SAFETY: guaranteed by the caller.
        let text = unsafe { crate::str_arg(text, len) }?;
        let parent = node(cx, parent)?;
        let done = match cx.kind {
            Context::Directive(_) => directive(cx, |d| d.append_text(parent, text).is_some())?,
            Context::Role(_) => role(cx, |r| r.append_text(parent, text).is_some())?,
        };
        check(cx, done, "appending the text")
    })
}

/// Appends `child`, which has no parent, to `parent`; both made by the
/// callback (see `rstx::extension::DirectiveContext::append_child`).
///
/// # Safety
///
/// `cx` must be the context of the running callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_append_child(
    cx: *mut rstx_extension_context,
    parent: u32,
    child: u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let (parent, child) = (node(cx, parent)?, node(cx, child)?);
        let done = match cx.kind {
            Context::Directive(_) => directive(cx, |d| d.append_child(parent, child))?,
            Context::Role(_) => role(cx, |r| r.append_child(parent, child))?,
        };
        check(cx, done, "appending the child")
    })
}

/// Sets the string attribute `name` of the element `node_id`, which the
/// callback made, to `value` (UTF-8 of the given lengths).
///
/// # Safety
///
/// `cx` must be the context of the running callback; `name` and `value`
/// must point to readable bytes of their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_set_attribute(
    cx: *mut rstx_extension_context,
    node_id: u32,
    name: *const c_char,
    name_len: usize,
    value: *const c_char,
    value_len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        // SAFETY: guaranteed by the caller.
        let name = unsafe { crate::str_arg(name, name_len) }?;
        // SAFETY: guaranteed by the caller.
        let value = AttrValue::Str(unsafe { crate::str_arg(value, value_len) }?.to_owned());
        let id = node(cx, node_id)?;
        match cx.kind {
            Context::Directive(_) => directive(cx, |d| d.set_attr(id, name, value))?,
            Context::Role(_) => role(cx, |r| r.set_attr(id, name, value))?,
        }
        Ok(())
    })
}

/// Adds the class `class_` (UTF-8 of `len` bytes) to the element `node_id`.
///
/// # Safety
///
/// `cx` must be the context of the running callback and `class_` must point
/// to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_add_class(
    cx: *mut rstx_extension_context,
    node_id: u32,
    class: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        // SAFETY: guaranteed by the caller.
        let class = unsafe { crate::str_arg(class, len) }?;
        let id = node(cx, node_id)?;
        match cx.kind {
            Context::Directive(_) => directive(cx, |d| d.add_class(id, class))?,
            Context::Role(_) => role(cx, |r| r.add_class(id, class))?,
        }
        Ok(())
    })
}

/// Parses `text` (`len` bytes of UTF-8) for inline markup into the element
/// `parent`, which a directive callback made; system messages about the
/// markup are placed after the directive's nodes.
///
/// # Safety
///
/// `cx` must be the context of a running directive callback and `text`
/// must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_parse_inline(
    cx: *mut rstx_extension_context,
    parent: u32,
    text: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        // SAFETY: guaranteed by the caller.
        let text = unsafe { crate::str_arg(text, len) }?;
        let parent = node(cx, parent)?;
        let messages = directive(cx, |d| d.parse_inline(parent, text))?;
        cx.nodes.extend(messages);
        Ok(())
    })
}

/// Has a directive's content parsed as reStructuredText into the element
/// `node_id` after the callback returns.
///
/// # Safety
///
/// `cx` must be the context of a running directive callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_parse_content(
    cx: *mut rstx_extension_context,
    node_id: u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let id = node(cx, node_id)?;
        directive(cx, |d| d.parse_content(id))
    })
}

/// Makes the directive's `name` option, if given, a name of the element
/// `node_id` (a hyperlink target).
///
/// # Safety
///
/// `cx` must be the context of a running directive callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_add_name(
    cx: *mut rstx_extension_context,
    node_id: u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let id = node(cx, node_id)?;
        directive(cx, |d| d.add_name(id))
    })
}

/// Places `node_id`, which the callback made and which has no parent, where
/// the directive or role is, after the nodes placed before.
///
/// # Safety
///
/// `cx` must be the context of the running callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_emit(
    cx: *mut rstx_extension_context,
    node_id: u32,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        let id = node(cx, node_id)?;
        cx.nodes.push(id);
        Ok(())
    })
}

/// Sets the error a callback reports by returning a status other than
/// `RSTX_OK`: a system message of `level` (0 to 4, as docutils' levels)
/// with `message` (`len` bytes of UTF-8), in place of the directive or
/// role.
///
/// # Safety
///
/// `cx` must be the context of the running callback and `message` must
/// point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rstx_context_set_error(
    cx: *mut rstx_extension_context,
    level: i32,
    message: *const c_char,
    len: usize,
) -> rstx_status {
    guard(|| {
        // SAFETY: guaranteed by the caller.
        let cx = unsafe { context(cx) }?;
        // SAFETY: guaranteed by the caller.
        let message = unsafe { crate::str_arg(message, len) }?;
        let level = match level {
            0 => Level::Debug,
            1 => Level::Info,
            2 => Level::Warning,
            3 => Level::Error,
            4 => Level::Severe,
            _ => return Err(Error::InvalidArgument(format!("no level {level}"))),
        };
        cx.error = Some((level, message.to_owned()));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        RSTX_ERROR_INVALID_ARGUMENT, RSTX_NODE_CONTAINER, RSTX_NODE_LITERAL, RSTX_OK,
        rstx_document_free, rstx_options_free, rstx_options_new, rstx_parse,
    };
    use std::ptr;

    /// `.. box:: TITLE`: a container with class `box` and the title's
    /// inline markup, with the content parsed into it; an error for the
    /// title `fail`.
    unsafe extern "C" fn boxed(_: *mut c_void, cx: *mut rstx_extension_context) -> rstx_status {
        // SAFETY: the library calls this with a live context.
        unsafe {
            let (mut ptr, mut len) = (ptr::null(), 0);
            assert_eq!(
                rstx_context_argument(cx, 0, &raw mut ptr, &raw mut len),
                RSTX_OK
            );
            let title = std::slice::from_raw_parts(ptr.cast::<u8>(), len);
            if title == b"fail" {
                let message = "No box.";
                rstx_context_set_error(cx, 2, message.as_ptr().cast(), message.len());
                return RSTX_ERROR_INVALID_ARGUMENT;
            }
            let mut id = 0;
            assert_eq!(
                rstx_context_new_element(cx, RSTX_NODE_CONTAINER, &raw mut id),
                RSTX_OK
            );
            rstx_context_add_class(cx, id, "box".as_ptr().cast(), 3);
            rstx_context_parse_inline(cx, id, ptr, len);
            assert_eq!(
                rstx_context_option(cx, "x".as_ptr().cast(), 1, &raw mut ptr, &raw mut len),
                RSTX_OK
            );
            rstx_context_set_attribute(cx, id, "x".as_ptr().cast(), 1, ptr, len);
            rstx_context_parse_content(cx, id);
            // Roles' functions are refused.
            assert_eq!(
                rstx_context_text(cx, &raw mut ptr, &raw mut len),
                RSTX_ERROR_INVALID_ARGUMENT
            );
            rstx_context_emit(cx, id)
        }
    }

    /// `:up:`: the text in capitals, in a literal.
    unsafe extern "C" fn up(_: *mut c_void, cx: *mut rstx_extension_context) -> rstx_status {
        // SAFETY: the library calls this with a live context.
        unsafe {
            let (mut ptr, mut len) = (ptr::null(), 0);
            assert_eq!(rstx_context_text(cx, &raw mut ptr, &raw mut len), RSTX_OK);
            let text = std::str::from_utf8(std::slice::from_raw_parts(ptr.cast::<u8>(), len))
                .unwrap()
                .to_uppercase();
            let mut id = 0;
            rstx_context_new_element(cx, RSTX_NODE_LITERAL, &raw mut id);
            rstx_context_append_text(cx, id, text.as_ptr().cast(), text.len());
            rstx_context_emit(cx, id)
        }
    }

    /// Stores the remaining bytes in the `usize` of `user_data`.
    unsafe extern "C" fn budget(data: *mut c_void, cx: *mut rstx_extension_context) -> rstx_status {
        // SAFETY: the test passes a live `usize` and the library a live
        // context.
        unsafe { rstx_context_remaining_bytes(cx, data.cast()) }
    }

    /// The bytes a directive's and a role's callbacks are told remain in a
    /// small document, with at most `max_nodes` nodes if given.
    fn remaining_bytes(max_nodes: Option<i64>) -> (usize, usize) {
        let src = ".. budget::\n\n:budget:`x`\n";
        let (mut in_directive, mut in_role) = (0_usize, 0_usize);
        let (mut ext, mut options, mut doc) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once, and the
        // counts outlive the parse.
        unsafe {
            assert_eq!(rstx_extensions_new(&raw mut ext), RSTX_OK);
            let name = "budget";
            assert_eq!(
                rstx_extensions_add_directive(
                    ext,
                    name.as_ptr().cast(),
                    name.len(),
                    0,
                    0,
                    0,
                    Some(budget),
                    (&raw mut in_directive).cast()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_extensions_add_role(
                    ext,
                    name.as_ptr().cast(),
                    name.len(),
                    Some(budget),
                    (&raw mut in_role).cast()
                ),
                RSTX_OK
            );
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            assert_eq!(rstx_options_set_extensions(options, ext), RSTX_OK);
            rstx_extensions_free(ext);
            if let Some(max) = max_nodes {
                assert_eq!(
                    crate::rstx_options_set_int(options, crate::RSTX_OPT_MAX_NODES, max),
                    RSTX_OK
                );
            }
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), options, &raw mut doc),
                RSTX_OK
            );
            rstx_document_free(doc);
            rstx_options_free(options);
        }
        (in_directive, in_role)
    }

    #[test]
    fn callbacks_see_the_remaining_bytes() {
        // A small document may have 100,000 nodes of 256 bytes.
        let (directive, role) = remaining_bytes(None);
        assert!(
            directive > 99_000 * 256 && directive <= 100_000 * 256,
            "{directive}"
        );
        assert!(role > 99_000 * 256 && role <= 100_000 * 256, "{role}");
        let (directive, role) = remaining_bytes(Some(1_000));
        assert!(
            directive > 900 * 256 && directive <= 1_000 * 256,
            "{directive}"
        );
        assert!(role > 900 * 256 && role <= 1_000 * 256, "{role}");
        // NULL is refused.
        assert_eq!(
            // SAFETY: NULL is checked.
            unsafe { rstx_context_remaining_bytes(ptr::null_mut(), ptr::null_mut()) },
            crate::RSTX_ERROR_NULL_POINTER
        );
    }

    /// Makes elements until the library refuses one, and stores the
    /// status of the refusal, and that of making a text "element", in the
    /// `(rstx_status, rstx_status)` of `user_data`.
    unsafe extern "C" fn flood(data: *mut c_void, cx: *mut rstx_extension_context) -> rstx_status {
        // SAFETY: the test passes a live pair and the library a live
        // context.
        unsafe {
            let statuses = &mut *data.cast::<(rstx_status, rstx_status)>();
            let mut id = 0;
            statuses.1 = rstx_context_new_element(cx, crate::RSTX_NODE_TEXT, &raw mut id);
            loop {
                let status = rstx_context_new_element(cx, RSTX_NODE_CONTAINER, &raw mut id);
                if status != RSTX_OK {
                    statuses.0 = status;
                    return status;
                }
            }
        }
    }

    #[test]
    fn the_node_limit_is_no_invalid_argument() {
        let src = ".. flood::\n";
        let mut statuses: (rstx_status, rstx_status) = (RSTX_OK, RSTX_OK);
        let (mut ext, mut options, mut doc) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once, and the
        // statuses outlive the parse.
        unsafe {
            assert_eq!(rstx_extensions_new(&raw mut ext), RSTX_OK);
            let name = "flood";
            assert_eq!(
                rstx_extensions_add_directive(
                    ext,
                    name.as_ptr().cast(),
                    name.len(),
                    0,
                    0,
                    0,
                    Some(flood),
                    (&raw mut statuses).cast()
                ),
                RSTX_OK
            );
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            assert_eq!(rstx_options_set_extensions(options, ext), RSTX_OK);
            rstx_extensions_free(ext);
            assert_eq!(
                crate::rstx_options_set_int(options, crate::RSTX_OPT_MAX_NODES, 1_000),
                RSTX_OK
            );
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), options, &raw mut doc),
                RSTX_OK
            );
            let diagnostics = (*doc).doc.diagnostics();
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.starts_with("node limit of 1000 reached")),
                "{diagnostics:?}"
            );
            rstx_document_free(doc);
            rstx_options_free(options);
        }
        assert_eq!(
            statuses,
            (crate::RSTX_ERROR_TOO_LARGE, RSTX_ERROR_INVALID_ARGUMENT)
        );
    }

    #[test]
    fn callbacks_define_directives_and_roles() {
        let src = ".. box:: A *title*\n   :x: 1\n\n   Text :up:`loud`.\n\n.. box:: fail\n";
        let (mut ext, mut options, mut doc) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: valid arguments; every handle is freed once.
        unsafe {
            assert_eq!(rstx_extensions_new(&raw mut ext), RSTX_OK);
            let flags = RSTX_DIRECTIVE_FINAL_ARGUMENT_WHITESPACE | RSTX_DIRECTIVE_CONTENT;
            let name = "box";
            assert_eq!(
                rstx_extensions_add_directive(
                    ext,
                    name.as_ptr().cast(),
                    name.len(),
                    1,
                    0,
                    flags,
                    Some(boxed),
                    ptr::null_mut()
                ),
                RSTX_OK
            );
            assert_eq!(
                rstx_extensions_add_role(ext, "up".as_ptr().cast(), 2, Some(up), ptr::null_mut()),
                RSTX_OK
            );
            assert_eq!(rstx_options_new(&raw mut options), RSTX_OK);
            assert_eq!(rstx_options_set_extensions(options, ext), RSTX_OK);
            // The options keep a copy.
            rstx_extensions_free(ext);
            assert_eq!(
                rstx_parse(src.as_ptr().cast(), src.len(), options, &raw mut doc),
                RSTX_OK
            );
            let tree = rstx::pseudoxml::to_string(&(*doc).doc);
            assert!(
                tree.contains("<container classes=\"box\" x=\"1\">"),
                "{tree}"
            );
            assert!(tree.contains("<emphasis>\n            title"), "{tree}");
            assert!(tree.contains("<literal>\n                LOUD"), "{tree}");
            assert!(tree.contains("No box."), "{tree}");
            rstx_document_free(doc);
            rstx_options_free(options);
        }
    }
}
