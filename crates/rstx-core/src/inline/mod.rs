// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inline markup parser: a port of docutils' `Inliner`.
//!
//! The text is searched for docutils' `initial` pattern (start-strings and
//! whole constructs such as `name_` and `[1]_`); each match is handled by
//! the method for its kind, which looks for the end-string and builds the
//! inline node, or reports the start-string as problematic. The text
//! between constructs becomes text nodes.
//!
//! Text between constructs is searched for standalone hyperlinks (docutils'
//! `implicit_inline`). Interpreted text runs a role (`roles.rs`).
//!
//! Inline nodes get the span of the whole text block for now.

mod chars;
mod roles;
pub(crate) mod scan;
pub(crate) mod source_map;
mod uri;

use crate::diagnostics::Level;
use crate::escape::{split_escaped_whitespace, unescape};
use crate::extension::{Builder, Data, Extensions, RoleContext};
use crate::languages::RstLanguage;
use crate::names::{fully_normalize_name, whitespace_normalize_name};
use crate::tree::{AttrValue, Document, NodeId, NodeKind, Span};
pub(crate) use roles::{CustomRole, Role, RoleOptions, Roles, is_standard as is_standard_role};
use scan::{EndKind, Initial, Scanner, StartKind};

/// Document-wide state and settings of the inline parser.
#[derive(Debug, Default)]
pub(crate) struct Context {
    /// The roles looked up or defined so far.
    pub(crate) roles: Roles,
    /// The reStructuredText language module of the document's language
    /// (docutils' `memo.language`), if there is one.
    pub(crate) language: Option<&'static RstLanguage>,
    /// Whether `language` was looked up (by the first parse).
    pub(crate) language_loaded: bool,
    /// docutils' `directives._directives`: the canonical names of the
    /// directives looked up so far, by lowercased name.
    pub(crate) directives: crate::hash::HashMap<String, String>,
    /// docutils' `raw_enabled`.
    pub(crate) raw_enabled: bool,
    /// docutils' `syntax_highlight`: whether code is highlighted, and with
    /// which names of token types.
    pub(crate) highlight: crate::options::SyntaxHighlight,
    /// docutils' `trim_footnote_reference_space`.
    pub(crate) trim_footnote_reference_space: bool,
    /// Keep the escapes (NUL characters, see `escape2null`) in the text
    /// nodes between inline elements, as docutils' `Text` nodes do, for a
    /// caller that processes them further.
    pub(crate) keep_escapes: bool,
    /// The memory of the last text block's source map.
    pub(crate) map_buffer: source_map::Buffer,
    /// The memory of the last text block's scanner.
    pub(crate) scan_buffers: scan::Buffers,
}

/// The roles the host registered, and its extensions' data.
pub(crate) struct HostRoles<'a> {
    pub(crate) extensions: Option<&'a Extensions>,
    pub(crate) data: &'a mut Data,
}

/// The depth the inline nodes of a role the host registered may have.
const MAX_ROLE_DEPTH: usize = 32;

/// Where problems in a text block are reported.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lines {
    /// The line of the text block (docutils passes it as `lineno`).
    pub(crate) line: Option<usize>,
    /// The current line of the document's root state machine, which
    /// docutils' reporter uses when no line is given.
    pub(crate) current: Option<usize>,
}

/// Where the text of a block is in the source.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Source<'a> {
    /// The span of the block.
    pub(crate) block: Span,
    /// The lines the text's lines come from, if it was made of lines.
    pub(crate) lines: &'a [crate::lines::Line<'a>],
}

/// Where the inline nodes go.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Target {
    /// The element the nodes are appended to.
    pub(crate) node: NodeId,
    /// The element that receives messages about duplicate names: the node
    /// of the state machine (docutils' `self.parent` of the inliner).
    pub(crate) msgnode: NodeId,
}

/// Parses the inline markup of `text` and appends the result to
/// `target.node`.
///
/// Like docutils' inliner, this returns the system messages it creates
/// instead of placing them; the caller attaches them where docutils does.
pub(crate) fn parse(
    doc: &mut Document,
    ctx: &mut Context,
    HostRoles { extensions, data }: HostRoles<'_>,
    target: Target,
    text: std::borrow::Cow<'_, str>,
    source: Source<'_>,
    lines: Lines,
) -> Vec<NodeId> {
    let span = source.block;
    let buffer = std::mem::take(&mut ctx.map_buffer);
    let map = source_map::SourceMap::new(buffer, &text, source, doc.source());
    if is_plain(&text) {
        // What `implicit_inline` makes of text without markup.
        let len = crate::lines::char_len(&text);
        if !text.is_empty()
            && let Some(id) = doc.new_text(text.into_owned(), span)
        {
            doc.set_span_deep(id, map.span(doc.source(), 0, len));
            doc.append_child(target.node, id);
        }
        ctx.map_buffer = map.into_buffer();
        return Vec::new();
    }
    let sc = Scanner::escaped(&text, std::mem::take(&mut ctx.scan_buffers));
    let mut inliner = Inliner {
        doc,
        ctx,
        extensions,
        data,
        parent: target.msgnode,
        span,
        line: lines.line,
        current_line: lines.current,
        sc,
        map,
    };
    let (nodes, messages) = inliner.parse();
    for id in nodes {
        inliner.doc.append_child(target.node, id);
    }
    inliner.ctx.map_buffer = inliner.map.into_buffer();
    inliner.ctx.scan_buffers = inliner.sc.into_buffers();
    messages
}

