// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Miscellaneous directives (docutils' `directives/misc.py`).

use super::{Call, Conv, DirectiveError, OptValue, Run, Spec};
use crate::block::explicit::After;
use crate::block::{Machine, Outcome, Parser};
use crate::diagnostics::Level;
use crate::escape::{escape2null, unescape};
use crate::inline::{CustomRole, Role, RoleOptions};
use crate::lines::Line;
use crate::pending::{Detail, Pending, Transform};
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

pub(super) const REPLACE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

impl Call {
    /// The check of the substitution directives that they run in a
    /// substitution definition.
    fn assert_in_substitution(&self) -> Result<(), DirectiveError> {
        if self.substitution.is_some() {
            Ok(())
        } else {
            Err(DirectiveError::error(format!(
                "Invalid context: the \"{}\" directive can only be used within a substitution \
                 definition.",
                self.name
            )))
        }
    }
}

impl<'s> Parser<'s, '_> {
    /// The `replace` directive: the content, one paragraph, becomes the
    /// substitution's text.
    pub(super) fn replace(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        call.assert_in_substitution()?;
        call.assert_has_content()?;
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        Ok(Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Replace {
                element,
                name: call.name.clone(),
                lineno: call.lineno,
            },
        })
    }

    /// The rest of `Replace.run` after the nested parse into `element`:
    /// the paragraph's children, after the system messages.
    pub(in crate::block) fn finish_replace(
        &mut self,
        m: &Machine<'s>,
        element: NodeId,
        name: &str,
        lineno: isize,
    ) -> Vec<NodeId> {
        let mut paragraph = None;
        let mut messages = Vec::new();
        for elem in self.doc.take_children(element) {
            match self.doc.get(elem).map(crate::tree::Node::kind) {
                Some(NodeKind::Paragraph) if paragraph.is_none() => paragraph = Some(elem),
                Some(NodeKind::SystemMessage) => {
                    self.doc
                        .set_attr(elem, "backrefs", AttrValue::List(Vec::new()));
                    messages.push(elem);
                }
                _ => {
                    let msg = format!(
                        "Error in \"{name}\" directive: may contain a single paragraph only."
                    );
                    return self
                        .report(m, Level::Error, &msg, Some(lineno))
                        .into_iter()
                        .collect();
                }
            }
        }
        if let Some(paragraph) = paragraph {
            messages.extend(self.doc.take_children(paragraph));
        }
        messages
    }
}

pub(super) const UNICODE: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: &[
        ("trim", Conv::Flag),
        ("ltrim", Conv::Flag),
        ("rtrim", Conv::Flag),
    ],
    content: false,
};

impl<'s> Parser<'s, '_> {
    /// The `unicode` directive: the characters with the codes in the
    /// argument, up to a comment (`..`), one text node per code.
    pub(super) fn unicode_directive(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        call.assert_in_substitution()?;
        // The trim options are attributes of the substitution definition,
        // which is the node of the machine running the directive.
        let trim = call.option("trim").is_some();
        for side in ["ltrim", "rtrim"] {
            if trim || call.option(side).is_some() {
                self.doc.set_attr(m.node, side, AttrValue::Int(1));
            }
        }
        let argument = call.arguments.first().map_or("", String::as_str);
        let mut nodes = Vec::new();
        for code in crate::py::split(strip_unicode_comment(argument)) {
            let decoded = unicode_code(code).map_err(|detail| {
                DirectiveError::error(format!(
                    "Invalid character code: {code}\nValueError: {detail}"
                ))
            })?;
            nodes.extend(self.doc.new_text(decoded, call.span));
        }
        Ok(Run::Done(nodes))
    }
}

/// The text before the `unicode` directive's comment pattern,
/// `( |\n|^)\.\. `.
fn strip_unicode_comment(argument: &str) -> &str {
    if argument.starts_with(".. ") {
        return "";
    }
    let found = [" .. ", "\n.. "]
        .iter()
        .filter_map(|pattern| argument.find(pattern))
        .min();
    found.map_or(argument, |i| argument.get(..i).unwrap_or_default())
}

