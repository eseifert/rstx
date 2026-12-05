// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hyperlink targets: docutils' `Body.hyperlink_target` (`.. _name: uri`),
//! `Body.anonymous_target` (`__ uri`) and the helpers they share.

use super::{Indented, Machine, Parser, lines_span};
use crate::escape::{escape2null, split_escaped_whitespace, unescape};
use crate::lines::{Line, py_isspace, py_strip};
use crate::names::{fully_normalize_name, simplename, whitespace_normalize_name};
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

/// What a target points to (docutils' `parse_target`).
enum TargetKind {
    /// An indirect target: the reference name it points to.
    Refname(String),
    /// An external target (or an internal one, if empty).
    Refuri(String),
}

impl<'s> Parser<'s, '_> {
    /// `Body.hyperlink_target`; `end` is the end of `.. _` in characters.
    /// `None` is docutils' `MarkupError` for a malformed target, in which
    /// case the machine has already moved past the target's lines.
    pub(super) fn hyperlink_target(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        end: usize,
    ) -> Option<(NodeId, bool)> {
        let lineno = m.abs_line_number();
        let how = Indented {
            until_blank: true,
            strip_indent: false,
            first_indent: Some(end),
            ..Indented::default()
        };
        let (block, _, _, blank_finish) = self.get_indented_with(m, how);
        let span = Span::new(line.start, lines_span(self.lines(block)).end.max(line.end));
        let block: Vec<Vec<char>> = self
            .lines(block)
            .iter()
            .map(|l| escape2null(&l.text).chars().collect())
            .collect();
        let mut escaped: Vec<char> = Vec::new();
        let mut index = 0;
        let found = loop {
            escaped.extend(block.get(index)?);
            if let Some(found) = match_target(&escaped) {
                break found;
            }
            index += 1;
        };
        let mut lines: Vec<String> = block
            .get(index..)
            .unwrap_or_default()
            .iter()
            .map(|l| l.iter().collect())
            .collect();
        if let Some(first) = lines.first_mut() {
            // The rest of the line after the match (docutils computes this
            // from the end, with Python's slice clamping).
            let from_end = escaped.len() - found.end;
            let start = first.chars().count().saturating_sub(from_end);
            let rest: String = first.chars().skip(start).collect();
            py_strip(&rest).clone_into(first);
        }
        let id = self.make_target(m, &lines, lineno, found.name.as_deref(), span)?;
        Some((id, blank_finish))
    }

    /// `Body.anonymous_target`; `end` is the end of the `__` marker in
    /// characters.
    pub(super) fn anonymous_target(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
        end: usize,
    ) -> (Option<NodeId>, bool) {
        let lineno = m.abs_line_number();
        let how = Indented {
            until_blank: true,
            first_indent: Some(end),
            ..Indented::default()
        };
        let (block, _, _, blank_finish) = self.get_indented_with(m, how);
        let span = Span::new(line.start, lines_span(self.lines(block)).end.max(line.end));
        let lines: Vec<String> = self
            .lines(block)
            .iter()
            .map(|l| escape2null(&l.text))
            .collect();
        let id = self.make_target(m, &lines, lineno, Some(""), span);
        (id, blank_finish)
    }

    /// `Body.make_target`: a detached target for `block` (escaped with
    /// [`escape2null`]) named `name` (`None` or empty: anonymous).
    fn make_target(
        &mut self,
        m: &Machine<'s>,
        block: &[String],
        lineno: isize,
        name: Option<&str>,
        span: Span,
    ) -> Option<NodeId> {
        let target = self.doc.new_node(NodeKind::Target, span)?;
        let line = usize::try_from(lineno).ok();
        // `add_target`
        self.doc.set_line(target, line);
        let refuri = match parse_target(block) {
            TargetKind::Refname(refname) => {
                self.doc.set_attr(
                    target,
                    "refname",
                    AttrValue::Str(fully_normalize_name(&refname)),
                );
                String::new()
            }
            TargetKind::Refuri(uri) => uri,
        };
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            let name = fully_normalize_name(&unescape(name));
            self.doc.list_attr_mut(target, "names").push(name);
            if !refuri.is_empty() {
                self.doc
                    .set_attr(target, "refuri", AttrValue::Str(adjust_uri(refuri)));
            }
            self.doc.note_explicit_target(target, Some(m.node), line);
        } else {
            if !refuri.is_empty() {
                self.doc.set_attr(target, "refuri", AttrValue::Str(refuri));
            }
            self.doc
                .set_attr(target, "anonymous", AttrValue::Bool(true));
            // `note_anonymous_target`
            self.doc.set_id(target, None, line);
        }
        Some(target)
    }
}

/// A match of docutils' `explicit.patterns.target`.
struct TargetMatch {
    /// The target name; `None` for an anonymous target (`__:`).
    name: Option<String>,
    /// The end of the match, in characters.
    end: usize,
}

/// docutils' `explicit.patterns.target`, matched at the start of `s` (the
/// text after `.. _`, escaped with [`escape2null`]): `_` (anonymous) or a
/// name, optionally in backquotes, then an optional space, a colon that is
/// not part of the name, and spaces or the end.
fn match_target(s: &[char]) -> Option<TargetMatch> {
    if s.first() == Some(&'_') {
        return target_tail(s, 1).map(|end| TargetMatch { name: None, end });
    }
    let quoted = s.first() == Some(&'`');
    let start = usize::from(quoted);
    if matches!(s.get(start), None | Some(' ' | '`')) {
        return None;
    }
    // The shortest name for which the rest matches (`.+?`).
    for e in start + 1..=s.len() {
        if s.get(e - 1).is_none_or(|&c| is_space_or_null(c)) {
            continue;
        }
        let mut p = e;
        if quoted {
            if s.get(e) != Some(&'`') {
                continue;
            }
            p += 1;
        }
        if let Some(end) = target_tail(s, p) {
            let name = s.get(start..e).unwrap_or_default().iter().collect();
            return Some(TargetMatch {
                name: Some(name),
                end,
            });
        }
    }
    None
}