/// Whether `text` is plain text, a single text node: it has none of the
/// characters that inline markup (`` *`_|[: ``), escapes (`\\`, or a NUL,
/// which marks one) and standalone hyperlinks (`:`, `@`) need. Most text
/// blocks with markup have it in only a few lines, but many have none, and
/// they are parsed without building a [`Scanner`].
fn is_plain(text: &str) -> bool {
    // Chunks are checked without a branch per byte.
    text.as_bytes().chunks(16).all(|chunk| {
        !chunk.iter().fold(false, |found, &b| {
            found | (NOT_PLAIN.get(usize::from(b)) == Some(&true))
        })
    })
}

/// The bytes [`is_plain`] looks for.
// The indexes are constants below 256, evaluated at compile time.
#[allow(clippy::indexing_slicing)]
static NOT_PLAIN: [bool; 256] = {
    let mut table = [false; 256];
    let bytes = b"*`_|[:@\\\0";
    let mut i = 0;
    while i < bytes.len() {
        table[bytes[i] as usize] = true;
        i += 1;
    }
    table
};

/// What handling one match produced (docutils' `before, inlines,
/// remaining, sysmessages`): the text before the construct ends at
/// `before_end`, parsing continues at `next`.
struct Step {
    before_end: usize,
    inlines: Vec<NodeId>,
    next: usize,
    messages: Vec<NodeId>,
}

struct Inliner<'d> {
    doc: &'d mut Document,
    ctx: &'d mut Context,
    /// The roles the host registered.
    extensions: Option<&'d Extensions>,
    /// The data of the host's extensions.
    data: &'d mut Data,
    /// The element that receives messages about duplicate names (docutils'
    /// `self.parent`).
    parent: NodeId,
    span: Span,
    line: Option<usize>,
    current_line: Option<usize>,
    sc: Scanner,
    /// Where the characters of the text are in the source.
    map: source_map::SourceMap,
}

