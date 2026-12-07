// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! A port of Sphinx's napoleon (`sphinx/ext/napoleon/docstring.py`):
//! `GoogleDocstring` and `NumpyDocstring`.
//!
//! Without a Python object or a Sphinx application, napoleon's lookups of
//! annotations (`_lookup_annotation`) find nothing and autodoc's options
//! are unset (no `:no-index:`). Descriptions are parsed as nested
//! docstrings, as napoleon does, but only [`MAX_DEPTH`] levels deep.

mod regex;
mod see_also;
mod types;

use std::collections::HashMap;

use crate::DocstringOptions;
use regex::is_space;
use types::{convert_type_spec, py_strip};

/// How deep descriptions are parsed as nested docstrings; deeper ones
/// stay as they are.
const MAX_DEPTH: usize = 32;

/// `GoogleDocstring(lines, config, what=..., name=...).lines()`.
pub(crate) fn google(
    lines: &[String],
    options: &DocstringOptions,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let config = Config::new(options, Style::Google);
    run(
        &config,
        lines.to_vec(),
        &options.what,
        &options.name,
        0,
        warnings,
    )
}

/// `NumpyDocstring(lines, config, what=..., name=...).lines()`.
pub(crate) fn numpy(
    lines: &[String],
    options: &DocstringOptions,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let config = Config::new(options, Style::Numpy);
    run(
        &config,
        lines.to_vec(),
        &options.what,
        &options.name,
        0,
        warnings,
    )
}

/// Parses `lines` as a docstring at nesting `depth`: its lines, with its
/// warnings added to `warnings`.
fn run(
    config: &Config<'_>,
    lines: Vec<String>,
    what: &str,
    name: &str,
    depth: usize,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let mut docstring = Docstring::new(config, lines, what, name, depth);
    docstring.parse();
    warnings.append(&mut docstring.warnings);
    docstring.parsed
}

/// napoleon's two classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// `GoogleDocstring`.
    Google,
    /// `NumpyDocstring`.
    Numpy,
}

/// The methods of `self._sections`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    /// `partial(self._parse_admonition, ...)`.
    Admonition(&'static str),
    /// `_parse_attributes_section`.
    Attributes,
    /// `_parse_custom_generic_section`.
    CustomGeneric,
    /// `_parse_custom_params_style_section`.
    CustomParams,
    /// `_parse_custom_returns_style_section`.
    CustomReturns,
    /// `_parse_examples_section`.
    Examples,
    /// `_parse_keyword_arguments_section`.
    KeywordArguments,
    /// `_parse_methods_section`.
    Methods,
    /// `_parse_notes_section`.
    Notes,
    /// `_parse_other_parameters_section`.
    OtherParameters,
    /// `_parse_parameters_section`.
    Parameters,
    /// `_parse_raises_section`.
    Raises,
    /// `_parse_receives_section`.
    Receives,
    /// `_parse_references_section`.
    References,
    /// `_parse_returns_section`.
    Returns,
    /// `_parse_see_also_section`.
    SeeAlso,
    /// `_parse_warns_section`.
    Warns,
    /// `_parse_yields_section`.
    Yields,
}

/// The sections every docstring knows (`self._sections`).
const SECTIONS: [(&str, Section); 34] = [
    ("args", Section::Parameters),
    ("arguments", Section::Parameters),
    ("attention", Section::Admonition("attention")),
    ("attributes", Section::Attributes),
    ("caution", Section::Admonition("caution")),
    ("danger", Section::Admonition("danger")),
    ("error", Section::Admonition("error")),
    ("example", Section::Examples),
    ("examples", Section::Examples),
    ("hint", Section::Admonition("hint")),
    ("important", Section::Admonition("important")),
    ("keyword args", Section::KeywordArguments),
    ("keyword arguments", Section::KeywordArguments),
    ("methods", Section::Methods),
    ("note", Section::Admonition("note")),
    ("notes", Section::Notes),
    ("other parameters", Section::OtherParameters),
    ("parameters", Section::Parameters),
    ("receive", Section::Receives),
    ("receives", Section::Receives),
    ("return", Section::Returns),
    ("returns", Section::Returns),
    ("raise", Section::Raises),
    ("raises", Section::Raises),
    ("references", Section::References),
    ("see also", Section::SeeAlso),
    ("tip", Section::Admonition("tip")),
    ("todo", Section::Admonition("todo")),
    ("warning", Section::Admonition("warning")),
    ("warnings", Section::Admonition("warning")),
    ("warn", Section::Warns),
    ("warns", Section::Warns),
    ("yield", Section::Yields),
    ("yields", Section::Yields),
];

