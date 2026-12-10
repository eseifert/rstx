// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives, roles and transforms that the host defines: the
//! [`Directive`], [`Role`] and [`DocumentTransform`] traits and the
//! [`Extensions`] registry the host passes in its [`Host`](crate::Host).
//!
//! A directive works as in docutils: the parser splits its block into
//! arguments, options and content according to the directive's
//! [`DirectiveSpec`], reporting malformed blocks itself, and then calls
//! [`Directive::run`]. The directive builds nodes through the
//! [`DirectiveContext`] and returns those that take its place in the
//! document; it can parse text for inline markup and have its content
//! parsed as reStructuredText into one of its nodes. A role gets the text
//! of interpreted text (`` :name:`text` ``) and builds its inline nodes
//! through a [`RoleContext`]. A transform changes the whole document after
//! parsing, among the standard transforms, through a [`TransformContext`].
//!
//! ```
//! use rstx_core::extension::{Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions};
//! use rstx_core::{Host, NodeId, NodeKind, ParseOptions};
//!
//! /// `.. aside::`: a sidebar without a title.
//! struct Aside;
//!
//! impl Directive for Aside {
//!     fn spec(&self) -> DirectiveSpec {
//!         DirectiveSpec::new().content(true)
//!     }
//!
//!     fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
//!         let Some(node) = cx.new_element(NodeKind::Container) else {
//!             return Ok(Vec::new());
//!         };
//!         cx.add_class(node, "aside");
//!         cx.parse_content(node);
//!         Ok(vec![node])
//!     }
//! }
//!
//! let mut extensions = Extensions::new();
//! extensions.add_directive("aside", Aside);
//! let mut host = Host::default();
//! host.extensions = Some(&extensions);
//! let doc = rstx_core::parse_with(".. aside::\n\n   *Hi*\n", &ParseOptions::default(), &host)?;
//! let aside = doc.children(doc.root()).next().unwrap();
//! assert_eq!(doc.get(aside).unwrap().kind(), NodeKind::Container);
//! # Ok::<(), rstx_core::InputError>(())
//! ```

use crate::hash::HashMap;
use std::any::{Any, TypeId};
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use crate::diagnostics::Level;
use crate::tree::{AttrValue, Document, Node, NodeId, NodeKind, Span};

/// The directives and roles a host adds to the standard ones.
///
/// A directive or role registered here takes precedence over a standard
/// one of the same name, as docutils' `register_directive` and
/// `register_local_role` do; a role defined in the document with the
/// `role` directive takes precedence over both, and may be based on a
/// registered role. Names are matched case-insensitively and are not
/// translated by
/// [`ParseOptions::language_code`](crate::ParseOptions::language_code).
///
/// Cloning a registry is cheap: the implementations are shared.
#[derive(Default, Clone)]
pub struct Extensions {
    directives: HashMap<String, Arc<dyn Directive>>,
    /// Other names of standard directives, by name.
    aliases: HashMap<String, String>,
    roles: HashMap<String, Arc<dyn Role>>,
    transforms: Vec<Arc<dyn DocumentTransform>>,
    fallback_directive: Option<Arc<dyn Directive>>,
    fallback_role: Option<Arc<dyn Role>>,
}

impl Extensions {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes `name` another name of the standard directive `standard` (its
    /// canonical English name, such as `class`), as Sphinx's `rst-class`
    /// is. A directive registered under `name` takes precedence.
    pub fn add_directive_alias(&mut self, name: &str, standard: &str) {
        self.aliases
            .insert(name.to_lowercase(), standard.to_lowercase());
    }

    /// Registers `directive` under `name`, replacing a directive registered
    /// under that name before.
    pub fn add_directive(&mut self, name: &str, directive: impl Directive + 'static) {
        self.directives
            .insert(name.to_lowercase(), Arc::new(directive));
    }

    /// Registers `role` under `name`, replacing a role registered under
    /// that name before.
    pub fn add_role(&mut self, name: &str, role: impl Role + 'static) {
        self.roles.insert(name.to_lowercase(), Arc::new(role));
    }

    /// Sets the directive that runs for directives that are neither
    /// registered nor standard, instead of the error docutils reports
    /// (`Unknown directive type`); it gets their name as written. A
    /// [`DirectiveSpec::any_options`] spec lets it take any options.
    pub fn set_fallback_directive(&mut self, directive: impl Directive + 'static) {
        self.fallback_directive = Some(Arc::new(directive));
    }

    /// Sets the role that runs for roles that are neither defined in the
    /// document, registered nor standard, instead of the error docutils
    /// reports (`Unknown interpreted text role`); it gets their name as
    /// written.
    pub fn set_fallback_role(&mut self, role: impl Role + 'static) {
        self.fallback_role = Some(Arc::new(role));
    }

    /// The role for unknown roles, if one is set.
    pub(crate) fn fallback_role(&self) -> Option<&dyn Role> {
        self.fallback_role.as_deref()
    }

    /// The directive for unknown directives, if one is set.
    pub(crate) fn fallback_directive(&self) -> Option<&dyn Directive> {
        self.fallback_directive.as_deref()
    }

    /// Adds `transform`, which runs after parsing if
    /// [`ParseOptions::apply_transforms`](crate::ParseOptions::apply_transforms)
    /// is set.
    pub fn add_transform(&mut self, transform: impl DocumentTransform + 'static) {
        self.transforms.push(Arc::new(transform));
    }

    /// Adds the directives, roles and transforms of `other`; its
    /// directives and roles replace those of the same name, and its
    /// fallback directive and role, if it has them, the fallback directive
    /// and role.
    pub fn extend(&mut self, other: &Extensions) {
        for (name, directive) in &other.directives {
            self.directives.insert(name.clone(), Arc::clone(directive));
        }
        for (name, standard) in &other.aliases {
            self.aliases.insert(name.clone(), standard.clone());
        }
        for (name, role) in &other.roles {
            self.roles.insert(name.clone(), Arc::clone(role));
        }
        self.transforms.extend(other.transforms.iter().cloned());
        if let Some(fallback) = &other.fallback_directive {
            self.fallback_directive = Some(Arc::clone(fallback));
        }
        if let Some(fallback) = &other.fallback_role {
            self.fallback_role = Some(Arc::clone(fallback));
        }
    }

    /// The transforms, in the order they were added.
    pub(crate) fn transforms(&self) -> impl Iterator<Item = &dyn DocumentTransform> {
        self.transforms.iter().map(Arc::as_ref)
    }

    /// The directive registered under the lowercase `name`.
    pub(crate) fn directive(&self, name: &str) -> Option<&dyn Directive> {
        self.directives.get(name).map(Arc::as_ref)
    }

    /// The canonical name of the standard directive that the lowercase
    /// `name` is another name of.
    pub(crate) fn directive_alias(&self, name: &str) -> Option<&str> {
        self.aliases.get(name).map(String::as_str)
    }

    /// The registered directives by lowercase name.
    pub(crate) fn directives(&self) -> impl Iterator<Item = (&str, &dyn Directive)> {
        self.directives
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_ref()))
    }

    /// The other names of standard directives, and their canonical names.
    pub(crate) fn directive_aliases(&self) -> impl Iterator<Item = (&str, &str)> {
        self.aliases.iter().map(|(n, s)| (n.as_str(), s.as_str()))
    }

    /// The lowercase names of the registered roles.
    pub(crate) fn role_names(&self) -> impl Iterator<Item = &str> {
        self.roles.keys().map(String::as_str)
    }

    /// The role registered under the lowercase `name`.
    pub(crate) fn role(&self, name: &str) -> Option<&dyn Role> {
        self.roles.get(name).map(Arc::as_ref)
    }
}

