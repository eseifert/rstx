// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Python docstrings as reStructuredText.
//!
//! This crate is an implementation detail of the `rstx` crate, released with
//! it in lockstep: its API may change in any release. Depend on `rstx`,
//! which uses it.
//!
//! [`convert`] turns a docstring into standard reStructuredText, which the
//! unchanged parser then parses: it removes the indentation as Python's
//! `inspect.cleandoc` does, optionally turns Markdown code fences into
//! `code-block` directives, and converts the sections of the Google and
//! NumPy conventions as Sphinx's napoleon extension does (`Args:` become
//! `:param:` fields, `Returns:` `:returns:` and `:rtype:`, `Note:` a note,
//! and so on). The result maps positions back to the docstring
//! ([`Converted::source_offset`]), so that diagnostics point into it.
//!
//! The crate does no I/O and imports no Python.

mod napoleon;

/// The convention a docstring follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum DocstringStyle {
    /// Both conventions, as napoleon with both enabled: NumPy's sections,
    /// then Google's, are converted; plain reStructuredText stays as it is.
    #[default]
    Auto,
    /// Plain reStructuredText (with Sphinx's fields such as `:param x:`).
    Rest,
    /// Google's sections (`Args:`, `Returns:`, ...).
    Google,
    /// NumPy's sections (`Parameters` underlined with `-`, ...).
    Numpy,
}

/// A section napoleon does not know (`napoleon_custom_sections`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CustomSection {
    /// A section of this name, shown as a generic section.
    Generic(String),
    /// A section of the first name, parsed as the section of the second:
    /// a known section, or `params_style` or `returns_style` for the
    /// style of the parameters or returns sections.
    Alias(String, String),
}

/// How a docstring is converted: napoleon's settings that matter for a
/// single docstring.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DocstringOptions {
    /// The convention of the docstring.
    pub style: DocstringStyle,
    /// What the docstring documents, as autodoc names it (`function`,
    /// `class`, `attribute`, `module`, ...; napoleon's `what`); `object`
    /// by default.
    pub what: String,
    /// The name of what the docstring documents (napoleon's `name`).
    pub name: String,
    /// `Example` and `Examples` sections as admonitions, not rubrics.
    pub use_admonition_for_examples: bool,
    /// `Notes` sections as admonitions.
    pub use_admonition_for_notes: bool,
    /// `References` sections as admonitions.
    pub use_admonition_for_references: bool,
    /// Attributes as `:ivar:` fields, not `attribute` directives.
    pub use_ivar: bool,
    /// Parameters as `:param:` and `:type:` fields (on by default).
    pub use_param: bool,
    /// Return types as `:rtype:` fields (on by default).
    pub use_rtype: bool,
    /// Keyword arguments as `:keyword:` and `:kwtype:` fields (on by
    /// default).
    pub use_keyword: bool,
    /// Types as cross-references (`napoleon_preprocess_types`).
    pub preprocess_types: bool,
    /// Translations of type names (`napoleon_type_aliases`).
    pub type_aliases: Vec<(String, String)>,
    /// More sections (`napoleon_custom_sections`).
    pub custom_sections: Vec<CustomSection>,
    /// Markdown code fences (```` ```lang ````) as `code-block` directives.
    pub markdown_fences: bool,
}

impl Default for DocstringOptions {
    fn default() -> Self {
        DocstringOptions {
            style: DocstringStyle::Auto,
            what: "object".to_owned(),
            name: String::new(),
            use_admonition_for_examples: false,
            use_admonition_for_notes: false,
            use_admonition_for_references: false,
            use_ivar: false,
            use_param: true,
            use_rtype: true,
            use_keyword: true,
            preprocess_types: false,
            type_aliases: Vec::new(),
            custom_sections: Vec::new(),
            markdown_fences: false,
        }
    }
}

/// A docstring converted to reStructuredText.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    text: String,
    /// The lines of `text`: their start in `text` and where they come from.
    lines: Vec<LineOrigin>,
    /// The length of the docstring.
    source_len: usize,
    warnings: Vec<String>,
}

