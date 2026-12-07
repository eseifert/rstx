// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives: docutils' `Body.directive`, `run_directive` and
//! `parse_directive_block`, and the standard directives.
//!
//! A directive's first line is `.. NAME::`; arguments, options (a field
//! list) and content follow, indented. The block is split into these parts
//! as docutils does, then the directive runs. A directive that needs a
//! nested parse of its content returns [`Run::Nested`]; the parser runs the
//! nested machine on its stack like any other nested parse.

mod admonitions;
mod body;
mod files;
mod host;
mod images;
mod misc;
pub(crate) mod options;
mod parts;
mod tables;

use std::borrow::Cow;

use super::explicit::{After, Construct};
use super::{Block, Indented, Machine, Parser, State, join_lines, lines_span, patterns};
use crate::diagnostics::Level;
use crate::languages::{Names, canonical_name};
use crate::lines::{Line, py_strip};
use crate::names::{fully_normalize_name, simplename};
use crate::tree::{NodeId, NodeKind, Span};
pub(super) use host::HostAfter;
pub(super) use images::PendingFigure;
pub(super) use misc::PendingMeta;
pub(super) use options::{Conv, OptValue};
pub(super) use tables::{PendingCsvTable, PendingTable};

/// The attributes of a docutils `Directive` class that the parser reads.
pub(super) struct Spec {
    /// Number of required arguments.
    pub(super) required: usize,
    /// Number of optional arguments.
    pub(super) optional: usize,
    /// Whether the final argument may contain whitespace.
    pub(super) final_whitespace: bool,
    /// Known options and their conversion functions (`option_spec`).
    pub(super) options: &'static [(&'static str, Conv)],
    /// Whether content is allowed.
    pub(super) content: bool,
}

/// The name of an option: from a directive's spec, which is static for the
/// standard directives.
pub(super) type OptName = Cow<'static, str>;

/// What `parse_directive_block` needs to know of a directive: docutils'
/// `Directive` class attributes.
pub(super) trait Signature {
    /// Numbers of required and optional arguments, and whether the final
    /// argument may contain whitespace.
    fn arguments(&self) -> (usize, usize, bool);
    /// Whether content is allowed.
    fn content(&self) -> bool;
    /// Whether the directive has options.
    fn has_options(&self) -> bool;
    /// For a known option `name`, the name it is kept under and its
    /// converted `value` (`Err`: the message of docutils' `ValueError`);
    /// `None` for an unknown option.
    fn convert_option(
        &self,
        name: &str,
        value: Option<&str>,
    ) -> Option<(OptName, Result<OptValue, String>)>;
}

impl Signature for Spec {
    fn arguments(&self) -> (usize, usize, bool) {
        (self.required, self.optional, self.final_whitespace)
    }

    fn content(&self) -> bool {
        self.content
    }

    fn has_options(&self) -> bool {
        !self.options.is_empty()
    }

    fn convert_option(
        &self,
        name: &str,
        value: Option<&str>,
    ) -> Option<(OptName, Result<OptValue, String>)> {
        let &(key, conv) = self.options.iter().find(|(n, _)| *n == name)?;
        Some((Cow::Borrowed(key), conv.convert(value)))
    }
}

/// The parsed parts of a directive, as docutils passes them to a
/// `Directive` instance.
#[derive(Debug, Clone)]
pub(super) struct Call {
    /// The directive name as written.
    pub(super) name: String,
    pub(super) arguments: Vec<String>,
    /// Options in the order they were given.
    pub(super) options: Vec<(OptName, OptValue)>,
    pub(super) content: Block,
    /// Absolute line offset of the content.
    pub(super) content_offset: isize,
    /// Absolute line number of the directive's first line.
    pub(super) lineno: isize,
    /// The whole directive's source text.
    pub(super) block_text: String,
    pub(super) span: Span,
    /// The name of the substitution definition the directive is embedded
    /// in (docutils: the state is `SubstitutionDef`).
    pub(super) substitution: Option<String>,
}

/// The `class` option.
const CLASS: (&str, Conv) = ("class", Conv::Class);
/// The `name` option.
const NAME: (&str, Conv) = ("name", Conv::Unchanged);
/// The `class` and `name` options most directives have.
const CLASS_NAME: &[(&str, Conv)] = &[CLASS, NAME];

