// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `Body` state: the first line of a block.

use super::explicit::Ctx;
use super::{Block, Machine, Outcome, Parser, Resume, State, join_lines, lines_span};
use crate::lines::{Line, indentation, py_lstrip, trim_left};
use crate::tree::{NodeId, NodeKind};

/// What happens after the last block quote of `Body.block_quote`.
#[derive(Debug, Clone, Copy)]
pub(super) enum QuoteDone {
    /// After `Body.indent` (and the option list fallback): warn if the
    /// indented block did not end with a blank line, naming `name`.
    Warn {
        blank_finish: bool,
        name: &'static str,
    },
    /// After a block quote directive (`epigraph`, ...): add `class` to the
    /// block quotes, then continue after the directive.
    Directive {
        class: &'static str,
        blank_finish: bool,
        ctx: Ctx,
    },
}

/// `Body.block_quote`'s loop state between the nested parses of consecutive
/// block quotes (separated by attributions).
pub(super) struct BlockQuoteLoop<'s> {
    /// The block quote whose content was just parsed.
    quote: NodeId,
    /// Its attribution lines and their absolute offset.
    attribution: Option<(Vec<Line<'s>>, isize)>,
    /// Indented lines after the attribution, still to be parsed.
    rest: Option<Block>,
    /// Absolute offset of `rest`.
    rest_offset: isize,
    /// What happens after the last block quote.
    done: QuoteDone,
    /// The block quotes and messages so far; docutils appends them to the
    /// parent only after the last block quote.
    elements: Vec<NodeId>,
}

impl<'s> Parser<'s, '_> {
    /// `Body.indent`: a block quote.
    pub(super) fn body_indent(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let (block, _, offset, blank_finish) = self.get_indented(m, false, None, None);
        let done = QuoteDone::Warn {
            blank_finish,
            name: "Block quote",
        };
        self.block_quote_next(m, Some(block), offset, done, Vec::new())
    }

    /// One iteration of `Body.block_quote`: starts the next block quote of
    /// `indented`, or finishes when there is none.
    pub(super) fn block_quote_next(
        &mut self,
        m: &mut Machine<'s>,
        indented: Option<Block>,
        line_offset: isize,
        done: QuoteDone,
        mut elements: Vec<NodeId>,
    ) -> Outcome<'s> {
        let Some(indented) = indented.filter(|b| !b.is_empty()) else {
            return self.block_quotes_done(m, done, elements);
        };
        let span = lines_span(self.lines(indented));
        let Some(quote) = self.doc.new_node(NodeKind::BlockQuote, span) else {
            return Outcome::Eof;
        };
        elements.push(quote);
        let split = self.split_attribution(indented, line_offset);
        let child = Machine::nested(split.content, line_offset, quote, State::Body);
        Outcome::Push(
            child,
            Resume::BlockQuote(BlockQuoteLoop {
                quote,
                attribution: split.attribution,
                rest: split.rest,
                rest_offset: split.rest_offset,
                done,
                elements,
            }),
        )
    }

    /// Continues `Body.block_quote` after a block quote's content was parsed.
    pub(super) fn block_quote_resume(
        &mut self,
        m: &mut Machine<'s>,
        mut st: BlockQuoteLoop<'s>,
    ) -> Outcome<'s> {
        if let Some((lines, offset)) = st.attribution {
            // `Body.parse_attribution`
            let text = join_lines(&lines);
            let text = text.trim_end_matches(crate::lines::py_isspace);
            let span = lines_span(&lines);
            if let Some(node) = self.doc.new_node(NodeKind::Attribution, span) {
                let line = self.source_line(m, Some(offset + 1));
                let messages = self.inline_lines(m, node, text.into(), &lines, span, line);
                self.doc.set_line(node, self.sm_line(m, offset + 1));
                self.doc.append_child(st.quote, node);
                st.elements.extend(messages);
            }
        }
        let mut rest = st.rest;
        let mut offset = st.rest_offset;
        if let Some(block) = rest {
            let blanks = self
                .lines(block)
                .iter()
                .take_while(|l| l.text.is_empty())
                .count();
            rest = Some(block.slice(blanks, block.len()));
            offset += blanks.cast_signed();
        }
        self.block_quote_next(m, rest, offset, st.done, st.elements)
    }

    /// Appends the block quotes and messages of `Body.block_quote` and
    /// continues.
    fn block_quotes_done(
        &mut self,
        m: &mut Machine<'s>,
        done: QuoteDone,
        elements: Vec<NodeId>,
    ) -> Outcome<'s> {
        if let QuoteDone::Directive { class, .. } = done {
            for &id in &elements {
                if self
                    .doc
                    .get(id)
                    .is_some_and(|n| n.kind() == NodeKind::BlockQuote)
                {
                    self.doc.list_attr_mut(id, "classes").push(class.to_owned());
                }
            }
        }
        for id in elements {
            self.doc.append_child(m.node, id);
        }
        match done {
            QuoteDone::Warn { blank_finish, name } => {
                if !blank_finish {
                    self.unindent_warning(m, name);
                }
                Outcome::Next(m.state)
            }
            QuoteDone::Directive {
                blank_finish, ctx, ..
            } => Self::construct_done(m, blank_finish, ctx),
        }
    }

    /// `Body.split_attribution`: splits an attribution (a line starting with
    /// "--", "---" or an em dash after a blank line, plus consistently
    /// indented continuation lines) off the block quote content.
    fn split_attribution(&self, indented: Block, line_offset: isize) -> AttributionSplit<'s> {
        let lines = self.lines(indented);
        let mut blank: Option<usize> = None;
        let mut nonblank_seen = false;
        for (i, line) in lines.iter().enumerate() {
            if line.is_blank() {
                blank = Some(i);
                continue;
            }
            if nonblank_seen
                && blank.is_some_and(|b| b + 1 == i)
                && let Some(marker_end) = attribution_marker(&line.text)
                && let Some((end, indent)) = check_attribution(lines, i)
            {
                let mut a_lines: Vec<Line<'s>> = lines.get(i..end).unwrap_or_default().to_vec();
                trim_left(a_lines.get_mut(..1).unwrap_or_default(), marker_end, 0);
                trim_left(&mut a_lines, indent, 1);
                return AttributionSplit {
                    content: indented.slice(0, i),
                    attribution: Some((a_lines, line_offset + i.cast_signed())),
                    rest: Some(indented.slice(end, indented.len())),
                    rest_offset: line_offset + end.cast_signed(),
                };
            }
            nonblank_seen = true;
        }
        AttributionSplit {
            content: indented,
            attribution: None,
            rest: None,
            rest_offset: line_offset,
        }
    }
}