impl fmt::Debug for Extensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut names: Vec<&str> = self.directives.keys().map(String::as_str).collect();
        names.sort_unstable();
        let mut roles: Vec<&str> = self.roles.keys().map(String::as_str).collect();
        roles.sort_unstable();
        let mut aliases: Vec<(&String, &String)> = self.aliases.iter().collect();
        aliases.sort_unstable();
        f.debug_struct("Extensions")
            .field("directives", &names)
            .field("aliases", &aliases)
            .field("roles", &roles)
            .field("transforms", &self.transforms.len())
            .field("fallback_directive", &self.fallback_directive.is_some())
            .field("fallback_role", &self.fallback_role.is_some())
            .finish()
    }
}

/// A directive the host defines (docutils' `Directive` class).
///
/// Implementations must not panic; problems with the input are reported by
/// returning a [`DirectiveError`] or by placing system messages
/// ([`DirectiveContext::system_message`]) among the returned nodes.
pub trait Directive: Send + Sync {
    /// The arguments, options and content the directive takes.
    fn spec(&self) -> DirectiveSpec;

    /// Runs the directive: the nodes that take its place in the document,
    /// in order. Only nodes made by this run that have no parent are used.
    ///
    /// # Errors
    ///
    /// A [`DirectiveError`] becomes a system message of its level, followed
    /// by the directive's source, in place of the directive.
    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError>;
}

/// An interpreted text role the host defines (a docutils role function).
///
/// Implementations must not panic; problems with the text are reported by
/// returning a [`RoleError`] or with [`RoleContext::system_message`].
pub trait Role: Send + Sync {
    /// Runs the role: the inline nodes that take the place of the
    /// interpreted text, in order. Only nodes made by this run that have no
    /// parent are used.
    ///
    /// # Errors
    ///
    /// A [`RoleError`] becomes a system message of its level, and the
    /// interpreted text a `problematic` node that links to it.
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError>;

    /// The options that the `role` directive takes for roles based on this
    /// one, besides `class`, which it takes for every role (the `options`
    /// of a docutils role function, such as the `language` of `code`);
    /// [`RoleContext::option`] gives their values. None by default.
    fn options(&self) -> &[(&str, OptionKind)] {
        &[]
    }
}

/// A transform the host defines (a docutils `Transform` class): it changes
/// the parsed document.
///
/// Transforms run in the order of their priorities, as in docutils; one
/// of the same priority as a standard transform runs after it, and host
/// transforms of the same priority run in the order they were added. Some
/// of docutils' priorities: substitutions 220, the document title 320,
/// hyperlink references 440 to 660, the table of contents 720, the
/// collection of messages not in the tree 860 (a transform that reports
/// messages should run before it), the filtering of messages below the
/// report level 870.
///
/// Implementations must not panic.
pub trait DocumentTransform: Send + Sync {
    /// The priority (docutils' `default_priority`): lower runs earlier.
    fn priority(&self) -> u32;

    /// Changes the document.
    fn apply(&self, cx: &mut TransformContext<'_>);
}

/// What a directive takes (docutils' `required_arguments`,
/// `optional_arguments`, `final_argument_whitespace`, `option_spec` and
/// `has_content`). By default nothing: no arguments, options or content.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectiveSpec {
    pub(crate) required: usize,
    pub(crate) optional: usize,
    pub(crate) final_whitespace: bool,
    pub(crate) options: Vec<(String, OptionKind)>,
    pub(crate) any_options: bool,
    pub(crate) content: bool,
}

impl DirectiveSpec {
    /// A directive that takes nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The numbers of required and optional arguments, which are separated
    /// by whitespace.
    #[must_use]
    pub fn arguments(mut self, required: usize, optional: usize) -> Self {
        self.required = required;
        self.optional = optional;
        self
    }

    /// Whether the final argument may contain whitespace: it takes the rest
    /// of the argument text.
    #[must_use]
    pub fn final_argument_whitespace(mut self, yes: bool) -> Self {
        self.final_whitespace = yes;
        self
    }

    /// Adds option `name` (lowercase), whose value `kind` converts.
    #[must_use]
    pub fn option(mut self, name: &str, kind: OptionKind) -> Self {
        let name = name.to_lowercase();
        self.options.retain(|(n, _)| *n != name);
        self.options.push((name, kind));
        self
    }

    /// Whether the directive takes options that are not given with
    /// [`DirectiveSpec::option`], as text ([`OptionKind::Unchanged`]).
    #[must_use]
    pub fn any_options(mut self, yes: bool) -> Self {
        self.any_options = yes;
        self
    }

    /// Whether the directive takes content.
    #[must_use]
    pub fn content(mut self, yes: bool) -> Self {
        self.content = yes;
        self
    }
}