/// Where a line of the reStructuredText comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LineOrigin {
    /// Its start in the reStructuredText.
    start: usize,
    /// Where the docstring line it was made from starts (its text).
    line_source: usize,
    /// Where in the line the text copied from the docstring starts.
    at: usize,
    /// Where that text is in the docstring.
    source: usize,
    /// How many of its bytes map one to one from `source` on.
    copied: usize,
}

impl Converted {
    /// The reStructuredText.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The warnings of the conversion, as napoleon logs them (such as
    /// `invalid value set (missing closing brace): {a`).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The offset in the docstring of the byte at `offset` in the
    /// reStructuredText: exact in text copied from the docstring, else the
    /// start of the docstring line it was made from.
    pub fn source_offset(&self, offset: usize) -> usize {
        let index = self
            .lines
            .partition_point(|l| l.start <= offset)
            .saturating_sub(1);
        let Some(line) = self.lines.get(index) else {
            return 0;
        };
        let within = offset - line.start.min(offset);
        let mapped = if within < line.at {
            line.line_source
        } else if within - line.at < line.copied {
            line.source + (within - line.at)
        } else {
            line.source + line.copied
        };
        mapped.min(self.source_len)
    }
}

/// Converts the docstring `text` to reStructuredText.
pub fn convert(text: &str, options: &DocstringOptions) -> Converted {
    let cleaned = cleandoc(text);
    let mut lines: Vec<String> = cleaned.iter().map(|l| l.text.clone()).collect();
    if options.markdown_fences {
        lines = fences(&lines);
    }
    let mut warnings = Vec::new();
    let lines = match options.style {
        DocstringStyle::Rest => lines,
        DocstringStyle::Google => napoleon::google(&lines, options, &mut warnings),
        DocstringStyle::Numpy => napoleon::numpy(&lines, options, &mut warnings),
        DocstringStyle::Auto => {
            let numpy = napoleon::numpy(&lines, options, &mut warnings);
            napoleon::google(&numpy, options, &mut warnings)
        }
    };
    let mut out = String::new();
    let mut origins = Vec::with_capacity(lines.len());
    let mut next = 0;
    for line in &lines {
        let (mut origin, found) = align(line, &cleaned, next);
        if let Some(found) = found {
            next = found;
        }
        origin.start = out.len();
        origins.push(origin);
        out.push_str(line);
        out.push('\n');
    }
    Converted {
        text: out,
        lines: origins,
        source_len: text.len(),
        warnings,
    }
}

/// What napoleon makes of `text` in `style` (`GoogleDocstring` or
/// `NumpyDocstring`, or both for [`DocstringStyle::Auto`]): its lines
/// joined, without `cleandoc`. For tests against napoleon.
#[doc(hidden)]
pub fn napoleon(text: &str, options: &DocstringOptions) -> String {
    let lines: Vec<String> = splitlines(text).map(str::to_owned).collect();
    let mut warnings = Vec::new();
    let lines = match options.style {
        DocstringStyle::Rest => lines,
        DocstringStyle::Google => napoleon::google(&lines, options, &mut warnings),
        DocstringStyle::Numpy => napoleon::numpy(&lines, options, &mut warnings),
        DocstringStyle::Auto => {
            let numpy = napoleon::numpy(&lines, options, &mut warnings);
            napoleon::google(&numpy, options, &mut warnings)
        }
    };
    lines.join("\n")
}

/// What napoleon makes of the lines `lines` (as [`napoleon`], for inputs
/// given as lists of lines). For tests against napoleon.
#[doc(hidden)]
pub fn napoleon_lines(lines: &[String], options: &DocstringOptions) -> String {
    let lines: Vec<String> = lines.iter().map(|l| l.trim_end().to_owned()).collect();
    let mut warnings = Vec::new();
    let lines = match options.style {
        DocstringStyle::Rest => lines,
        DocstringStyle::Google => napoleon::google(&lines, options, &mut warnings),
        DocstringStyle::Numpy => napoleon::numpy(&lines, options, &mut warnings),
        DocstringStyle::Auto => {
            let numpy = napoleon::numpy(&lines, options, &mut warnings);
            napoleon::google(&numpy, options, &mut warnings)
        }
    };
    lines.join("\n")
}