/// docutils' `directives.unicode_code`: the character with a decimal or
/// hexadecimal code (`0x`, `x`, `\x`, `U+`, `U`, `\u` or `&#x...;`), or the
/// code itself if it is neither. `Err` is the message of the `ValueError`.
/// Python's `chr()` accepts surrogates, Rust's `char` does not: they become
/// U+FFFD.
fn unicode_code(code: &str) -> Result<String, String> {
    const RANGE: &str = "chr() arg not in range(0x110000)";
    let to_char = |value: Option<u32>| match value {
        Some(0xD800..=0xDFFF) => Ok('\u{fffd}'.to_string()),
        value => value
            .and_then(char::from_u32)
            .map(String::from)
            .ok_or_else(|| RANGE.to_owned()),
    };
    if !code.is_empty() && code.chars().all(crate::unicode::is_digit) {
        if !code.chars().all(|c| crate::unicode::decimal(c).is_some()) {
            let code = crate::py::repr(code);
            return Err(format!("invalid literal for int() with base 10: {code}"));
        }
        // `None`: beyond `i128`, and so beyond Unicode.
        let value = crate::py::int(code).and_then(|v| u32::try_from(v).ok());
        return to_char(value);
    }
    let Some(hex) = unicode_hex(code) else {
        return Ok(code.to_owned());
    };
    let value = if hex.trim_start_matches('0').len() > 8 {
        None
    } else {
        u32::from_str_radix(hex, 16).ok()
    };
    to_char(value)
}

/// The hexadecimal digits of docutils' `unicode_pattern`,
/// `(?:0x|x|\\x|U\+?|\\u)([0-9a-f]+)$|&#x([0-9a-f]+);$` (any case).
fn unicode_hex(code: &str) -> Option<&str> {
    let is_hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    let lower = code.to_ascii_lowercase();
    for prefix in ["0x", "x", "\\x", "u+", "u", "\\u"] {
        if lower.starts_with(prefix) {
            let rest = code.get(prefix.len()..)?;
            if is_hex(rest) {
                return Some(rest);
            }
        }
    }
    let inner = lower
        .strip_prefix("&#x")
        .and_then(|rest| rest.strip_suffix(';'))?;
    let rest = code.get(3..3 + inner.len())?;
    is_hex(rest).then_some(rest)
}

pub(super) const DATE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

impl Parser<'_, '_> {
    /// The `date` directive: the time from [`crate::ParseOptions::date`],
    /// formatted with the content as `strftime` format (`%Y-%m-%d` by
    /// default).
    pub(super) fn date(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        call.assert_in_substitution()?;
        let Some(timestamp) = self.opts.date else {
            return Err(DirectiveError::error(format!(
                "No date available for the \"{}\" directive: the application did not supply one.",
                call.name
            )));
        };
        let format = super::join_lines(self.lines(call.content));
        let format = if format.is_empty() {
            "%Y-%m-%d"
        } else {
            &format
        };
        let text = crate::strftime::strftime(format, timestamp);
        Ok(Run::Done(
            self.doc.new_text(text, call.span).into_iter().collect(),
        ))
    }
}

pub(super) const META: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

/// A `meta` directive waiting for the nested parse of its fields.
pub(in crate::block) struct PendingMeta {
    element: NodeId,
    content_offset: isize,
    content_len: usize,
    block_text: String,
    span: Span,
    lineno: isize,
}