impl Inliner<'_> {
    /// docutils' `Inliner.parse`: the inline nodes and the system messages.
    fn parse(&mut self) -> (Vec<NodeId>, Vec<NodeId>) {
        let mut processed = Vec::new();
        let mut messages = Vec::new();
        // The start of the text not turned into nodes yet (`unprocessed`).
        let mut pending = 0;
        let mut r = 0;
        while r < self.sc.len() {
            let Some(m) = self.sc.initial(r) else {
                break;
            };
            let step = self.dispatch(r, m);
            if !step.inlines.is_empty() {
                // The construct and its messages get its source span.
                let span = self.map.span(self.doc.source(), step.before_end, step.next);
                for &id in step.inlines.iter().chain(&step.messages) {
                    self.doc.set_span_deep(id, span);
                }
            }
            messages.extend(step.messages);
            if !step.inlines.is_empty() {
                self.implicit_inline(pending, step.before_end, &mut processed);
                processed.extend(step.inlines);
                pending = step.next;
            }
            r = step.next;
        }
        self.implicit_inline(pending, self.sc.len(), &mut processed);
        (processed, messages)
    }

    fn dispatch(&mut self, r: usize, m: Initial) -> Step {
        match m {
            Initial::Start { kind, start, end } => match kind {
                StartKind::Emphasis => {
                    self.inline_obj(r, start, end, EndKind::Emphasis, NodeKind::Emphasis)
                        .0
                }
                StartKind::Strong => {
                    self.inline_obj(r, start, end, EndKind::Strong, NodeKind::Strong)
                        .0
                }
                StartKind::Literal => {
                    self.inline_obj(r, start, end, EndKind::Literal, NodeKind::Literal)
                        .0
                }
                StartKind::Target => self.inline_internal_target(r, start, end),
                StartKind::Substitution => self.substitution_reference(r, start, end),
            },
            Initial::Reference {
                start,
                name_end,
                end,
                anonymous,
            } => self.reference(start, name_end, end, anonymous),
            Initial::Footnote {
                start,
                label,
                end,
                citation,
            } => self.footnote_reference(r, start, label, end, citation),
            Initial::Backquote {
                start,
                role,
                backquote,
                end,
            } => self.interpreted_or_phrase_ref(r, start, role, backquote, end),
        }
    }

    /// docutils' `interpreted_or_phrase_ref`: `` `text` `` with an optional
    /// role prefix or suffix, or a phrase reference `` `text`_ ``.
    fn interpreted_or_phrase_ref(
        &mut self,
        r: usize,
        rolestart: usize,
        prefix_role: Option<(usize, usize)>,
        matchstart: usize,
        matchend: usize,
    ) -> Step {
        let mut role = prefix_role.map(|(a, b)| self.sc.text(a, b));
        let mut position = if role.is_some() { "prefix" } else { "" };
        if role.is_none() && self.quoted_start(r, matchstart, matchend) {
            return Self::no_markup(matchend);
        }
        let Some(m) = self.sc.end(EndKind::Interpreted, matchend) else {
            let msg = "Inline interpreted text or phrase reference start-string without \
                       end-string.";
            let text = self.sc.text(matchstart, matchend).replace('\0', "\\");
            return self.problematic_step(matchstart, matchend, &text, Level::Warning, msg);
        };
        let textend = m.end;
        let raw = |sc: &Scanner, a: usize| sc.text(a, textend).replace('\0', "\\");
        if let Some((a, _)) = m.role {
            if role.is_some() {
                let msg = "Multiple roles in interpreted text (both prefix and suffix present; \
                           only one allowed).";
                let text = raw(&self.sc, rolestart);
                return self.problematic_step(rolestart, textend, &text, Level::Warning, msg);
            }
            // docutils takes the role from the suffix group, which includes
            // a reference mark if there is one.
            let suffix = self.sc.text(a - 1, textend);
            let len = suffix.chars().count();
            role = Some(suffix.chars().skip(1).take(len.saturating_sub(2)).collect());
            position = "suffix";
        }
        let escaped = self.sc.text(matchend, m.start);
        let rawsource = raw(&self.sc, matchstart);
        if rawsource.ends_with('_') {
            if role.is_some() {
                let msg = format!(
                    "Mismatch: both interpreted text role {position} and reference suffix."
                );
                let text = raw(&self.sc, rolestart);
                return self.problematic_step(rolestart, textend, &text, Level::Warning, &msg);
            }
            let inlines = self.phrase_ref(&rawsource, &escaped);
            return Step {
                before_end: matchstart,
                inlines,
                next: textend,
                messages: Vec::new(),
            };
        }
        let rawsource = raw(&self.sc, rolestart);
        let (inlines, messages) =
            self.interpreted(&rawsource, &escaped, role.as_deref().unwrap_or(""));
        Step {
            before_end: rolestart,
            inlines,
            next: textend,
            messages,
        }
    }

    /// docutils' `phrase_ref`: a reference, with a target for an embedded
    /// URI or alias (`` `text <uri>`_ ``, `` `text <alias_>`_ ``).
    fn phrase_ref(&mut self, rawsource: &str, escaped: &str) -> Vec<NodeId> {
        let anonymous = rawsource.ends_with("__");
        let embedded = embedded_link(escaped);
        let mut target: Option<(NodeId, bool, String)> = None;
        let text = match embedded {
            Some((start, alias_start)) => {
                let text: String = escaped.chars().take(start).collect();
                let aliastext: String = escaped
                    .chars()
                    .skip(alias_start)
                    .take(escaped.chars().count() - alias_start - 1)
                    .collect();
                let rawaliastext = aliastext.replace('\0', "\\");
                let underscore_escaped = rawaliastext.ends_with("\\_");
                let is_name = aliastext.ends_with('_')
                    && !(underscore_escaped || Self::uri_matches(&aliastext));
                let alias = if is_name {
                    let name = aliastext.strip_suffix('_').unwrap_or(&aliastext);
                    fully_normalize_name(&unescape(name))
                } else {
                    let parts: Vec<String> = split_escaped_whitespace(&aliastext)
                        .into_iter()
                        .map(|part| crate::py::split(part).collect())
                        .collect();
                    let alias = adjust_uri(unescape(&parts.join(" ")));
                    match alias.strip_suffix("\\_") {
                        Some(stripped) => format!("{stripped}_"),
                        None => alias,
                    }
                };
                if let Some(node) = self.doc.new_node(NodeKind::Target, self.span) {
                    let attr = if is_name { "refname" } else { "refuri" };
                    self.doc.set_attr(node, attr, AttrValue::Str(alias.clone()));
                    let embedded: String = escaped.chars().skip(start).collect();
                    self.doc.set_rawsource(node, unescape(&embedded));
                    if !is_name {
                        self.doc.mark_referenced(node);
                    }
                    target = Some((node, is_name, alias.clone()));
                }
                if text.is_empty() { alias } else { text }
            }
            None => escaped.to_owned(),
        };
        let unescaped = unescape(&text);
        let refname = fully_normalize_name(&unescaped);
        let Some(reference) = self.element(NodeKind::Reference, &text) else {
            return Vec::new();
        };
        self.doc.set_rawsource(reference, rawsource.to_owned());
        self.doc.set_attr(
            reference,
            "name",
            AttrValue::Str(whitespace_normalize_name(&unescaped)),
        );
        let mut nodes = vec![reference];
        match target {
            Some((_, is_name, alias)) if anonymous => {
                let attr = if is_name { "refname" } else { "refuri" };
                self.doc.set_attr(reference, attr, AttrValue::Str(alias));
                if is_name {
                    self.doc.note_refname(reference);
                }
            }
            None if anonymous => {
                self.doc
                    .set_attr(reference, "anonymous", AttrValue::Bool(true));
            }
            Some((node, is_name, alias)) => {
                self.doc.list_attr_mut(node, "names").push(refname);
                let attr = if is_name { "refname" } else { "refuri" };
                self.doc.set_attr(reference, attr, AttrValue::Str(alias));
                if is_name {
                    self.doc.note_indirect_target(node);
                    self.doc.note_refname(reference);
                }
                self.doc
                    .note_implicit_target(node, Some(self.parent), self.current_line);
                nodes.push(node);
            }
            None => {
                self.doc
                    .set_attr(reference, "refname", AttrValue::Str(refname));
                self.doc.note_refname(reference);
            }
        }
        nodes
    }

    /// Whether `text` starts with a standalone hyperlink
    /// (`patterns.uri.match`).
    fn uri_matches(text: &str) -> bool {
        let chars: Vec<char> = crate::lines::chars(text);
        uri::UriScanner::new(&chars)
            .match_start(0, chars.len())
            .is_some()
    }

    /// docutils' `interpreted`: runs the role `role` on `text` (escaped).
    fn interpreted(
        &mut self,
        rawsource: &str,
        text: &str,
        role: &str,
    ) -> (Vec<NodeId>, Vec<NodeId>) {
        let (found, info) = self
            .ctx
            .roles
            .lookup(role, self.ctx.language, self.extensions);
        let mut messages: Vec<NodeId> = Vec::new();
        if let Some(info) = info {
            messages.extend(
                self.doc
                    .system_message(Level::Info, &info, self.line, self.span),
            );
        }
        let Some(found) = found else {
            let msg = format!("Unknown interpreted text role \"{role}\".");
            let (prb, msg) = self.problem(rawsource, Level::Error, &msg, self.line);
            messages.extend(msg);
            return (prb.into_iter().collect(), messages);
        };
        let (nodes, more) = self.run_role(&found, role, rawsource, text);
        messages.extend(more);
        (nodes, messages)
    }

    /// The `pep-reference` and `rfc-reference` roles: a reference, or the
    /// error message for an invalid number.
    fn pep_or_rfc(&mut self, role: &Role, text: &str) -> Result<Option<NodeId>, String> {
        let unescaped = unescape(text);
        if *role == Role::Pep {
            let number = crate::py::int(&unescaped).filter(|n| (0..=9999).contains(n));
            let Some(number) = number else {
                return Err(format!(
                    "PEP number must be a number from 0 to 9999; \"{unescaped}\" is invalid."
                ));
            };
            let node = self.element(NodeKind::Reference, &format!("PEP {text}"));
            if let Some(node) = node {
                let uri = format!("{}pep-{number:04}", roles::PEP_BASE_URL);
                self.doc.set_attr(node, "refuri", AttrValue::Str(uri));
            }
            return Ok(node);
        }
        let (number, section) = match unescaped.split_once('#') {
            Some((n, s)) if text.contains('#') => (n, Some(s)),
            _ => (unescaped.as_str(), None),
        };
        let Some(number) = crate::py::int(number).filter(|&n| n >= 1) else {
            return Err(format!(
                "RFC number must be a number greater than or equal to 1; \"{unescaped}\" is \
                 invalid."
            ));
        };
        let node = self.element(NodeKind::Reference, &format!("RFC {number}"));
        if let Some(node) = node {
            let mut uri = format!("{}rfc{number}.html", roles::RFC_BASE_URL);
            if let Some(section) = section {
                uri.push('#');
                uri.push_str(section);
            }
            self.doc.set_attr(node, "refuri", AttrValue::Str(uri));
        }
        Ok(node)
    }

    /// A problematic node for `rawsource` and its system message.
    fn problem(
        &mut self,
        rawsource: &str,
        level: Level,
        message: &str,
        line: Option<usize>,
    ) -> (Option<NodeId>, Option<NodeId>) {
        let msg = self.doc.system_message(level, message, line, self.span);
        let prb = msg.and_then(|msg| self.problematic(rawsource, msg));
        (prb, msg)
    }

    /// Runs a role function (docutils' `roles.py`).
    fn run_role(
        &mut self,
        role: &Role,
        name: &str,
        rawsource: &str,
        text: &str,
    ) -> (Vec<NodeId>, Vec<NodeId>) {
        let (role, options) = role.resolve();
        let empty = RoleOptions::default();
        let options = options.unwrap_or(&empty);
        let error = |inl: &mut Self, level, msg: &str, line| {
            let (prb, msg) = inl.problem(rawsource, level, msg, line);
            (prb.into_iter().collect(), msg.into_iter().collect())
        };
        let restored = text.replace('\0', "\\");
        let node = match role {
            Role::Generic(kind) => self.element(*kind, text),
            Role::Math => self.element(NodeKind::Math, &restored),
            Role::Code => match self.code_role(name, options, &restored) {
                Ok(node) => node,
                // The `LexerError` is reported when the language was given
                // explicitly.
                Err(msg) => return error(self, Level::Warning, &msg, self.current_line),
            },
            Role::Pep | Role::Rfc => match self.pep_or_rfc(role, text) {
                Ok(node) => node,
                Err(msg) => return error(self, Level::Error, &msg, self.line),
            },
            Role::Raw => {
                if !self.ctx.raw_enabled {
                    let line = self.current_line;
                    return error(
                        self,
                        Level::Warning,
                        "raw (and derived) roles disabled",
                        line,
                    );
                }
                let Some(format) = &options.format else {
                    let msg = format!(
                        "No format (Writer name) is associated with this role: \"{name}\".\n\
                         The \"raw\" role cannot be used directly.\n\
                         Instead, use the \"role\" directive to create a new role with an \
                         associated format."
                    );
                    return error(self, Level::Error, &msg, self.line);
                };
                // A role made with the `role` directive and its `format`.
                let node = self.element(NodeKind::Raw, &restored);
                if let Some(node) = node {
                    self.doc
                        .set_attr(node, "format", AttrValue::Str(format.clone()));
                    self.doc
                        .set_attr(node, "xml:space", AttrValue::Str("preserve".into()));
                    self.doc.set_line(node, self.line);
                }
                node
            }
            Role::Unimplemented => {
                let msg = format!("Interpreted text role \"{name}\" not implemented.");
                return error(self, Level::Error, &msg, self.line);
            }
            Role::Host(key) => {
                let role = self.extensions.and_then(|e| e.role(key));
                return self.host_role(role, name, rawsource, text, options);
            }
            Role::HostFallback => {
                let role = self.extensions.and_then(Extensions::fallback_role);
                return self.host_role(role, name, rawsource, text, options);
            }
            // `resolve` never returns a custom role.
            Role::Custom(_) => None,
        };
        if let Some(node) = node
            && *role != Role::Code
            && let Some(classes) = &options.classes
        {
            self.doc
                .set_attr(node, "classes", AttrValue::List(classes.clone()));
        }
        (node.into_iter().collect(), Vec::new())
    }

    /// Runs `role`, which the host registered (with the classes and
    /// options of a custom role based on it), on the escaped `text`.
    fn host_role(
        &mut self,
        role: Option<&dyn crate::extension::Role>,
        name: &str,
        rawsource: &str,
        text: &str,
        options: &RoleOptions,
    ) -> (Vec<NodeId>, Vec<NodeId>) {
        let Some(role) = role else {
            return (Vec::new(), Vec::new());
        };
        let build = Builder {
            first_new: self.doc.len(),
            max_depth: MAX_ROLE_DEPTH,
            span: self.span,
            line: self.line,
        };
        let unescaped = unescape(text);
        let source_text = text.replace('\0', "\\");
        let mut cx = RoleContext {
            doc: self.doc,
            data: self.data,
            name,
            raw_text: rawsource,
            text: &unescaped,
            source_text: &source_text,
            classes: options.classes.as_deref().unwrap_or_default(),
            options: &options.host,
            build,
            messages: Vec::new(),
        };
        let result = role.run(&mut cx);
        let messages = cx.messages;
        match result {
            Ok(nodes) => (build.outputs(self.doc, nodes), messages),
            Err(error) => {
                let (prb, msg) = self.problem(rawsource, error.level(), error.message(), self.line);
                let mut all = messages;
                all.extend(msg);
                (prb.into_iter().collect(), all)
            }
        }
    }

    /// docutils' `quoted_start`: whether the start-string at `start..end`
    /// of the slice starting at `r` is enclosed in matching punctuation.
    fn quoted_start(&self, r: usize, start: usize, end: usize) -> bool {
        if start == r {
            return false;
        }
        let Some(poststart) = self.sc.s.get(end).copied() else {
            // At the end of the text: not quoted, but no start-string either.
            return true;
        };
        self.sc
            .s
            .get(start - 1)
            .is_some_and(|&prestart| chars::match_chars(prestart, poststart))
    }

    /// docutils' `inline_obj`: the construct from the start-string at
    /// `start..end` to the end-string, or a problematic start-string. Also
    /// returns the end-string.
    fn inline_obj(
        &mut self,
        r: usize,
        start: usize,
        end: usize,
        end_kind: EndKind,
        kind: NodeKind,
    ) -> (Step, String) {
        if self.quoted_start(r, start, end) {
            return (Self::no_markup(end), String::new());
        }
        if let Some(m) = self.sc.end(end_kind, end) {
            let mut text = self.sc.text(end, m.start);
            if kind == NodeKind::Literal {
                // `restore_backslashes`
                text = text.replace('\0', "\\");
            }
            let node = self.element(kind, &text);
            let step = Step {
                before_end: start,
                inlines: node.into_iter().collect(),
                next: m.end,
                messages: Vec::new(),
            };
            return (step, self.sc.text(m.start, m.end));
        }
        let name = kind.name();
        let msg = format!("Inline {name} start-string without end-string.");
        let raw = self.sc.text(start, end).replace('\0', "\\");
        (
            self.problematic_step(start, end, &raw, Level::Warning, &msg),
            String::new(),
        )
    }

    /// A start-string that is not markup: it stays text.
    fn no_markup(end: usize) -> Step {
        Step {
            before_end: end,
            inlines: Vec::new(),
            next: end,
            messages: Vec::new(),
        }
    }

    /// A problematic node for `start..end` with `text`, and a system message.
    fn problematic_step(
        &mut self,
        start: usize,
        end: usize,
        text: &str,
        level: Level,
        message: &str,
    ) -> Step {
        let msg = self
            .doc
            .system_message(level, message, self.line, self.span);
        let prb = msg.and_then(|msg| self.problematic(text, msg));
        Step {
            before_end: start,
            inlines: prb.into_iter().collect(),
            next: end,
            messages: msg.into_iter().collect(),
        }
    }

    /// docutils' `problematic`: a `problematic` node with `text` that refers
    /// to `message`, which refers back to it.
    fn problematic(&mut self, text: &str, message: NodeId) -> Option<NodeId> {
        let msgid = self
            .doc
            .set_id(message, Some(self.parent), self.current_line);
        let prb = self.element(NodeKind::Problematic, text)?;
        self.doc.set_attr(prb, "refid", AttrValue::Str(msgid));
        let prbid = self.doc.set_id(prb, None, self.current_line);
        self.doc.list_attr_mut(message, "backrefs").push(prbid);
        Some(prb)
    }

    /// docutils' `inline_internal_target`: `` _`name` ``.
    fn inline_internal_target(&mut self, r: usize, start: usize, end: usize) -> Step {
        let (step, _) = self.inline_obj(r, start, end, EndKind::Target, NodeKind::Target);
        if let [target] = step.inlines.as_slice()
            && self.kind(*target) == Some(NodeKind::Target)
        {
            let name = fully_normalize_name(&self.doc.astext(*target));
            self.doc.list_attr_mut(*target, "names").push(name);
            self.doc
                .note_explicit_target(*target, Some(self.parent), self.current_line);
        }
        step
    }

    /// docutils' `substitution_reference`: `|name|`, `|name|_` or
    /// `|name|__`.
    fn substitution_reference(&mut self, r: usize, start: usize, end: usize) -> Step {
        let (mut step, endstring) = self.inline_obj(
            r,
            start,
            end,
            EndKind::Substitution,
            NodeKind::SubstitutionReference,
        );
        if let [subref] = step.inlines.as_slice()
            && self.kind(*subref) == Some(NodeKind::SubstitutionReference)
        {
            let subref = *subref;
            // docutils' `rawsource`: the markup with its backslashes and the
            // underscores of a reference.
            let raw = self.sc.text(start, step.next).replace('\0', "\\");
            self.doc.set_rawsource(subref, raw);
            let text = self.doc.astext(subref);
            // `note_substitution_ref`
            self.doc.set_attr(
                subref,
                "refname",
                AttrValue::Str(whitespace_normalize_name(&text)),
            );
            if endstring.ends_with('_')
                && let Some(reference) = self.doc.new_node(NodeKind::Reference, self.span)
            {
                if endstring.ends_with("__") {
                    self.doc
                        .set_attr(reference, "anonymous", AttrValue::Bool(true));
                } else {
                    let refname = fully_normalize_name(&text);
                    self.doc
                        .set_attr(reference, "refname", AttrValue::Str(refname));
                    self.doc.note_refname(reference);
                }
                self.doc
                    .set_rawsource(reference, format!("|{text}{endstring}"));
                self.doc.append_child(reference, subref);
                step.inlines = vec![reference];
            }
        }
        step
    }

    /// docutils' `footnote_reference`: `[1]_`, `[#]_`, `[#label]_`, `[*]_`
    /// or a citation reference `[label]_`.
    fn footnote_reference(
        &mut self,
        r: usize,
        start: usize,
        (label_start, label_end): (usize, usize),
        end: usize,
        citation: bool,
    ) -> Step {
        let label = self.sc.text(label_start, label_end);
        let mut refname = fully_normalize_name(&label);
        let kind = if citation {
            NodeKind::CitationReference
        } else {
            NodeKind::FootnoteReference
        };
        let node = self.doc.new_node(kind, self.span);
        if let Some(node) = node {
            // docutils' `rawsource`, which a problematic node shows.
            self.doc
                .set_rawsource(node, format!("[{}]_", unescape(&label)));
            if citation {
                self.doc
                    .set_attr(node, "refname", AttrValue::Str(refname.clone()));
                self.append_text(node, &label);
                self.doc.note_citation_ref(node, self.current_line);
            } else {
                if refname.starts_with('#') {
                    refname.remove(0);
                    self.doc.set_attr(node, "auto", AttrValue::Int(1));
                    // `note_autofootnote_ref`
                    self.doc.set_id(node, None, self.current_line);
                    self.doc.notes_mut().autofootnote_refs.push(node);
                } else if refname == "*" {
                    refname.clear();
                    self.doc.set_attr(node, "auto", AttrValue::Str("*".into()));
                    // `note_symbol_footnote_ref`
                    self.doc.set_id(node, None, self.current_line);
                    self.doc.notes_mut().symbol_footnote_refs.push(node);
                } else {
                    self.append_text(node, &label);
                }
                if !refname.is_empty() {
                    self.doc.set_attr(node, "refname", AttrValue::Str(refname));
                    self.doc.note_footnote_ref(node, self.current_line);
                }
            }
        }
        // docutils strips the text before a footnote reference (from the
        // end of the previous match) of trailing whitespace.
        let mut before_end = start;
        if self.ctx.trim_footnote_reference_space && !citation {
            while before_end > r
                && self
                    .sc
                    .s
                    .get(before_end - 1)
                    .is_some_and(|&c| crate::lines::py_isspace(c))
            {
                before_end -= 1;
            }
        }
        Step {
            before_end,
            inlines: node.into_iter().collect(),
            next: end,
            messages: Vec::new(),
        }
    }

    /// docutils' `reference` and `anonymous_reference`: `name_`, `name__`.
    fn reference(&mut self, start: usize, name_end: usize, end: usize, anonymous: bool) -> Step {
        let name = self.sc.text(start, name_end);
        let node = self.element(NodeKind::Reference, &name);
        if let Some(node) = node {
            let refend = if anonymous { "__" } else { "_" };
            self.doc
                .set_rawsource(node, format!("{}{refend}", unescape(&name)));
            self.doc.set_attr(
                node,
                "name",
                AttrValue::Str(whitespace_normalize_name(&name)),
            );
            if anonymous {
                self.doc.set_attr(node, "anonymous", AttrValue::Bool(true));
            } else {
                let refname = fully_normalize_name(&name);
                self.doc.set_attr(node, "refname", AttrValue::Str(refname));
                self.doc.note_refname(node);
            }
        }
        Step {
            before_end: start,
            inlines: node.into_iter().collect(),
            next: end,
            messages: Vec::new(),
        }
    }

    /// docutils' `implicit_inline` for the text `start..end`: standalone
    /// hyperlinks and text nodes. docutils recurses into the text before and
    /// after each hyperlink, searching each part as a string of its own;
    /// a work stack does the same here.
    fn implicit_inline(&mut self, start: usize, end: usize, nodes: &mut Vec<NodeId>) {
        enum Piece {
            Text(usize, usize),
            Uri(uri::UriMatch),
        }
        if start >= end {
            return;
        }
        // Most text has no hyperlink: it becomes one text node, found
        // without the work lists below.
        if !self.may_have_uri(start, end) {
            self.text_piece(start, end, nodes);
            return;
        }
        let mut pieces = Vec::new();
        let mut uris = uri::UriScanner::new(&self.sc.s);
        let mut work = vec![Piece::Text(start, end)];
        while let Some(piece) = work.pop() {
            let Piece::Text(lo, hi) = piece else {
                pieces.push(piece);
                continue;
            };
            if lo >= hi {
                continue;
            }
            if !self.may_have_uri(lo, hi) {
                pieces.push(Piece::Text(lo, hi));
                continue;
            }
            match uris.search(lo, hi) {
                // An unknown scheme makes the whole part text (docutils'
                // `MarkupMismatch`).
                Some(m)
                    if m.scheme.is_none_or(|(a, b)| {
                        let scheme: String =
                            self.sc.s.get(a..b).unwrap_or_default().iter().collect();
                        uri::is_known_scheme(&scheme)
                    }) =>
                {
                    work.push(Piece::Text(m.end, hi));
                    work.push(Piece::Uri(m));
                    work.push(Piece::Text(lo, m.start));
                }
                _ => pieces.push(Piece::Text(lo, hi)),
            }
        }
        for piece in pieces {
            match piece {
                Piece::Text(lo, hi) => self.text_piece(lo, hi, nodes),
                Piece::Uri(m) => {
                    let span = self.map.span(self.doc.source(), m.start, m.end);
                    if let Some(node) = self.standalone_uri(m) {
                        self.doc.set_span_deep(node, span);
                        nodes.push(node);
                    }
                }
            }
        }
    }

    /// Whether characters `lo..hi` may contain a standalone hyperlink.
    fn may_have_uri(&self, lo: usize, hi: usize) -> bool {
        // In ASCII text, the colons and at signs a hyperlink needs are
        // looked for first, which is much faster.
        let none = self
            .sc
            .ascii_bytes(lo, hi)
            .is_some_and(|b| !b.contains(&b':') && !b.contains(&b'@'));
        !none && uri::may_match(self.sc.s.get(lo..hi).unwrap_or_default())
    }

    /// Appends the text node of characters `lo..hi` to `nodes`.
    fn text_piece(&mut self, lo: usize, hi: usize, nodes: &mut Vec<NodeId>) {
        let span = self.map.span(self.doc.source(), lo, hi);
        let text = self.sc.text(lo, hi);
        let node = if self.ctx.keep_escapes || !text.contains('\0') {
            self.doc.new_text(text, self.span)
        } else {
            let node = self.text_node(&unescape(&text));
            if let Some(node) = node {
                self.doc.set_escaped_text(node, text);
            }
            node
        };
        if let Some(node) = node {
            self.doc.set_span_deep(node, span);
            nodes.push(node);
        }
    }

    /// docutils' `standalone_uri`: a reference to the hyperlink.
    fn standalone_uri(&mut self, m: uri::UriMatch) -> Option<NodeId> {
        let text = self.sc.text(m.start, m.end);
        let scheme = if m.scheme.is_none() { "mailto:" } else { "" };
        let refuri = format!("{scheme}{}", unescape(&text));
        let node = self.element(NodeKind::Reference, &text)?;
        self.doc.set_attr(node, "refuri", AttrValue::Str(refuri));
        Some(node)
    }

    /// A detached text node (docutils `Text.astext()`: without escapes).
    fn text_node(&mut self, text: &str) -> Option<NodeId> {
        self.doc.new_text(text.to_owned(), self.span)
    }

    /// Appends text (with escapes) to `node`.
    fn append_text(&mut self, node: NodeId, text: &str) {
        let unescaped = unescape(text);
        if !unescaped.is_empty()
            && let Some(id) = self.doc.append_text(node, unescaped, self.span)
            && text.contains('\0')
        {
            self.doc.set_escaped_text(id, text.to_owned());
        }
    }

    /// docutils' `code_role`: a literal of `code`, highlighted in the
    /// language of the role's options or name, or the message of a
    /// language without a lexer given in the options.
    fn code_role(
        &mut self,
        name: &str,
        options: &RoleOptions,
        code: &str,
    ) -> Result<Option<NodeId>, String> {
        let mut language =
            options
                .language
                .as_deref()
                .unwrap_or(if name == "code" { "" } else { name });
        if language.to_lowercase() == "none" {
            language = "";
        }
        let mut classes = vec!["code".to_owned()];
        classes.extend(options.classes.iter().flatten().cloned());
        if !language.is_empty() && !classes.iter().any(|c| c == language) {
            classes.push(language.to_owned());
        }
        let tokens = match crate::highlight::analyze(code, language, self.ctx.highlight) {
            Ok(tokens) => tokens,
            Err(msg) if options.language.is_some() => return Err(msg),
            Err(_) => vec![(crate::highlight::CodeClass::Plain, code.to_owned())],
        };
        let Some(node) = self.doc.new_node(NodeKind::Literal, self.span) else {
            return Ok(None);
        };
        self.doc.set_attr(node, "classes", AttrValue::List(classes));
        for (class, value) in tokens {
            let classes = class.classes(self.ctx.highlight);
            if classes.is_empty() {
                self.append_text(node, &value);
            } else if let Some(inline) = self.doc.append(node, NodeKind::Inline, self.span) {
                self.doc
                    .set_attr(inline, "classes", AttrValue::List(classes));
                self.append_text(inline, &value);
            }
        }
        Ok(Some(node))
    }

    /// A detached element of `kind` containing `text` (with escapes).
    fn element(&mut self, kind: NodeKind, text: &str) -> Option<NodeId> {
        let id = self.doc.new_node(kind, self.span)?;
        self.append_text(id, text);
        Some(id)
    }

    fn kind(&self, id: NodeId) -> Option<NodeKind> {
        self.doc.get(id).map(crate::tree::Node::kind)
    }
}