/// How an option's value is checked and converted (docutils' option
/// conversion functions). An invalid value is an error in the directive.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OptionKind {
    /// No value (`directives.flag`): [`OptionValue::None`].
    Flag,
    /// Any text or none (`directives.unchanged`): [`OptionValue::Str`],
    /// empty without a value.
    Unchanged,
    /// Any text, which must be given (`directives.unchanged_required`).
    UnchangedRequired,
    /// Class names made from the words (`directives.class_option`):
    /// [`OptionValue::List`].
    Class,
    /// A path, its lines joined (`directives.path`).
    Path,
    /// A URI, whitespace removed unless escaped (`directives.uri`).
    Uri,
    /// An integer (Python's `int`): [`OptionValue::Int`].
    Int,
    /// A non-negative integer (`directives.nonnegative_int`).
    NonnegativeInt,
    /// A positive integer (`directives.positive_int`).
    PositiveInt,
    /// No value ([`OptionValue::None`]), or a non-negative integer
    /// (Sphinx's `optional_int`).
    OptionalNonnegativeInt,
    /// A CSS length or a number (`directives.length_or_unitless`).
    LengthOrUnitless,
    /// A CSS length, a percentage or a number
    /// (`directives.length_or_percentage_or_unitless`).
    LengthOrPercentageOrUnitless,
    /// A non-negative integer, optionally followed by `%`
    /// (`directives.percentage`).
    Percentage,
    /// One of the values, given in lowercase (`directives.choice`); the
    /// option's value is lowercased: [`OptionValue::Str`].
    Choice(Vec<String>),
    /// The name of a text encoding Python knows (`directives.encoding`):
    /// [`OptionValue::Str`].
    Encoding,
}

/// Why [`DirectiveContext::read_file`] could not read a file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReadFileError {
    /// Directives may not read files
    /// ([`ParseOptions::file_insertion_enabled`](crate::ParseOptions::file_insertion_enabled)
    /// is off).
    Disabled,
    /// The host's resolver did not read the file, or there is none.
    File(crate::FileError),
    /// The file is not text in the encoding: the message of Python's
    /// `UnicodeDecodeError`, or that rstx does not know the encoding.
    Decode(String),
    /// Reading the file would exceed
    /// [`Limits::max_input_bytes`](crate::Limits::max_input_bytes).
    TooLarge,
}

impl fmt::Display for ReadFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadFileError::Disabled => f.write_str("file insertion disabled"),
            ReadFileError::File(error) => error.fmt(f),
            ReadFileError::Decode(message) => f.write_str(message),
            ReadFileError::TooLarge => f.write_str("the input size limit is exceeded"),
        }
    }
}

impl std::error::Error for ReadFileError {}

/// The value of an option, converted according to its [`OptionKind`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OptionValue {
    /// No value (a flag).
    None,
    /// Text.
    Str(String),
    /// A list of words, such as class names.
    List(Vec<String>),
    /// An integer.
    Int(i64),
}

/// A problem that keeps a directive from running (docutils'
/// `DirectiveError`): a system message of its level replaces the
/// directive, followed by the directive's source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveError {
    pub(crate) level: Level,
    pub(crate) message: String,
}

impl DirectiveError {
    /// An error of `level` with `message`.
    pub fn new(level: Level, message: impl Into<String>) -> Self {
        DirectiveError {
            level,
            message: message.into(),
        }
    }

    /// An error (docutils' `Directive.error()`).
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(Level::Error, message)
    }

    /// A warning (docutils' `Directive.warning()`).
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(Level::Warning, message)
    }

    /// The level of the message.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The text of the message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for DirectiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DirectiveError {}

/// A problem with interpreted text that keeps a role from making its nodes:
/// a system message of its level, and a `problematic` node for the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleError {
    level: Level,
    message: String,
}

impl RoleError {
    /// An error of `level` with `message`.
    pub fn new(level: Level, message: impl Into<String>) -> Self {
        RoleError {
            level,
            message: message.into(),
        }
    }

    /// An error.
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(Level::Error, message)
    }

    /// A warning.
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(Level::Warning, message)
    }

    /// The level of the message.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The text of the message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for RoleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RoleError {}

/// The data extensions keep while a document is parsed and transformed,
/// one value of each type.
#[derive(Default)]
pub(crate) struct Data(HashMap<TypeId, Box<dyn Any>>);

impl Data {
    /// Runs `f` with the value of type `T`, made with `T::default()` the
    /// first time.
    pub(crate) fn with<T: Default + 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        let value = self
            .0
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(T::default()));
        match value.downcast_mut::<T>() {
            Some(value) => f(value),
            // The value for `TypeId::of::<T>()` is always a `T`.
            None => f(&mut T::default()),
        }
    }
}

/// What the parser does for a [`DirectiveContext`].
pub(crate) trait Ops {
    fn doc(&self) -> &Document;
    fn doc_mut(&mut self) -> &mut Document;
    /// Parses `text` for inline markup into `parent`; returns the system
    /// messages, detached.
    fn parse_inline(&mut self, parent: NodeId, text: &str) -> Vec<NodeId>;
    /// A detached system message about the directive.
    fn system_message(&mut self, level: Level, message: &str) -> Option<NodeId>;
    /// A detached system message about line `index` of the content.
    fn content_system_message(
        &mut self,
        level: Level,
        message: &str,
        index: usize,
    ) -> Option<NodeId>;
    /// docutils' `Directive.add_name`.
    fn add_name(&mut self, node: NodeId);
    /// docutils' `document.note_explicit_target`.
    fn note_explicit_target(&mut self, node: NodeId);
    /// The path of a file the directive gives, as the resolver gets it.
    fn file_path(&self, path: &str) -> String;
    /// Reads a file through the host's resolver.
    fn read_file(&mut self, path: &str, encoding: &str) -> Result<String, ReadFileError>;
    /// A diagnostic about the directive, without a system message.
    fn diagnostic(&mut self, level: Level, message: &str);
    /// A diagnostic about line `index` of the content, without a system
    /// message.
    fn content_diagnostic(&mut self, level: Level, message: &str, index: usize);
    /// The extensions' data.
    fn data(&mut self) -> &mut Data;
}

/// The nodes a directive or role makes, and the checks that keep it from
/// changing any other node or breaking the tree.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Builder {
    /// The first node id made by this run.
    pub(crate) first_new: usize,
    /// The bound of the depth of the nodes.
    pub(crate) max_depth: usize,
    /// The span of new nodes.
    pub(crate) span: Span,
    /// The line of new elements.
    pub(crate) line: Option<usize>,
}