impl Call {
    /// `Directive.assert_has_content`.
    pub(super) fn assert_has_content(&self) -> Result<(), DirectiveError> {
        if self.content.is_empty() {
            Err(DirectiveError::error(format!(
                "Content block expected for the \"{}\" directive; none found.",
                self.name
            )))
        } else {
            Ok(())
        }
    }

    /// The value of option `name`.
    pub(super) fn option(&self, name: &str) -> Option<&OptValue> {
        self.options
            .iter()
            .find_map(|(n, v)| (*n == name).then_some(v))
    }
}

/// What running a directive produced.
pub(super) enum Run {
    /// Nodes for the parent.
    Done(Vec<NodeId>),
    /// Nodes for the parent, and a nested parse of `content` (at absolute
    /// line offset `offset`) into `node` (docutils' `state.nested_parse`).
    Nested {
        nodes: Vec<NodeId>,
        node: NodeId,
        content: Block,
        offset: isize,
    },
    /// docutils' `state.block_quote(content, offset)`: block quotes with
    /// `class` added.
    BlockQuote {
        content: Block,
        offset: isize,
        class: &'static str,
    },
    /// Lines to insert into the input after the directive (`include`).
    Insert(Vec<Line<'static>>),
    /// Nested parses of table cells (entries, contents and offsets), after
    /// which `after` makes the directive's nodes.
    Cells {
        cells: Vec<(NodeId, Block, isize)>,
        after: After,
    },
    /// A nested parse of `content` into `node`, whose result `after` turns
    /// into the directive's nodes.
    Deferred {
        node: NodeId,
        content: Block,
        offset: isize,
        after: After,
    },
}

/// docutils' `DirectiveError`: a message of the given level, reported with
/// the directive's source.
pub(super) struct DirectiveError {
    level: Level,
    message: String,
}

impl DirectiveError {
    /// `Directive.error()`.
    pub(super) fn error(message: String) -> Self {
        DirectiveError {
            level: Level::Error,
            message,
        }
    }

    /// `Directive.warning()`.
    pub(super) fn warning(message: String) -> Self {
        DirectiveError {
            level: Level::Warning,
            message,
        }
    }
}

/// The standard directives rstx implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// An admonition with a fixed title (`note`, `warning`, ...): the node
    /// kind.
    Admonition(NodeKind),
    /// The generic `admonition`.
    GenericAdmonition,
    /// `epigraph`, `highlights` or `pull-quote`: the class.
    BlockQuote(&'static str),
    Class,
    Code,
    Compound,
    Contents,
    CsvTable,
    DefaultRole,
    Container,
    Date,
    /// `header` or `footer`: the node kind.
    Decoration(NodeKind),
    Figure,
    Image,
    Include,
    LineBlock,
    ListTable,
    Math,
    Meta,
    ParsedLiteral,
    Raw,
    Replace,
    Role,
    Rubric,
    SectNum,
    Sidebar,
    Table,
    TargetNotes,
    TestDirective,
    Title,
    Topic,
    Unicode,
}

impl Kind {
    /// The directive with the canonical name `name` (docutils'
    /// `_directive_registry`).
    fn from_canonical(name: &str) -> Option<Kind> {
        let admonition = |kind| Some(Kind::Admonition(kind));
        match name {
            "attention" => admonition(NodeKind::Attention),
            "caution" => admonition(NodeKind::Caution),
            "danger" => admonition(NodeKind::Danger),
            "error" => admonition(NodeKind::Error),
            "hint" => admonition(NodeKind::Hint),
            "important" => admonition(NodeKind::Important),
            "note" => admonition(NodeKind::Note),
            "tip" => admonition(NodeKind::Tip),
            "warning" => admonition(NodeKind::Warning),
            "admonition" => Some(Kind::GenericAdmonition),
            "epigraph" => Some(Kind::BlockQuote("epigraph")),
            "highlights" => Some(Kind::BlockQuote("highlights")),
            "pull-quote" => Some(Kind::BlockQuote("pull-quote")),
            "class" => Some(Kind::Class),
            "code" => Some(Kind::Code),
            "default-role" => Some(Kind::DefaultRole),
            "role" => Some(Kind::Role),
            "compound" => Some(Kind::Compound),
            "contents" => Some(Kind::Contents),
            "container" => Some(Kind::Container),
            "date" => Some(Kind::Date),
            "header" => Some(Kind::Decoration(NodeKind::Header)),
            "footer" => Some(Kind::Decoration(NodeKind::Footer)),
            "figure" => Some(Kind::Figure),
            "image" => Some(Kind::Image),
            "include" => Some(Kind::Include),
            "line-block" => Some(Kind::LineBlock),
            "list-table" => Some(Kind::ListTable),
            "csv-table" => Some(Kind::CsvTable),
            "table" => Some(Kind::Table),
            "math" => Some(Kind::Math),
            "meta" => Some(Kind::Meta),
            "parsed-literal" => Some(Kind::ParsedLiteral),
            "raw" => Some(Kind::Raw),
            "replace" => Some(Kind::Replace),
            "rubric" => Some(Kind::Rubric),
            "sectnum" => Some(Kind::SectNum),
            "target-notes" => Some(Kind::TargetNotes),
            "sidebar" => Some(Kind::Sidebar),
            "title" => Some(Kind::Title),
            "restructuredtext-test-directive" => Some(Kind::TestDirective),
            "topic" => Some(Kind::Topic),
            "unicode" => Some(Kind::Unicode),
            _ => None,
        }
    }

