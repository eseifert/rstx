// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives and roles written in JavaScript.
//!
//! A function gets a `Context` that records what it builds: `newElement`
//! returns ids that count the elements made, and the other methods take
//! those ids. Once the function returns, its recording is replayed on the
//! parser's context, whose borrow cannot be handed to JavaScript, and the
//! ids it returned become the nodes that take the directive's or role's
//! place.
//!
//! The parser's `Directive` and `Role` must be `Send + Sync`, which
//! JavaScript functions are not, so they hold the index of the function in
//! a registry of this thread (the only one WebAssembly has here), filled
//! for the duration of a parse.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Function, Object, RangeError, Reflect, TypeError};
use rstx::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, OptionValue, Role, RoleContext,
    RoleError,
};
use rstx::{AttrValue, Extensions, Level, NodeId, NodeKind};
use wasm_bindgen::prelude::*;

thread_local! {
    static FUNCTIONS: RefCell<Vec<Function>> = const { RefCell::new(Vec::new()) };
}

/// The functions registered for one parse, removed again when it is
/// dropped. A directive may parse another document, so registrations nest.
pub(crate) struct Registered {
    base: usize,
}

impl Registered {
    fn new() -> Self {
        Registered {
            base: FUNCTIONS.with_borrow(Vec::len),
        }
    }

    fn add(function: Function) -> usize {
        FUNCTIONS.with_borrow_mut(|functions| {
            functions.push(function);
            functions.len() - 1
        })
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        FUNCTIONS.with_borrow_mut(|functions| functions.truncate(self.base));
    }
}