impl<'s> Parser<'s, '_> {
    /// The `meta` directive: its fields become `meta` elements at the start
    /// of the document.
    pub(super) fn meta(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        let pending = PendingMeta {
            element,
            content_offset: call.content_offset,
            content_len: call.content.len(),
            block_text: call.block_text.clone(),
            span: call.span,
            lineno: call.lineno,
        };
        Ok(Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Meta(Box::new(pending)),
        })
    }

    /// The rest of `Meta.run` after the nested parse (which ended at
    /// absolute line offset `end`): an error if the content is not all
    /// fields, then everything moves to the start of the document, after
    /// titles and earlier `meta` elements.
    pub(in crate::block) fn finish_meta(
        &mut self,
        m: &Machine<'s>,
        st: &PendingMeta,
        end: isize,
    ) -> Vec<NodeId> {
        if end - st.content_offset != st.content_len.cast_signed() {
            let msg = "Invalid meta directive.";
            if let Some(error) = self.report(m, Level::Error, msg, Some(st.lineno)) {
                if let Some(literal) =
                    self.text_element(NodeKind::LiteralBlock, &st.block_text, st.span)
                {
                    self.doc.append_child(error, literal);
                }
                self.doc.append_child(st.element, error);
            }
        }
        // `first_child_not_matching_class((Titular, meta)) or 0`
        let root = self.doc.root();
        let mut children = self.doc.children(root);
        let first = children.clone().next();
        let next = children
            .find(|&c| {
                !matches!(
                    self.doc.get(c).map(crate::tree::Node::kind),
                    Some(NodeKind::Title | NodeKind::Subtitle | NodeKind::Rubric | NodeKind::Meta)
                )
            })
            .or(first);
        for child in self.doc.take_children(st.element) {
            match next {
                Some(next) => self.doc.insert_before(root, next, child),
                None => self.doc.append_child(root, child),
            }
        }
        Vec::new()
    }

    /// `MetaBody.field_marker`: one field of the `meta` directive, a `meta`
    /// element (or a message).
    pub(in crate::block) fn meta_field(
        &mut self,
        m: &mut Machine<'s>,
        line: &Line<'s>,
    ) -> Outcome<'s> {
        let Some(fm) = crate::block::patterns::field_marker(&line.text) else {
            return Outcome::Next(m.state);
        };
        let name = unescape(&escape2null(fm.name));
        let (block, _, _, _) = self.get_indented(m, false, None, Some(fm.end));
        let lines = self.lines(block);
        let content: Vec<&str> = lines.iter().map(|l| l.text.as_ref()).collect();
        let content = unescape(&escape2null(&content.join(" ")));
        let span = Span::new(
            line.start,
            crate::block::lines_span(lines).end.max(line.end),
        );
        let current = self.current_text(m);
        let node = if block.is_empty() {
            let msg = format!("No content for meta tag \"{name}\".");
            self.message_with_line(m, Level::Info, &msg, &current, span)
        } else {
            self.meta_element(m, &name, content, &current, span)
        };
        if let Some(node) = node {
            self.doc.append_child(m.node, node);
        }
        Outcome::Next(m.state)
    }

    /// The `meta` element of field `name` with `content`, or an error about
    /// its attributes.
    fn meta_element(
        &mut self,
        m: &Machine<'s>,
        name: &str,
        content: String,
        current: &str,
        span: Span,
    ) -> Option<NodeId> {
        let node = self.doc.new_node(NodeKind::Meta, span)?;
        self.doc.set_attr(node, "content", AttrValue::Str(content));
        let mut tokens = crate::py::split(name);
        if let Some(first) = tokens.next() {
            match extract_name_value(first) {
                Ok((attname, value)) => self.doc.set_attr(node, &attname, AttrValue::Str(value)),
                Err(_) => self
                    .doc
                    .set_attr(node, "name", AttrValue::Str(first.into())),
            }
        }
        for token in tokens {
            match extract_name_value(token) {
                Ok((attname, value)) => self.doc.set_attr(node, &attname, AttrValue::Str(value)),
                Err(detail) => {
                    let msg = format!("Error parsing meta tag attribute \"{token}\": {detail}.");
                    return self.message_with_line(m, Level::Error, &msg, current, span);
                }
            }
        }
        Some(node)
    }

    /// The text of machine `m`'s current line (docutils'
    /// `state_machine.line`).
    fn current_text(&self, m: &Machine<'s>) -> String {
        let i = usize::try_from(m.line_offset).unwrap_or(usize::MAX);
        self.lines(m.input)
            .get(i)
            .map(|l| l.text.to_string())
            .unwrap_or_default()
    }

    /// A message of `level`, reported at the current line, with a literal
    /// block of `text`.
    fn message_with_line(
        &mut self,
        m: &Machine<'s>,
        level: Level,
        msg: &str,
        text: &str,
        span: Span,
    ) -> Option<NodeId> {
        let id = self.report(m, level, msg, None)?;
        if let Some(literal) = self.text_element(NodeKind::LiteralBlock, text, span) {
            self.doc.append_child(id, literal);
        }
        Some(id)
    }
}

