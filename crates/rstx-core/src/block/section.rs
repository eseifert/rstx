// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Section titles and transitions: `Body.line`, `Text.underline`, the `Line`
//! state (the line after an overline) and `RSTState.check_subsection` /
//! `new_subsection`.
//!
//! Like docutils 0.23, sections are not parsed by nested state machines: a
//! new section only changes the machine's current node.

use std::fmt;

use super::{Machine, Outcome, Parser, State, Trans, is_line_marker};
use crate::diagnostics::Level;
use crate::lines::{Line, char_len, py_strip};
use crate::names::fully_normalize_name;
use crate::tree::{AttrValue, NodeId, NodeKind, Span};
use crate::unicode::column_width;

/// A section title adornment style: underline only, or over- and underline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TitleStyle {
    over: Option<char>,
    under: char,
}

impl fmt::Display for TitleStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.over {
            Some(over) => write!(f, "{over}/{}", self.under),
            None => write!(f, "{}", self.under),
        }
    }
}

impl<'s> Parser<'s, '_> {
    /// `Body.line`: a section title overline or a transition marker.
    pub(super) fn body_line(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        if m.match_titles {
            m.context = vec![line.clone()];
            return Outcome::Next(State::Line);
        }
        let marker = py_strip(&line.text);
        if marker == "::" {
            return Outcome::TransitionCorrection(Trans::Text);
        }
        let lineno = Some(m.abs_line_number());
        if char_len(marker) < 4 {
            let msg = "Unexpected possible title overline or transition.\n\
                       Treating it as ordinary text because it's so short.";
            if let Some(id) = self.report(m, Level::Info, msg, lineno) {
                self.doc.append_child(m.node, id);
            }
            return Outcome::TransitionCorrection(Trans::Text);
        }
        if let Some(id) = self.report(
            m,
            Level::Error,
            "Unexpected section title or transition.",
            lineno,
        ) {
            self.append_literal(id, &line.text);
            self.doc.append_child(m.node, id);
        }
        Outcome::Next(m.state)
    }

    /// `Text.underline`: a section title with an underline only.
    pub(super) fn text_underline(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let lineno = m.abs_line_number();
        let Some(first) = m.context.first().cloned() else {
            return Outcome::Next(State::Body);
        };
        let title = first.text.trim_end_matches(crate::lines::py_isspace);
        let underline = line.text.trim_end_matches(crate::lines::py_isspace);
        let source = format!("{title}\n{underline}");
        let blocktext = format!("{}\n{}", first.text, line.text);
        let mut messages = Vec::new();
        if column_width(title) > char_len(underline) {
            if char_len(underline) < 4 {
                if m.match_titles {
                    let msg = "Possible title underline, too short for the title.\n\
                               Treating it as ordinary text because it's so short.";
                    if let Some(id) = self.report(m, Level::Info, msg, Some(lineno)) {
                        self.doc.append_child(m.node, id);
                    }
                }
                return Outcome::TransitionCorrection(Trans::Text);
            }
            if let Some(id) = self.report(
                m,
                Level::Warning,
                "Title underline too short.",
                Some(lineno),
            ) {
                self.append_literal(id, &blocktext);
                messages.push(id);
            }
        }
        if !m.match_titles {
            // docutils passes the current line's source line directly.
            let srcline = self.machine_line(m);
            for id in messages {
                self.doc.append_child(m.node, id);
            }
            let msg =
                srcline.and_then(|l| self.report_at(Level::Error, "Unexpected section title.", l));
            if let Some(id) = msg {
                self.append_literal(id, &blocktext);
                self.doc.append_child(m.node, id);
            }
            return Outcome::Next(State::Body);
        }
        let style = TitleStyle {
            over: None,
            under: underline.chars().next().unwrap_or(' '),
        };
        m.context.clear();
        let span = Span::new(first.start, line.end);
        let title = title.to_owned();
        self.section(m, &title, &source, style, lineno - 1, messages, span);
        Outcome::Next(State::Body)
    }

    /// The transitions of the `Line` state (after an overline).
    pub(super) fn line_transition(
        &mut self,
        m: &mut Machine<'s>,
        t: Trans,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        match t {
            Trans::Blank => self.line_blank(m),
            Trans::Underline => self.line_underline(m, line),
            _ => self.line_text(m, line),
        }
    }

    /// `Line.blank`: a transition marker.
    fn line_blank(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let srcline = self.machine_line(m);
        let Some(marker) = m.context.first().cloned() else {
            return Outcome::Next(State::Body);
        };
        if char_len(py_strip(&marker.text)) < 4 {
            return state_correction(m, 1);
        }
        self.transition(m, &marker, srcline);
        Outcome::Next(State::Body)
    }

    /// `Line.eof`: a transition marker at the end of the input.
    pub(super) fn line_eof(&mut self, m: &mut Machine<'s>) -> Outcome<'s> {
        let Some(marker) = m.context.first().cloned() else {
            return Outcome::Next(m.state);
        };
        if char_len(py_strip(&marker.text)) < 4 {
            return state_correction(m, 1);
        }
        let srcline = self.machine_line(m);
        self.transition(m, &marker, srcline);
        Outcome::Next(m.state)
    }

    fn transition(&mut self, m: &Machine<'s>, marker: &Line<'s>, srcline: Option<usize>) {
        let span = Span::new(marker.start, marker.end);
        if let Some(id) = self.doc.new_node(NodeKind::Transition, span) {
            self.doc.set_line(id, srcline.map(|l| l - 1));
            self.doc.append_child(m.node, id);
        }
    }

    /// `Line.text` (and `Line.indent`): a title with over- and underline.
    #[allow(clippy::similar_names)] // overline/underline, as in docutils
    fn line_text(&mut self, m: &mut Machine<'s>, title_line: &Line<'s>) -> Outcome<'s> {
        let lineno = m.abs_line_number() - 1;
        let Some(over_line) = m.context.first().cloned() else {
            return Outcome::Next(State::Body);
        };
        let overline_raw = &*over_line.text;
        let title_raw = &*title_line.text;
        let under_line = if self.next_line(m, 1) {
            self.line(m)
        } else {
            if is_short(overline_raw) {
                return self.short_overline(m, lineno, 2);
            }
            let blocktext = format!("{overline_raw}\n{title_raw}");
            self.section_error(m, "Incomplete section title.", &blocktext, lineno);
            return Outcome::Next(State::Body);
        };
        let underline_raw = under_line.as_ref().map_or("", |l| &*l.text);
        let source = format!("{overline_raw}\n{title_raw}\n{underline_raw}");
        let overline = overline_raw.trim_end_matches(crate::lines::py_isspace);
        let underline = underline_raw.trim_end_matches(crate::lines::py_isspace);
        if !is_line_marker(underline) {
            if is_short(overline) {
                return self.short_overline(m, lineno, 2);
            }
            let msg = "Missing matching underline for section title overline.";
            self.section_error(m, msg, &source, lineno);
            return Outcome::Next(State::Body);
        }
        if overline != underline {
            if is_short(overline) {
                return self.short_overline(m, lineno, 2);
            }
            self.section_error(m, "Title overline & underline mismatch.", &source, lineno);
            return Outcome::Next(State::Body);
        }
        let title = title_raw.trim_end_matches(crate::lines::py_isspace);
        let mut messages = Vec::new();
        if column_width(title) > char_len(overline) {
            if is_short(overline) {
                return self.short_overline(m, lineno, 2);
            }
            if let Some(id) =
                self.report(m, Level::Warning, "Title overline too short.", Some(lineno))
            {
                self.append_literal(id, &source);
                messages.push(id);
            }
        }
        let style = TitleStyle {
            over: overline.chars().next(),
            under: underline.chars().next().unwrap_or(' '),
        };
        let end = under_line.as_ref().map_or(title_line.end, |l| l.end);
        let span = Span::new(over_line.start, end);
        let title = title
            .trim_start_matches(crate::lines::py_isspace)
            .to_owned();
        self.section(m, &title, &source, style, lineno + 1, messages, span);
        Outcome::Next(State::Body)
    }

    /// `Line.underline`: two adornment lines in a row.
    fn line_underline(&mut self, m: &mut Machine<'s>, line: &Line<'s>) -> Outcome<'s> {
        let Some(overline) = m.context.first().cloned() else {
            return Outcome::Next(State::Body);
        };
        let lineno = m.abs_line_number() - 1;
        if is_short(&overline.text) {
            return self.short_overline(m, lineno, 1);
        }
        let blocktext = format!("{}\n{}", overline.text, line.text);
        self.section_error(
            m,
            "Invalid section title or transition marker.",
            &blocktext,
            lineno,
        );
        Outcome::Next(State::Body)
    }

    /// `Line.short_overline`: the overline is too short to be one; reparse it
    /// as text.
    fn short_overline(&mut self, m: &mut Machine<'s>, lineno: isize, lines: isize) -> Outcome<'s> {
        let msg = "Possible incomplete section title.\n\
                   Treating the overline as ordinary text because it's so short.";
        if let Some(id) = self.report(m, Level::Info, msg, Some(lineno)) {
            self.doc.append_child(m.node, id);
        }
        state_correction(m, lines)
    }

    /// An error with a literal block of the source, appended to `m`'s node.
    fn section_error(&mut self, m: &Machine<'s>, message: &str, source: &str, lineno: isize) {
        if let Some(id) = self.report(m, Level::Error, message, Some(lineno)) {
            self.append_literal(id, source);
            self.doc.append_child(m.node, id);
        }
    }

    /// `RSTState.section`: checks the title style and starts a new section.
    #[allow(clippy::too_many_arguments)]
    fn section(
        &mut self,
        m: &mut Machine<'s>,
        title: &str,
        source: &str,
        style: TitleStyle,
        lineno: isize,
        messages: Vec<NodeId>,
        span: Span,
    ) {
        if self.check_subsection(m, source, style, lineno) {
            self.new_subsection(m, title, lineno, messages, span);
        }
    }

    /// `RSTState.check_subsection`: whether a title of `style` may start a
    /// section here; moves `m` to the new section's parent.
    fn check_subsection(
        &mut self,
        m: &mut Machine<'s>,
        source: &str,
        style: TitleStyle,
        lineno: isize,
    ) -> bool {
        let parents = self.section_hierarchy(m.node);
        let oldlevel = parents.len();
        let newlevel = self
            .title_styles
            .iter()
            .position(|&s| s == style)
            .map_or(self.title_styles.len() + 1, |i| i + 1);
        if newlevel > oldlevel + 1 {
            let styles: Vec<String> = self.title_styles.iter().map(ToString::to_string).collect();
            let msg =
                format!("Inconsistent title style: skip from level {oldlevel} to {newlevel}.");
            if let Some(id) = self.report(m, Level::Error, &msg, Some(lineno)) {
                self.append_literal(id, source);
                let text = format!("Established title styles: {}", styles.join(" "));
                if let Some(p) = self.doc.append(id, NodeKind::Paragraph, Span::default()) {
                    let _ = self.doc.append_text(p, text, Span::default());
                }
                self.doc.append_child(m.node, id);
            }
            return false;
        }
        if newlevel <= oldlevel {
            // The new section is a sibling or further up the hierarchy.
            let ancestor = parents.get(newlevel - 1).copied();
            if let Some(parent) = ancestor.and_then(|s| self.doc.get(s)?.parent()) {
                m.node = parent;
            }
        }
        if newlevel > self.title_styles.len() {
            self.title_styles.push(style);
        }
        true
    }

    /// `RSTState.new_subsection`: appends a section and makes it current.
    fn new_subsection(
        &mut self,
        m: &mut Machine<'s>,
        title: &str,
        lineno: isize,
        messages: Vec<NodeId>,
        span: Span,
    ) {
        let Some(section) = self.doc.new_node(NodeKind::Section, span) else {
            return;
        };
        // docutils' setup_child gives the section the current line.
        let current = self.current_line(m);
        self.doc.set_line(section, current);
        self.doc.append_child(m.node, section);
        let Some(title_node) = self.doc.new_node(NodeKind::Title, span) else {
            return;
        };
        let line = self.source_line(m, Some(lineno));
        let title_messages = self.inline_text(m, title_node, title, span, line);
        let name = fully_normalize_name(&self.doc.astext(title_node));
        self.doc
            .set_attr(section, "names", AttrValue::List(vec![name]));
        self.doc.append_child(section, title_node);
        for id in messages.into_iter().chain(title_messages) {
            self.doc.append_child(section, id);
        }
        let fallback = self.source_line(m, None);
        self.doc
            .note_implicit_target(section, Some(section), fallback);
        m.node = section;
    }

    /// docutils' `section_hierarchy()`: the sections containing `node`
    /// (including itself), outermost first.
    fn section_hierarchy(&self, node: NodeId) -> Vec<NodeId> {
        let mut sections = Vec::new();
        let mut cur = Some(node);
        while let Some(n) = cur.and_then(|c| self.doc.get(c).map(|n| (c, n))) {
            let (id, node) = n;
            if node.parent().is_none() {
                break;
            }
            if node.kind() == NodeKind::Section {
                sections.push(id);
            }
            cur = node.parent();
        }
        sections.reverse();
        sections
    }
}

/// An overline shorter than four characters is not taken as one.
fn is_short(overline: &str) -> bool {
    char_len(overline.trim_end_matches(crate::lines::py_isspace)) < 4
}

/// `Line.state_correction`: back up `lines` lines (plus the one the driver
/// backs up) and reparse the overline as text in the Body state.
fn state_correction<'s>(m: &mut Machine<'s>, lines: isize) -> Outcome<'s> {
    m.previous_line(lines);
    m.context.clear();
    Outcome::StateCorrection(State::Body, Some(Trans::Text))
}