impl Builder {
    /// Whether this run made `id`.
    fn is_new(self, doc: &Document, id: NodeId) -> bool {
        id.index() >= self.first_new && doc.get(id).is_some()
    }

    /// Whether `id` is a new element, which can get children.
    fn is_new_element(self, doc: &Document, id: NodeId) -> bool {
        self.is_new(doc, id) && doc.get(id).is_some_and(|n| n.kind() != NodeKind::Text)
    }

    fn new_element(self, doc: &mut Document, kind: NodeKind) -> Option<NodeId> {
        if matches!(
            kind,
            NodeKind::Text | NodeKind::Document | NodeKind::Pending | NodeKind::SystemMessage
        ) {
            return None;
        }
        let id = doc.new_node(kind, self.span)?;
        doc.set_line(id, self.line);
        Some(id)
    }

    fn new_text(self, doc: &mut Document, text: &str) -> Option<NodeId> {
        doc.new_text(text.to_owned(), self.span)
    }

    fn append_child(self, doc: &mut Document, parent: NodeId, child: NodeId) -> bool {
        if !self.is_new_element(doc, parent) || !self.is_new(doc, child) {
            return false;
        }
        if doc.get(child).and_then(Node::parent).is_some() {
            return false;
        }
        // The depth of `parent` among its ancestors, which must not
        // include `child`.
        let mut depth = 0;
        let mut ancestor = Some(parent);
        while let Some(id) = ancestor {
            if id == child || depth >= self.max_depth {
                return false;
            }
            depth += 1;
            ancestor = doc.get(id).and_then(Node::parent);
        }
        if depth + height(doc, child, self.max_depth) > self.max_depth {
            return false;
        }
        doc.append_child(parent, child);
        true
    }

    /// Inserts `child` before `next`, whose parent this run made.
    fn insert_before(self, doc: &mut Document, next: NodeId, child: NodeId) -> bool {
        let Some(parent) = doc.get(next).and_then(Node::parent) else {
            return false;
        };
        // Appending checks everything for `parent`; the child goes before
        // `next` instead.
        if !self.append_child(doc, parent, child) {
            return false;
        }
        doc.detach(child);
        doc.insert_before(parent, next, child);
        true
    }

    /// Removes `node`, which this run made, from its parent.
    fn remove(self, doc: &mut Document, node: NodeId) {
        if self.is_new(doc, node) {
            doc.detach(node);
        }
    }

    fn set_attr(self, doc: &mut Document, node: NodeId, name: &str, value: AttrValue) {
        if self.is_new_element(doc, node) {
            doc.set_attr(node, name, value);
        }
    }

    fn add_class(self, doc: &mut Document, node: NodeId, class: &str) {
        if self.is_new_element(doc, node) {
            let classes = doc.list_attr_mut(node, "classes");
            if !classes.iter().any(|c| c == class) {
                classes.push(class.to_owned());
            }
        }
    }

    /// The nodes of `nodes` that this run made and that have no parent,
    /// each once, in order.
    pub(crate) fn outputs(self, doc: &Document, nodes: Vec<NodeId>) -> Vec<NodeId> {
        let mut seen = crate::hash::HashSet::default();
        nodes
            .into_iter()
            .filter(|&id| {
                self.is_new(doc, id)
                    && doc.get(id).is_some_and(|n| n.parent().is_none())
                    && seen.insert(id)
            })
            .collect()
    }
}

/// The height of the subtree of `id`: 1 for a leaf. Stops counting past
/// `limit`.
fn height(doc: &Document, id: NodeId, limit: usize) -> usize {
    let mut max = 0;
    let mut stack = vec![(id, 1)];
    while let Some((node, depth)) = stack.pop() {
        max = max.max(depth);
        if depth > limit {
            break;
        }
        stack.extend(doc.children(node).map(|c| (c, depth + 1)));
    }
    max
}

/// The parsed parts of a directive and the means to build its nodes,
/// passed to [`Directive::run`].
///
/// Nodes made here have the span of the directive. They can only be
/// combined with each other: [`DirectiveContext::append_child`] and the
/// other methods that change nodes ignore nodes that the directive did not
/// make.
pub struct DirectiveContext<'a> {
    pub(crate) ops: &'a mut (dyn Ops + 'a),
    pub(crate) name: &'a str,
    pub(crate) arguments: &'a [String],
    pub(crate) options: &'a [(String, OptionValue)],
    pub(crate) content: &'a [String],
    pub(crate) content_span: Span,
    pub(crate) substitution: Option<&'a str>,
    pub(crate) build: Builder,
    /// The parses of the content requested, in order.
    pub(crate) parses: Vec<ContentParse>,
    /// What runs after the parses.
    pub(crate) finish: Option<Finish>,
}