fn type_error(message: &str) -> JsValue {
    TypeError::new(message).into()
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

/// The entries of an object of named functions or descriptions.
fn named(value: &JsValue, what: &str) -> Result<Vec<(String, JsValue)>, JsValue> {
    if value.is_undefined() {
        return Ok(Vec::new());
    }
    let Some(object) = value.dyn_ref::<Object>() else {
        return Err(type_error(&format!("extensions.{what} must be an object")));
    };
    Ok(Object::entries(object)
        .iter()
        .map(|entry| {
            let pair: Array = entry.unchecked_into();
            (pair.get(0).as_string().unwrap_or_default(), pair.get(1))
        })
        .collect())
}

/// The registry of an `Extensions` object: `directives`, an object of
/// directive descriptions (`run`, `requiredArguments`, `optionalArguments`,
/// `finalArgumentWhitespace`, `hasContent`, docutils' names), and `roles`,
/// an object of functions.
pub(crate) fn extensions(value: &JsValue) -> Result<(Extensions, Registered), JsValue> {
    if !value.is_object() {
        return Err(type_error("option extensions must be an object"));
    }
    let registered = Registered::new();
    let mut ext = Extensions::new();
    for (key, _) in named(value, "extensions")? {
        if key != "directives" && key != "roles" {
            return Err(type_error(&format!("unknown key extensions.{key}")));
        }
    }
    for (name, d) in named(&get(value, "directives"), "directives")? {
        let what = format!("directive {name}");
        for (key, _) in named(&d, &what)? {
            if !matches!(
                key.as_str(),
                "run"
                    | "requiredArguments"
                    | "optionalArguments"
                    | "finalArgumentWhitespace"
                    | "hasContent"
            ) {
                return Err(type_error(&format!("unknown key {key} of {what}")));
            }
        }
        let run = get(&d, "run")
            .dyn_into::<Function>()
            .map_err(|_| type_error(&format!("{what} needs a run function")))?;
        let count = |key: &str| -> Result<usize, JsValue> {
            let v = get(&d, key);
            if v.is_undefined() {
                return Ok(0);
            }
            match v.as_f64() {
                Some(n) if n.fract() == 0.0 && (0.0..=100.0).contains(&n) =>
                {
                    #[allow(clippy::cast_sign_loss)]
                    Ok(n as usize)
                }
                Some(_) => Err(RangeError::new(&format!(
                    "{what}: {key} must be a whole number from 0 to 100"
                ))
                .into()),
                None => Err(type_error(&format!("{what}: {key} must be a number"))),
            }
        };
        let flag = |key: &str| -> Result<bool, JsValue> {
            let v = get(&d, key);
            if v.is_undefined() {
                return Ok(false);
            }
            v.as_bool()
                .ok_or_else(|| type_error(&format!("{what}: {key} must be a boolean")))
        };
        let spec = DirectiveSpec::new()
            .arguments(count("requiredArguments")?, count("optionalArguments")?)
            .final_argument_whitespace(flag("finalArgumentWhitespace")?)
            .any_options(true)
            .content(flag("hasContent")?);
        ext.add_directive(
            &name,
            JsDirective {
                function: Registered::add(run),
                spec,
            },
        );
    }
    for (name, run) in named(&get(value, "roles"), "roles")? {
        let run = run
            .dyn_into::<Function>()
            .map_err(|_| type_error(&format!("role {name} must be a function")))?;
        ext.add_role(
            &name,
            JsRole {
                function: Registered::add(run),
            },
        );
    }
    Ok((ext, registered))
}

/// What a function did, in order.
enum Op {
    NewElement(NodeKind),
    AppendText(u32, String),
    AppendChild(u32, u32),
    SetAttribute(u32, String, String),
    AddClass(u32, String),
    ParseInline(u32, String),
    ParseContent(u32),
    AddName(u32),
}

#[derive(Default)]
struct Recording {
    ops: Vec<Op>,
    elements: u32,
    /// Whether the function's call is over, after which its context
    /// refuses to work.
    over: bool,
}

/// The parts of a directive or role, read before its function runs.
struct Parts {
    directive: bool,
    name: String,
    arguments: Vec<String>,
    options: Vec<(String, String)>,
    content: String,
    text: String,
    /// The bytes of text and attribute values the document can still store.
    remaining_bytes: usize,
}

/// What a directive or role function runs with: its parts and the means
/// to build its nodes, whose ids it returns. Valid only during the call.
/// Its TypeScript type is the interface `Context` (see `lib.rs`), without
/// the class's `free`, which only the package calls.
#[wasm_bindgen(skip_typescript)]
pub struct Context {
    parts: Parts,
    recording: Rc<RefCell<Recording>>,
}

#[wasm_bindgen]
impl Context {
    /// Fails once the function's call is over, with an `Error` of the
    /// `code` `ERR_INVALID_STATE`, as Node.js's objects that are used in a
    /// state that does not allow it.
    fn live(&self) -> Result<(), JsValue> {
        if !self.recording.borrow().over {
            return Ok(());
        }
        let error: JsValue = js_sys::Error::new("the context is used after its call").into();
        Reflect::set(&error, &"code".into(), &"ERR_INVALID_STATE".into())?;
        Err(error)
    }

    fn element(&self, id: u32) -> Result<u32, JsValue> {
        self.live()?;
        if id < self.recording.borrow().elements {
            Ok(id)
        } else {
            Err(RangeError::new(&format!("no element {id} made by this function")).into())
        }
    }

    fn record(&self, op: Op) {
        self.recording.borrow_mut().ops.push(op);
    }

    fn directive_only(&self, what: &str) -> Result<(), JsValue> {
        self.live()?;
        if self.parts.directive {
            Ok(())
        } else {
            Err(type_error(&format!("{what} is for directives")))
        }
    }

    /// The name of the directive or role, as written.
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> Result<String, JsValue> {
        self.live()?;
        Ok(self.parts.name.clone())
    }

    /// A directive's arguments.
    #[wasm_bindgen(getter)]
    pub fn arguments(&self) -> Result<Vec<String>, JsValue> {
        self.live()?;
        Ok(self.parts.arguments.clone())
    }

    /// A directive's content, its lines joined with `"\n"`.
    #[wasm_bindgen(getter)]
    pub fn content(&self) -> Result<String, JsValue> {
        self.live()?;
        Ok(self.parts.content.clone())
    }

    /// A role's text, backslash escapes resolved.
    #[wasm_bindgen(getter)]
    pub fn text(&self) -> Result<String, JsValue> {
        self.live()?;
        Ok(self.parts.text.clone())
    }

    /// How many more bytes of text and attribute values the document can
    /// store before it reaches the node limit (`maxNodes` and
    /// `maxNodesPerInputByte`; 0 once it was reached): a function that
    /// builds large text can stop once it outgrows this, as placing it would
    /// fail anyway. What the function builds is stored once it returns, so
    /// this stays the same during the call.
    #[wasm_bindgen(getter, js_name = remainingBytes)]
    pub fn remaining_bytes(&self) -> Result<usize, JsValue> {
        self.live()?;
        Ok(self.parts.remaining_bytes)
    }

    /// A directive's option `name` (empty for an option without a value),
    /// or `undefined` if it was not given.
    pub fn option(&self, name: &str) -> Result<Option<String>, JsValue> {
        self.live()?;
        Ok(self
            .parts
            .options
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone()))
    }

    /// Makes a new element of type `kind` (a docutils name such as
    /// `"container"`), not attached to the tree yet, and returns its id, as
    /// the DOM's `document.createElement` makes one.
    #[wasm_bindgen(js_name = createElement)]
    pub fn new_element(&self, kind: &str) -> Result<u32, JsValue> {
        self.live()?;
        let Some(&kind) = NodeKind::ALL
            .iter()
            .find(|k| k.name() == kind && **k != NodeKind::Text)
        else {
            return Err(RangeError::new(&format!("no element type \"{kind}\"")).into());
        };
        self.record(Op::NewElement(kind));
        let mut recording = self.recording.borrow_mut();
        recording.elements += 1;
        Ok(recording.elements - 1)
    }

    /// Appends a text node with `text` to the element `parent`.
    #[wasm_bindgen(js_name = appendText)]
    pub fn append_text(&self, parent: u32, text: String) -> Result<(), JsValue> {
        self.record(Op::AppendText(self.element(parent)?, text));
        Ok(())
    }

    /// Appends `child`, which has no parent, to `parent`.
    #[wasm_bindgen(js_name = appendChild)]
    pub fn append_child(&self, parent: u32, child: u32) -> Result<(), JsValue> {
        self.record(Op::AppendChild(self.element(parent)?, self.element(child)?));
        Ok(())
    }

    /// Sets the string attribute `name` of `node`.
    #[wasm_bindgen(js_name = setAttribute)]
    pub fn set_attribute(&self, node: u32, name: String, value: String) -> Result<(), JsValue> {
        self.record(Op::SetAttribute(self.element(node)?, name, value));
        Ok(())
    }

    /// Adds the class `cls` to `node`.
    #[wasm_bindgen(js_name = addClass)]
    pub fn add_class(&self, node: u32, cls: String) -> Result<(), JsValue> {
        self.record(Op::AddClass(self.element(node)?, cls));
        Ok(())
    }

    /// Parses `text` for inline markup into the element `parent` (in a
    /// directive); system messages about the markup follow its nodes.
    #[wasm_bindgen(js_name = parseInline)]
    pub fn parse_inline(&self, parent: u32, text: String) -> Result<(), JsValue> {
        self.directive_only("parseInline")?;
        self.record(Op::ParseInline(self.element(parent)?, text));
        Ok(())
    }

    /// Has a directive's content parsed as reStructuredText into `node`.
    #[wasm_bindgen(js_name = parseContent)]
    pub fn parse_content(&self, node: u32) -> Result<(), JsValue> {
        self.directive_only("parseContent")?;
        self.record(Op::ParseContent(self.element(node)?));
        Ok(())
    }

    /// Makes a directive's `name` option, if given, a name of `node` (a
    /// hyperlink target).
    #[wasm_bindgen(js_name = addName)]
    pub fn add_name(&self, node: u32) -> Result<(), JsValue> {
        self.directive_only("addName")?;
        self.record(Op::AddName(self.element(node)?));
        Ok(())
    }
}