    fn spec(self) -> &'static Spec {
        match self {
            Kind::Admonition(_) => &admonitions::ADMONITION,
            Kind::GenericAdmonition => &admonitions::GENERIC_ADMONITION,
            Kind::BlockQuote(_) => &body::BLOCK_QUOTE,
            Kind::Class => &misc::CLASS,
            Kind::Code => &body::CODE,
            Kind::Compound | Kind::LineBlock | Kind::Math | Kind::ParsedLiteral => {
                &body::CONTENT_CLASS_NAME
            }
            Kind::Container => &body::CONTAINER,
            Kind::Contents => &parts::CONTENTS,
            Kind::CsvTable => &tables::CSV_TABLE,
            Kind::Date => &misc::DATE,
            Kind::Decoration(_) => &parts::DECORATION,
            Kind::DefaultRole => &misc::DEFAULT_ROLE,
            Kind::Role => &misc::ROLE,
            Kind::Figure => &images::FIGURE,
            Kind::Image => &images::IMAGE,
            Kind::Include => &misc::INCLUDE,
            Kind::ListTable => &tables::LIST_TABLE,
            Kind::Table => &tables::TABLE,
            Kind::Meta => &misc::META,
            Kind::Raw => &misc::RAW,
            Kind::Replace => &misc::REPLACE,
            Kind::Rubric => &body::RUBRIC,
            Kind::SectNum => &parts::SECTNUM,
            Kind::Sidebar => &body::SIDEBAR,
            Kind::TargetNotes => &parts::TARGET_NOTES,
            Kind::TestDirective => &misc::TEST_DIRECTIVE,
            Kind::Title => &misc::TITLE,
            Kind::Topic => &body::TOPIC,
            Kind::Unicode => &misc::UNICODE,
        }
    }
}

/// What the standard directive with the canonical name `name` takes, for
/// [`crate::catalog`]; `None` if there is no such directive.
pub(crate) fn standard_directive(name: &str) -> Option<crate::catalog::DirectiveInfo> {
    let spec = Kind::from_canonical(name)?.spec();
    Some(crate::catalog::DirectiveInfo {
        name: name.to_owned(),
        required_arguments: spec.required,
        optional_arguments: spec.optional,
        options: spec.options.iter().map(|&(n, _)| n.to_owned()).collect(),
        any_options: false,
        content: spec.content,
    })
}

/// Where a directive comes from.
#[derive(Clone, Copy)]
enum Implementation<'e> {
    /// A standard directive.
    Standard(Kind),
    /// A directive the host registered.
    Host(&'e dyn crate::extension::Directive),
}

impl Implementation<'_> {
    /// What the directive takes.
    fn spec(self) -> SpecOf {
        match self {
            Implementation::Standard(kind) => SpecOf::Standard(kind.spec()),
            Implementation::Host(directive) => SpecOf::Host(directive.spec()),
        }
    }
}