/// What a directive does after its content was parsed.
pub(crate) type Finish = Box<dyn FnOnce(&mut FinishContext<'_>)>;

/// A parse of content lines into a node that a directive requested.
#[derive(Debug, Clone)]
pub(crate) struct ContentParse {
    pub(crate) node: NodeId,
    /// The content lines.
    pub(crate) lines: Range<usize>,
    /// The characters removed from the start of each line.
    pub(crate) dedent: usize,
    /// Whether this is the whole content as it is
    /// ([`DirectiveContext::parse_content`]).
    pub(crate) whole: bool,
    /// Whether section titles start sections
    /// ([`DirectiveContext::parse_content_with_sections`]).
    pub(crate) sections: bool,
}

impl DirectiveContext<'_> {
    /// The directive's name as written.
    pub fn name(&self) -> &str {
        self.name
    }

    /// The arguments.
    pub fn arguments(&self) -> &[String] {
        self.arguments
    }

    /// The value of option `name`, if it was given.
    pub fn option(&self, name: &str) -> Option<&OptionValue> {
        self.options
            .iter()
            .find_map(|(n, v)| (n == name).then_some(v))
    }

    /// The options given, in order.
    pub fn options(&self) -> impl Iterator<Item = (&str, &OptionValue)> {
        self.options.iter().map(|(n, v)| (n.as_str(), v))
    }

    /// The lines of the content, without their common indentation.
    pub fn content(&self) -> &[String] {
        self.content
    }

    /// The line of the directive's start in the source (1-based), if known.
    pub fn line(&self) -> Option<usize> {
        self.build.line
    }

    /// The span of the whole directive.
    pub fn span(&self) -> Span {
        self.build.span
    }

    /// The span of the content.
    pub fn content_span(&self) -> Span {
        self.content_span
    }

    /// The name of the substitution definition the directive is in (as in
    /// `.. |name| directive::`), if it is.
    pub fn substitution(&self) -> Option<&str> {
        self.substitution
    }

    /// The document as parsed so far.
    pub fn document(&self) -> &Document {
        self.ops.doc()
    }

    /// A new element of `kind`, not attached to the tree yet; `None` once
    /// the node limit is reached, and for the kinds that need more than an
    /// element (text, the document, pending nodes and system messages,
    /// which [`DirectiveContext::system_message`] makes).
    pub fn new_element(&mut self, kind: NodeKind) -> Option<NodeId> {
        self.build.new_element(self.ops.doc_mut(), kind)
    }

    /// A new element of `kind` appended to `parent` (see
    /// [`DirectiveContext::new_element`]).
    pub fn append_element(&mut self, parent: NodeId, kind: NodeKind) -> Option<NodeId> {
        let id = self.new_element(kind)?;
        self.append_child(parent, id).then_some(id)
    }

    /// A new text node with `text`, not attached to the tree yet.
    pub fn new_text(&mut self, text: &str) -> Option<NodeId> {
        self.build.new_text(self.ops.doc_mut(), text)
    }

    /// A new text node with `text` appended to `parent`.
    pub fn append_text(&mut self, parent: NodeId, text: &str) -> Option<NodeId> {
        if !self.build.is_new_element(self.ops.doc(), parent) {
            return None;
        }
        let id = self.new_text(text)?;
        self.append_child(parent, id).then_some(id)
    }

    /// Appends `child`, which has no parent, to `parent`. Both must have
    /// been made by the directive, and `parent` must not be inside `child`
    /// nor be a text node. `false` if the child was not appended, also if
    /// the directive's nodes would nest more deeply than the nesting depth
    /// limit allows.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        self.build.append_child(self.ops.doc_mut(), parent, child)
    }

    /// Sets attribute `name` of the element `node`, replacing an earlier
    /// value. Names and ids of targets are better given with
    /// [`DirectiveContext::add_name`], which registers them.
    pub fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue) {
        self.build.set_attr(self.ops.doc_mut(), node, name, value);
    }

    /// Adds `class` to the `classes` of `node`.
    pub fn add_class(&mut self, node: NodeId, class: &str) {
        self.build.add_class(self.ops.doc_mut(), node, class);
    }

    /// Parses `text` for inline markup and appends the result to `parent`
    /// (docutils' `state.inline_text`). Returns the system messages about
    /// the markup, which the directive places among its nodes.
    pub fn parse_inline(&mut self, parent: NodeId, text: &str) -> Vec<NodeId> {
        if !self.build.is_new_element(self.ops.doc(), parent) {
            return Vec::new();
        }
        self.ops.parse_inline(parent, text)
    }

    /// Has the content parsed as reStructuredText into `node` after the
    /// directive ran (docutils' `state.nested_parse` of `self.content`).
    pub fn parse_content(&mut self, node: NodeId) {
        self.request(node, 0..self.content.len(), 0, true);
    }

    /// Has the content parsed into `node` like
    /// [`DirectiveContext::parse_content`], but with section titles, as
    /// Sphinx's `only` does: the sections' levels follow the title styles
    /// of the content alone, and if its first title style is one the
    /// document uses, `node` takes its place among the document's sections
    /// of that level: it is appended to the end of the section that
    /// contains them, and the directive leaves no nodes where it is.
    pub fn parse_content_with_sections(&mut self, node: NodeId) {
        self.request(node, 0..self.content.len(), 0, true);
        if let Some(parse) = self.parses.last_mut()
            && parse.node == node
        {
            parse.sections = true;
        }
    }

    /// Has content lines `lines` (indices into
    /// [`DirectiveContext::content`]) parsed as reStructuredText into
    /// `node` after the directive ran, with `dedent` characters removed
    /// from the start of each line (Python's `line[dedent:]`), as a
    /// separate piece of text: `include` in it does not insert lines after
    /// it. A directive can request several parses (as Sphinx's `glossary`
    /// does, one for each definition); they run in the order requested.
    pub fn parse_lines(&mut self, node: NodeId, lines: Range<usize>, dedent: usize) {
        self.request(node, lines, dedent, false);
    }

    /// Has `finish` run after the content was parsed (or right after the
    /// directive, if it requested no parse), before its nodes are placed:
    /// to change the nodes the parse made, as Sphinx's `versionadded`
    /// does. It can change the nodes the directive and the parses made,
    /// which are then not attached to the document yet. A second call
    /// replaces the first.
    pub fn then(&mut self, finish: impl FnOnce(&mut FinishContext<'_>) + 'static) {
        self.finish = Some(Box::new(finish));
    }

    fn request(&mut self, node: NodeId, lines: Range<usize>, dedent: usize, whole: bool) {
        let end = lines.end.min(self.content.len());
        let lines = lines.start.min(end)..end;
        if self.build.is_new_element(self.ops.doc(), node) {
            self.parses.push(ContentParse {
                node,
                lines,
                dedent,
                whole,
                sections: false,
            });
        }
    }

    /// Makes the `name` option, if given, a name of `node`, which makes it
    /// a hyperlink target (docutils' `Directive.add_name`).
    pub fn add_name(&mut self, node: NodeId) {
        if self.build.is_new_element(self.ops.doc(), node) {
            self.ops.add_name(node);
        }
    }

    /// A system message about the directive, to be placed among its nodes;
    /// it is also one of the document's diagnostics.
    pub fn system_message(&mut self, level: Level, message: &str) -> Option<NodeId> {
        self.ops.system_message(level, message)
    }

    /// Records a diagnostic about line `index` of the content that is not
    /// a system message in the document (see
    /// [`DirectiveContext::diagnostic`]).
    pub fn content_diagnostic(&mut self, level: Level, message: &str, index: usize) {
        self.ops.content_diagnostic(level, message, index);
    }

    /// A system message about line `index` of the content (see
    /// [`DirectiveContext::content`]), with that line.
    pub fn content_system_message(
        &mut self,
        level: Level,
        message: &str,
        index: usize,
    ) -> Option<NodeId> {
        self.ops.content_system_message(level, message, index)
    }

    /// Registers the names (the `names` attribute, as they are) and ids of
    /// the element `node`, which the directive made, as those of an
    /// explicit target, giving it an id if it has none (docutils'
    /// `document.note_explicit_target`).
    pub fn note_explicit_target(&mut self, node: NodeId) {
        if self.build.is_new_element(self.ops.doc(), node) {
            self.ops.note_explicit_target(node);
        }
    }

    /// Registers the ids of the element `node`, which the directive made
    /// (giving it one if it has none, as
    /// [`TransformContext::set_id`] does), so that references can find
    /// it and ids used twice are reported. Returns its last id.
    pub fn set_id(&mut self, node: NodeId) -> Option<String> {
        if !self.build.is_new_element(self.ops.doc(), node) {
            return None;
        }
        let line = self.build.line;
        Some(self.ops.doc_mut().set_id(node, None, line))
    }

    /// Records a diagnostic about the directive that is not a system
    /// message in the document, as Sphinx's logged warnings are.
    pub fn diagnostic(&mut self, level: Level, message: &str) {
        self.ops.diagnostic(level, message);
    }

    /// The path of the file `path` that the directive names, as the host's
    /// [`FileResolver`](crate::FileResolver) gets it (relative to the
    /// directory of the source the directive is in, as docutils'
    /// `adapt_path` makes it), for messages about it.
    pub fn file_path(&self, path: &str) -> String {
        self.ops.file_path(path)
    }

    /// Reads the file `path` that the directive names through the host's
    /// [`FileResolver`](crate::FileResolver), as `include` does, and
    /// decodes it with `encoding` (a Python codec name; UTF-8, its `-sig`
    /// variant, ASCII and Latin-1 are supported). It fails unless
    /// [`ParseOptions::file_insertion_enabled`](crate::ParseOptions::file_insertion_enabled)
    /// is set, and its bytes count against
    /// [`Limits::max_input_bytes`](crate::Limits::max_input_bytes).
    ///
    /// # Errors
    ///
    /// A [`ReadFileError`] if the file cannot or may not be read.
    pub fn read_file(&mut self, path: &str, encoding: &str) -> Result<String, ReadFileError> {
        self.ops.read_file(path, encoding)
    }

    /// Runs `f` with this document's value of type `T` (made with
    /// `T::default()` the first time): state that directives, roles and
    /// transforms keep while one document is parsed and transformed, such
    /// as the language Sphinx's `highlight` directive sets for later code
    /// blocks. Use a type of your own, so that no other extension uses
    /// the same.
    pub fn with_data<T: Default + 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        self.ops.data().with(f)
    }
}