/// Runs the function `index` with a context of `parts`; its recording and
/// the ids it returned, or the level and message of the system message
/// that takes its place.
fn call(index: usize, parts: Parts) -> Result<(Vec<Op>, Vec<u32>), (Level, String)> {
    let function = FUNCTIONS
        .with_borrow(|functions| functions.get(index).cloned())
        .ok_or_else(|| (Level::Error, "the function is gone".to_owned()))?;
    let recording = Rc::new(RefCell::new(Recording::default()));
    let elements = |r: &Recording| r.elements;
    let context = Context {
        parts,
        recording: Rc::clone(&recording),
    };
    let returned = function.call1(&JsValue::UNDEFINED, &JsValue::from(context));
    recording.borrow_mut().over = true;
    let returned = returned.map_err(|error| thrown(&error))?;
    let made = elements(&recording.borrow());
    let mut ids = Vec::new();
    if !returned.is_undefined() && !returned.is_null() {
        if !Array::is_array(&returned) {
            return Err((
                Level::Error,
                "the function must return an array of element ids".to_owned(),
            ));
        }
        for id in Array::from(&returned).iter() {
            match id.as_f64() {
                #[allow(clippy::cast_sign_loss)]
                Some(n) if n.fract() == 0.0 && n >= 0.0 && n < f64::from(made) => {
                    ids.push(n as u32);
                }
                _ => {
                    return Err((
                        Level::Error,
                        format!("the function returned {id:?}, which is not an element it made"),
                    ));
                }
            }
        }
    }
    let ops = std::mem::take(&mut recording.borrow_mut().ops);
    Ok((ops, ids))
}