/// What all docstrings of one conversion share: the settings, the class
/// and the sections.
struct Config<'a> {
    options: &'a DocstringOptions,
    style: Style,
    sections: HashMap<String, Section>,
}

impl<'a> Config<'a> {
    fn new(options: &'a DocstringOptions, style: Style) -> Self {
        let mut sections: HashMap<String, Section> = SECTIONS
            .iter()
            .map(|&(name, section)| (name.to_owned(), section))
            .collect();
        // `_load_custom_sections`
        for entry in &options.custom_sections {
            match entry {
                crate::CustomSection::Generic(name) => {
                    sections.insert(name.to_lowercase(), Section::CustomGeneric);
                }
                crate::CustomSection::Alias(name, target) => {
                    let section = match target.as_str() {
                        "params_style" => Section::CustomParams,
                        "returns_style" => Section::CustomReturns,
                        _ => sections
                            .get(&target.to_lowercase())
                            .copied()
                            .unwrap_or(Section::CustomGeneric),
                    };
                    sections.insert(name.to_lowercase(), section);
                }
            }
        }
        Config {
            options,
            style,
            sections,
        }
    }
}

/// A field: its name, type and description.
type Field = (String, String, Vec<String>);

/// A docstring being parsed: napoleon's `GoogleDocstring` or
/// `NumpyDocstring` object.
struct Docstring<'a> {
    config: &'a Config<'a>,
    what: &'a str,
    name: &'a str,
    /// How deep the docstring is nested in descriptions.
    depth: usize,
    /// The lines (`self._lines`, a deque): those from `pos` on are left.
    lines: Vec<String>,
    pos: usize,
    /// `self._parsed_lines`.
    parsed: Vec<String>,
    /// `self._is_in_section`.
    in_section: bool,
    /// `self._section_indent`.
    section_indent: usize,
    /// What napoleon logs as warnings.
    warnings: Vec<String>,
}

impl<'a> Docstring<'a> {
    fn new(
        config: &'a Config<'a>,
        lines: Vec<String>,
        what: &'a str,
        name: &'a str,
        depth: usize,
    ) -> Self {
        Docstring {
            config,
            what,
            name,
            depth,
            lines: lines.into_iter().map(|l| rstrip(&l).to_owned()).collect(),
            pos: 0,
            parsed: Vec::new(),
            in_section: false,
            section_indent: 0,
            warnings: Vec::new(),
        }
    }

