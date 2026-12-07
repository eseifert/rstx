// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives the host registers ([`crate::extension`]): their specs, and
//! running them with a [`DirectiveContext`].

use std::borrow::Cow;

use super::super::section::TitleStyle;
use super::files::ReadError;
use super::options::{Conv, OptValue, choice};
use super::{After, Call, DirectiveError, OptName, Run, Signature};
use crate::block::{Machine, Parser, lines_span};
use crate::diagnostics::Level;
use crate::extension::{
    Builder, Data, Directive, DirectiveContext, DirectiveSpec, Finish, FinishContext, Ops,
    OptionKind, OptionValue, ReadFileError,
};
use crate::tree::{Document, NodeId};

impl Signature for DirectiveSpec {
    fn arguments(&self) -> (usize, usize, bool) {
        (self.required, self.optional, self.final_whitespace)
    }

    fn content(&self) -> bool {
        self.content
    }

    fn has_options(&self) -> bool {
        self.any_options || !self.options.is_empty()
    }

    fn convert_option(
        &self,
        name: &str,
        value: Option<&str>,
    ) -> Option<(OptName, Result<OptValue, String>)> {
        let Some((key, kind)) = self.options.iter().find(|(n, _)| n == name) else {
            return self
                .any_options
                .then(|| (Cow::Owned(name.to_owned()), Conv::Unchanged.convert(value)));
        };
        let conv = match kind {
            OptionKind::Flag => Conv::Flag,
            OptionKind::Unchanged => Conv::Unchanged,
            OptionKind::UnchangedRequired => Conv::UnchangedRequired,
            OptionKind::Class => Conv::Class,
            OptionKind::Path => Conv::Path,
            OptionKind::Uri => Conv::Uri,
            OptionKind::Int => Conv::Int,
            OptionKind::NonnegativeInt => Conv::NonnegativeInt,
            OptionKind::PositiveInt => Conv::PositiveInt,
            OptionKind::OptionalNonnegativeInt => Conv::OptionalNonnegativeInt,
            OptionKind::LengthOrUnitless => Conv::LengthOrUnitless,
            OptionKind::LengthOrPercentageOrUnitless => Conv::LengthOrPercentageOrUnitless,
            OptionKind::Percentage => Conv::Percentage,
            OptionKind::Encoding => Conv::Encoding,
            OptionKind::Choice(values) => {
                let values: Vec<&str> = values.iter().map(String::as_str).collect();
                return Some((Cow::Owned(key.clone()), choice(value, &values)));
            }
        };
        Some((Cow::Owned(key.clone()), conv.convert(value)))
    }
}

/// What a host directive does after the parses of its content.
pub(in crate::block) struct HostAfter {
    /// Its nodes.
    nodes: Vec<NodeId>,
    build: Builder,
    finish: Option<Finish>,
    /// Whether the content is parsed with section titles.
    pub(in crate::block) sections: bool,
    /// The document's title styles, while the content is parsed with its
    /// own.
    pub(in crate::block) surrounding: Option<Vec<TitleStyle>>,
}

/// What a [`DirectiveContext`] asks of the parser, for one directive.
struct Bridge<'p, 's, 'd> {
    parser: &'p mut Parser<'s, 'd>,
    m: &'p Machine<'s>,
    call: &'p Call,
    line: Option<usize>,
}

impl Ops for Bridge<'_, '_, '_> {
    fn doc(&self) -> &Document {
        self.parser.doc
    }

    fn doc_mut(&mut self) -> &mut Document {
        self.parser.doc
    }

    fn parse_inline(&mut self, parent: NodeId, text: &str) -> Vec<NodeId> {
        self.parser
            .inline_text(self.m, parent, text, self.call.span, self.line)
    }

    fn system_message(&mut self, level: Level, message: &str) -> Option<NodeId> {
        self.parser
            .report(self.m, level, message, Some(self.call.lineno))
    }

    fn content_diagnostic(&mut self, level: Level, message: &str, index: usize) {
        let lineno = self.call.content_offset + index.cast_signed() + 1;
        let line = self.parser.source_line(self.m, Some(lineno));
        let span = self.parser.line_span(line);
        self.parser.doc.diagnostic(level, message, line, span);
    }

    fn content_system_message(
        &mut self,
        level: Level,
        message: &str,
        index: usize,
    ) -> Option<NodeId> {
        let lineno = self.call.content_offset + index.cast_signed() + 1;
        self.parser.report(self.m, level, message, Some(lineno))
    }

    fn add_name(&mut self, node: NodeId) {
        self.parser.add_name(self.m, node, self.call);
    }

    fn note_explicit_target(&mut self, node: NodeId) {
        let fallback = self.parser.source_line(self.m, None);
        self.parser
            .doc
            .note_explicit_target(node, Some(node), fallback);
    }

    fn diagnostic(&mut self, level: Level, message: &str) {
        let line = self.parser.source_line(self.m, Some(self.call.lineno));
        self.parser
            .doc
            .diagnostic(level, message, line, self.call.span);
    }

    fn data(&mut self) -> &mut Data {
        self.parser.data
    }

    fn file_path(&self, path: &str) -> String {
        self.parser.file_path(self.m, path)
    }

    fn read_file(&mut self, path: &str, encoding: &str) -> Result<String, ReadFileError> {
        if !self.parser.opts.file_insertion_enabled {
            return Err(ReadFileError::Disabled);
        }
        let (_, result) = self
            .parser
            .read_file_as(self.m, &self.call.name, path, encoding);
        result.map_err(|error| match error {
            ReadError::File(error) => ReadFileError::File(error),
            ReadError::Decode(message) => ReadFileError::Decode(message),
            ReadError::TooLarge => ReadFileError::TooLarge,
        })
    }
}