/// Python's `str.splitlines()`.
fn splitlines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        for (i, c) in rest.char_indices() {
            let len = match c {
                '\r' if rest.get(i + 1..).is_some_and(|r| r.starts_with('\n')) => 2,
                '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}'
                | '\u{2028}' | '\u{2029}' => c.len_utf8(),
                _ => continue,
            };
            let line = rest.get(..i).unwrap_or_default();
            rest = rest.get(i + len..).unwrap_or_default();
            return Some(line);
        }
        let line = rest;
        rest = "";
        Some(line)
    })
}

/// A line of the cleaned docstring and where its text starts in the
/// docstring.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CleanLine {
    text: String,
    /// The offset in the docstring of the first byte of `text`.
    source: usize,
    /// Whether `text` is the docstring's bytes from `source` on (no tabs
    /// were expanded in it).
    exact: bool,
}

/// Python's `inspect.cleandoc`: tabs expanded, the first line's leading
/// whitespace and the common indentation of the others removed, and
/// leading and trailing blank lines dropped.
fn cleandoc(text: &str) -> Vec<CleanLine> {
    // The lines (split at `\n`, as `str.split('\n')`) and their starts.
    let mut raw = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        raw.push((start, line));
        start += line.len() + 1;
    }
    let expanded: Vec<(usize, String, bool)> = raw
        .iter()
        .map(|&(start, line)| (start, expand_tabs(line), !line.contains('\t')))
        .collect();
    let indent = |line: &str| line.len() - line.trim_start_matches(char::is_whitespace).len();
    let margin = expanded
        .iter()
        .skip(1)
        .filter(|(_, line, _)| !line.trim_start().is_empty())
        .map(|(_, line, _)| indent(line))
        .min()
        .unwrap_or(0);
    let mut lines: Vec<CleanLine> = expanded
        .into_iter()
        .enumerate()
        .map(|(i, (start, line, exact))| {
            let cut = if i == 0 {
                indent(&line)
            } else {
                margin.min(line.len())
            };
            // Cut at a character boundary.
            let cut = (0..=cut)
                .rev()
                .find(|&c| line.is_char_boundary(c))
                .unwrap_or(0);
            CleanLine {
                text: line.get(cut..).unwrap_or_default().to_owned(),
                source: start + if exact { cut } else { 0 },
                exact,
            }
        })
        .collect();
    while lines.last().is_some_and(|l| l.text.trim().is_empty()) {
        lines.pop();
    }
    let blank = lines
        .iter()
        .take_while(|l| l.text.trim().is_empty())
        .count();
    lines.drain(..blank);
    lines
}

/// Python's `str.expandtabs()` (tab stops every 8 columns).
fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = 8 - column % 8;
            out.extend(std::iter::repeat_n(' ', n));
            column += n;
        } else {
            out.push(c);
            column += 1;
        }
    }
    out
}

/// Markdown code fences as `code-block` directives: a line of three
/// backquotes and a language starts one (without a language, in the
/// current language), and a line of three backquotes with the same
/// indentation ends it.
fn fences(lines: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut open: Option<String> = None;
    for line in lines {
        let trimmed = line.trim_start();
        let indent = line.get(..line.len() - trimmed.len()).unwrap_or_default();
        match &open {
            Some(fence_indent) if trimmed.trim_end() == "```" && indent == fence_indent => {
                open = None;
                out.push(String::new());
            }
            Some(fence_indent) => {
                let rest = line.strip_prefix(fence_indent.as_str()).unwrap_or(trimmed);
                out.push(if rest.trim().is_empty() {
                    String::new()
                } else {
                    format!("{fence_indent}   {rest}")
                });
            }
            None => match trimmed.strip_prefix("```") {
                Some(language) if !language.contains('`') => {
                    let language = language.trim();
                    out.push(
                        format!("{indent}.. code-block:: {language}")
                            .trim_end()
                            .to_owned(),
                    );
                    out.push(String::new());
                    open = Some(indent.to_owned());
                }
                _ => out.push(line.clone()),
            },
        }
    }
    out
}