/// The system message for an exception: an error with a numeric `level`
/// (0 to 4) gives its level and message; others are errors, with their
/// name in front of their message.
fn thrown(error: &JsValue) -> (Level, String) {
    let level = get(error, "level").as_f64();
    let message = get(error, "message").as_string();
    let levels = [
        Level::Debug,
        Level::Info,
        Level::Warning,
        Level::Error,
        Level::Severe,
    ];
    match (level, message) {
        #[allow(clippy::cast_sign_loss)]
        (Some(level), Some(message)) if level.fract() == 0.0 && (0.0..=4.0).contains(&level) => (
            levels.get(level as usize).copied().unwrap_or(Level::Error),
            message,
        ),
        (_, Some(message)) => {
            let name = get(error, "name")
                .as_string()
                .unwrap_or_else(|| "Error".to_owned());
            (Level::Error, format!("{name}: {message}"))
        }
        _ => (
            Level::Error,
            error
                .as_string()
                .unwrap_or_else(|| "the function threw".to_owned()),
        ),
    }
}

/// The operations the parser's directive and role contexts share; those
/// only directives have do nothing for roles (their contexts refuse them
/// before).
trait Builder {
    fn new_element(&mut self, kind: NodeKind) -> Option<NodeId>;
    fn append_text(&mut self, parent: NodeId, text: &str) -> Option<NodeId>;
    fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool;
    fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue);
    fn add_class(&mut self, node: NodeId, class: &str);
    /// The system messages about the markup.
    fn parse_inline(&mut self, _parent: NodeId, _text: &str) -> Vec<NodeId> {
        Vec::new()
    }
    fn parse_content(&mut self, _node: NodeId) {}
    fn add_name(&mut self, _node: NodeId) {}
}

impl Builder for DirectiveContext<'_> {
    fn new_element(&mut self, kind: NodeKind) -> Option<NodeId> {
        DirectiveContext::new_element(self, kind)
    }
    fn append_text(&mut self, parent: NodeId, text: &str) -> Option<NodeId> {
        DirectiveContext::append_text(self, parent, text)
    }
    fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        DirectiveContext::append_child(self, parent, child)
    }
    fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue) {
        DirectiveContext::set_attr(self, node, name, value);
    }
    fn add_class(&mut self, node: NodeId, class: &str) {
        DirectiveContext::add_class(self, node, class);
    }
    fn parse_inline(&mut self, parent: NodeId, text: &str) -> Vec<NodeId> {
        DirectiveContext::parse_inline(self, parent, text)
    }
    fn parse_content(&mut self, node: NodeId) {
        DirectiveContext::parse_content(self, node);
    }
    fn add_name(&mut self, node: NodeId) {
        DirectiveContext::add_name(self, node);
    }
}

