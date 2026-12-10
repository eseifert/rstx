// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Block-level parser: a port of docutils' `RSTStateMachine` and its states.
//!
//! docutils parses nested blocks (block quote contents, list items, ...) by
//! running a nested state machine from inside a transition method, which is
//! recursion. Here every state machine is a [`Machine`] on an explicit stack
//! instead, so deeply nested input cannot overflow the call stack. A
//! transition that needs a nested parse returns [`Outcome::Push`] with the
//! child machine and a [`Resume`] continuation; when the child finishes, the
//! continuation runs on the parent with the child's [`ChildResult`]. This
//! keeps docutils' order of side effects, which matters for generated ids.
//!
//! Line offsets follow docutils: `line_offset` is relative to the machine's
//! input and `-1` before the first line; "absolute" offsets count from the
//! start of the document.

mod body;
mod directives;

pub(crate) use directives::options::length_or_percentage_or_unitless;
pub(crate) use directives::standard_directive;
mod explicit;
mod lists;
pub(crate) use lists::roman_numeral;
mod patterns;
mod section;
mod substitutions;
mod tableparser;
mod tables;
mod targets;
mod text;

use crate::diagnostics::Level;
use crate::host::Host;
use crate::inline;
use crate::lines::Line;
use crate::options::ParseOptions;
use crate::tree::{AttrValue, Document, NodeId, NodeKind, Span};
use std::borrow::Cow;

/// Parses `text` as a document of its own into a new detached node of `doc`
/// (docutils: a new document, as the `DocInfo` transform makes), and returns
/// it. Its system messages are dropped, as they would be in docutils.
pub(crate) fn parse_fragment(
    doc: &mut Document,
    text: &str,
    opts: &ParseOptions,
) -> Option<NodeId> {
    let root = doc.new_node(NodeKind::Generic, Span::default())?;
    let mark = doc.message_mark();
    let lines: Vec<Line<'_>> = crate::lines::split_lines(text, 0, opts.tab_width)
        .into_iter()
        .map(|l| Line {
            text: l.text.into_owned().into(),
            ..l
        })
        .collect();
    let inline = inline::Context {
        raw_enabled: opts.raw_enabled,
        highlight: opts.syntax_highlight,
        trim_footnote_reference_space: opts.trim_footnote_reference_space,
        ..inline::Context::default()
    };
    let own = doc.swap_own_registry(crate::names::OwnRegistry::default());
    let mut data = crate::extension::Data::default();
    let mut parser = Parser::new(doc, opts, Host::default(), &mut data, root, lines, inline);
    parser.run_root();
    doc.swap_own_registry(own);
    doc.rollback_messages(mark);
    Some(root)
}

/// Parses `lines` (the whole document) into `doc`.
pub(crate) fn parse_document(
    doc: &mut Document,
    lines: Vec<Line<'_>>,
    opts: &ParseOptions,
    host: Host<'_>,
    data: &mut crate::extension::Data,
) {
    let len = lines.len();
    let inline = inline::Context {
        raw_enabled: opts.raw_enabled,
        highlight: opts.syntax_highlight,
        trim_footnote_reference_space: opts.trim_footnote_reference_space,
        ..inline::Context::default()
    };
    let mut parser = Parser::new(doc, opts, host, data, NodeId::ROOT, lines, inline);
    parser.doc.reserve_lines(len);
    if let Some(name) = &opts.default_role {
        parser.set_default_role(name);
    }
    parser.run_root();
}

impl<'s, 'd> Parser<'s, 'd> {
    /// Sets the default role `name` as Sphinx's `default_role` setting
    /// does: looked up in English without messages, else a warning.
    fn set_default_role(&mut self, name: &str) {
        let english = crate::languages::RstLanguage::english();
        let (role, _) = self
            .inline
            .roles
            .lookup(name, english, self.host.extensions);
        // The fallback for unknown roles is not a role of that name.
        if let Some(role) = role.filter(|r| *r != inline::Role::HostFallback) {
            self.inline.roles.set_default(Some(role));
        } else {
            let message = format!("default role {name} not found");
            self.doc
                .diagnostic(Level::Warning, &message, None, Span::default());
        }
    }

    /// A parser for `lines` into `root` (the document, or the container of a
    /// separately parsed file).
    fn new(
        doc: &'d mut Document,
        opts: &'d ParseOptions,
        host: Host<'d>,
        data: &'d mut crate::extension::Data,
        root: NodeId,
        lines: Vec<Line<'s>>,
        inline: inline::Context,
    ) -> Self {
        let len = lines.len();
        let depth = opts.limits.max_nesting_depth as usize;
        Parser {
            doc,
            opts,
            host,
            data,
            root,
            decoration: None,
            bufs: vec![lines],
            stack: Vec::new(),
            max_depth: depth,
            base_depth: 0,
            title_styles: Vec::new(),
            line_indents: crate::hash::HashMap::default(),
            include_log: Vec::new(),
            insert_budget: opts.limits.max_input_bytes / 16,
            meta_last: None,
            // Generous: docutils looks at each line a few times per nesting
            // level.
            step_budget: (len + 16).saturating_mul(64 + 16 * depth),
            inline,
        }
    }

    /// Runs the root machine over all lines, with section titles allowed,
    /// unless a line exceeds the line length limit (docutils' `Parser.parse`).
    fn run_root(&mut self) {
        let limit = self.opts.line_length_limit;
        let too_long = self
            .bufs
            .first()
            // A line has at most as many characters as bytes: only longer
            // ones are counted.
            .and_then(|lines| {
                lines
                    .iter()
                    .position(|l| l.text.len() > limit && l.text.chars().count() > limit)
            });
        if let Some(i) = too_long {
            let msg = format!("Line {} exceeds the line-length-limit.", i + 1);
            if let Some(id) = self
                .doc
                .system_message(Level::Error, &msg, None, Span::default())
            {
                self.doc.append_child(self.root, id);
            }
            return;
        }
        if !self.inline.language_loaded {
            // `RSTStateMachine.run`: docutils caches the module, so a
            // separately parsed file gets no messages.
            let (language, messages) = crate::languages::get_rst_language(&self.opts.language_code);
            for (level, message) in messages {
                self.report_detached(level, &message, None);
            }
            self.inline.language = language;
            self.inline.language_loaded = true;
        }
        let len = self.bufs.first().map_or(0, Vec::len);
        let block = Block {
            buf: 0,
            lo: 0,
            hi: len,
        };
        let mut root = Machine::new(block, 0, State::Body, self.root);
        root.match_titles = true;
        self.run(root);
    }