/// docutils' `patterns.embedded_link` searched in `escaped`, the text of a
/// phrase reference: `<...>` at the end, after whitespace or at the start,
/// without unescaped angle brackets inside. Returns where the whitespace
/// before `<` starts and where the alias after `<` starts, in characters.
fn embedded_link(escaped: &str) -> Option<(usize, usize)> {
    let s: Vec<char> = crate::lines::chars(escaped);
    let last = s.len().checked_sub(1)?;
    if s.get(last) != Some(&'>') {
        return None;
    }
    // The opening bracket: the last one that is not escaped.
    let open = (0..last)
        .rev()
        .find(|&i| s.get(i) == Some(&'<') && (i == 0 || s.get(i - 1) != Some(&'\0')))?;
    let alias = s.get(open + 1..last)?;
    let first = *alias.first()?;
    let final_char = *alias.last()?;
    if crate::lines::py_isspace(first) || crate::lines::py_isspace(final_char) || final_char == '\0'
    {
        return None;
    }
    // No unescaped angle brackets inside.
    let mut i = 0;
    while let Some(&c) = alias.get(i) {
        match c {
            '\0' if matches!(alias.get(i + 1), Some('<' | '>')) => i += 2,
            '<' | '>' => return None,
            _ => i += 1,
        }
    }
    if open == 0 {
        return Some((0, 1));
    }
    // `[ \n]+` before the bracket; the match starts with the first of them.
    let spaces = s
        .get(..open)?
        .iter()
        .rev()
        .take_while(|&&c| c == ' ' || c == '\n')
        .count();
    (spaces > 0).then_some((open - spaces, open + 1))
}

/// docutils' `Inliner.adjust_uri`: an email address gets `mailto:`.
pub(crate) fn adjust_uri(uri: String) -> String {
    if uri::is_email(&uri) {
        format!("mailto:{uri}")
    } else {
        uri
    }
}