/// The end of the target pattern from position `p`: no unescaped colon or
/// whitespace before it, `[ ]?:` and `([ ]+|$)`.
fn target_tail(s: &[char], p: usize) -> Option<usize> {
    let before = *s.get(p.checked_sub(1)?)?;
    let escaped = p >= 2 && s.get(p - 2) == Some(&'\0');
    if (before == ':' && !escaped) || is_space_or_null(before) {
        return None;
    }
    let colon = match (s.get(p), s.get(p + 1)) {
        (Some(' '), Some(':')) => p + 2,
        (Some(':'), _) => p + 1,
        _ => return None,
    };
    let spaces = s.get(colon..)?.iter().take_while(|&&c| c == ' ').count();
    (spaces > 0 || colon == s.len()).then_some(colon + spaces)
}

fn is_space_or_null(c: char) -> bool {
    c == '\0' || py_isspace(c)
}

/// docutils' `Body.parse_target`: an indirect target if the block is a
/// reference (`name_` or `` `phrase`_ ``), else the URI with whitespace
/// removed.
fn parse_target(block: &[String]) -> TargetKind {
    if block.last().is_some_and(|l| py_strip(l).ends_with('_')) {
        let reference: Vec<&str> = block.iter().map(|l| py_strip(l)).collect();
        if let Some(refname) = is_reference(&reference.join(" ")) {
            return TargetKind::Refname(refname);
        }
    }
    let joined = block.join(" ");
    let parts: Vec<String> = split_escaped_whitespace(&joined)
        .into_iter()
        .map(|part| unescape(part).chars().filter(|&c| !py_isspace(c)).collect())
        .collect();
    TargetKind::Refuri(parts.join(" "))
}

/// docutils' `Body.is_reference` (`explicit.patterns.reference`): the
/// reference name if `reference` is exactly `simplename_` or
/// `` `phrase`_ ``.
fn is_reference(reference: &str) -> Option<String> {
    let reference = whitespace_normalize_name(reference);
    let body = reference.strip_suffix('_')?;
    if !body.is_empty() && simplename(body) == body.len() {
        return Some(unescape(body));
    }
    let phrase = body.strip_prefix('`')?.strip_suffix('`')?;
    let last = phrase.chars().next_back()?;
    if phrase.starts_with(' ') || is_space_or_null(last) {
        return None;
    }
    Some(unescape(phrase))
}

/// docutils' `Inliner.adjust_uri`: an email address gets `mailto:`.
fn adjust_uri(uri: String) -> String {
    if is_email(&uri) {
        format!("mailto:{uri}")
    } else {
        uri
    }
}

/// Whether all of `s` matches docutils' `email_pattern`: dot-separated runs
/// of `emailc` characters, `@` (not escaped), a host of `emailc` characters
/// and dots that starts with an `emailc` character, and a final `urilast`
/// character.
fn is_email(s: &str) -> bool {
    let emailc = |c: char| c.is_ascii_alphanumeric() || "-_!~*'{|}/#?^`&=+$%\0".contains(c);
    let urilast = |c: char| c.is_ascii_alphanumeric() || "_~*/=+".contains(c);
    let Some((name, host)) = s.split_once('@') else {
        return false;
    };
    let name_ok = name
        .split('.')
        .all(|run| !run.is_empty() && run.chars().all(emailc))
        && !name.ends_with('\0');
    let mut host_chars = host.chars();
    let host_ok = host.chars().count() >= 2
        && host_chars.next().is_some_and(emailc)
        && host.chars().all(|c| c == '.' || emailc(c))
        && host_chars.next_back().is_some_and(urilast);
    name_ok && host_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(s: &str) -> Option<(Option<String>, usize)> {
        let chars: Vec<char> = s.chars().collect();
        match_target(&chars).map(|m| (m.name, m.end))
    }

    #[test]
    fn target_pattern() {
        assert_eq!(target("name: uri"), Some((Some("name".into()), 6)));
        assert_eq!(target("name :"), Some((Some("name".into()), 6)));
        assert_eq!(target("_: uri"), Some((None, 3)));
        assert_eq!(target("`a: b`: uri"), Some((Some("a: b".into()), 8)));
        assert_eq!(target("a: b: uri"), Some((Some("a".into()), 3)));
        assert_eq!(target("colon\0:: ok"), Some((Some("colon\0:".into()), 9)));
        assert_eq!(target("colon:: no"), None);
        assert_eq!(target("`open: no"), None);
        assert_eq!(target("name:uri"), None);
        assert_eq!(target(" name:"), None);
    }

    #[test]
    fn references() {
        assert_eq!(is_reference("name_").as_deref(), Some("name"));
        assert_eq!(is_reference("`a  phrase`_").as_deref(), Some("a phrase"));
        assert_eq!(is_reference("not a name_"), None);
        assert_eq!(is_reference("uri\0__"), None);
    }

    #[test]
    fn emails() {
        assert!(is_email("jdoe@example.com"));
        assert!(is_email("a.b@c.d"));
        assert!(is_email("a@b..c"));
        assert!(is_email("a@bc/"));
        assert!(!is_email("a.b@c."));
        assert!(!is_email("a.b@c"));
        assert!(!is_email("a@.bc"));
        assert!(!is_email(".a@bc"));
        assert!(!is_email("a..b@cd"));
        assert!(!is_email("a@b."));
        assert!(!is_email("http://example.com"));
        assert!(!is_email("a@b@c"));
    }
}