    fn options(&self) -> &'a DocstringOptions {
        self.config.options
    }

    fn numpy(&self) -> bool {
        self.config.style == Style::Numpy
    }

    /// `self._lines.get(n)`, `None` for the sentinel.
    fn peek(&self, n: usize) -> Option<&str> {
        self.lines.get(self.pos + n).map(String::as_str)
    }

    /// `bool(self._lines)`.
    fn has_lines(&self) -> bool {
        self.pos < self.lines.len()
    }

    /// `self._lines.next()`, `None` for `StopIteration`.
    fn next_line(&mut self) -> Option<String> {
        let line = self.lines.get_mut(self.pos).map(std::mem::take)?;
        self.pos += 1;
        Some(line)
    }

    /// `self.__class__(lines, self._config).lines()`.
    fn nested(&mut self, lines: Vec<String>) -> Vec<String> {
        if self.depth >= MAX_DEPTH {
            return lines.iter().map(|l| rstrip(l).to_owned()).collect();
        }
        run(
            self.config,
            lines,
            "object",
            "",
            self.depth + 1,
            &mut self.warnings,
        )
    }

    /// `_convert_type_spec` with the settings' type aliases.
    fn convert_type(&mut self, spec: &str) -> String {
        convert_type_spec(spec, &self.options().type_aliases, &mut self.warnings)
    }

    /// `_consume_indented_block`.
    fn consume_indented_block(&mut self, indent: usize) -> Vec<String> {
        let mut lines = Vec::new();
        while !self.is_section_break()
            && self
                .peek(0)
                .is_some_and(|l| l.is_empty() || is_indented(l, indent))
        {
            lines.extend(self.next_line());
        }
        lines
    }

    /// `_consume_contiguous`.
    fn consume_contiguous(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while self.peek(0).is_some_and(|l| !l.is_empty()) && !self.is_section_header() {
            lines.extend(self.next_line());
        }
        lines
    }

    /// `_consume_empty`.
    fn consume_empty(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while self.peek(0) == Some("") {
            lines.extend(self.next_line());
        }
        lines
    }

    /// `_consume_field` of either class.
    fn consume_field(&mut self, parse_type: bool, prefer_type: bool) -> Option<Field> {
        if self.numpy() {
            self.consume_numpy_field(parse_type, prefer_type)
        } else {
            self.consume_google_field(parse_type, prefer_type)
        }
    }

    /// `GoogleDocstring._consume_field`.
    fn consume_google_field(&mut self, parse_type: bool, prefer_type: bool) -> Option<Field> {
        let line = self.next_line()?;
        let (before, _colon, desc) = partition_field_on_colon(&line);
        let mut name = before.clone();
        let mut type_ = String::new();
        if parse_type && let Some((group1, group2)) = regex::google_typed_arg(&before) {
            py_strip(&group1).clone_into(&mut name);
            type_ = group2;
        }
        let mut name = self.escape_args_and_kwargs(&name);
        if prefer_type && type_.is_empty() {
            std::mem::swap(&mut type_, &mut name);
        }
        if !type_.is_empty() && self.options().preprocess_types {
            type_ = self.convert_type(&type_);
        }
        let indent = get_indent(&line) + 1;
        let block = self.consume_indented_block(indent);
        let mut descs = vec![desc];
        descs.extend(dedent(&block));
        Some((name, type_, self.nested(descs)))
    }

    /// `NumpyDocstring._consume_field`.
    fn consume_numpy_field(&mut self, parse_type: bool, prefer_type: bool) -> Option<Field> {
        let line = self.next_line()?;
        let (name, type_) = if parse_type {
            let (name, _, type_) = partition_field_on_colon(&line);
            (name, type_)
        } else {
            (line.clone(), String::new())
        };
        let mut name = self.escape_args_and_kwargs(py_strip(&name));
        let mut type_ = py_strip(&type_).to_owned();
        // `_lookup_annotation` finds no type without an object.
        if prefer_type && type_.is_empty() {
            std::mem::swap(&mut type_, &mut name);
        }
        if self.options().preprocess_types {
            type_ = self.convert_type(&type_);
        }
        let indent = get_indent(&line) + 1;
        let block = self.consume_indented_block(indent);
        let desc = dedent(&block);
        Some((name, type_, self.nested(desc)))
    }

    /// `_consume_fields`.
    fn consume_fields(
        &mut self,
        parse_type: bool,
        prefer_type: bool,
        multiple: bool,
    ) -> Vec<Field> {
        self.consume_empty();
        let mut fields = Vec::new();
        while !self.is_section_break() {
            let Some((name, type_, desc)) = self.consume_field(parse_type, prefer_type) else {
                break;
            };
            if multiple && !name.is_empty() {
                for name in name.split(',') {
                    fields.push((py_strip(name).to_owned(), type_.clone(), desc.clone()));
                }
            } else if !name.is_empty() || !type_.is_empty() || !desc.is_empty() {
                fields.push((name, type_, desc));
            }
        }
        fields
    }

    /// `_consume_inline_attribute`, `None` when there is no line.
    fn consume_inline_attribute(&mut self) -> Option<(String, Vec<String>)> {
        let line = self.next_line()?;
        let (mut type_, colon, mut desc) = partition_field_on_colon(&line);
        if colon.is_empty() || desc.is_empty() {
            std::mem::swap(&mut type_, &mut desc);
            desc.push_str(&colon);
        }
        let rest = self.consume_to_end();
        let mut descs = vec![desc];
        descs.extend(dedent(&rest));
        Some((type_, self.nested(descs)))
    }

    /// `_consume_returns_section` of either class.
    fn consume_returns_section(&mut self, preprocess_types: bool) -> Vec<Field> {
        if self.numpy() {
            return self.consume_fields(true, true, false);
        }
        let lines = dedent(&self.consume_to_next_section());
        let Some(first) = lines.first() else {
            return Vec::new();
        };
        let (before, colon, after) = partition_field_on_colon(first);
        let mut type_ = String::new();
        let mut desc = lines.clone();
        if !colon.is_empty() {
            let rest = lines.iter().skip(1).cloned();
            desc = if after.is_empty() {
                rest.collect()
            } else {
                std::iter::once(after).chain(rest).collect()
            };
            type_ = before;
        }
        if !type_.is_empty() && preprocess_types && self.options().preprocess_types {
            type_ = self.convert_type(&type_);
        }
        vec![(String::new(), type_, self.nested(desc))]
    }

    /// `_consume_section_header` of either class.
    fn consume_section_header(&mut self) -> String {
        let section = self.next_line().unwrap_or_default();
        if self.numpy() {
            if !regex::directive(&section) {
                // The underline.
                self.next_line();
            }
            return section;
        }
        let stripped = section.trim_matches(':');
        if self.config.sections.contains_key(&stripped.to_lowercase()) {
            return stripped.to_owned();
        }
        section
    }

    /// `_consume_to_end`.
    fn consume_to_end(&mut self) -> Vec<String> {
        let rest = self.lines.split_off(self.pos.min(self.lines.len()));
        self.pos = self.lines.len();
        rest
    }

    /// `_consume_to_next_section`.
    fn consume_to_next_section(&mut self) -> Vec<String> {
        self.consume_empty();
        let mut lines = Vec::new();
        while !self.is_section_break() {
            let Some(line) = self.next_line() else {
                break;
            };
            lines.push(line);
        }
        lines.extend(self.consume_empty());
        lines
    }

    /// `_escape_args_and_kwargs` of either class.
    fn escape_args_and_kwargs(&self, name: &str) -> String {
        if self.numpy() && name.contains(", ") {
            return name
                .split(", ")
                .map(escape_args_and_kwargs)
                .collect::<Vec<_>>()
                .join(", ");
        }
        escape_args_and_kwargs(name)
    }

    /// `_get_current_indent`.
    fn get_current_indent(&self, peek_ahead: usize) -> usize {
        let mut n = peek_ahead;
        while let Some(line) = self.peek(n) {
            if !line.is_empty() {
                return get_indent(line);
            }
            n += 1;
        }
        0
    }

    /// `_is_section_header` of either class.
    fn is_section_header(&self) -> bool {
        let Some(line) = self.peek(0) else {
            return false;
        };
        let section = line.to_lowercase();
        if self.numpy() {
            if self.config.sections.contains_key(&section)
                && let Some(underline) = self.peek(1)
            {
                return regex::numpy_section(underline);
            }
            // `_directive_sections`
            return regex::directive(&section) && section.starts_with(".. index::");
        }
        if regex::google_section(&section)
            && self.config.sections.contains_key(section.trim_matches(':'))
        {
            let header_indent = get_indent(&section);
            let section_indent = self.get_current_indent(1);
            return section_indent > header_indent;
        }
        false
    }

    /// `_is_section_break` of either class.
    fn is_section_break(&self) -> bool {
        let Some(line) = self.peek(0) else {
            return true;
        };
        self.is_section_header()
            || (self.numpy() && line.is_empty() && self.peek(1) == Some(""))
            || (self.in_section && !line.is_empty() && !is_indented(line, self.section_indent))
    }

    /// `_parse`.
    fn parse(&mut self) {
        self.parsed = self.consume_empty();
        if !self.name.is_empty() && matches!(self.what, "attribute" | "data" | "property") {
            // `StopIteration` when there is no line is suppressed.
            if let Some(lines) = self.parse_attribute_docstring() {
                self.parsed.extend(lines);
            }
            return;
        }
        while self.has_lines() {
            let start = self.pos;
            let lines = if self.is_section_header() {
                self.parse_section()
            } else if self.parsed.is_empty() {
                let mut lines = self.consume_contiguous();
                lines.extend(self.consume_empty());
                lines
            } else {
                self.consume_to_next_section()
            };
            self.parsed.extend(lines);
            if self.pos == start {
                // Not reached: every step consumes lines.
                let line = self.next_line();
                self.parsed.extend(line);
            }
        }
    }

    /// A section of `_parse`: its header and content.
    fn parse_section(&mut self) -> Vec<String> {
        let section = self.consume_section_header();
        self.in_section = true;
        self.section_indent = self.get_current_indent(0);
        let lines = if regex::directive(&section) {
            let mut lines = vec![section];
            lines.extend(self.consume_to_next_section());
            lines
        } else {
            let kind = self
                .config
                .sections
                .get(&section.to_lowercase())
                .copied()
                .unwrap_or(Section::CustomGeneric);
            self.parse_section_kind(kind, &section)
        };
        self.in_section = false;
        self.section_indent = 0;
        lines
    }

    /// `self._sections[section.lower()](section)`.
    fn parse_section_kind(&mut self, kind: Section, section: &str) -> Vec<String> {
        let options = self.options();
        match kind {
            Section::Admonition(admonition) => self.parse_admonition(admonition),
            Section::Attributes => self.parse_attributes_section(),
            Section::CustomGeneric => self.parse_generic_section(section, false),
            Section::CustomParams => {
                let fields = self.consume_fields(true, false, false);
                format_fields(section, fields)
            }
            Section::CustomReturns | Section::Yields => {
                let fields = self.consume_returns_section(true);
                format_fields(
                    if kind == Section::Yields {
                        "Yields"
                    } else {
                        section
                    },
                    fields,
                )
            }
            Section::Examples => {
                let label = match section.to_lowercase().as_str() {
                    "example" => "Example",
                    "examples" => "Examples",
                    _ => section,
                };
                self.parse_generic_section(label, options.use_admonition_for_examples)
            }
            Section::KeywordArguments => {
                let fields = self.consume_fields(true, false, false);
                if options.use_keyword {
                    format_docutils_params(fields, "keyword", "kwtype")
                } else {
                    format_fields("Keyword Arguments", fields)
                }
            }
            Section::Methods => self.parse_methods_section(),
            Section::Notes => self.parse_generic_section("Notes", options.use_admonition_for_notes),
            Section::OtherParameters => self.parse_parameters_section("Other Parameters"),
            Section::Parameters => self.parse_parameters_section("Parameters"),
            Section::Raises => self.parse_raises_section(),
            Section::Receives => self.parse_parameters_section("Receives"),
            Section::References => {
                self.parse_generic_section("References", options.use_admonition_for_references)
            }
            Section::Returns => self.parse_returns_section(),
            Section::SeeAlso => self.parse_see_also_section(),
            Section::Warns => {
                let fields = self.consume_fields(true, false, false);
                format_fields("Warns", fields)
            }
        }
    }

    /// `_parse_admonition`.
    fn parse_admonition(&mut self, admonition: &str) -> Vec<String> {
        let lines = self.consume_to_next_section();
        format_admonition(admonition, lines)
    }

    /// `_parse_attribute_docstring`, `None` when there is no line.
    fn parse_attribute_docstring(&mut self) -> Option<Vec<String>> {
        let (type_, desc) = self.consume_inline_attribute()?;
        let mut lines = format_field("", "", desc);
        if !type_.is_empty() {
            lines.push(String::new());
            lines.push(format!(":type: {type_}"));
        }
        Some(lines)
    }

    /// `_parse_attributes_section`.
    fn parse_attributes_section(&mut self) -> Vec<String> {
        let use_ivar = self.options().use_ivar;
        let mut lines = Vec::new();
        // `_lookup_annotation` finds no type without an object.
        for (name, type_, desc) in self.consume_fields(true, false, false) {
            if use_ivar {
                lines.extend(format_block(&format!(":ivar {name}: "), &desc));
                if !type_.is_empty() {
                    lines.push(format!(":vartype {name}: {type_}"));
                }
            } else {
                lines.push(format!(".. attribute:: {name}"));
                lines.push(String::new());
                lines.extend(indent(&format_field("", "", desc), 3));
                if !type_.is_empty() {
                    lines.push(String::new());
                    lines.extend(indent(&[format!(":type: {type_}")], 3));
                }
                lines.push(String::new());
            }
        }
        if use_ivar {
            lines.push(String::new());
        }
        lines
    }

    /// `_parse_generic_section`.
    fn parse_generic_section(&mut self, section: &str, use_admonition: bool) -> Vec<String> {
        let lines = dedent(&strip_empty(self.consume_to_next_section()));
        let (header, lines) = if use_admonition {
            (format!(".. admonition:: {section}"), indent(&lines, 3))
        } else {
            (format!(".. rubric:: {section}"), lines)
        };
        let mut result = vec![header, String::new()];
        if !lines.is_empty() {
            result.extend(lines);
            result.push(String::new());
        }
        result
    }

    /// `_parse_methods_section`.
    fn parse_methods_section(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        for (name, _, desc) in self.consume_fields(false, false, false) {
            lines.push(format!(".. method:: {name}"));
            if !desc.is_empty() {
                lines.push(String::new());
                lines.extend(indent(&desc, 3));
            }
            lines.push(String::new());
        }
        lines
    }

    /// `_parse_parameters_section`, `_parse_other_parameters_section` and
    /// `_parse_receives_section`, with the label of their fields.
    fn parse_parameters_section(&mut self, label: &str) -> Vec<String> {
        if self.options().use_param {
            // Several parameters at once (`x, y: int`).
            let fields = self.consume_fields(true, false, true);
            format_docutils_params(fields, "param", "type")
        } else {
            let fields = self.consume_fields(true, false, false);
            format_fields(label, fields)
        }
    }

    /// `_parse_raises_section`.
    fn parse_raises_section(&mut self) -> Vec<String> {
        let fields = self.consume_fields(false, true, false);
        let mut lines = Vec::new();
        for (_, type_, desc) in fields {
            let type_ = match regex::name_rgx(&type_).and_then(|m| m.name) {
                Some(name) if !name.is_empty() => name,
                _ if regex::xref(&type_) => {
                    // `_type[pos + 1 : -1]`
                    let start = type_.find('`').map_or(0, |pos| pos + 1);
                    let end = type_.char_indices().last().map_or(0, |(i, _)| i);
                    type_.get(start..end).unwrap_or_default().to_owned()
                }
                _ => type_,
            };
            let type_ = if type_.is_empty() {
                type_
            } else {
                format!(" {type_}")
            };
            let desc = strip_empty(desc);
            let descs = if desc.iter().any(|l| !l.is_empty()) {
                format!(" {}", desc.join("\n    "))
            } else {
                String::new()
            };
            lines.push(format!(":raises{type_}:{descs}"));
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    /// `_parse_returns_section`.
    fn parse_returns_section(&mut self) -> Vec<String> {
        let fields = self.consume_returns_section(false);
        let multi = fields.len() > 1;
        let use_rtype = !multi && self.options().use_rtype;
        let mut lines = Vec::new();
        for (name, type_, desc) in fields {
            let field = format_field(&name, if use_rtype { "" } else { &type_ }, desc);
            if multi {
                let prefix = if lines.is_empty() {
                    ":returns: * "
                } else {
                    "          * "
                };
                lines.extend(format_block(prefix, &field));
            } else {
                // `:returns:` only if there is something to say.
                if field.iter().any(|l| !l.is_empty()) {
                    lines.extend(format_block(":returns: ", &field));
                }
                if !type_.is_empty() && use_rtype {
                    lines.push(format!(":rtype: {type_}"));
                    lines.push(String::new());
                }
            }
        }
        if lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(String::new());
        }
        lines
    }

    /// `_parse_see_also_section` of either class.
    fn parse_see_also_section(&mut self) -> Vec<String> {
        if !self.numpy() {
            return self.parse_admonition("seealso");
        }
        let lines = self.consume_to_next_section();
        match see_also::parse_numpydoc_see_also_section(&lines, &self.options().type_aliases) {
            Some(parsed) => parsed,
            // `ValueError`
            None => format_admonition("seealso", lines),
        }
    }
}