impl<'s> Parser<'s, '_> {
    /// Runs a directive the host registered.
    pub(super) fn host_directive(
        &mut self,
        m: &Machine<'s>,
        directive: &dyn Directive,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        let options: Vec<(String, OptionValue)> = call
            .options
            .iter()
            .filter_map(|(name, value)| {
                let value = match value {
                    OptValue::None => OptionValue::None,
                    OptValue::Str(s) => OptionValue::Str(s.clone()),
                    OptValue::List(items) => OptionValue::List(items.clone()),
                    OptValue::Int(n) => OptionValue::Int(*n),
                    // No option kind of the extension API makes these.
                    OptValue::IntList(_) => return None,
                };
                Some((name.to_string(), value))
            })
            .collect();
        let lines = self.lines(call.content);
        let content: Vec<String> = lines.iter().map(|l| l.text.to_string()).collect();
        let content_span = lines_span(lines);
        let line = self.source_line(m, Some(call.lineno));
        let build = Builder {
            first_new: self.doc.len(),
            max_depth: self.opts.limits.max_nesting_depth as usize,
            span: call.span,
            line,
        };
        let mut bridge = Bridge {
            parser: self,
            m,
            call,
            line,
        };
        let mut cx = DirectiveContext {
            ops: &mut bridge,
            name: &call.name,
            arguments: &call.arguments,
            options: &options,
            content: &content,
            content_span,
            substitution: call.substitution.as_deref(),
            build,
            parses: Vec::new(),
            finish: None,
        };
        let result = directive.run(&mut cx);
        let parses = std::mem::take(&mut cx.parses);
        let finish = cx.finish.take();
        let nodes = result.map_err(|error| DirectiveError {
            level: error.level,
            message: error.message,
        })?;
        let nodes = build.outputs(self.doc, nodes);
        let mut after = HostAfter {
            nodes,
            build,
            finish,
            sections: false,
            surrounding: None,
        };
        if let [parse] = parses.as_slice()
            && parse.whole
        {
            let (node, content, offset) = (parse.node, call.content, call.content_offset);
            after.sections = parse.sections;
            if after.finish.is_none() && !after.sections {
                return Ok(Run::Nested {
                    nodes: after.nodes,
                    node,
                    content,
                    offset,
                });
            }
            return Ok(Run::Deferred {
                node,
                content,
                offset,
                after: After::Host(Box::new(after)),
            });
        }
        if parses.is_empty() {
            return Ok(Run::Done(self.finish_host_directive(m, after)));
        }
        let cells = parses
            .into_iter()
            .map(|parse| {
                let (start, end) = (parse.lines.start, parse.lines.end);
                let block = if parse.dedent == 0 {
                    call.content.slice(start, end)
                } else {
                    let lines = self.lines(call.content.slice(start, end));
                    let lines = lines.iter().map(|l| l.skip_chars(parse.dedent)).collect();
                    self.add_buffer(lines)
                };
                (parse.node, block, call.content_offset + start.cast_signed())
            })
            .collect();
        Ok(Run::Cells {
            cells,
            after: After::Host(Box::new(after)),
        })
    }

    /// Runs what a host directive does after its parses, and returns its
    /// nodes.
    pub(in crate::block) fn finish_host_directive(
        &mut self,
        m: &Machine<'s>,
        after: HostAfter,
    ) -> Vec<NodeId> {
        let HostAfter {
            nodes,
            build,
            finish,
            surrounding,
            ..
        } = after;
        let (mut discarded, mut unwrapped) = (Vec::new(), Vec::new());
        if let Some(finish) = finish {
            let mut fx = FinishContext {
                doc: self.doc,
                data: self.data,
                build,
                discarded: Vec::new(),
                unwrapped: Vec::new(),
            };
            finish(&mut fx);
            (discarded, unwrapped) = (fx.discarded, fx.unwrapped);
        }
        let mut placed = Vec::new();
        for node in nodes.into_iter().filter(|n| !discarded.contains(n)) {
            if !unwrapped.contains(&node) {
                placed.push(node);
                continue;
            }
            let children: Vec<NodeId> = self.doc.children(node).collect();
            for child in children {
                self.doc.detach(child);
                placed.push(child);
            }
        }
        let nodes = placed;
        let nodes = build.outputs(self.doc, nodes);
        let Some(surrounding) = surrounding else {
            return nodes;
        };
        let nested = std::mem::replace(&mut self.title_styles, surrounding);
        // Sphinx's `Only.run`: the nodes go where sections of the content's
        // first title style are.
        let Some(level) = nested
            .first()
            .and_then(|first| self.title_styles.iter().position(|s| s == first))
        else {
            return nodes;
        };
        let mut depth: isize = -2;
        let mut ancestor = Some(m.node);
        while let Some(id) = ancestor {
            depth += 1;
            ancestor = self.doc.get(id).and_then(crate::tree::Node::parent);
        }
        let mut parent = m.node;
        for _ in 0..(depth - level.cast_signed() + 1).max(0) {
            if let Some(up) = self.doc.get(parent).and_then(crate::tree::Node::parent) {
                parent = up;
            }
        }
        for node in nodes {
            self.doc.append_child(parent, node);
        }
        Vec::new()
    }
}