/// The interpreted text a role runs on and the means to build its inline
/// nodes, passed to [`Role::run`].
///
/// As with [`DirectiveContext`], only nodes the role made can be changed and
/// combined, and no more than 32 levels deep.
pub struct RoleContext<'a> {
    pub(crate) doc: &'a mut Document,
    pub(crate) data: &'a mut Data,
    pub(crate) name: &'a str,
    pub(crate) raw_text: &'a str,
    pub(crate) text: &'a str,
    pub(crate) source_text: &'a str,
    pub(crate) classes: &'a [String],
    /// The options of [`Role::options`] given to the `role` directive.
    pub(crate) options: &'a [(String, OptionValue)],
    pub(crate) build: Builder,
    pub(crate) messages: Vec<NodeId>,
}

impl RoleContext<'_> {
    /// The role's name as written; empty for the default role.
    pub fn name(&self) -> &str {
        self.name
    }

    /// The whole interpreted text as written, with the role and the
    /// backquotes (docutils' `rawtext`).
    pub fn raw_text(&self) -> &str {
        self.raw_text
    }

    /// The text between the backquotes, with backslash escapes resolved
    /// (docutils' `utils.unescape(text)`).
    pub fn text(&self) -> &str {
        self.text
    }

    /// The text between the backquotes as written, backslashes included,
    /// for roles that handle escapes themselves.
    pub fn source_text(&self) -> &str {
        self.source_text
    }

    /// The classes of a role defined with the `role` directive on top of
    /// this one (its `class` option, or the role's name), if it was used;
    /// docutils' roles give them to the elements they make.
    pub fn classes(&self) -> Option<&[String]> {
        (!self.classes.is_empty()).then_some(self.classes)
    }

    /// The value of option `name` (one of [`Role::options`]) of a role
    /// defined with the `role` directive on top of this one, if it was
    /// given.
    pub fn option(&self, name: &str) -> Option<&OptionValue> {
        self.options
            .iter()
            .find_map(|(n, v)| (n == name).then_some(v))
    }

    /// The line of the text block in the source (1-based), if known.
    pub fn line(&self) -> Option<usize> {
        self.build.line
    }

    /// The document as parsed so far.
    pub fn document(&self) -> &Document {
        self.doc
    }

    /// A new element of `kind`, not attached to the tree yet (see
    /// [`DirectiveContext::new_element`]).
    pub fn new_element(&mut self, kind: NodeKind) -> Option<NodeId> {
        self.build.new_element(self.doc, kind)
    }

    /// A new element of `kind` appended to `parent`.
    pub fn append_element(&mut self, parent: NodeId, kind: NodeKind) -> Option<NodeId> {
        let id = self.new_element(kind)?;
        self.append_child(parent, id).then_some(id)
    }

    /// A new text node with `text`, not attached to the tree yet.
    pub fn new_text(&mut self, text: &str) -> Option<NodeId> {
        self.build.new_text(self.doc, text)
    }

    /// A new text node with `text` appended to `parent`.
    pub fn append_text(&mut self, parent: NodeId, text: &str) -> Option<NodeId> {
        if !self.build.is_new_element(self.doc, parent) {
            return None;
        }
        let id = self.new_text(text)?;
        self.append_child(parent, id).then_some(id)
    }

    /// Appends `child` to `parent` (see [`DirectiveContext::append_child`]).
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        self.build.append_child(self.doc, parent, child)
    }

    /// Sets attribute `name` of the element `node`, replacing an earlier
    /// value.
    pub fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue) {
        self.build.set_attr(self.doc, node, name, value);
    }

    /// Adds `class` to the `classes` of `node`.
    pub fn add_class(&mut self, node: NodeId, class: &str) {
        self.build.add_class(self.doc, node, class);
    }

    /// Reports a problem with the text that still lets the role make its
    /// nodes: a system message after the paragraph (or other element) the
    /// text is in.
    pub fn system_message(&mut self, level: Level, message: &str) {
        let msg = self
            .doc
            .system_message(level, message, self.build.line, self.build.span);
        self.messages.extend(msg);
    }

    /// Runs `f` with this document's value of type `T` (see
    /// [`DirectiveContext::with_data`]).
    pub fn with_data<T: Default + 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        self.data.with(f)
    }

    /// Registers the names and ids of the element `node`, which the role
    /// made, as those of an explicit target (see
    /// [`DirectiveContext::note_explicit_target`]).
    pub fn note_explicit_target(&mut self, node: NodeId) {
        if self.build.is_new_element(self.doc, node) {
            self.doc.note_explicit_target(node, None, self.build.line);
        }
    }

    /// Records a diagnostic about the text that is not a system message in
    /// the document (see [`DirectiveContext::diagnostic`]).
    pub fn diagnostic(&mut self, level: Level, message: &str) {
        self.doc
            .diagnostic(level, message, self.build.line, self.build.span);
    }
}