/// Python's `str.rstrip()`.
fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// `_partition_field_on_colon`: the text before the first colon outside
/// cross-references and code, the colon, and the text after it.
fn partition_field_on_colon(line: &str) -> (String, String, String) {
    let mut before = String::new();
    let mut after = String::new();
    let mut colon = "";
    for (i, source) in regex::xref_or_code_split(line).iter().enumerate() {
        if !colon.is_empty() {
            after.push_str(source);
        } else if i % 2 == 0
            && let Some(at) = regex::single_colon(source)
        {
            colon = ":";
            before.push_str(source.get(..at).unwrap_or_default());
            after.push_str(source.get(at + 1..).unwrap_or_default());
        } else {
            before.push_str(source);
        }
    }
    (
        py_strip(&before).to_owned(),
        colon.to_owned(),
        py_strip(&after).to_owned(),
    )
}

/// `_escape_args_and_kwargs` of `GoogleDocstring`: `*args` and `**kwargs`
/// escaped.
fn escape_args_and_kwargs(name: &str) -> String {
    if let Some(rest) = name.strip_prefix("**") {
        format!(r"\*\*{rest}")
    } else if let Some(rest) = name.strip_prefix('*') {
        format!(r"\*{rest}")
    } else {
        name.to_owned()
    }
}