/// docutils' `utils.extract_name_value` for a single `name=value` pair:
/// the lower-cased name and the value (which may be quoted). `Err` is the
/// detail of the `NameValueError`.
fn extract_name_value(token: &str) -> Result<(String, String), String> {
    use crate::lines::{py_isspace, py_strip};
    let Some(equals) = token.find('=') else {
        return Err("missing \"=\"".into());
    };
    let attname = py_strip(token.get(..equals).unwrap_or_default());
    if attname.is_empty() {
        return Err("missing attribute name before \"=\"".into());
    }
    let rest = token
        .get(equals + 1..)
        .unwrap_or_default()
        .trim_start_matches(py_isspace);
    let Some(quote) = rest.chars().next() else {
        return Err(format!("missing value after \"{attname}=\""));
    };
    let value = if quote == '\'' || quote == '"' {
        let inner = rest.get(1..).unwrap_or_default();
        let Some(end) = inner.find(quote) else {
            return Err(format!(
                "attribute \"{attname}\" missing end quote ({quote})"
            ));
        };
        if inner
            .get(end + 1..)
            .and_then(|s| s.chars().next())
            .is_some_and(|c| !py_isspace(c))
        {
            return Err(format!(
                "attribute \"{attname}\" end quote ({quote}) not followed by whitespace"
            ));
        }
        inner.get(..end).unwrap_or_default()
    } else {
        rest.split(' ').next().unwrap_or_default()
    };
    Ok((attname.to_lowercase(), value.to_owned()))
}

pub(super) const TEST_DIRECTIVE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: &[("option", Conv::UnchangedRequired)],
    content: true,
};

impl<'s> Parser<'s, '_> {
    /// `restructuredtext-test-directive`: an info message describing the
    /// directive's parts, for testing.
    pub(super) fn test_directive(&mut self, m: &Machine<'s>, call: &Call) -> Run {
        let arguments: Vec<String> = call.arguments.iter().map(|a| crate::py::repr(a)).collect();
        let options: Vec<String> = call
            .options
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    OptValue::Str(s) => crate::py::repr(s),
                    _ => "None".into(),
                };
                format!("{}: {value}", crate::py::repr(name))
            })
            .collect();
        let content = if call.content.is_empty() { " None" } else { "" };
        let msg = format!(
            "Directive processed. Type=\"{}\", arguments=[{}], options={{{}}}, content:{content}",
            call.name,
            arguments.join(", "),
            options.join(", ")
        );
        let info = self.report(m, Level::Info, &msg, Some(call.lineno));
        if let Some(info) = info
            && !call.content.is_empty()
        {
            let text = super::join_lines(self.lines(call.content));
            if let Some(literal) = self.text_element(NodeKind::LiteralBlock, &text, call.span) {
                self.doc.append_child(info, literal);
            }
        }
        Run::Done(info.into_iter().collect())
    }
}

pub(super) const INCLUDE: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: &[
        ("literal", Conv::Flag),
        ("code", Conv::Unchanged),
        ("encoding", Conv::Encoding),
        ("parser", Conv::ParserName),
        ("tab-width", Conv::Int),
        ("start-line", Conv::Int),
        ("end-line", Conv::Int),
        ("start-after", Conv::Unchanged),
        ("end-before", Conv::Unchanged),
        ("number-lines", Conv::OptionalInt),
        super::CLASS,
        super::NAME,
    ],
    content: false,
};

impl Parser<'_, '_> {
    /// The `include` directive. Disabled unless
    /// [`crate::ParseOptions::file_insertion_enabled`] is set; rstx reads
    /// no files itself, so it fails until file resolvers exist.
    pub(super) fn include(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        if !self.opts.file_insertion_enabled {
            return Err(DirectiveError::warning(format!(
                "\"{}\" directive disabled.",
                call.name
            )));
        }
        Err(DirectiveError::error(format!(
            "Problems with \"{}\" directive path:\nno file resolver is available.",
            call.name
        )))
    }
}

pub(super) const RAW: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: &[
        ("file", Conv::Path),
        ("url", Conv::Uri),
        ("encoding", Conv::Encoding),
        super::CLASS,
    ],
    content: true,
};

pub(super) const TITLE: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: &[],
    content: false,
};