    /// The nesting depth of the running machine: the number of machines
    /// it is nested in.
    fn depth(&self) -> usize {
        self.base_depth + self.stack.len()
    }

    /// Parses `lines` as a document of its own into the detached `root`,
    /// as docutils does for `include` with a `parser` option: with its own
    /// section title styles, decoration, id counters and substitution
    /// definitions, but the names, ids, roles and include log of this one.
    fn parse_separately(&mut self, root: NodeId, lines: Vec<Line<'s>>) {
        let inline = std::mem::take(&mut self.inline);
        let own = self
            .doc
            .swap_own_registry(crate::names::OwnRegistry::default());
        // The nesting continues in the separate document.
        let depth = self.depth() + 1;
        let mut sub = Parser::new(
            &mut *self.doc,
            self.opts,
            self.host,
            &mut *self.data,
            root,
            lines,
            inline,
        );
        sub.base_depth = depth;
        sub.include_log = std::mem::take(&mut self.include_log);
        sub.insert_budget = self.insert_budget;
        sub.run_root();
        self.inline = std::mem::take(&mut sub.inline);
        self.include_log = std::mem::take(&mut sub.include_log);
        self.insert_budget = sub.insert_budget;
        self.doc.swap_own_registry(own);
    }
}

/// The states of docutils' reStructuredText state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Generic classifier of the first line of a block.
    Body,
    /// Second and subsequent bullet list items.
    BulletList,
    /// Second and subsequent definition list items.
    DefinitionList,
    /// Second and subsequent enumerated list items.
    EnumeratedList,
    /// Second and subsequent fields of a field list.
    FieldList,
    /// Second and subsequent option list items.
    OptionList,
    /// Second and subsequent lines of a line block.
    LineBlock,
    /// Classifier of the second line of a text block.
    Text,
    /// Second line of a potential definition list item.
    Definition,
    /// Quoted (unindented) literal block.
    QuotedLiteralBlock,
    /// Second line of an over- and underlined section title or transition.
    Line,
    /// Second and subsequent constructs of an explicit markup block.
    Explicit,
    /// The contents of a substitution definition: an embedded directive or
    /// text.
    SubstitutionDef,
    /// The content of the `meta` directive: a field list.
    MetaBody,
}

impl State {
    /// The transitions tried, in order, for a line in this state.
    fn transitions(self, quote_seen: bool) -> &'static [Trans] {
        use Trans::{
            Anonymous, Blank, Bullet, Doctest, EmbeddedDirective, Enumerator, ExplicitMarkup,
            FieldMarker, GridTableTop, Indent, InitialQuoted, Line, LineBlock, OptionMarker,
            Quoted, SimpleTableTop, Text, Underline,
        };
        match self {
            State::Body
            | State::BulletList
            | State::DefinitionList
            | State::EnumeratedList
            | State::FieldList
            | State::OptionList
            | State::LineBlock
            | State::Explicit
            | State::MetaBody => &[
                Blank,
                Indent,
                Bullet,
                Enumerator,
                FieldMarker,
                OptionMarker,
                Doctest,
                LineBlock,
                GridTableTop,
                SimpleTableTop,
                ExplicitMarkup,
                Anonymous,
                Line,
                Text,
            ],
            State::Text | State::Definition | State::Line => &[Blank, Indent, Underline, Text],
            State::SubstitutionDef => &[EmbeddedDirective, Text],
            State::QuotedLiteralBlock if quote_seen => &[Quoted, Blank, Indent, Text],
            State::QuotedLiteralBlock => &[Blank, Indent, InitialQuoted, Text],
        }
    }
}

/// Transition names, as in docutils.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trans {
    Blank,
    Indent,
    Bullet,
    Enumerator,
    FieldMarker,
    OptionMarker,
    Doctest,
    LineBlock,
    /// The top border of a grid table.
    GridTableTop,
    /// The top border of a simple table.
    SimpleTableTop,
    /// `..`: the start of an explicit markup construct.
    ExplicitMarkup,
    /// `__`: an anonymous hyperlink target.
    Anonymous,
    /// `name::`: a directive in a substitution definition.
    EmbeddedDirective,
    /// Section title overline or transition marker (Body states).
    Line,
    /// Section title underline (Text states); the same pattern as `Line`.
    Underline,
    Text,
    InitialQuoted,
    Quoted,
}

/// What a transition (or end-of-file handler) asks the driver to do next.
enum Outcome<'s> {
    /// Continue with the next line in the given state.
    Next(State),
    /// End this machine (docutils raises `EOFError`); the state's end-of-file
    /// handler runs first.
    Eof,
    /// Back up one line and retry it with only the given transition.
    TransitionCorrection(Trans),
    /// Back up one line and retry it in another state, optionally with only
    /// the given transition. An end-of-file handler may return this too, and
    /// the machine then keeps running (as in docutils).
    StateCorrection(State, Option<Trans>),
    /// Run a nested machine, then `Resume` on this one.
    Push(Box<Machine<'s>>, Resume<'s>),
}