/// `_dedent`: the common indentation removed.
fn dedent(lines: &[String]) -> Vec<String> {
    let min_indent = get_min_indent(lines);
    lines
        .iter()
        .map(|l| l.chars().skip(min_indent).collect())
        .collect()
}

/// `_get_indent`: the number of whitespace characters at the start.
fn get_indent(line: &str) -> usize {
    line.chars().take_while(|&c| is_space(c)).count()
}

/// `_get_initial_indent`: the indentation of the first non-empty line.
fn get_initial_indent(lines: &[String]) -> usize {
    lines
        .iter()
        .find(|l| !l.is_empty())
        .map_or(0, |l| get_indent(l))
}

/// `_get_min_indent`: the smallest indentation of the non-empty lines.
fn get_min_indent(lines: &[String]) -> usize {
    lines
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| get_indent(l))
        .min()
        .unwrap_or(0)
}

/// `_indent`.
fn indent(lines: &[String], n: usize) -> Vec<String> {
    let padding = " ".repeat(n);
    lines.iter().map(|l| format!("{padding}{l}")).collect()
}

/// `_is_indented`: whether `line` starts with at least `indent`
/// whitespace characters and something after them.
fn is_indented(line: &str, indent: usize) -> bool {
    for (i, c) in line.chars().enumerate() {
        if i >= indent {
            return true;
        } else if !is_space(c) {
            return false;
        }
    }
    false
}

