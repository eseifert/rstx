// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Body element directives (docutils' `directives/body.py`).

use super::{CLASS_NAME, Call, Conv, DirectiveError, OptValue, Run, Spec};
use crate::block::{Machine, Parser};
use crate::tree::{AttrValue, NodeId, NodeKind};

pub(super) const RUBRIC: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: CLASS_NAME,
    content: false,
};

impl<'s> Parser<'s, '_> {
    /// The `rubric` directive: an informal heading.
    pub(super) fn rubric(&mut self, m: &Machine<'s>, call: &Call) -> Run {
        let text = call.arguments.first().map_or("", String::as_str);
        let Some(rubric) = self.doc.new_node(NodeKind::Rubric, call.span) else {
            return Run::Done(Vec::new());
        };
        let line = self.source_line(m, Some(call.lineno));
        let messages = self.inline_text(m, rubric, text, call.span, line);
        self.set_option_attrs(rubric, call);
        self.doc.set_line(rubric, line);
        self.add_name(m, rubric, call);
        let mut nodes = vec![rubric];
        nodes.extend(messages);
        Run::Done(nodes)
    }

    /// Sets the options as attributes of `node`, like docutils' node
    /// constructors with `**normalize_options(self.options)`: `class`
    /// becomes `classes`, and `name` is left to `add_name`. (In a
    /// substitution definition, this includes the `alt` preset.)
    pub(super) fn set_option_attrs(&mut self, node: NodeId, call: &Call) {
        for (name, value) in &call.options {
            let (name, value) = match (name.as_ref(), value) {
                ("name", _) => continue,
                ("class", value) => ("classes", value),
                (name, value) => (name, value),
            };
            let value = match value {
                OptValue::Str(s) => AttrValue::Str(s.clone()),
                OptValue::List(l) => AttrValue::List(l.clone()),
                OptValue::Int(i) => AttrValue::Int(*i),
                OptValue::None | OptValue::IntList(_) => continue,
            };
            self.doc.set_attr(node, name, value);
        }
    }
}

const CLASS_NAME_SUBTITLE: &[(&str, Conv)] = &[
    ("class", Conv::Class),
    ("name", Conv::Unchanged),
    ("subtitle", Conv::UnchangedRequired),
];

pub(super) const TOPIC: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: CLASS_NAME,
    content: true,
};

pub(super) const SIDEBAR: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: CLASS_NAME_SUBTITLE,
    content: true,
};

/// `line-block`, `parsed-literal`, `math` and `compound`.
pub(super) const CONTENT_CLASS_NAME: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: CLASS_NAME,
    content: true,
};

pub(super) const CODE: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: false,
    options: &[
        ("class", Conv::Class),
        ("name", Conv::Unchanged),
        ("number-lines", Conv::OptionalInt),
    ],
    content: true,
};

/// `epigraph`, `highlights` and `pull-quote`.
pub(super) const BLOCK_QUOTE: Spec = Spec {
    required: 0,
    optional: 0,
    final_whitespace: false,
    options: &[],
    content: true,
};

pub(super) const CONTAINER: Spec = Spec {
    required: 0,
    optional: 1,
    final_whitespace: true,
    options: &[("name", Conv::Unchanged)],
    content: true,
};

/// The node kinds in which docutils' `BasePseudoSection` (`topic`,
/// `sidebar`) refuses to run: its `invalid_parents` other than `Root`,
/// `section` and `sidebar`.
pub(super) fn invalid_pseudo_section_parent(kind: NodeKind) -> bool {
    const NAMES: &[&str] = &[
        "address",
        "admonition",
        "attention",
        "attribution",
        "author",
        "authors",
        "block_quote",
        "bullet_list",
        "caption",
        "caution",
        "citation",
        "classifier",
        "colspec",
        "comment",
        "compound",
        "contact",
        "container",
        "copyright",
        "danger",
        "date",
        "decoration",
        "definition",
        "definition_list",
        "definition_list_item",
        "description",
        "docinfo",
        "doctest_block",
        "entry",
        "enumerated_list",
        "error",
        "field",
        "field_body",
        "field_list",
        "field_name",
        "figure",
        "footer",
        "footnote",
        "header",
        "hint",
        "image",
        "important",
        "label",
        "legend",
        "line",
        "line_block",
        "list_item",
        "literal_block",
        "math_block",
        "meta",
        "note",
        "option",
        "option_argument",
        "option_group",
        "option_list",
        "option_list_item",
        "option_string",
        "organization",
        "paragraph",
        "pending",
        "raw",
        "reference",
        "revision",
        "row",
        "rubric",
        "status",
        "substitution_definition",
        "subtitle",
        "system_message",
        "table",
        "target",
        "tbody",
        "term",
        "tgroup",
        "thead",
        "tip",
        "title",
        "topic",
        "transition",
        "version",
        "warning",
    ];
    NAMES.contains(&kind.name())
}