/// Continuations: what a machine does after a nested machine finished.
enum Resume<'s> {
    /// `Body.block_quote`'s loop, after parsing one block quote's content.
    BlockQuote(body::BlockQuoteLoop<'s>),
    /// `Text.literal_block`, after a quoted literal block; then go to `next`.
    QuotedLiteral { next: State },
    /// After the first item of a list: parse the rest of the list with a
    /// nested machine in `state`.
    ListFirst {
        list: NodeId,
        state: State,
        blank_finish: bool,
        name: &'static str,
    },
    /// `ListFirst` for an enumerated list.
    EnumListFirst {
        list: NodeId,
        blank_finish: bool,
        enum_state: lists::EnumState,
    },
    /// After the rest of a list: warn if it did not end with a blank line.
    ListRest { name: &'static str },
    /// After a further list item: continue in state `next`.
    ListItem { blank_finish: bool, next: State },
    /// After the further lines of a line block.
    LineBlockRest { block: NodeId, lineno: isize },
    /// After the nested parse of an explicit construct's content.
    Explicit {
        blank_finish: bool,
        ctx: explicit::Ctx,
    },
    /// After a deferred nested parse of an explicit construct.
    Deferred(Box<explicit::After>, bool, explicit::Ctx),
    /// After the nested parse of a table cell's content.
    TableCells(tables::PendingCells),
}

/// What a finished machine reports to its parent.
#[derive(Debug, Clone, Copy)]
struct ChildResult {
    /// The child's final absolute line offset.
    abs_line_offset: isize,
    /// The child's `blank_finish` state.
    blank_finish: bool,
}

/// A view of lines `lo..hi` of buffer `buf` (docutils' `StringList` slices).
#[derive(Debug, Clone, Copy)]
struct Block {
    buf: usize,
    lo: usize,
    hi: usize,
}

impl Block {
    fn len(self) -> usize {
        self.hi.saturating_sub(self.lo)
    }

    fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Lines `from..to` of this view (clamped).
    fn slice(self, from: usize, to: usize) -> Block {
        let lo = (self.lo + from).min(self.hi);
        Block {
            buf: self.buf,
            lo,
            hi: (self.lo + to).clamp(lo, self.hi),
        }
    }
}

/// One running state machine.
struct Machine<'s> {
    /// The machine's input lines.
    input: Block,
    /// Absolute line offset of the first input line.
    input_offset: isize,
    /// Current line, relative to the input; `-1` before the first.
    line_offset: isize,
    state: State,
    /// The node new elements are appended to (docutils' `state_machine.node`).
    node: NodeId,
    /// Whether section titles are allowed (else they are errors).
    match_titles: bool,
    /// Lines carried from one transition to the next.
    context: Vec<Line<'s>>,
    /// Restricts the next line to one transition (after a correction).
    only: Option<Trans>,
    /// docutils' per-state `blank_finish` of list-like states.
    blank_finish: bool,
    /// Set once the end-of-file handler ran: the machine ends afterwards.
    ending: bool,
    /// Continuation waiting for a child machine.
    resume: Option<Resume<'s>>,
    /// `QuotedLiteralBlock`: the quote character of the first line.
    quote: Option<char>,
    /// `QuotedLiteralBlock`: messages appended after the block.
    messages: Vec<NodeId>,
    /// `QuotedLiteralBlock`: absolute line number of the first quoted line.
    initial_lineno: Option<isize>,
    /// `EnumeratedList`: the list's format and last ordinal.
    enum_state: Option<lists::EnumState>,
    /// Whether lines inserted into the input are also inserted into the
    /// parent's input (docutils: the input `StringList` has a parent; table
    /// cells and substitution definitions are disconnected).
    connected: bool,
    /// Set when the machine moved without updating the document's current
    /// line (see `Parser::sync_line`).
    moved: bool,
    /// Whether docutils parses into a node that is not attached to the
    /// document yet (as a list item's body, a directive's content); rstx
    /// attaches some such nodes before, so the document marks them as
    /// being built while the machine runs (see `Document::set_building`).
    detached: bool,
}

impl<'s> Machine<'s> {
    /// Makes `line` the only line of the context, keeping the vector's
    /// memory for the next one.
    fn set_context(&mut self, line: &Line<'s>) {
        self.context.clear();
        self.context.push(line.clone());
    }

    /// Empties the context taken out of the machine and puts it back, so
    /// that its memory is used again.
    fn restore_context(&mut self, mut context: Vec<Line<'s>>) {
        context.clear();
        self.context = context;
    }
}

impl Machine<'_> {
    fn new(input: Block, input_offset: isize, state: State, node: NodeId) -> Self {
        Machine {
            input,
            input_offset,
            line_offset: -1,
            state,
            node,
            match_titles: false,
            context: Vec::new(),
            only: None,
            blank_finish: true,
            ending: false,
            resume: None,
            quote: None,
            messages: Vec::new(),
            initial_lineno: None,
            enum_state: None,
            connected: true,
            moved: false,
            detached: false,
        }
    }

    /// Creates a nested machine (docutils' `nested_parse`) over `block`.
    fn nested(block: Block, input_offset: isize, node: NodeId, state: State) -> Box<Self> {
        let mut machine = Machine::new(block, input_offset, state, node);
        machine.detached = true;
        Box::new(machine)
    }

    /// A nested machine over the rest of the input after the current line
    /// (docutils' `nested_list_parse`).
    fn nested_list(&self, node: NodeId, state: State, blank_finish: bool) -> Box<Self> {
        let from = usize::try_from(self.line_offset + 1).unwrap_or(0);
        let rest = self.input.slice(from, self.input.len());
        let mut child = Machine::new(rest, self.abs_line_offset() + 1, state, node);
        child.blank_finish = blank_finish;
        Box::new(child)
    }

    /// `SpecializedBody.invalid_input`: not a member of the list-like
    /// construct; back up so the parent machine can reassess the line.
    fn invalid_input_body<'s>(&mut self) -> Outcome<'s> {
        self.previous_line(1);
        Outcome::Eof
    }

    /// Backs up `n` lines. The parser's `previous_line` also updates the
    /// document's current line; the driver does that for moves made here.
    fn previous_line(&mut self, n: isize) {
        self.line_offset -= n;
        self.moved = true;
    }

    /// Jumps to absolute line offset `abs` (ignoring jumps past the end, like
    /// docutils' `RSTState.goto_line`).
    fn goto_line(&mut self, abs: isize) {
        self.line_offset = abs - self.input_offset;
        self.moved = true;
    }

    fn abs_line_offset(&self) -> isize {
        self.line_offset + self.input_offset
    }

    fn abs_line_number(&self) -> isize {
        self.abs_line_offset() + 1
    }

    /// docutils' `at_eof`: whether the current line is the last one.
    fn at_eof(&self) -> bool {
        self.line_offset >= self.input.len().cast_signed() - 1
    }
}