/// `_is_list`.
fn is_list(lines: &[String]) -> bool {
    let Some(first) = lines.first() else {
        return false;
    };
    if regex::bullet_list(first) || regex::enumerated_list(first) {
        return true;
    }
    if lines.len() < 2 || first.ends_with("::") {
        return false;
    }
    let indent = get_indent(first);
    let next_indent = lines
        .iter()
        .skip(1)
        .find(|l| !l.is_empty())
        .map_or(indent, |l| get_indent(l));
    next_indent > indent
}

/// `_strip_empty`: the empty lines at the start and end removed.
fn strip_empty(lines: Vec<String>) -> Vec<String> {
    let Some(start) = lines.iter().position(|l| !l.is_empty()) else {
        return Vec::new();
    };
    let end = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(start, |e| e + 1);
    lines
        .into_iter()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

/// `_fix_field_desc`.
fn fix_field_desc(desc: Vec<String>) -> Vec<String> {
    let blank_first = |desc: Vec<String>| std::iter::once(String::new()).chain(desc).collect();
    if is_list(&desc) {
        return blank_first(desc);
    }
    let Some(first) = desc.first().filter(|f| f.ends_with("::")) else {
        return desc;
    };
    let block = desc.get(1..).unwrap_or_default();
    if get_initial_indent(block) > get_indent(first) {
        blank_first(desc)
    } else {
        let mut fixed = vec![String::new(), first.clone()];
        fixed.extend(indent(block, 4));
        fixed
    }
}

/// `_format_admonition`.
fn format_admonition(admonition: &str, lines: Vec<String>) -> Vec<String> {
    let lines = strip_empty(lines);
    match lines.as_slice() {
        [] => vec![format!(".. {admonition}::"), String::new()],
        [line] => vec![
            format!(".. {admonition}:: {}", py_strip(line)),
            String::new(),
        ],
        _ => {
            let mut result = vec![format!(".. {admonition}::"), String::new()];
            result.extend(indent(&dedent(&lines), 3));
            result.push(String::new());
            result
        }
    }
}

/// `_format_block`: `prefix` before the first line, its width of spaces
/// before the others.
fn format_block(prefix: &str, lines: &[String]) -> Vec<String> {
    if lines.is_empty() {
        return vec![prefix.to_owned()];
    }
    let padding = " ".repeat(prefix.chars().count());
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if i == 0 {
                rstrip(&format!("{prefix}{line}")).to_owned()
            } else if line.is_empty() {
                String::new()
            } else {
                format!("{padding}{line}")
            }
        })
        .collect()
}