impl<'s> Parser<'s, '_> {
    /// `BasePseudoSection.run`: a `topic`, or a `sidebar` (`kind`).
    pub(super) fn pseudo_section(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        kind: NodeKind,
    ) -> Result<Run, DirectiveError> {
        let parent = self.doc.get(m.node).map(crate::tree::Node::kind);
        if kind == NodeKind::Sidebar {
            if parent == Some(NodeKind::Sidebar) {
                return Err(DirectiveError::error(format!(
                    "The \"{}\" directive may not be used within a sidebar element.",
                    call.name
                )));
            }
            if call.option("subtitle").is_some() && call.arguments.is_empty() {
                return Err(DirectiveError::error(
                    "The \"subtitle\" option may not be used without a title.".into(),
                ));
            }
        }
        if parent.is_some_and(invalid_pseudo_section_parent) {
            return Err(DirectiveError::error(format!(
                "The \"{}\" directive may not be used within topics or body elements.",
                call.name
            )));
        }
        call.assert_has_content()?;
        let Some(node) = self.doc.new_node(kind, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        let line = self.source_line(m, Some(call.lineno));
        if let Some(title) = call.arguments.first() {
            let mut messages = Vec::new();
            if let Some(id) = self.doc.append(node, NodeKind::Title, call.span) {
                messages.extend(self.inline_text(m, id, title, call.span, line));
            }
            if let Some(OptValue::Str(subtitle)) = call.option("subtitle")
                && let Some(id) = self.doc.append(node, NodeKind::Subtitle, call.span)
            {
                messages.extend(self.inline_text(m, id, subtitle, call.span, line));
            }
            for msg in messages {
                self.doc.append_child(node, msg);
            }
        }
        self.add_classes(node, call);
        self.doc.set_line(node, line);
        self.add_name(m, node, call);
        Ok(Run::Nested {
            nodes: vec![node],
            node,
            content: call.content,
            offset: call.content_offset,
        })
    }

    /// Adds the `class` option to the `classes` of `node` (docutils:
    /// `node['classes'] += self.options.get('class', [])`).
    fn add_classes(&mut self, node: NodeId, call: &Call) {
        if let Some(OptValue::List(classes)) = call.option("class") {
            self.doc
                .list_attr_mut(node, "classes")
                .extend(classes.iter().cloned());
        }
    }

    /// The `line-block` directive (docutils' legacy `LineBlock`).
    pub(super) fn line_block_directive(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let Some(block) = self.doc.new_node(NodeKind::LineBlock, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.add_classes(block, call);
        let block_line = self.source_line(m, Some(call.lineno));
        self.doc.set_line(block, block_line);
        self.add_name(m, block, call);
        let mut nodes = vec![block];
        let lines: Vec<crate::lines::Line<'s>> = self.lines(call.content).to_vec();
        for (content_offset, (i, line)) in (call.content_offset..).zip(lines.iter().enumerate()) {
            let text = crate::lines::py_strip(&line.text);
            let span = crate::tree::Span::new(line.start, line.end);
            let Some(node) = self.doc.new_node(NodeKind::Line, span) else {
                break;
            };
            // docutils passes the sum of the directive's line number and the
            // content offset as the line to report problems at.
            let lineno = self.source_line(m, Some(call.lineno + content_offset));
            nodes.extend(self.inline_text(m, node, text, span, lineno));
            self.doc.set_line(node, block_line.map(|l| l + i));
            let indent = (!text.is_empty()).then(|| {
                crate::lines::char_len(&line.text)
                    - crate::lines::char_len(crate::lines::py_lstrip(&line.text))
            });
            self.line_indents.insert(node, indent);
            self.doc.append_child(block, node);
        }
        nodes.extend(self.nest_line_block_lines(m, block, call.lineno));
        // The messages follow the block.
        Ok(Run::Done(nodes))
    }

    /// The `parsed-literal` directive: a literal block with inline markup.
    pub(super) fn parsed_literal(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let lines = self.lines(call.content).to_vec();
        let text = super::join_lines(&lines);
        let Some(node) = self.text_element(NodeKind::LiteralBlock, "", call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        let line = self.source_line(m, Some(call.lineno));
        let messages = self.inline_lines(m, node, &text, &lines, call.span, line);
        self.set_option_attrs(node, call);
        if let Ok(number) = usize::try_from(call.content_offset + 1) {
            self.set_unsourced_line(m, node, number);
        }
        self.add_name(m, node, call);
        let mut nodes = vec![node];
        nodes.extend(messages);
        Ok(Run::Done(nodes))
    }

    /// The `code` directive. rstx does not highlight code, like docutils
    /// without Pygments: a language other than `text` is a warning.
    pub(super) fn code(&mut self, m: &Machine<'s>, call: &Call) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let language = call.arguments.first().map_or("", String::as_str);
        let lines = self.lines(call.content);
        let code = super::join_lines(lines);
        let count = lines.len();
        self.code_block(m, call, language, &code, count, None)
    }

    /// `CodeBlock.run` after the content check: a literal block of `code`
    /// (`count` lines of content) in `language`. `include` passes the file
    /// as `source`.
    pub(super) fn code_block(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        language: &str,
        code: &str,
        count: usize,
        source: Option<&str>,
    ) -> Result<Run, DirectiveError> {
        // docutils' `Lexer` fails without Pygments; the directive reports
        // that unless highlighting is off or warnings are not reported.
        let highlight = self.opts.syntax_highlight != crate::options::SyntaxHighlight::None;
        if highlight && self.opts.report_level <= 2 && !language.is_empty() && language != "text" {
            return Err(DirectiveError::warning(
                "Cannot analyze code. Pygments package not found.".into(),
            ));
        }
        let mut classes = vec!["code".to_owned()];
        if !language.is_empty() {
            classes.push(language.to_owned());
        }
        if let Some(OptValue::List(extra)) = call.option("class") {
            classes.extend(extra.iter().cloned());
        }
        let Some(node) = self.text_element(NodeKind::LiteralBlock, "", call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.doc.set_attr(node, "classes", AttrValue::List(classes));
        self.add_name(m, node, call);
        if let Some(source) = source {
            self.doc
                .set_attr(node, "source", AttrValue::Str(source.to_owned()));
        }
        let tokens: Vec<(bool, String)> = match call.option("number-lines") {
            Some(start) => {
                let start = match start {
                    OptValue::Int(n) => *n,
                    _ => 1,
                };
                number_lines(code, start, start + i64::try_from(count).unwrap_or(0))
            }
            None => vec![(false, code.to_owned())],
        };
        self.append_number_tokens(node, tokens, call.span);
        Ok(Run::Done(vec![node]))
    }

    /// Appends the tokens of `number_lines` to `node`: line numbers as
    /// inline elements with the class `ln`, the rest as text.
    pub(super) fn append_number_tokens(
        &mut self,
        node: NodeId,
        tokens: Vec<(bool, String)>,
        span: crate::tree::Span,
    ) {
        for (is_number, value) in tokens {
            if is_number {
                if let Some(inline) = self.doc.append(node, NodeKind::Inline, span) {
                    self.doc
                        .set_attr(inline, "classes", AttrValue::List(vec!["ln".into()]));
                    let _ = self.doc.append_text(inline, value, span);
                }
            } else if !value.is_empty() {
                let _ = self.doc.append_text(node, value, span);
            }
        }
    }

    /// The `math` directive: a math block per paragraph of the content.
    pub(super) fn math_block(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let content = super::join_lines(self.lines(call.content));
        let line = self.source_line(m, Some(call.lineno));
        let mut nodes = Vec::new();
        for block in content.split("\n\n").filter(|b| !b.is_empty()) {
            let Some(node) = self.text_element(NodeKind::MathBlock, block, call.span) else {
                break;
            };
            self.set_option_attrs(node, call);
            if !nodes.is_empty()
                && let Some(OptValue::Str(name)) = call.option("name")
            {
                // `add_name` popped the name for the first block only, so
                // the others keep it as an attribute.
                self.doc
                    .set_attr(node, "name", AttrValue::Str(name.clone()));
            }
            self.doc.set_line(node, line);
            if nodes.is_empty() {
                self.add_name(m, node, call);
            }
            nodes.push(node);
        }
        Ok(Run::Done(nodes))
    }

    /// `epigraph`, `highlights` and `pull-quote`: block quotes with a class.
    pub(super) fn block_quote_directive(
        call: &Call,
        class: &'static str,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        Ok(Run::BlockQuote {
            content: call.content,
            offset: call.content_offset,
            class,
        })
    }

    /// `compound` and `container` (`kind`), with the content parsed into
    /// them.
    pub(super) fn compound_or_container(
        &mut self,
        m: &Machine<'s>,
        call: &Call,
        kind: NodeKind,
    ) -> Result<Run, DirectiveError> {
        call.assert_has_content()?;
        let classes = if kind == NodeKind::Container {
            match call.arguments.first() {
                Some(arg) => match Conv::Class.convert(Some(arg)) {
                    Ok(OptValue::List(classes)) => classes,
                    _ => {
                        return Err(DirectiveError::error(format!(
                            "Invalid class attribute value for \"{}\" directive: \"{arg}\".",
                            call.name
                        )));
                    }
                },
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let Some(node) = self.doc.new_node(kind, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.add_classes(node, call);
        self.doc.list_attr_mut(node, "classes").extend(classes);
        self.doc
            .set_line(node, self.source_line(m, Some(call.lineno)));
        self.add_name(m, node, call);
        Ok(Run::Nested {
            nodes: vec![node],
            node,
            content: call.content,
            offset: call.content_offset,
        })
    }
}

/// docutils' `NumberLines` over a single token: line number tokens (`true`)
/// before each line of `code`, formatted to the width of `end`.
pub(super) fn number_lines(code: &str, start: i64, end: i64) -> Vec<(bool, String)> {
    let width = end.to_string().len();
    let mut tokens = Vec::new();
    let mut lineno = start;
    tokens.push((true, format!("{lineno:>width$} ")));
    let lines: Vec<&str> = code.split('\n').collect();
    let (last, init) = lines.split_last().unwrap_or((&"", &[]));
    for line in init {
        tokens.push((false, format!("{line}\n")));
        lineno += 1;
        tokens.push((true, format!("{lineno:>width$} ")));
    }
    tokens.push((false, (*last).to_owned()));
    tokens
}