/// What the driver does with a machine after one step.
enum Flow<'s> {
    Continue,
    Push(Box<Machine<'s>>),
    Done,
}

struct Parser<'s, 'd> {
    doc: &'d mut Document,
    opts: &'d ParseOptions,
    /// What the host supplies.
    host: Host<'d>,
    /// The data of the host's extensions.
    data: &'d mut crate::extension::Data,
    /// The node of the root machine: the document, or the container of a
    /// separately parsed file.
    root: NodeId,
    /// The document's `decoration` element, once created.
    decoration: Option<NodeId>,
    /// Line buffers: 0 is the document; nested blocks get their own.
    bufs: Vec<Vec<Line<'s>>>,
    /// Suspended parent machines (the running one is popped off).
    stack: Vec<Machine<'s>>,
    max_depth: usize,
    /// The nesting depth this parser starts at: that of the directive of
    /// a document parsed separately (see [`Parser::parse_separately`]).
    base_depth: usize,
    /// Section title styles in order of first use (docutils' `memo.title_styles`).
    title_styles: Vec<section::TitleStyle>,
    /// The indentation of `line` elements of line blocks being parsed.
    line_indents: crate::hash::HashMap<NodeId, Option<usize>>,
    /// Upper bound on steps, as a safety net against non-termination.
    step_budget: usize,
    /// The inline parser's document-wide state.
    inline: inline::Context,
    /// docutils' `document.include_log`: the files being included, with
    /// their clipping options, the document first.
    include_log: Vec<(String, IncludeClip)>,
    /// How many more lines inserting input may copy: each insertion copies
    /// the inputs of the machines that see the lines.
    insert_budget: usize,
    /// A child of the document that, like all before it, is a title or a
    /// `meta` element: where the `meta` directive looks for the end of
    /// these.
    meta_last: Option<NodeId>,
}

/// The clipping options of an `include` directive: `start-line`,
/// `end-line`, `start-after` and `end-before`.
type IncludeClip = (Option<i64>, Option<i64>, Option<String>, Option<String>);

/// The gap between the internal line offsets of inserted runs of lines, so
/// that line numbers computed relative to a line stay in its run.
pub(crate) const LINE_OFFSET_GAP: usize = 16;