impl<'s> Parser<'s, '_> {
    /// The `raw` directive: its content, passed through to writers of the
    /// given formats. Disabled unless [`crate::ParseOptions::raw_enabled`]
    /// is set. rstx never accesses the network, so `url` is refused, and
    /// it reads no files itself.
    pub(super) fn raw_directive(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        let file = call.option("file");
        let url = call.option("url");
        let external = file.is_some() || url.is_some();
        if !self.opts.raw_enabled || (!self.opts.file_insertion_enabled && external) {
            return Err(DirectiveError::warning(format!(
                "\"{}\" directive disabled.",
                call.name
            )));
        }
        if !call.content.is_empty() && external {
            return Err(DirectiveError::error(format!(
                "\"{}\" directive may not both specify an external file and have content.",
                call.name
            )));
        }
        if file.is_some() && url.is_some() {
            return Err(DirectiveError::error(format!(
                "The \"file\" and \"url\" options may not be simultaneously specified for \
                 the \"{}\" directive.",
                call.name
            )));
        }
        if let Some(OptValue::Str(url)) = url {
            return Err(DirectiveError::error(format!(
                "Problems with \"{}\" directive URL \"{url}\":\nnetwork access is disabled.",
                call.name
            )));
        }
        if file.is_some() {
            return Err(DirectiveError::error(format!(
                "Problems with \"{}\" directive path:\nno file resolver is available.",
                call.name
            )));
        }
        call.assert_has_content()?;
        let argument = call.arguments.first().map_or("", String::as_str);
        let format = crate::py::split(&argument.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        let text = super::join_lines(self.lines(call.content));
        let Some(raw) = self.text_element(NodeKind::Raw, &text, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.doc.set_attr(raw, "format", AttrValue::Str(format));
        if let Some(OptValue::List(classes)) = call.option("class") {
            self.doc
                .list_attr_mut(raw, "classes")
                .extend(classes.iter().cloned());
        }
        let line = self.source_line(m, Some(call.lineno));
        self.doc.set_line(raw, line);
        Ok(Run::Done(vec![raw]))
    }

    /// The `title` directive: sets the document's `title` attribute.
    pub(super) fn title_directive(&mut self, call: &Call) -> Run {
        let title = call.arguments.first().cloned().unwrap_or_default();
        let root = self.doc.root();
        self.doc.set_attr(root, "title", AttrValue::Str(title));
        Run::Done(Vec::new())
    }
}

pub(super) const CLASS: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: &[],
    content: true,
};

impl Parser<'_, '_> {
    /// The `class` directive: adds classes to the elements of its content,
    /// or, without content, leaves a pending node for the next element.
    pub(super) fn class_directive(&mut self, call: &Call) -> Result<Run, DirectiveError> {
        let argument = call.arguments.first().map_or("", String::as_str);
        let Ok(OptValue::List(classes)) = Conv::Class.convert(Some(argument)) else {
            return Err(DirectiveError::error(format!(
                "Invalid class attribute value for \"{}\" directive: \"{argument}\".",
                call.name
            )));
        };
        if call.content.is_empty() {
            let pending = Pending::new(
                Transform::ClassAttribute,
                vec![
                    ("class".into(), Detail::List(classes)),
                    ("directive".into(), Detail::Str(call.name.clone())),
                ],
            );
            let node = self.doc.new_pending(pending, call.span);
            return Ok(Run::Done(node.into_iter().collect()));
        }
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        Ok(Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Class { element, classes },
        })
    }

    /// The rest of `Class.run` after the nested parse into `element`: the
    /// classes are added to each top-level node.
    pub(in crate::block) fn finish_class(
        &mut self,
        element: NodeId,
        classes: &[String],
    ) -> Vec<NodeId> {
        let nodes = self.doc.take_children(element);
        for &node in &nodes {
            self.doc
                .list_attr_mut(node, "classes")
                .extend_from_slice(classes);
        }
        nodes
    }
}

pub(super) const ROLE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

pub(super) const DEFAULT_ROLE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: false,
    options: &[],
    content: false,
};

/// The options of roles (docutils sets `class` on every role function):
/// most roles, and `raw` and `code` with their own option.
const ROLE_GENERIC: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[super::CLASS],
    content: false,
};
const ROLE_RAW: Spec = Spec {
    options: &[("format", super::Conv::Unchanged), super::CLASS],
    ..ROLE_GENERIC
};
const ROLE_CODE: Spec = Spec {
    options: &[("language", super::Conv::Unchanged), super::CLASS],
    ..ROLE_GENERIC
};

/// The `role` directive's argument pattern,
/// `(simplename)\s*(\(\s*(simplename)\s*\)\s*)?$`: the new role's name and
/// the base role's name.
fn role_arguments(args: &str) -> Option<(&str, Option<&str>)> {
    use crate::lines::py_isspace;
    let name = args.get(..crate::names::simplename(args))?;
    if name.is_empty() {
        return None;
    }
    let rest = args.get(name.len()..)?.trim_start_matches(py_isspace);
    if rest.is_empty() {
        return Some((name, None));
    }
    let inner = rest.strip_prefix('(')?.trim_start_matches(py_isspace);
    let base = inner.get(..crate::names::simplename(inner))?;
    if base.is_empty() {
        return None;
    }
    let after = inner.get(base.len()..)?.trim_start_matches(py_isspace);
    let after = after.strip_prefix(')')?;
    after
        .trim_start_matches(py_isspace)
        .is_empty()
        .then_some((name, Some(base)))
}