/// How many cleaned lines before and after the last one found a line of the
/// reStructuredText is searched in.
const SEARCH_BEHIND: usize = 16;
const SEARCH_AHEAD: usize = 64;

/// Where the reStructuredText line `line` comes from among the cleaned
/// lines, searched near `from` (napoleon rearranges lines only within a
/// section, and a bounded search keeps this linear), and the cleaned
/// line's index: the line's text in a docstring line (copied), else the
/// part after a field's name or a directive (`:param x: text`) in one.
fn align(line: &str, cleaned: &[CleanLine], from: usize) -> (LineOrigin, Option<usize>) {
    let nowhere = |source| LineOrigin {
        start: 0,
        line_source: source,
        at: 0,
        source,
        copied: 0,
    };
    let content = line.trim();
    if content.is_empty() {
        return (nowhere(cleaned.get(from).map_or(0, |l| l.source)), None);
    }
    let lead = line.len() - line.trim_start().len();
    let tail = content
        .strip_prefix(':')
        .and_then(|rest| rest.split_once(": ").map(|(_, t)| t))
        .or_else(|| content.split_once(":: ").map(|(_, t)| t))
        .unwrap_or(content)
        .trim();
    for part in [content, tail] {
        if part.is_empty() {
            continue;
        }
        let at = line.find(part).unwrap_or(lead);
        let window = from.saturating_sub(SEARCH_BEHIND)..(from + SEARCH_AHEAD).min(cleaned.len());
        for i in window
            .clone()
            .skip(SEARCH_BEHIND.min(from))
            .chain(window.take(SEARCH_BEHIND.min(from)))
        {
            let Some(clean) = cleaned.get(i) else {
                continue;
            };
            if let Some(found) = clean.text.find(part) {
                let indent = clean.text.len() - clean.text.trim_start().len();
                let origin = LineOrigin {
                    start: 0,
                    line_source: clean.source + indent.min(found),
                    at,
                    source: clean.source + found,
                    copied: if clean.exact { part.len() } else { 0 },
                };
                return (origin, Some(i));
            }
        }
    }
    (nowhere(cleaned.get(from).map_or(0, |l| l.source)), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[CleanLine]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn cleans_like_python() {
        let lines = cleandoc("  Summary.\n\n    More.\n      Indented.\n\t\n");
        assert_eq!(texts(&lines), ["Summary.", "", "More.", "  Indented."]);
        assert_eq!(lines.first().map(|l| l.source), Some(2));
        assert_eq!(lines.get(2).map(|l| l.source), Some(16));
        assert_eq!(cleandoc("\n \n"), [] as [CleanLine; 0]);
        assert_eq!(texts(&cleandoc("\n\n  a\n  b")), ["a", "b"]);
    }

    #[test]
    fn turns_fences_into_code_blocks() {
        let lines: Vec<String> = ["Text:", "", "```python", "x = 1", "", "```", "After."]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(
            fences(&lines),
            [
                "Text:",
                "",
                ".. code-block:: python",
                "",
                "   x = 1",
                "",
                "",
                "After."
            ]
        );
    }

    #[test]
    fn maps_positions_back() {
        let text = "Summary.\n\n    Args:\n        x (int): The x.\n";
        let options = DocstringOptions {
            style: DocstringStyle::Rest,
            ..DocstringOptions::default()
        };
        let converted = convert(text, &options);
        let rest = converted.text();
        let at = rest.find("The x").unwrap_or(0);
        assert_eq!(converted.source_offset(at), text.find("The x").unwrap_or(0));
    }
}