/// The spec of a standard or host directive.
enum SpecOf {
    Standard(&'static Spec),
    Host(crate::extension::DirectiveSpec),
}

impl SpecOf {
    fn signature(&self) -> &dyn Signature {
        match self {
            SpecOf::Standard(spec) => *spec,
            SpecOf::Host(spec) => spec,
        }
    }
}

/// docutils' directive pattern, `\.\.[ ]+(simplename)[ ]?::([ ]+|$)`: the
/// directive name and the end of the match, in characters.
pub(super) fn directive_start(line: &str) -> Option<(&str, usize)> {
    let rest = line.strip_prefix("..")?;
    let spaces = rest.bytes().take_while(|&b| b == b' ').count();
    if spaces == 0 {
        return None;
    }
    let rest = rest.get(spaces..)?;
    let name = rest.get(..simplename(rest))?;
    if name.is_empty() {
        return None;
    }
    let after = rest.get(name.len()..)?;
    let (after, space) = match after.strip_prefix(' ') {
        Some(a) if a.starts_with("::") => (a, 1),
        _ => (after, 0),
    };
    let after = after.strip_prefix("::")?;
    let trailing = after.bytes().take_while(|&b| b == b' ').count();
    if trailing == 0 && !after.is_empty() {
        return None;
    }
    let end = 2 + spaces + crate::lines::char_len(name) + space + 2 + trailing;
    Some((name, end))
}

/// `SubstitutionDef`'s `embedded_directive` pattern, `(simplename)::( +|$)`:
/// the directive name and the end of the match, in characters.
pub(super) fn embedded_directive(line: &str) -> Option<(&str, usize)> {
    let name = line.get(..simplename(line))?;
    if name.is_empty() {
        return None;
    }
    let after = line.get(name.len()..)?.strip_prefix("::")?;
    let spaces = after.bytes().take_while(|&b| b == b' ').count();
    if spaces == 0 && !after.is_empty() {
        return None;
    }
    Some((name, crate::lines::char_len(name) + 2 + spaces))
}

impl<'s> Parser<'s, '_> {
    /// `Body.directive`: looks the directive up, then runs it; `end` is the
    /// end of the directive marker in characters. `substitution` is the name
    /// of the substitution definition the directive is embedded in, which
    /// is also the preset of an `alt` option.
    pub(super) fn directive(
        &mut self,
        m: &mut Machine<'s>,
        type_name: &str,
        end: usize,
        substitution: Option<String>,
    ) -> Construct<'s> {
        // `directives.directive()`, which caches what it finds. Directives
        // registered by the host are found first and not translated.
        let normname = type_name.to_lowercase();
        let registered = self.host.extensions.and_then(|e| e.directive(&normname));
        if let Some(directive) = registered {
            let implementation = Implementation::Host(directive);
            return self.run_directive(m, implementation, type_name, end, substitution);
        }
        let alias = self
            .host
            .extensions
            .and_then(|e| e.directive_alias(&normname))
            .and_then(Kind::from_canonical);
        if let Some(kind) = alias {
            let implementation = Implementation::Standard(kind);
            return self.run_directive(m, implementation, type_name, end, substitution);
        }
        let canonical = if let Some(canonical) = self.inline.directives.get(&normname) {
            canonical.clone()
        } else {
            let (canonical, message) =
                canonical_name(self.inline.language, Names::Directives, type_name);
            if let Some(msg) = message {
                let line = self.current_line(m).map(usize::cast_signed);
                if let Some(id) = self.report(m, Level::Info, &msg, line) {
                    self.doc.append_child(m.node, id);
                }
            }
            canonical
        };
        match Kind::from_canonical(&canonical) {
            Some(kind) => {
                self.inline.directives.insert(normname, canonical);
                let implementation = Implementation::Standard(kind);
                self.run_directive(m, implementation, type_name, end, substitution)
            }
            None => match self.host.extensions.and_then(|e| e.fallback_directive()) {
                Some(fallback) => {
                    let implementation = Implementation::Host(fallback);
                    self.run_directive(m, implementation, type_name, end, substitution)
                }
                None => self.unknown_directive(m, type_name),
            },
        }
    }

    /// `Body.unknown_directive`: an error with the directive's text.
    fn unknown_directive(&mut self, m: &mut Machine<'s>, type_name: &str) -> Construct<'s> {
        let lineno = m.abs_line_number();
        let how = Indented {
            strip_indent: false,
            first_indent: Some(0),
            ..Indented::default()
        };
        let (block, _, _, blank_finish) = self.get_indented_with(m, how);
        let lines = self.lines(block);
        let text = join_lines(lines);
        let span = lines_span(lines);
        let msg = format!("Unknown directive type \"{type_name}\".");
        let error = self.report(m, Level::Error, &msg, Some(lineno));
        if let Some(id) = error {
            self.append_literal_text(id, &text, span);
        }
        Construct::Done(error.into_iter().collect(), blank_finish)
    }

    /// `Body.run_directive`: parses the directive block and runs the
    /// directive.
    fn run_directive(
        &mut self,
        m: &mut Machine<'s>,
        implementation: Implementation<'_>,
        type_name: &str,
        end: usize,
        substitution: Option<String>,
    ) -> Construct<'s> {
        let lineno = m.abs_line_number();
        let initial = usize::try_from(m.line_offset).unwrap_or(0);
        let how = Indented {
            strip_top: false,
            first_indent: Some(end),
            ..Indented::default()
        };
        let (indented, _, line_offset, blank_finish) = self.get_indented_with(m, how);
        let last = usize::try_from(m.line_offset + 1).unwrap_or(0);
        let source = self.lines(m.input).get(initial..last).unwrap_or_default();
        let block_text = join_lines(source);
        let span = lines_span(source);
        let presets: Vec<(OptName, OptValue)> = substitution
            .iter()
            .map(|name| (Cow::Borrowed("alt"), OptValue::Str(name.clone())))
            .collect();
        let spec = implementation.spec();
        let parsed =
            self.parse_directive_block(m, indented, line_offset, spec.signature(), presets);
        let (arguments, options, content, content_offset) = match parsed {
            Ok(parts) => parts,
            Err(detail) => {
                let msg = format!("Error in \"{type_name}\" directive:\n{detail}.");
                let error = self.report(m, Level::Error, &msg, Some(lineno));
                if let Some(id) = error {
                    self.append_literal_text(id, &block_text, span);
                }
                return Construct::Done(error.into_iter().collect(), blank_finish);
            }
        };
        let call = Call {
            name: type_name.to_owned(),
            arguments,
            options,
            content,
            content_offset,
            lineno,
            block_text,
            span,
            substitution,
        };
        let blank_finish = blank_finish || self.is_next_line_blank(m);
        let run = match implementation {
            Implementation::Standard(kind) => self.run_kind(m, kind, &call),
            Implementation::Host(directive) => self.host_directive(m, directive, &call),
        };
        match run {
            Ok(Run::Done(nodes)) => Construct::Done(nodes, blank_finish),
            Ok(Run::Nested {
                nodes,
                node,
                content,
                offset,
            }) => {
                let child = Machine::nested(content, offset, node, State::Body);
                Construct::Nested(nodes, child, blank_finish)
            }
            Ok(Run::BlockQuote {
                content,
                offset,
                class,
            }) => Construct::BlockQuote(content, offset, class, blank_finish),
            Ok(Run::Deferred {
                node,
                content,
                offset,
                after,
            }) => self.deferred(node, content, offset, after, blank_finish),
            Ok(Run::Cells { cells, after }) => Construct::Cells(cells, after, blank_finish),
            Ok(Run::Insert(lines)) => {
                if self.insert_input(m, &lines) {
                    // The next line is the blank line before the inserted ones.
                    return Construct::Done(Vec::new(), true);
                }
                // The inclusion does not happen, so it does not end either.
                self.include_log.pop();
                let msg = format!(
                    "\"{type_name}\" directive: including the file would exceed the resource \
                     limits."
                );
                let msg = self.report(m, Level::Warning, &msg, Some(lineno));
                if let Some(id) = msg {
                    self.append_literal_text(id, &call.block_text, call.span);
                }
                Construct::Done(msg.into_iter().collect(), blank_finish)
            }
            Err(error) => {
                let line = Some(lineno);
                let msg = self.report(m, error.level, &error.message, line);
                if let Some(id) = msg {
                    self.append_literal_text(id, &call.block_text, call.span);
                }
                Construct::Done(msg.into_iter().collect(), blank_finish)
            }
        }
    }

    /// A deferred nested parse of `content` into `node`, which `after`
    /// finishes.
    fn deferred(
        &mut self,
        node: NodeId,
        content: Block,
        offset: isize,
        mut after: After,
        blank_finish: bool,
    ) -> Construct<'s> {
        let mut child = Machine::nested(content, offset, node, after.initial_state());
        if let After::Host(host) = &mut after
            && host.sections
        {
            // The content's sections have title styles of their own.
            child.match_titles = true;
            host.surrounding = Some(std::mem::take(&mut self.title_styles));
        }
        Construct::Deferred(child, after, blank_finish)
    }

    /// Runs the implementation of directive `kind`.
    fn run_kind(
        &mut self,
        m: &Machine<'s>,
        kind: Kind,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        match kind {
            Kind::Admonition(node) => self.admonition(m, call, node),
            Kind::GenericAdmonition => self.admonition(m, call, NodeKind::Admonition),
            Kind::BlockQuote(class) => Self::block_quote_directive(call, class),
            Kind::Class => self.class_directive(call),
            Kind::Code => self.code(m, call),
            Kind::Compound => self.compound_or_container(m, call, NodeKind::Compound),
            Kind::Container => self.compound_or_container(m, call, NodeKind::Container),
            Kind::Contents => self.contents(m, call),
            Kind::CsvTable => Ok(self.csv_table(m, call)),
            Kind::Date => self.date(call),
            Kind::Decoration(kind) => self.decoration(call, kind),
            Kind::DefaultRole => Ok(self.default_role_directive(m, call)),
            Kind::Role => self.role_directive(m, call),
            Kind::Figure => self.figure(m, call),
            Kind::Image => self.image(m, call),
            Kind::Include => self.include(m, call),
            Kind::LineBlock => self.line_block_directive(m, call),
            Kind::ListTable => Ok(self.table_directive(m, call, true)),
            Kind::Table => Ok(self.table_directive(m, call, false)),
            Kind::Math => self.math_block(m, call),
            Kind::ParsedLiteral => self.parsed_literal(m, call),
            Kind::Meta => self.meta(call),
            Kind::Raw => self.raw_directive(m, call),
            Kind::Replace => self.replace(call),
            Kind::Rubric => Ok(self.rubric(m, call)),
            Kind::SectNum => Ok(self.sectnum(call)),
            Kind::Sidebar => self.pseudo_section(m, call, NodeKind::Sidebar),
            Kind::TargetNotes => Ok(self.target_notes(call)),
            Kind::TestDirective => Ok(self.test_directive(m, call)),
            Kind::Title => Ok(self.title_directive(call)),
            Kind::Topic => self.pseudo_section(m, call, NodeKind::Topic),
            Kind::Unicode => self.unicode_directive(m, call),
        }
    }

    /// `Body.parse_directive_block`: splits `indented` into arguments,
    /// options and content. `Err` is the detail of docutils' `MarkupError`.
    #[allow(clippy::type_complexity)]
    fn parse_directive_block(
        &mut self,
        m: &Machine<'s>,
        indented: Block,
        mut line_offset: isize,
        spec: &dyn Signature,
        presets: Vec<(OptName, OptValue)>,
    ) -> Result<(Vec<String>, Vec<(OptName, OptValue)>, Block, isize), String> {
        let mut indented = indented;
        if self.lines(indented).first().is_some_and(Line::is_blank) {
            indented = indented.slice(1, indented.len());
            line_offset += 1;
        }
        let trailing = self
            .lines(indented)
            .iter()
            .rev()
            .take_while(|l| l.is_blank())
            .count();
        indented = indented.slice(0, indented.len() - trailing);
        let (required, optional, _) = spec.arguments();
        let takes_arguments = required > 0 || optional > 0;
        let has_options = spec.has_options();
        let (mut arg_block, mut content, mut content_offset, split) =
            if !indented.is_empty() && (takes_arguments || has_options) {
                let i = self
                    .lines(indented)
                    .iter()
                    .position(Line::is_blank)
                    .unwrap_or(indented.len());
                (
                    indented.slice(0, i),
                    indented.slice(i + 1, indented.len()),
                    line_offset + i.cast_signed() + 1,
                    i,
                )
            } else {
                (indented.slice(0, 0), indented, line_offset, 0)
            };
        let mut options = Vec::new();
        if has_options {
            // `parse_directive_options`
            options = presets;
            let fields = self
                .lines(arg_block)
                .iter()
                .position(|l| patterns::field_marker(&l.text).is_some());
            if let Some(i) = fields {
                let opt_block = arg_block.slice(i, arg_block.len());
                arg_block = arg_block.slice(0, i);
                for (name, value) in self.parse_extension_options(m, opt_block, spec)? {
                    options.retain(|(n, _)| *n != name);
                    options.push((name, value));
                }
            }
        }
        if !arg_block.is_empty() && !takes_arguments {
            // The would-be arguments are content, but the options are not.
            content = if arg_block.len() == split {
                indented
            } else {
                let mut lines = self.lines(arg_block).to_vec();
                lines.extend_from_slice(self.lines(indented.slice(split, indented.len())));
                self.add_buffer(lines)
            };
            content_offset = line_offset;
            arg_block = indented.slice(0, 0);
        }
        let blank = self
            .lines(content)
            .iter()
            .take_while(|l| l.is_blank())
            .count();
        content = content.slice(blank, content.len());
        content_offset += blank.cast_signed();
        let arguments = if takes_arguments {
            parse_directive_arguments(spec, &join_lines(self.lines(arg_block)))?
        } else {
            Vec::new()
        };
        if !content.is_empty() && !spec.content() {
            return Err("no content permitted".into());
        }
        Ok((arguments, options, content, content_offset))
    }

    /// `Body.parse_extension_options`: the options in `block`, a field
    /// list. docutils parses it with a nested state machine in state
    /// `ExtensionOptions`, whose field bodies are plain paragraphs; this
    /// does the same directly. `Err` is the detail of the `MarkupError`.
    fn parse_extension_options(
        &mut self,
        m: &Machine<'s>,
        block: Block,
        spec: &dyn Signature,
    ) -> Result<Vec<(OptName, OptValue)>, String> {
        let lines: Vec<Line<'s>> = self.lines(block).to_vec();
        let mut fields: Vec<(String, Vec<Vec<String>>, bool)> = Vec::new();
        let mut blank_finish = true;
        let mut i = 0;
        while let Some(line) = lines.get(i) {
            if line.is_blank() {
                i += 1;
                continue;
            }
            let Some(fm) = patterns::field_marker(&line.text) else {
                // docutils' nested machine stops on the line before.
                let before = i.checked_sub(1).and_then(|b| lines.get(b)).or(lines.last());
                self.doc.set_current_line(before.map(|l| l.offset + 1));
                return Err("invalid option block".into());
            };
            let ind = crate::lines::get_indented(&lines, i, false, true, None, Some(fm.end));
            i += ind.lines.len().max(1);
            blank_finish = ind.blank_finish;
            // The field name is parsed for inline markup, like any field's.
            let span = Span::new(line.start, line.end);
            let (name, has_messages) = match self.doc.new_node(NodeKind::FieldName, span) {
                Some(node) => {
                    let messages =
                        self.inline_text(m, node, fm.name, span, self.source_line(m, None));
                    (self.doc.astext(node), !messages.is_empty())
                }
                None => (fm.name.to_owned(), false),
            };
            // `ExtensionOptions.parse_field_body`: one paragraph per group
            // of non-blank lines.
            let mut paragraphs: Vec<Vec<String>> = Vec::new();
            let mut current: Vec<String> = Vec::new();
            for l in &ind.lines {
                if py_strip(&l.text).is_empty() {
                    if !current.is_empty() {
                        paragraphs.push(std::mem::take(&mut current));
                    }
                } else {
                    current.push(l.text.to_string());
                }
            }
            if !current.is_empty() {
                paragraphs.push(current);
            }
            fields.push((name, paragraphs, has_messages));
        }
        // docutils parses the options with a nested state machine, which ends
        // past its last line, where the current line is unknown.
        self.doc.set_current_line(None);
        // `utils.extract_options`
        let mut list: Vec<(String, Option<String>)> = Vec::new();
        for (name, paragraphs, has_messages) in fields {
            if crate::py::split(&name).count() != 1 {
                return Err("invalid option data: extension option field name may not \
                            contain multiple words"
                    .into());
            }
            let name = name.to_lowercase();
            let data = match (paragraphs.as_slice(), has_messages) {
                ([], false) => None,
                ([paragraph], false) => Some(paragraph.join("\n")),
                _ => {
                    return Err(format!(
                        "invalid option data: extension option field body may contain\n\
                         a single paragraph only (option \"{name}\")"
                    ));
                }
            };
            list.push((name, data));
        }
        // `utils.assemble_option_dict`
        let mut options: Vec<(OptName, OptValue)> = Vec::new();
        for (name, value) in list {
            let Some((key, converted)) = spec.convert_option(&name, value.as_deref()) else {
                return Err(format!("unknown option: \"{name}\""));
            };
            if options.iter().any(|(n, _)| *n == key) {
                return Err(format!("invalid option data: duplicate option \"{name}\""));
            }
            let converted = converted.map_err(|detail| {
                let value = value
                    .as_deref()
                    .map_or_else(|| "None".into(), crate::py::repr);
                format!("invalid option value: (option: \"{name}\"; value: {value})\n{detail}")
            })?;
            options.push((key, converted));
        }
        if blank_finish {
            Ok(options)
        } else {
            Err("option data incompletely parsed".into())
        }
    }

    /// docutils' `state_machine.is_next_line_blank()`: whether the line after
    /// the current one is blank or missing.
    pub(super) fn is_next_line_blank(&self, m: &Machine<'s>) -> bool {
        let next = usize::try_from(m.line_offset + 1).unwrap_or(usize::MAX);
        self.lines(m.input).get(next).is_none_or(Line::is_blank)
    }

    /// Appends a literal block with `text` (the source of a construct) to a
    /// system message.
    fn append_literal_text(&mut self, msg: NodeId, text: &str, span: Span) {
        if let Some(id) = self.text_element(NodeKind::LiteralBlock, text, span) {
            self.doc.append_child(msg, id);
        }
    }

    /// `Directive.add_name`: registers the `name` option as an explicit
    /// target of `node`.
    pub(super) fn add_name(&mut self, m: &Machine<'s>, node: NodeId, call: &Call) {
        if let Some(OptValue::Str(name)) = call.option("name") {
            let name = fully_normalize_name(name);
            self.doc.list_attr_mut(node, "names").push(name);
            // Messages about a node without a line get the current line.
            let fallback = self.source_line(m, None);
            self.doc.note_explicit_target(node, Some(node), fallback);
        }
    }
}

