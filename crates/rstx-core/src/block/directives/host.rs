// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives the host registers ([`crate::extension`]): their specs, and
//! running them with a [`DirectiveContext`].

use std::borrow::Cow;

use super::options::{Conv, OptValue, choice};
use super::{Call, DirectiveError, OptName, Run, Signature};
use crate::block::{Machine, Parser, lines_span};
use crate::diagnostics::Level;
use crate::extension::{Directive, DirectiveContext, DirectiveSpec, Ops, OptionKind, OptionValue};
use crate::tree::{Document, NodeId};

impl Signature for DirectiveSpec {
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
        let (key, kind) = self.options.iter().find(|(n, _)| n == name)?;
        let conv = match kind {
            OptionKind::Flag => Conv::Flag,
            OptionKind::Unchanged => Conv::Unchanged,
            OptionKind::UnchangedRequired => Conv::UnchangedRequired,
            OptionKind::Class => Conv::Class,
            OptionKind::Path => Conv::Path,
            OptionKind::Uri => Conv::Uri,
            OptionKind::Int => Conv::Int,
            OptionKind::NonnegativeInt => Conv::NonnegativeInt,
            OptionKind::LengthOrUnitless => Conv::LengthOrUnitless,
            OptionKind::LengthOrPercentageOrUnitless => Conv::LengthOrPercentageOrUnitless,
            OptionKind::Percentage => Conv::Percentage,
            OptionKind::Choice(values) => {
                let values: Vec<&str> = values.iter().map(String::as_str).collect();
                return Some((Cow::Owned(key.clone()), choice(value, &values)));
            }
        };
        Some((Cow::Owned(key.clone()), conv.convert(value)))
    }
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

    fn add_name(&mut self, node: NodeId) {
        self.parser.add_name(self.m, node, self.call);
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
        let first_new = self.doc.len();
        let max_depth = self.opts.limits.max_nesting_depth as usize;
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
            line,
            span: call.span,
            content_span,
            substitution: call.substitution.as_deref(),
            first_new,
            max_depth,
            content_into: None,
        };
        let result = directive.run(&mut cx);
        let content_into = cx.content_into;
        let nodes = result.map_err(|error| DirectiveError {
            level: error.level,
            message: error.message,
        })?;
        // Only new nodes without a parent, each once.
        let mut seen = std::collections::HashSet::new();
        let nodes: Vec<NodeId> = nodes
            .into_iter()
            .filter(|&id| {
                id.index() >= first_new
                    && self.doc.get(id).is_some_and(|n| n.parent().is_none())
                    && seen.insert(id)
            })
            .collect();
        Ok(match content_into {
            Some(node) => Run::Nested {
                nodes,
                node,
                content: call.content,
                offset: call.content_offset,
            },
            None => Run::Done(nodes),
        })
    }
}