/// `_format_docutils_params`.
fn format_docutils_params(fields: Vec<Field>, field_role: &str, type_role: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for (name, type_, desc) in fields {
        let desc = strip_empty(desc);
        if desc.iter().any(|l| !l.is_empty()) {
            let desc = fix_field_desc(desc);
            lines.extend(format_block(&format!(":{field_role} {name}: "), &desc));
        } else {
            lines.push(format!(":{field_role} {name}:"));
        }
        if !type_.is_empty() {
            lines.push(format!(":{type_role} {name}: {type_}"));
        }
    }
    lines.push(String::new());
    lines
}

/// `_format_field`.
fn format_field(name: &str, type_: &str, desc: Vec<String>) -> Vec<String> {
    let desc = strip_empty(desc);
    let has_desc = desc.iter().any(|l| !l.is_empty());
    let separator = if has_desc { " -- " } else { "" };
    let field = match (name.is_empty(), type_.is_empty()) {
        (false, false) if type_.contains('`') => format!("**{name}** ({type_}){separator}"),
        (false, false) => format!("**{name}** (*{type_}*){separator}"),
        (false, true) => format!("**{name}**{separator}"),
        (true, false) if type_.contains('`') => format!("{type_}{separator}"),
        (true, false) => format!("*{type_}*{separator}"),
        (true, true) => String::new(),
    };
    if !has_desc {
        return vec![field];
    }
    let mut desc = fix_field_desc(desc).into_iter();
    match desc.next() {
        Some(first) if !first.is_empty() => std::iter::once(field + &first).chain(desc).collect(),
        Some(first) => [field, first].into_iter().chain(desc).collect(),
        None => vec![field],
    }
}

/// `_format_fields`.
fn format_fields(field_type: &str, fields: Vec<Field>) -> Vec<String> {
    let field_type = format!(":{}:", py_strip(field_type));
    let padding = " ".repeat(field_type.chars().count());
    let multi = fields.len() > 1;
    let mut lines = Vec::new();
    for (name, type_, desc) in fields {
        let field = format_field(&name, &type_, desc);
        let prefix = if !multi {
            format!("{field_type} ")
        } else if lines.is_empty() {
            format!("{field_type} * ")
        } else {
            format!("{padding} * ")
        };
        lines.extend(format_block(&prefix, &field));
    }
    if lines.last().is_some_and(|l: &String| !l.is_empty()) {
        lines.push(String::new());
    }
    lines
}