/// The document a [`DocumentTransform`] changes, passed to
/// [`DocumentTransform::apply`].
///
/// The methods keep the tree a tree: a node gets a parent only if it has
/// none, the root never does, and no node becomes its own ancestor; the
/// tree cannot grow deeper than four times the nesting depth limit (plus
/// 32). Methods given an invalid id do nothing.
pub struct TransformContext<'a> {
    pub(crate) doc: &'a mut Document,
    pub(crate) opts: &'a crate::ParseOptions,
    pub(crate) data: &'a mut Data,
    pub(crate) xrefs: Option<&'a dyn crate::XrefResolver>,
}

impl TransformContext<'_> {
    /// The document.
    pub fn document(&self) -> &Document {
        self.doc
    }

    /// The options of the parse.
    pub fn options(&self) -> &crate::ParseOptions {
        self.opts
    }

    /// Asks the host's [`XrefResolver`](crate::XrefResolver), if it has
    /// one, where a cross-reference leads.
    pub fn resolve_xref(&self, request: &crate::XrefRequest<'_>) -> Option<crate::Xref> {
        self.xrefs?.resolve(request)
    }

    /// The bound of the depth of the tree.
    fn max_depth(&self) -> usize {
        (self.opts.limits.max_nesting_depth as usize)
            .saturating_mul(4)
            .saturating_add(32)
    }

    /// A new element of `kind` with `span`, not attached to the tree yet;
    /// `None` once the node limit is reached, and for the kinds that need
    /// more than an element (text, the document, pending nodes and system
    /// messages).
    pub fn new_element(&mut self, kind: NodeKind, span: Span) -> Option<NodeId> {
        if matches!(
            kind,
            NodeKind::Text | NodeKind::Document | NodeKind::Pending | NodeKind::SystemMessage
        ) {
            return None;
        }
        self.doc.new_node(kind, span)
    }

    /// A new text node with `text` and `span`, not attached to the tree
    /// yet.
    pub fn new_text(&mut self, text: &str, span: Span) -> Option<NodeId> {
        self.doc.new_text(text.to_owned(), span)
    }

    /// Whether `child` can become a child of `parent`.
    fn can_attach(&self, parent: NodeId, child: NodeId) -> bool {
        let doc = &*self.doc;
        if child == NodeId::ROOT
            || doc.get(child).is_none_or(|n| n.parent().is_some())
            || doc.get(parent).is_none_or(|n| n.kind() == NodeKind::Text)
        {
            return false;
        }
        let max = self.max_depth();
        let mut depth = 0;
        let mut ancestor = Some(parent);
        while let Some(id) = ancestor {
            if id == child || depth >= max {
                return false;
            }
            depth += 1;
            ancestor = doc.get(id).and_then(Node::parent);
        }
        depth + height(doc, child, max) <= max
    }

    /// Appends `child`, which has no parent, to `parent`. `false` if it
    /// was not appended.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        if !self.can_attach(parent, child) {
            return false;
        }
        self.doc.append_child(parent, child);
        true
    }

    /// Inserts `child`, which has no parent, before `next`, a child of
    /// another node. `false` if it was not inserted.
    pub fn insert_before(&mut self, next: NodeId, child: NodeId) -> bool {
        let Some(parent) = self.doc.get(next).and_then(Node::parent) else {
            return false;
        };
        if !self.can_attach(parent, child) {
            return false;
        }
        self.doc.insert_before(parent, next, child);
        true
    }

    /// Removes `node` from its parent; it can be attached elsewhere.
    pub fn remove(&mut self, node: NodeId) {
        self.doc.detach(node);
    }

    /// Replaces `old` with the nodes `new`, which have no parent (docutils'
    /// `replace_self`): if the first is an element, it gets the `ids`,
    /// `names`, `dupnames` and `classes` of `old`. New nodes that cannot
    /// take the place of `old` are left out.
    pub fn replace(&mut self, old: NodeId, new: &[NodeId]) {
        let Some(parent) = self.doc.get(old).and_then(Node::parent) else {
            return;
        };
        let mut seen = crate::hash::HashSet::default();
        let new: Vec<NodeId> = new
            .iter()
            .copied()
            .filter(|&n| n != old && self.can_attach(parent, n) && seen.insert(n))
            .collect();
        self.doc.replace_self(old, &new);
    }

    /// Sets attribute `name` of the element `node`, replacing an earlier
    /// value.
    pub fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue) {
        if self
            .doc
            .get(node)
            .is_some_and(|n| n.kind() != NodeKind::Text)
        {
            self.doc.set_attr(node, name, value);
        }
    }

    /// Removes attribute `name` of `node`.
    pub fn remove_attr(&mut self, node: NodeId, name: &str) {
        self.doc.remove_attr(node, name);
    }

    /// Moves the `ids` and `names` of the element `from` to the element
    /// `to`, which becomes the element of those ids, as Sphinx's `figure`
    /// takes the name that docutils gives its image.
    pub fn move_ids(&mut self, from: NodeId, to: NodeId) {
        let is_element =
            |doc: &Document, id| doc.get(id).is_some_and(|n| n.kind() != NodeKind::Text);
        if from == to || !is_element(self.doc, from) || !is_element(self.doc, to) {
            return;
        }
        for name in ["ids", "names"] {
            let Some(AttrValue::List(moved)) =
                self.doc.get(from).and_then(|n| n.attr(name)).cloned()
            else {
                continue;
            };
            let mut list = match self.doc.get(to).and_then(|n| n.attr(name)) {
                Some(AttrValue::List(list)) => list.clone(),
                _ => Vec::new(),
            };
            list.extend(moved.iter().cloned());
            self.doc.set_attr(to, name, AttrValue::List(list));
            self.doc.remove_attr(from, name);
            if name == "ids" {
                for id in &moved {
                    self.doc.set_id_owner(id, to);
                }
            }
        }
    }

    /// Adds `class` to the `classes` of the element `node`.
    pub fn add_class(&mut self, node: NodeId, class: &str) {
        if self
            .doc
            .get(node)
            .is_some_and(|n| n.kind() != NodeKind::Text)
        {
            let classes = self.doc.list_attr_mut(node, "classes");
            if !classes.iter().any(|c| c == class) {
                classes.push(class.to_owned());
            }
        }
    }

    /// Replaces the text of the text node `node`.
    pub fn set_text(&mut self, node: NodeId, text: &str) {
        if self
            .doc
            .get(node)
            .is_some_and(|n| n.kind() == NodeKind::Text)
        {
            self.doc.set_text(node, text.to_owned());
        }
    }

    /// Runs `f` with this document's value of type `T` (see
    /// [`DirectiveContext::with_data`]).
    pub fn with_data<T: Default + 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        self.data.with(f)
    }

    /// Records a diagnostic about `base`, a node of the document, that is
    /// not a system message in the document (as Sphinx's logged warnings
    /// are).
    pub fn diagnostic(&mut self, level: Level, message: &str, base: NodeId) {
        let line = self.doc.source_line_of(base);
        let span = self.doc.get(base).map(Node::span).unwrap_or_default();
        self.doc.diagnostic(level, message, line, span);
    }

    /// Gives the element `node` an id if it has none, made from its names
    /// or else from [`ParseOptions::auto_id_prefix`](crate::ParseOptions::auto_id_prefix),
    /// and registers its ids, reporting those another element has
    /// (docutils' `document.set_id`). Returns its last id.
    pub fn set_id(&mut self, node: NodeId) -> Option<String> {
        if self
            .doc
            .get(node)
            .is_none_or(|n| n.kind() == NodeKind::Text)
        {
            return None;
        }
        Some(self.doc.set_id(node, None, None))
    }

    /// Reports a problem with `base`, a node of the document (docutils'
    /// `reporter.system_message` with `base_node`): a system message with
    /// its line and span, also one of the document's diagnostics. A
    /// message that is not placed in the tree is collected at the end of
    /// the document, unless the transform runs after that (priority 860).
    pub fn system_message(&mut self, level: Level, message: &str, base: NodeId) -> Option<NodeId> {
        let line = self.doc.source_line_of(base);
        let span = self.doc.get(base).map(Node::span).unwrap_or_default();
        self.doc.system_message(level, message, line, span)
    }
}