impl<'s> Parser<'s, '_> {
    /// Runs `root` and every machine it spawns to completion.
    ///
    /// The running machine is kept out of the stack, which holds its
    /// ancestors, so that it is not moved for each step.
    fn run(&mut self, root: Machine<'s>) {
        let mut m = root;
        let mut finished: Option<ChildResult> = None;
        loop {
            if self.doc.node_limit_hit() {
                return;
            }
            if self.step_budget == 0 {
                self.report_detached(
                    Level::Severe,
                    "Parser step limit reached; rest of the document ignored.",
                    None,
                );
                return;
            }
            self.step_budget -= 1;
            let outcome = match (finished.take(), m.resume.take()) {
                (Some(result), Some(resume)) => self.resume(&mut m, resume, result),
                _ => self.step(&mut m),
            };
            match self.apply(&mut m, outcome) {
                Flow::Continue => {}
                Flow::Push(child) => {
                    if child.detached {
                        self.doc.set_building(child.node, true);
                    }
                    let parent = std::mem::replace(&mut m, *child);
                    self.stack.push(parent);
                }
                Flow::Done => {
                    if self.stack.is_empty() && self.root == NodeId::ROOT {
                        // The reporter's line after parsing (the root
                        // machine's last position).
                        let line = info_line(self.lines(m.input), m.abs_line_offset());
                        self.doc.set_end_line(line);
                    }
                    if m.detached {
                        self.doc.set_building(m.node, false);
                    }
                    finished = Some(ChildResult {
                        abs_line_offset: m.abs_line_offset(),
                        blank_finish: m.blank_finish,
                    });
                    match self.stack.pop() {
                        Some(parent) => m = parent,
                        None => return,
                    }
                }
            }
        }
    }

    /// Reads the next line and runs the matching transition.
    fn step(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        if !self.next_line(m, 1) {
            return Outcome::Eof;
        }
        let Some(line) = self.line(m) else {
            return Outcome::Eof;
        };
        let only = m.only.take();
        for &t in m.state.transitions(m.quote.is_some()) {
            if only.is_some_and(|o| o != t) {
                continue;
            }
            if matches(t, &line.text, m.quote) {
                return self.dispatch(m, t, &line);
            }
        }
        // docutils reports an internal error here; every state ends with an
        // always-matching transition, so this is unreachable in practice.
        Outcome::Eof
    }

    /// Applies an outcome to `m`; runs the end-of-file handler if it ends.
    fn apply(&mut self, m: &mut Machine<'s>, mut outcome: Outcome<'s>) -> Flow<'s> {
        loop {
            // Moves made where the parser was not at hand.
            self.sync_line(m);
            match outcome {
                Outcome::Push(child, resume) => {
                    if self.depth() + 1 >= self.max_depth {
                        let msg = format!(
                            "Nesting depth limit ({}) exceeded; nested content ignored.",
                            self.max_depth
                        );
                        if let Some(id) =
                            self.report(m, Level::Severe, &msg, Some(m.abs_line_number()))
                        {
                            self.doc.append_child(child.node, id);
                        }
                        let result = ChildResult {
                            abs_line_offset: child.input_offset - 1,
                            blank_finish: child.blank_finish,
                        };
                        outcome = self.resume(m, resume, result);
                        continue;
                    }
                    m.resume = Some(resume);
                    return Flow::Push(child);
                }
                Outcome::Eof if !m.ending => {
                    m.ending = true;
                    outcome = self.eof(m);
                }
                Outcome::TransitionCorrection(t) => {
                    m.ending = false;
                    self.previous_line(m, 1);
                    m.only = Some(t);
                    return Flow::Continue;
                }
                Outcome::StateCorrection(state, t) => {
                    m.ending = false;
                    self.previous_line(m, 1);
                    m.state = state;
                    m.only = t;
                    return Flow::Continue;
                }
                _ if m.ending => return Flow::Done,
                Outcome::Next(state) => {
                    m.state = state;
                    return Flow::Continue;
                }
                Outcome::Eof => return Flow::Done,
            }
        }
    }

    fn dispatch(&mut self, m: &mut Machine<'s>, t: Trans, line: &Line<'s>) -> Outcome<'s> {
        use State as S;
        match (m.state, t) {
            (S::Body, Trans::Indent) => self.body_indent(m),
            (S::Body, Trans::Bullet) => self.body_bullet(m, line),
            (S::Body, Trans::Enumerator) => self.body_enumerator(m, line),
            (S::Body, Trans::FieldMarker) => self.body_field_marker(m, line),
            (S::Body, Trans::OptionMarker) => self.body_option_marker(m, line),
            (S::Body, Trans::Doctest) => self.body_doctest(m),
            (S::Body, Trans::LineBlock) => self.body_line_block(m, line),
            (S::Body, Trans::Line) => self.body_line(m, line),
            (S::Body, Trans::Text) => {
                m.set_context(line);
                Outcome::Next(S::Text)
            }
            (S::BulletList, Trans::Bullet) => self.bullet_list_item(m, line),
            (S::EnumeratedList, Trans::Enumerator) => self.enum_list_item(m, line),
            (S::FieldList, Trans::FieldMarker) => self.field_list_item(m, line),
            (S::MetaBody, Trans::FieldMarker) => self.meta_field(m, line),
            (S::OptionList, Trans::OptionMarker) => self.option_list_next(m, line),
            (S::LineBlock, Trans::LineBlock) => self.line_block_next(m, line),
            (S::Body, Trans::GridTableTop) => self.table_top(m, true),
            (S::Body, Trans::SimpleTableTop) => self.table_top(m, false),
            (S::Body, Trans::ExplicitMarkup) => self.body_explicit_markup(m, line),
            (S::Explicit, Trans::ExplicitMarkup) => self.explicit_next(m, line),
            (S::SubstitutionDef, Trans::EmbeddedDirective) => self.embedded_directive(m, line),
            (S::SubstitutionDef, _) => {
                // `SubstitutionDef.text`
                if !m.at_eof() {
                    m.blank_finish = self.is_next_line_blank(m);
                }
                Outcome::Eof
            }
            (S::Body, Trans::Anonymous) => self.anonymous(m, line, true),
            (S::Explicit, Trans::Anonymous) => self.anonymous(m, line, false),
            (S::DefinitionList, Trans::Text) => {
                m.set_context(line);
                Outcome::Next(S::Definition)
            }
            // Blank lines (and transitions not implemented yet) in Body; a
            // blank line ends a line block, but not the other lists.
            (S::Body, _)
            | (
                S::BulletList
                | S::DefinitionList
                | S::EnumeratedList
                | S::FieldList
                | S::OptionList
                | S::MetaBody,
                Trans::Blank,
            ) => Outcome::Next(m.state),
            (
                S::BulletList
                | S::DefinitionList
                | S::EnumeratedList
                | S::FieldList
                | S::OptionList
                | S::LineBlock
                | S::Explicit
                | S::MetaBody,
                _,
            ) => m.invalid_input_body(),
            (S::Text, Trans::Blank) => self.text_blank(m),
            (S::Text, Trans::Indent) => self.text_indent(m),
            (S::Text, Trans::Underline) => self.text_underline(m, line),
            (S::Text, _) => self.text_text(m),
            (S::Definition, Trans::Indent) => self.definition_indent(m),
            (S::Definition, _) => Outcome::Eof,
            (S::QuotedLiteralBlock, _) => self.quoted_literal_transition(m, t, line),
            (S::Line, _) => self.line_transition(m, t, line),
        }
    }

    /// The state's end-of-file handler.
    fn eof(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        match m.state {
            State::Text => self.text_eof(m),
            State::Definition => {
                // Not a definition: back up so the parent can reassess.
                self.previous_line(m, 2);
                Outcome::Next(m.state)
            }
            State::QuotedLiteralBlock => self.quoted_literal_eof(m),
            State::Line => self.line_eof(m),
            State::Body
            | State::BulletList
            | State::DefinitionList
            | State::EnumeratedList
            | State::FieldList
            | State::OptionList
            | State::LineBlock
            | State::Explicit
            | State::SubstitutionDef
            | State::MetaBody => Outcome::Next(m.state),
        }
    }

    fn resume(
        &mut self,
        m: &mut Machine<'s>,
        resume: Resume<'s>,
        child: ChildResult,
    ) -> Outcome<'s> {
        match resume {
            Resume::BlockQuote(state) => self.block_quote_resume(m, state),
            Resume::QuotedLiteral { next } => {
                self.goto_line(m, child.abs_line_offset);
                Outcome::Next(next)
            }
            Resume::ListFirst {
                list,
                state,
                blank_finish,
                name,
            } => Self::list_rest(m, list, state, blank_finish, name, None),
            Resume::EnumListFirst {
                list,
                blank_finish,
                enum_state,
            } => Self::list_rest(
                m,
                list,
                State::EnumeratedList,
                blank_finish,
                "Enumerated list",
                Some(enum_state),
            ),
            Resume::ListRest { name } => {
                self.goto_line(m, child.abs_line_offset);
                if !child.blank_finish {
                    self.unindent_warning(m, name);
                }
                Outcome::Next(State::Body)
            }
            Resume::ListItem { blank_finish, next } => {
                m.blank_finish = blank_finish;
                Outcome::Next(next)
            }
            Resume::LineBlockRest { block, lineno } => {
                self.goto_line(m, child.abs_line_offset);
                self.finish_line_block(m, block, lineno, child.blank_finish)
            }
            Resume::Explicit { blank_finish, ctx } => Self::construct_done(m, blank_finish, ctx),
            Resume::Deferred(after, blank_finish, ctx) => {
                self.explicit_deferred(m, *after, blank_finish, &child, ctx)
            }
            Resume::TableCells(pending) => self.next_cell(m, pending),
        }
    }

    // ---- line access (docutils' StateMachine) ----

    fn lines(&self, block: Block) -> &[Line<'s>] {
        self.bufs
            .get(block.buf)
            .and_then(|b| b.get(block.lo..block.hi))
            .unwrap_or_default()
    }

    /// The current line of `m`, if it is inside the input.
    fn line(&self, m: &Machine<'s>) -> Option<Line<'s>> {
        let i = usize::try_from(m.line_offset).ok()?;
        self.lines(m.input).get(i).cloned()
    }

    /// Moves `n` lines forward; `false` at the end of the input.
    fn next_line(&mut self, m: &mut Machine<'s>, n: isize) -> bool {
        m.line_offset += n;
        m.moved = true;
        self.sync_line(m);
        self.line(m).is_some()
    }

    /// Backs `m` up `n` lines.
    fn previous_line(&mut self, m: &mut Machine<'s>, n: isize) {
        m.previous_line(n);
        self.sync_line(m);
    }

    /// Moves `m` to absolute line offset `abs`.
    fn goto_line(&mut self, m: &mut Machine<'s>, abs: isize) {
        m.goto_line(abs);
        self.sync_line(m);
    }

    /// docutils' observers of state machine moves (`document.note_source`):
    /// after `m` moved, the document's current line is `m`'s.
    fn sync_line(&mut self, m: &mut Machine<'s>) {
        if m.moved {
            m.moved = false;
            let line = self.current_line(m);
            self.doc.set_current_line(line);
        }
    }

    /// Adds `lines` as a new buffer and returns a view of all of it.
    fn add_buffer(&mut self, lines: Vec<Line<'s>>) -> Block {
        let hi = lines.len();
        self.bufs.push(lines);
        Block {
            buf: self.bufs.len() - 1,
            lo: 0,
            hi,
        }
    }

    /// [`Parser::add_buffer`] for the lines of a table cell, which are
    /// parsed on their own: the step budget grows as for as many lines of
    /// input, so that tables with many cells per line are parsed
    /// completely.
    fn add_cell_buffer(&mut self, lines: Vec<Line<'s>>) -> Block {
        let steps = (lines.len() + 1).saturating_mul(64 + 16 * self.max_depth);
        self.step_budget = self.step_budget.saturating_add(steps);
        self.add_buffer(lines)
    }

    /// docutils' `StateMachineWS.get_indented()` (`first_indent` and
    /// `block_indent` select `get_first_known_indented()` and
    /// `get_known_indented()`). Returns the block, its indent, the absolute
    /// offset of its first line and whether it ended with a blank line.
    fn get_indented(
        &mut self,
        m: &mut Machine<'s>,
        until_blank: bool,
        block_indent: Option<usize>,
        first_indent: Option<usize>,
    ) -> (Block, usize, isize, bool) {
        let how = Indented {
            until_blank,
            block_indent,
            first_indent,
            ..Indented::default()
        };
        self.get_indented_with(m, how)
    }

    /// [`Self::get_indented`] with all of docutils' arguments.
    fn get_indented_with(
        &mut self,
        m: &mut Machine<'s>,
        how: Indented,
    ) -> (Block, usize, isize, bool) {
        let Indented {
            until_blank,
            strip_indent,
            strip_top,
            block_indent,
            first_indent,
        } = how;
        let mut offset = m.abs_line_offset();
        let start = usize::try_from(m.line_offset).unwrap_or(0);
        let ind = crate::lines::get_indented(
            self.lines(m.input),
            start,
            until_blank,
            strip_indent,
            block_indent,
            first_indent,
        );
        if !ind.lines.is_empty() || block_indent.is_some() || first_indent.is_some() {
            // Advance to the last indented line.
            self.next_line(m, ind.lines.len().cast_signed() - 1);
        }
        let mut lines = ind.lines;
        if strip_top {
            let skip = lines.iter().take_while(|l| l.is_blank()).count();
            lines.drain(..skip);
            offset += skip.cast_signed();
        }
        (self.add_buffer(lines), ind.indent, offset, ind.blank_finish)
    }

    // ---- reporting ----

    /// docutils' `get_source_and_line()` of the document's root machine,
    /// which its reporter uses to fill in the `line` of a system message:
    /// for absolute line number `lineno`, or the root machine's current line.
    fn source_line(&self, current: &Machine<'s>, lineno: Option<isize>) -> Option<usize> {
        // The root machine's input contains the lines `include` inserted.
        let root = self.stack.first().unwrap_or(current);
        let offset = lineno.map_or(root.abs_line_offset(), |l| l - 1);
        info_line(self.lines(root.input), offset)
    }

    /// docutils' `state_machine.insert_input`: inserts `lines` after the
    /// current line of `m`. docutils inserts them into the parent's input
    /// too, up to the root, unless an input is disconnected (table cells,
    /// substitution definitions). A parent skips them when its child is done
    /// (`nested_parse`) or jumps to where the child ended (`nested_list_parse`),
    /// so each parent's current line moves past them.
    ///
    /// `false` if this would copy more lines than the budget allows.
    fn insert_input(&mut self, m: &mut Machine<'s>, lines: &[Line<'s>]) -> bool {
        let mut cost = m.input.len() + lines.len();
        let mut connected = m.connected;
        for parent in self.stack.iter().rev() {
            if !connected {
                break;
            }
            cost += parent.input.len() + lines.len();
            connected = parent.connected;
        }
        let Some(rest) = self.insert_budget.checked_sub(cost) else {
            return false;
        };
        self.insert_budget = rest;
        let at = m.abs_line_offset() + 1;
        m.input = self.with_inserted(m.input, at - m.input_offset, lines);
        let count = lines.len().cast_signed();
        let mut connected = m.connected;
        for i in (0..self.stack.len()).rev() {
            let Some(parent) = self.stack.get(i).filter(|_| connected) else {
                break;
            };
            let (block, offset) = (parent.input, parent.input_offset);
            let input = self.with_inserted(block, at - offset, lines);
            if let Some(parent) = self.stack.get_mut(i) {
                parent.input = input;
                parent.line_offset += count;
                connected = parent.connected;
            }
        }
        // Keep the step budget proportional to the input.
        self.step_budget = self.step_budget.saturating_add(lines.len() * 64);
        true
    }

    /// A copy of `block` with `lines` inserted at index `at` (clamped).
    fn with_inserted(&mut self, block: Block, at: isize, lines: &[Line<'s>]) -> Block {
        let mut all = self.lines(block).to_vec();
        let index = usize::try_from(at).unwrap_or(0).min(all.len());
        all.splice(index..index, lines.iter().cloned());
        self.add_buffer(all)
    }

    /// The name of the source of `m`'s current line (docutils'
    /// `document.current_source`): the document's, or that of an included
    /// file.
    fn current_source(&self, m: &Machine<'s>) -> String {
        let source = self
            .machine_line(m)
            .and_then(|line| self.doc.locate_line(line).0);
        source.unwrap_or(&self.opts.source_name).to_owned()
    }

    /// Sets the line of `id` to docutils' line number `number` without a
    /// source, as docutils sets some (such as `target.line = lineno`): its
    /// reporter takes the number for an absolute line number of the root
    /// state machine, unless attaching the node to the document gives it a
    /// source.
    fn set_unsourced_line(&mut self, m: &Machine<'s>, id: NodeId, number: usize) {
        let root = self.stack.first().unwrap_or(m);
        let line = info_line(
            self.lines(root.input),
            number.cast_signed() - root.input_offset - 1,
        );
        self.doc.set_unsourced_line(id, number, line);
    }

    /// `get_source_and_line(lineno)` of machine `m` itself (not the root
    /// machine): the line of absolute line number `lineno` in `m`'s input.
    fn sm_line(&self, m: &Machine<'s>, lineno: isize) -> Option<usize> {
        info_line(self.lines(m.input), lineno - m.input_offset - 1)
    }

    /// `get_source_and_line()` of machine `m` for its current line.
    fn machine_line(&self, m: &Machine<'s>) -> Option<usize> {
        info_line(self.lines(m.input), m.line_offset)
    }

    /// docutils' `document.current_line` after machine `m` moved: the source
    /// line of its current line, `None` past the end.
    fn current_line(&self, m: &Machine<'s>) -> Option<usize> {
        let lines = self.lines(m.input);
        let i = py_index(m.line_offset, lines.len())?;
        lines.get(i).map(|l| l.offset + 1)
    }

    /// Span of the source line with 1-based number `line`.
    fn line_span(&self, line: Option<usize>) -> Span {
        if let Some(span) = line.and_then(|l| self.doc.inserted_line_span(l)) {
            return span;
        }
        line.and_then(|l| self.bufs.first()?.get(l.checked_sub(1)?))
            .map_or_else(Span::default, |l| Span::new(l.start, l.end))
    }

    /// A detached `system_message` for absolute line number `lineno` (or the
    /// root machine's current line).
    fn report(
        &mut self,
        m: &Machine<'s>,
        level: Level,
        message: &str,
        lineno: Option<isize>,
    ) -> Option<NodeId> {
        let line = self.source_line(m, lineno);
        self.doc
            .system_message(level, message, line, self.line_span(line))
    }

    /// A `system_message` whose `line` is given directly (docutils: the
    /// caller passes `source` and `line`, so no lookup happens).
    fn report_at(&mut self, level: Level, message: &str, line: usize) -> Option<NodeId> {
        self.doc
            .system_message(level, message, Some(line), self.line_span(Some(line)))
    }

    /// A diagnostic that is not part of the tree.
    fn report_detached(&mut self, level: Level, message: &str, line: Option<usize>) {
        let _ = self
            .doc
            .system_message(level, message, line, self.line_span(line));
    }

    /// docutils' `unindent_warning`, appended to `m`'s node.
    fn unindent_warning(&mut self, m: &Machine<'s>, what: &str) {
        let msg = format!("{what} ends without a blank line; unexpected unindent.");
        // The actual problem is one line below the current line.
        if let Some(id) = self.report(m, Level::Warning, &msg, Some(m.abs_line_number() + 1)) {
            self.doc.append_child(m.node, id);
        }
    }

    // ---- node helpers ----

    /// A detached element with optional text content (docutils'
    /// `TextElement(rawsource, text)`: no text node for empty text).
    fn text_element(&mut self, kind: NodeKind, text: &str, span: Span) -> Option<NodeId> {
        let id = self.doc.new_node(kind, span)?;
        // docutils' FixedTextElement subclasses preserve whitespace.
        if matches!(
            kind,
            NodeKind::LiteralBlock
                | NodeKind::DoctestBlock
                | NodeKind::MathBlock
                | NodeKind::Comment
                | NodeKind::Address
                | NodeKind::Raw
        ) {
            self.doc
                .set_attr(id, "xml:space", AttrValue::Str("preserve".into()));
        }
        if !text.is_empty() {
            self.doc.append_text(id, text.into(), span)?;
        }
        Some(id)
    }

    /// Appends a literal block with `text` to `parent` (used for the source
    /// excerpts in system messages).
    fn append_literal(&mut self, parent: NodeId, text: &str) {
        let span = self.doc.span_of(parent);
        if let Some(id) = self.text_element(NodeKind::LiteralBlock, text, span) {
            self.doc.append_child(parent, id);
        }
    }

    /// Parses inline markup of `text` into `parent`; returns system messages
    /// the caller has to place. `line` is where problems are reported.
    /// The inline nodes get spans within `span`, where the text is looked
    /// for.
    fn inline_text(
        &mut self,
        m: &Machine<'s>,
        parent: NodeId,
        text: &str,
        span: Span,
        line: Option<usize>,
    ) -> Vec<NodeId> {
        self.inline_lines(m, parent, text.into(), &[], span, line)
    }

    /// [`Parser::inline_text`] for text whose lines are `sources` (with
    /// changes such as indentation removed), which locate the inline nodes
    /// without a search. Text given as a string becomes the text node of
    /// text without markup.
    fn inline_lines(
        &mut self,
        m: &Machine<'s>,
        parent: NodeId,
        text: Cow<'_, str>,
        sources: &[Line<'_>],
        span: Span,
        line: Option<usize>,
    ) -> Vec<NodeId> {
        let lines = inline::Lines {
            line,
            current: self.source_line(m, None),
        };
        let target = inline::Target {
            node: parent,
            msgnode: m.node,
        };
        let source = inline::Source {
            block: span,
            lines: sources,
        };
        let host = inline::HostRoles {
            extensions: self.host.extensions,
            data: self.data,
        };
        inline::parse(
            self.doc,
            &mut self.inline,
            host,
            target,
            text,
            source,
            lines,
        )
    }
}

/// The arguments of docutils' `get_indented` family of methods.
#[derive(Debug, Clone, Copy)]
struct Indented {
    /// Stop at the first blank line.
    until_blank: bool,
    /// Remove the common indentation.
    strip_indent: bool,
    /// Remove leading blank lines.
    strip_top: bool,
    /// The known indentation of the block.
    block_indent: Option<usize>,
    /// The known indentation of the first line (`get_first_known_indented`).
    first_indent: Option<usize>,
}

impl Default for Indented {
    fn default() -> Self {
        Indented {
            until_blank: false,
            strip_indent: true,
            strip_top: true,
            block_indent: None,
            first_indent: None,
        }
    }
}

/// Python's index into a list of length `len` (negative counts from the end).
fn py_index(offset: isize, len: usize) -> Option<usize> {
    let i = if offset < 0 {
        offset + len.cast_signed()
    } else {
        offset
    };
    usize::try_from(i).ok().filter(|&i| i < len)
}

/// `ViewList.info()` plus `get_source_and_line()`'s handling of the
/// position just past the end: the 1-based source line of `lines[offset]`.
fn info_line(lines: &[Line<'_>], offset: isize) -> Option<usize> {
    if let Some(line) = py_index(offset, lines.len()).and_then(|i| lines.get(i)) {
        return Some(line.offset + 1);
    }
    if offset == lines.len().cast_signed() {
        // docutils looks up the line before and adds one.
        return lines.last().map(|l| l.offset + 2);
    }
    None
}

/// Whether transition `t` matches `line` (docutils' transition patterns).
fn matches(t: Trans, line: &str, quote: Option<char>) -> bool {
    match t {
        Trans::Blank => line.bytes().all(|b| b == b' '),
        Trans::Indent => line.starts_with(' '),
        Trans::Bullet => patterns::bullet(line).is_some(),
        Trans::Enumerator => patterns::enumerator(line).is_some(),
        Trans::FieldMarker => patterns::field_marker(line).is_some(),
        Trans::OptionMarker => patterns::option_marker(line).is_some(),
        Trans::Doctest => patterns::doctest(line),
        Trans::LineBlock => patterns::line_block(line).is_some(),
        Trans::GridTableTop => tables::is_grid_border(line),
        Trans::SimpleTableTop => tables::is_simple_top(line),
        Trans::ExplicitMarkup => explicit::explicit_markup(line).is_some(),
        Trans::Anonymous => explicit::anonymous(line).is_some(),
        Trans::EmbeddedDirective => directives::embedded_directive(line).is_some(),
        Trans::Line | Trans::Underline => is_line_marker(line),
        Trans::Text => true,
        Trans::InitialQuoted => line.chars().next().is_some_and(is_nonalphanum7bit),
        Trans::Quoted => quote.is_some_and(|q| line.starts_with(q)),
    }
}

/// docutils' `nonalphanum7bit`: printable 7-bit ASCII punctuation.
fn is_nonalphanum7bit(c: char) -> bool {
    c.is_ascii_punctuation()
}

/// docutils' `line` pattern: one punctuation character repeated, then
/// optional spaces (a section adornment or transition marker).
fn is_line_marker(line: &str) -> bool {
    let trimmed = line.trim_end_matches(' ');
    let mut chars = trimmed.chars();
    chars
        .next()
        .is_some_and(|c| is_nonalphanum7bit(c) && chars.all(|d| d == c))
}

/// Joins line texts with `\n` (Python `'\n'.join(lines)`).
fn join_lines(lines: &[Line<'_>]) -> String {
    let len = lines.iter().map(|l| l.text.len() + 1).sum::<usize>();
    let mut text = String::with_capacity(len.saturating_sub(1));
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(&line.text);
    }
    text
}

/// Span covering `lines`.
fn lines_span(lines: &[Line<'_>]) -> Span {
    match (lines.first(), lines.last()) {
        (Some(first), Some(last)) => Span::new(first.start, last.end.max(first.start)),
        _ => Span::default(),
    }
}