struct AttributionSplit<'s> {
    content: Block,
    attribution: Option<(Vec<Line<'s>>, isize)>,
    rest: Option<Block>,
    rest_offset: isize,
}

/// docutils' `attribution_pattern`, `(---?(?!-)|—) *(?=[^ \n])`:
/// returns the length in characters of the dash and spaces.
fn attribution_marker(line: &str) -> Option<usize> {
    let dash = if line.starts_with("---") {
        3
    } else if line.starts_with("--") {
        2
    } else if line.starts_with('\u{2014}') {
        1
    } else {
        return None;
    };
    if dash != 1 && line.chars().nth(dash) == Some('-') {
        return None; // more than three dashes
    }
    let spaces = line.chars().skip(dash).take_while(|&c| c == ' ').count();
    // Something other than a space or newline must follow.
    let next = line.chars().nth(dash + spaces);
    next.filter(|&c| c != ' ' && c != '\n')?;
    Some(dash + spaces)
}

/// `Body.check_attribution`: the end index of the attribution starting at
/// `start` and its continuation indent, or `None` if the indentation of the
/// continuation lines is inconsistent.
fn check_attribution(lines: &[Line<'_>], start: usize) -> Option<(usize, usize)> {
    let mut indent: Option<usize> = None;
    let mut end = lines.len();
    for (i, line) in lines.iter().enumerate().skip(start + 1) {
        if line.is_blank() {
            end = i;
            break;
        }
        let line_indent = indentation(&line.text, py_lstrip(&line.text));
        match indent {
            None => indent = Some(line_indent),
            Some(n) if n != line_indent => return None,
            Some(_) => {}
        }
    }
    Some((end, indent.unwrap_or(0)))
}