/// The nodes of a directive after its content was parsed, passed to the
/// function given to [`DirectiveContext::then`].
///
/// As with [`DirectiveContext`], only the nodes made by the directive, now
/// including those its content parses made, can be changed and combined.
pub struct FinishContext<'a> {
    pub(crate) doc: &'a mut Document,
    pub(crate) data: &'a mut Data,
    pub(crate) build: Builder,
    /// The directive's nodes to leave out.
    pub(crate) discarded: Vec<NodeId>,
    /// The directive's nodes whose children take their place.
    pub(crate) unwrapped: Vec<NodeId>,
}

impl FinishContext<'_> {
    /// The document.
    pub fn document(&self) -> &Document {
        self.doc
    }

    /// A new element of `kind` (see [`DirectiveContext::new_element`]).
    pub fn new_element(&mut self, kind: NodeKind) -> Option<NodeId> {
        self.build.new_element(self.doc, kind)
    }

    /// A new text node with `text`, not attached to the tree yet.
    pub fn new_text(&mut self, text: &str) -> Option<NodeId> {
        self.build.new_text(self.doc, text)
    }

    /// Appends `child` to `parent` (see [`DirectiveContext::append_child`]).
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> bool {
        self.build.append_child(self.doc, parent, child)
    }

    /// Inserts `child`, which has no parent, before `next`, with the checks
    /// of [`FinishContext::append_child`] for the parent of `next`.
    pub fn insert_before(&mut self, next: NodeId, child: NodeId) -> bool {
        self.build.insert_before(self.doc, next, child)
    }

    /// Removes `node` from its parent; it can be attached elsewhere.
    pub fn remove(&mut self, node: NodeId) {
        self.build.remove(self.doc, node);
    }

    /// Records a diagnostic about the directive that is not a system
    /// message in the document (see [`DirectiveContext::diagnostic`]).
    pub fn diagnostic(&mut self, level: Level, message: &str) {
        self.doc
            .diagnostic(level, message, self.build.line, self.build.span);
    }

    /// Leaves `node`, one of the nodes the directive returned, out of the
    /// document.
    pub fn discard(&mut self, node: NodeId) {
        self.discarded.push(node);
    }

    /// Puts the children of `node`, one of the nodes the directive
    /// returned, in its place, as Sphinx's `py:module` places the nodes of
    /// its content after its own.
    pub fn unwrap(&mut self, node: NodeId) {
        self.unwrapped.push(node);
    }

    /// Sets attribute `name` of the element `node`.
    pub fn set_attr(&mut self, node: NodeId, name: &str, value: AttrValue) {
        self.build.set_attr(self.doc, node, name, value);
    }

    /// Adds `class` to the `classes` of `node`.
    pub fn add_class(&mut self, node: NodeId, class: &str) {
        self.build.add_class(self.doc, node, class);
    }

    /// Runs `f` with this document's value of type `T` (see
    /// [`DirectiveContext::with_data`]).
    pub fn with_data<T: Default + 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        self.data.with(f)
    }
}