impl<'s> Parser<'s, '_> {
    /// Looks up role `name` like docutils' `roles.role()` for a directive:
    /// the role, and the info message about the lookup, if any.
    fn lookup_role(
        &mut self,
        m: &Machine<'s>,
        name: &str,
        lineno: isize,
        messages: &mut Vec<NodeId>,
    ) -> Option<Role> {
        let (role, info) = self.inline.roles.lookup(name);
        if let Some(info) = info {
            messages.extend(self.report(m, Level::Info, &info, Some(lineno)));
        }
        role
    }

    /// An error about the directive `call`, with its source.
    fn directive_error(&mut self, m: &Machine<'s>, call: &Call, msg: &str) -> Option<NodeId> {
        let id = self.report(m, Level::Error, msg, Some(call.lineno))?;
        if let Some(literal) =
            self.text_element(NodeKind::LiteralBlock, &call.block_text, call.span)
        {
            self.doc.append_child(id, literal);
        }
        Some(id)
    }

    /// The `role` directive: defines a custom interpreted text role.
    pub(super) fn role_directive(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        let first = self.lines(call.content).first().map(|l| l.text.to_string());
        let Some(args) = first.filter(|_| call.content_offset <= call.lineno) else {
            return Err(DirectiveError::error(format!(
                "\"{}\" directive requires arguments on the first line.",
                call.name
            )));
        };
        let Some((new_name, base_name)) = role_arguments(&args) else {
            return Err(DirectiveError::error(format!(
                "\"{}\" directive arguments not valid role names: \"{args}\".",
                call.name
            )));
        };
        let mut messages = Vec::new();
        let base = match base_name {
            Some(base_name) => {
                let Some(role) = self.lookup_role(m, base_name, call.lineno, &mut messages) else {
                    let msg = format!("Unknown interpreted text role \"{base_name}\".");
                    messages.extend(self.directive_error(m, call, &msg));
                    return Ok(Run::Done(messages));
                };
                role
            }
            // docutils' `generic_custom_role`
            None => Role::Generic(NodeKind::Inline),
        };
        let (resolved, inherited) = base.resolve();
        let resolved = resolved.clone();
        let inherited = inherited.cloned().unwrap_or_default();
        let spec = match resolved {
            Role::Raw => &ROLE_RAW,
            Role::Code => &ROLE_CODE,
            _ => &ROLE_GENERIC,
        };
        let rest = call.content.slice(1, call.content.len());
        let parsed = self.parse_directive_block(m, rest, call.content_offset, spec, Vec::new());
        let options = match parsed {
            Ok((_, options, _, _)) => options,
            Err(detail) => {
                let msg = format!("Error in \"{}\" directive:\n{detail}.", call.name);
                messages.extend(self.directive_error(m, call, &msg));
                return Ok(Run::Done(messages));
            }
        };
        let option = |name: &str| options.iter().find_map(|(n, v)| (*n == name).then_some(v));
        let classes = match option("class") {
            Some(OptValue::List(classes)) => classes.clone(),
            _ => match Conv::Class.convert(Some(new_name)) {
                Ok(OptValue::List(classes)) => classes,
                Err(detail) => {
                    let msg = format!(
                        "Invalid argument for \"{}\" directive:\n{detail}.",
                        call.name
                    );
                    messages.extend(self.directive_error(m, call, &msg));
                    return Ok(Run::Done(messages));
                }
                Ok(_) => Vec::new(),
            },
        };
        let text = |name: &str| match option(name) {
            Some(OptValue::Str(s)) => Some(s.clone()),
            _ => None,
        };
        // A role based on a custom role runs it with the options merged.
        let options = RoleOptions {
            classes: Some(classes),
            format: text("format").or(inherited.format),
            language: text("language").or(inherited.language),
        };
        let role = Role::Custom(Box::new(CustomRole {
            base: resolved,
            options,
        }));
        self.inline.roles.register(new_name, role);
        Ok(Run::Done(messages))
    }

    /// The `default-role` directive: sets (or resets) the role of
    /// interpreted text without an explicit role.
    pub(super) fn default_role_directive(&mut self, m: &Machine<'s>, call: &Call) -> Run {
        let Some(name) = call.arguments.first() else {
            self.inline.roles.set_default(None);
            return Run::Done(Vec::new());
        };
        let mut messages = Vec::new();
        if let Some(role) = self.lookup_role(m, name, call.lineno, &mut messages) {
            self.inline.roles.set_default(Some(role));
        } else {
            let msg = format!("Unknown interpreted text role \"{name}\".");
            messages.extend(self.directive_error(m, call, &msg));
        }
        Run::Done(messages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_codes() {
        assert_eq!(unicode_code("0x02014"), Ok("\u{2014}".into()));
        assert_eq!(unicode_code("\\u00A9"), Ok("©".into()));
        assert_eq!(unicode_code("&#x000A0;"), Ok("\u{a0}".into()));
        assert_eq!(unicode_code("U0003D"), Ok("=".into()));
        assert_eq!(unicode_code("U+003A9"), Ok("Ω".into()));
        assert_eq!(unicode_code("X41"), Ok("A".into()));
        assert_eq!(unicode_code("65"), Ok("A".into()));
        assert_eq!(unicode_code("\u{663}"), Ok("\u{3}".into()));
        assert_eq!(unicode_code("0xHEX"), Ok("0xHEX".into()));
        assert_eq!(unicode_code("UABCX"), Ok("UABCX".into()));
        assert_eq!(unicode_code("&#x41"), Ok("&#x41".into()));
        let range = Err("chr() arg not in range(0x110000)".into());
        assert_eq!(unicode_code("0x110000"), range);
        assert_eq!(unicode_code("0x0000000000041"), Ok("A".into()));
        assert_eq!(
            unicode_code("99999999999999999999999999999999999999999"),
            range
        );
        assert_eq!(
            unicode_code("\u{b2}"),
            Err("invalid literal for int() with base 10: '\u{b2}'".into())
        );
    }

    #[test]
    fn date_directive() {
        let src = ".. |a| date::\n.. |b| date:: %d.%m.%Y\n   %H:%M\n";
        let mut opts = crate::ParseOptions {
            apply_transforms: false,
            ..crate::ParseOptions::default()
        };
        let doc = crate::parse(src, &opts).unwrap();
        assert!(
            doc.diagnostics()
                .iter()
                .any(|d| d.message.starts_with("No date available"))
        );
        opts.date = Some(1_796_475_849);
        let doc = crate::parse(src, &opts).unwrap();
        assert!(doc.diagnostics().is_empty());
        assert_eq!(
            doc.astext(crate::tree::NodeId::ROOT),
            "2026-12-0505.12.2026\n13:04"
        );
    }

    #[test]
    fn name_values() {
        assert_eq!(
            extract_name_value("Lang=en"),
            Ok(("lang".into(), "en".into()))
        );
        assert_eq!(
            extract_name_value("a=\"b=c\""),
            Ok(("a".into(), "b=c".into()))
        );
        assert_eq!(extract_name_value("a='b'"), Ok(("a".into(), "b".into())));
        assert_eq!(extract_name_value("name"), Err("missing \"=\"".into()));
        assert_eq!(
            extract_name_value("=x"),
            Err("missing attribute name before \"=\"".into())
        );
        assert_eq!(
            extract_name_value("a="),
            Err("missing value after \"a=\"".into())
        );
        assert_eq!(
            extract_name_value("a='b"),
            Err("attribute \"a\" missing end quote (')".into())
        );
        assert_eq!(
            extract_name_value("a='b'c"),
            Err("attribute \"a\" end quote (') not followed by whitespace".into())
        );
    }

    #[test]
    fn unicode_comments() {
        assert_eq!(strip_unicode_comment("0xA9 .. sign"), "0xA9");
        assert_eq!(strip_unicode_comment("a b\n.. c"), "a b");
        assert_eq!(strip_unicode_comment(".. c"), "");
        assert_eq!(strip_unicode_comment("a ..b"), "a ..b");
    }

    #[test]
    fn role_argument_pattern() {
        assert_eq!(role_arguments("custom"), Some(("custom", None)));
        assert_eq!(role_arguments("tex( code )  "), Some(("tex", Some("code"))));
        assert_eq!(role_arguments("a (b)"), Some(("a", Some("b"))));
        assert_eq!(role_arguments("a b"), None);
        assert_eq!(role_arguments("a(b"), None);
        assert_eq!(role_arguments("(b)"), None);
    }
}