impl Builder for RoleContext<'_> {
    fn new_element(&mut self, kind: NodeKind) -> Option<NodeId> {
        RoleContext::new_element(self, kind)
    }
    fn append_text(&mut self, parent: NodeId, text: &str) -> Option<NodeId> {
        RoleContext::append_text(self, parent, text)
    }
    fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        RoleContext::append_child(self, parent, child)
    }
    fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue) {
        RoleContext::set_attr(self, node, name, value);
    }
    fn add_class(&mut self, node: NodeId, class: &str) {
        RoleContext::add_class(self, node, class);
    }
}

/// Replays a recording on the parser's context; the nodes for the
/// returned ids, followed by the system messages of inline markup.
fn replay(cx: &mut impl Builder, ops: Vec<Op>, returned: &[u32]) -> Result<Vec<NodeId>, String> {
    let mut ids: Vec<NodeId> = Vec::new();
    let mut messages = Vec::new();
    let full = || "the document has too many nodes".to_owned();
    for op in ops {
        let id = |i: u32| {
            ids.get(i as usize)
                .copied()
                .ok_or_else(|| format!("no element {i}"))
        };
        match op {
            Op::NewElement(kind) => ids.push(cx.new_element(kind).ok_or_else(full)?),
            Op::AppendText(parent, text) => {
                cx.append_text(id(parent)?, &text).ok_or_else(full)?;
            }
            Op::AppendChild(parent, child) => {
                if !cx.append_child(id(parent)?, id(child)?) {
                    return Err(format!("cannot append element {child} to element {parent}"));
                }
            }
            Op::SetAttribute(node, name, value) => {
                cx.set_attr(id(node)?, &name, AttrValue::Str(value));
            }
            Op::AddClass(node, class) => cx.add_class(id(node)?, &class),
            Op::ParseInline(parent, text) => messages.extend(cx.parse_inline(id(parent)?, &text)),
            Op::ParseContent(node) => cx.parse_content(id(node)?),
            Op::AddName(node) => cx.add_name(id(node)?),
        }
    }
    let mut nodes = returned
        .iter()
        .map(|&i| {
            ids.get(i as usize)
                .copied()
                .ok_or_else(|| format!("no element {i}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    nodes.extend(messages);
    Ok(nodes)
}

/// A directive whose function is in the registry.
struct JsDirective {
    function: usize,
    spec: DirectiveSpec,
}

impl Directive for JsDirective {
    fn spec(&self) -> DirectiveSpec {
        self.spec.clone()
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let parts = Parts {
            directive: true,
            name: cx.name().to_owned(),
            arguments: cx.arguments().to_vec(),
            options: cx
                .options()
                .map(|(name, value)| {
                    let value = match value {
                        OptionValue::Str(s) => s.clone(),
                        OptionValue::List(items) => items.join(" "),
                        OptionValue::Int(n) => n.to_string(),
                        _ => String::new(),
                    };
                    (name.to_owned(), value)
                })
                .collect(),
            content: cx.content().join("\n"),
            text: String::new(),
            remaining_bytes: cx.document().remaining_bytes(),
        };
        let (ops, returned) = call(self.function, parts)
            .map_err(|(level, message)| DirectiveError::new(level, message))?;
        replay(cx, ops, &returned).map_err(DirectiveError::error)
    }
}

/// A role whose function is in the registry.
struct JsRole {
    function: usize,
}

impl Role for JsRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let parts = Parts {
            directive: false,
            name: cx.name().to_owned(),
            arguments: Vec::new(),
            options: Vec::new(),
            content: String::new(),
            text: cx.text().to_owned(),
            remaining_bytes: cx.document().remaining_bytes(),
        };
        let (ops, returned) = call(self.function, parts)
            .map_err(|(level, message)| RoleError::new(level, message))?;
        replay(cx, ops, &returned).map_err(RoleError::error)
    }
}