/// `Body.parse_directive_arguments`. `Err` is the detail of the
/// `MarkupError`.
fn parse_directive_arguments(spec: &dyn Signature, arg_text: &str) -> Result<Vec<String>, String> {
    let (required, optional, final_whitespace) = spec.arguments();
    let count = crate::py::split(arg_text).count();
    if count < required {
        return Err(format!("{required} argument(s) required, {count} supplied"));
    }
    if count > required + optional {
        if !final_whitespace {
            return Err(format!(
                "maximum {} argument(s) allowed, {count} supplied",
                required + optional
            ));
        }
        let parts = crate::py::split_max(arg_text, (required + optional).saturating_sub(1));
        return Ok(parts.into_iter().map(String::from).collect());
    }
    Ok(crate::py::split(arg_text).map(String::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directive_marker() {
        assert_eq!(directive_start(".. note::"), Some(("note", 9)));
        assert_eq!(directive_start("..  note :: x"), Some(("note", 12)));
        assert_eq!(
            directive_start(".. py:function:: f()"),
            Some(("py:function", 17))
        );
        assert_eq!(directive_start(".. note::x"), None);
        assert_eq!(directive_start(".. note:"), None);
        assert_eq!(directive_start(".. note  ::"), None);
        assert_eq!(directive_start("..note::"), None);
    }

    #[test]
    fn arguments() {
        let spec = Spec {
            required: 1,
            optional: 1,
            final_whitespace: true,
            options: &[],
            content: false,
        };
        assert_eq!(
            parse_directive_arguments(&spec, "a b\nc d"),
            Ok(vec!["a".into(), "b\nc d".into()])
        );
        assert_eq!(
            parse_directive_arguments(&spec, ""),
            Err("1 argument(s) required, 0 supplied".into())
        );
        let spec = Spec {
            final_whitespace: false,
            ..spec
        };
        assert_eq!(
            parse_directive_arguments(&spec, "a b c"),
            Err("maximum 2 argument(s) allowed, 3 supplied".into())
        );
    }
}
