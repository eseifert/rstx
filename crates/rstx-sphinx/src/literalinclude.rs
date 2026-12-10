// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `literalinclude` (`directives/code.py`): a code block with the
//! text of a file, or of the part of it its options select.
//!
//! The file is read through the host's resolver, as `include` reads its
//! file, and only with file insertion enabled. `pyobject` finds classes
//! and functions as Sphinx's `ModuleAnalyzer` does (`pycode.rs`), and
//! `diff` shows the difference to another file as Python's
//! `difflib.unified_diff` does, unless working it out takes too long.

use rstx_core::__private::repr;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, Extensions, OptionKind,
    OptionValue, ReadFileError,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

use crate::code::{container_wrapper, dedent, emphasize_lines, parse_line_num_spec, prefix};
use crate::{difflib, pycode};

/// Registers the directive.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("literalinclude", LiteralInclude);
}

/// The options that cannot be used together (`INVALID_OPTIONS_PAIR`).
const INVALID_PAIRS: &[(&str, &str)] = &[
    ("lineno-match", "lineno-start"),
    ("lineno-match", "append"),
    ("lineno-match", "prepend"),
    ("start-after", "start-at"),
    ("end-before", "end-at"),
    ("diff", "pyobject"),
    ("diff", "lineno-start"),
    ("diff", "lineno-match"),
    ("diff", "lines"),
    ("diff", "start-after"),
    ("diff", "end-before"),
    ("diff", "start-at"),
    ("diff", "end-at"),
];

/// Sphinx's `LiteralInclude`.
struct LiteralInclude;

impl Directive for LiteralInclude {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
            .option("dedent", OptionKind::OptionalNonnegativeInt)
            .option("linenos", OptionKind::Flag)
            .option("lineno-start", OptionKind::Int)
            .option("lineno-match", OptionKind::Flag)
            .option("tab-width", OptionKind::Int)
            .option("language", OptionKind::UnchangedRequired)
            .option("force", OptionKind::Flag)
            .option("encoding", OptionKind::Encoding)
            .option("pyobject", OptionKind::UnchangedRequired)
            .option("lines", OptionKind::UnchangedRequired)
            .option("start-after", OptionKind::UnchangedRequired)
            .option("end-before", OptionKind::UnchangedRequired)
            .option("start-at", OptionKind::UnchangedRequired)
            .option("end-at", OptionKind::UnchangedRequired)
            .option("prepend", OptionKind::UnchangedRequired)
            .option("append", OptionKind::UnchangedRequired)
            .option("emphasize-lines", OptionKind::UnchangedRequired)
            .option("caption", OptionKind::Unchanged)
            .option("class", OptionKind::Class)
            .option("name", OptionKind::Unchanged)
            .option("diff", OptionKind::UnchangedRequired)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        // Sphinx returns its errors as warnings in the document.
        match include(cx) {
            Ok(node) => Ok(node.into_iter().collect()),
            Err(message) => Ok(cx
                .system_message(Level::Warning, &message)
                .into_iter()
                .collect()),
        }
    }
}

/// Whether the option `name` is given.
fn has(cx: &DirectiveContext<'_>, name: &str) -> bool {
    cx.option(name).is_some()
}

/// The text option `name`, if given.
fn text(cx: &DirectiveContext<'_>, name: &str) -> Option<String> {
    match cx.option(name) {
        Some(OptionValue::Str(value)) => Some(value.clone()),
        _ => None,
    }
}

/// The integer option `name`, if given.
fn integer(cx: &DirectiveContext<'_>, name: &str) -> Option<i64> {
    match cx.option(name) {
        Some(OptionValue::Int(value)) => Some(*value),
        _ => None,
    }
}

/// `LiteralInclude.run`: the literal block (or the container with its
/// caption), or the message of the exception Sphinx raises.
fn include(cx: &mut DirectiveContext<'_>) -> Result<Option<NodeId>, String> {
    let argument = cx.arguments().first().cloned().unwrap_or_default();
    let encoding = text(cx, "encoding").unwrap_or_else(|| "utf-8-sig".to_owned());
    let path = cx.file_path(&argument);
    let read = cx.read_file(&argument, &encoding);
    if read == Err(ReadFileError::Disabled) {
        return Err("File insertion disabled".to_owned());
    }
    if let Some((a, b)) = INVALID_PAIRS.iter().find(|(a, b)| has(cx, a) && has(cx, b)) {
        return Err(format!("Cannot use both \"{a}\" and \"{b}\" options"));
    }
    let content = read.map_err(|error| read_error(&error, &encoding, &path))?;
    let mut reader = Reader {
        lines: lines_of(cx, &content),
        lineno_start: integer(cx, "lineno-start").unwrap_or(1),
        lineno_match: has(cx, "lineno-match"),
        path,
    };
    let diff = text(cx, "diff");
    if let Some(old) = &diff {
        // `show_diff`: the other options that select lines cannot be used
        // with `diff`, and the others are ignored.
        let old_path = cx.file_path(old);
        let old_text = cx
            .read_file(old, &encoding)
            .map_err(|error| read_error(&error, &encoding, &old_path))?;
        let old_lines = lines_of(cx, &old_text);
        reader.lines = difflib::unified_diff(&old_lines, &reader.lines, &old_path, &reader.path)
            .map_err(|difflib::TooCostly| {
                format!(
                    "The difference between '{old_path}' and '{}' takes too long to work out",
                    reader.path
                )
            })?;
    } else {
        reader.pyobject_filter(cx, &argument, &encoding, &content)?;
        reader.start_filter(cx)?;
        reader.end_filter(cx)?;
        reader.lines_filter(cx)?;
        reader.dedent_filter(cx);
        if let Some(prepend) = self::text(cx, "prepend") {
            reader.lines.insert(0, format!("{prepend}\n"));
        }
        if let Some(append) = self::text(cx, "append") {
            reader.lines.push(format!("{append}\n"));
        }
    }
    let code = reader.lines.concat();
    let count = reader.lines.len();
    let hl_lines = emphasized(cx, count)?;
    let Some(literal) = cx.new_element(NodeKind::LiteralBlock) else {
        return Ok(None);
    };
    cx.append_text(literal, &code);
    cx.set_attr(literal, "xml:space", AttrValue::Str("preserve".to_owned()));
    cx.set_attr(literal, "source", AttrValue::Str(reader.path.clone()));
    cx.set_attr(literal, "force", AttrValue::Bool(has(cx, "force")));
    if diff.is_some() {
        cx.set_attr(literal, "language", AttrValue::Str("udiff".to_owned()));
    } else if let Some(language) = self::text(cx, "language") {
        cx.set_attr(literal, "language", AttrValue::Str(language));
    }
    if has(cx, "linenos") || has(cx, "lineno-start") || has(cx, "lineno-match") {
        cx.set_attr(literal, "linenos", AttrValue::Bool(true));
    }
    if let Some(OptionValue::List(classes)) = cx.option("class") {
        for class in classes.clone() {
            cx.add_class(literal, &class);
        }
    }
    let mut args = Vec::new();
    if let Some(lines) = hl_lines {
        args.push(format!("'hl_lines': [{}]", lines.join(", ")));
    }
    args.push(format!("'linenostart': {}", reader.lineno_start));
    let args = format!("{{{}}}", args.join(", "));
    cx.set_attr(literal, "highlight_args", AttrValue::Str(args));
    let mut node = literal;
    if let Some(caption) = self::text(cx, "caption") {
        let caption = if caption.is_empty() {
            argument
        } else {
            caption
        };
        let Some(wrapped) = container_wrapper(cx, literal, &caption) else {
            return Ok(None);
        };
        node = wrapped;
    }
    cx.add_name(node);
    Ok(Some(node))
}

/// Sphinx's message when `read_file` fails to read the file at `path`.
fn read_error(error: &ReadFileError, encoding: &str, path: &str) -> String {
    match error {
        ReadFileError::Decode(_) => format!(
            "Encoding {} used for reading included file '{path}' seems to be wrong, try \
             giving an :encoding: option",
            repr(encoding)
        ),
        _ => format!("Include file '{path}' not found or reading it failed"),
    }
}

/// The lines of a file's `text` as `read_file` gives them: with their
/// line ends, and tabs expanded as `tab-width` says.
fn lines_of(cx: &DirectiveContext<'_>, text: &str) -> Vec<String> {
    match integer(cx, "tab-width") {
        Some(width) => splitlines(&expand_tabs(text, width)),
        None => splitlines(text),
    }
}

/// The source code of the file `argument` as `ModuleAnalyzer.for_file`
/// reads it (`tokenize.open`): in the encoding its coding cookie names,
/// else UTF-8, without a byte order mark. `text` is the file read in
/// `encoding`, which is used again if the encodings agree.
fn source_code(
    cx: &mut DirectiveContext<'_>,
    argument: &str,
    encoding: &str,
    text: &str,
    path: &str,
) -> Result<String, String> {
    let wanted = pycode::coding_cookie(text).unwrap_or_else(|| "utf-8".to_owned());
    let code = if pycode::normal_name(&wanted) == pycode::normal_name(encoding) {
        text.to_owned()
    } else {
        let read_as = if wanted == "utf-8" {
            "utf-8-sig"
        } else {
            &wanted
        };
        cx.read_file(argument, read_as).map_err(|error| {
            let reason = match error {
                ReadFileError::Decode(message) => message,
                ReadFileError::TooLarge => "the file is too large".to_owned(),
                _ => "the file could not be read".to_owned(),
            };
            format!("error opening {} (exception was: {reason})", repr(path))
        })?
    };
    Ok(match code.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => code,
    })
}

/// The numbers of the lines `emphasize-lines` lists among the `count`
/// lines of the block, as Python list items.
fn emphasized(cx: &mut DirectiveContext<'_>, count: usize) -> Result<Option<Vec<String>>, String> {
    let Some(spec) = text(cx, "emphasize-lines") else {
        return Ok(None);
    };
    let (numbers, beyond) = emphasize_lines(&spec, count)
        .ok_or_else(|| format!("invalid line number spec: {}", repr(&spec)))?;
    if beyond {
        let message = format!(
            "line number spec is out of range(1-{count}): {}",
            repr(&spec)
        );
        cx.diagnostic(Level::Warning, &message);
    }
    Ok(Some(numbers.iter().map(i64::to_string).collect()))
}

/// `LiteralIncludeReader`: the lines of the file, with their line ends,
/// and the number of the first.
struct Reader {
    lines: Vec<String>,
    lineno_start: i64,
    lineno_match: bool,
    /// The path of the file, for messages.
    path: String,
}

impl Reader {
    /// Adds `n` to the number of the first line for `lineno-match`.
    fn advance(&mut self, n: usize) {
        if self.lineno_match {
            self.lineno_start = self
                .lineno_start
                .saturating_add(i64::try_from(n).unwrap_or(i64::MAX));
        }
    }

    /// `pyobject_filter`: the lines of the class, function or method
    /// `pyobject` names (dotted, such as `Class.method`), with its
    /// decorators.
    fn pyobject_filter(
        &mut self,
        cx: &mut DirectiveContext<'_>,
        argument: &str,
        encoding: &str,
        text: &str,
    ) -> Result<(), String> {
        let Some(object) = self::text(cx, "pyobject") else {
            return Ok(());
        };
        let code = source_code(cx, argument, encoding, text, &self.path)?;
        let tags = pycode::find_tags(&code)
            .map_err(|error| format!("parsing {} failed: {error}", repr(&self.path)))?;
        let Some(definition) = tags.get(&object) else {
            return Err(format!(
                "Object named {} not found in include file {}",
                repr(&object),
                repr(&self.path)
            ));
        };
        // `lines[start - 1:end]`.
        let end = definition.end.min(self.lines.len());
        let start = definition.start.saturating_sub(1).min(end);
        self.lines = self.lines.get(start..end).unwrap_or_default().to_vec();
        if self.lineno_match {
            self.lineno_start = i64::try_from(definition.start).unwrap_or(i64::MAX);
        }
        Ok(())
    }

    /// `start_filter`: the lines from (`start-at`) or after
    /// (`start-after`) the first line that contains the text.
    fn start_filter(&mut self, cx: &DirectiveContext<'_>) -> Result<(), String> {
        let (start, after) = match (text(cx, "start-at"), text(cx, "start-after")) {
            (Some(start), _) => (start, false),
            (None, Some(start)) => (start, true),
            (None, None) => return Ok(()),
        };
        let Some(index) = self.lines.iter().position(|l| l.contains(&start)) else {
            let option = if after { "start-after" } else { "start-at" };
            return Err(format!("{option} pattern not found: {start}"));
        };
        let index = index + usize::from(after);
        self.advance(index);
        self.lines.drain(..index);
        Ok(())
    }

    /// `end_filter`: the lines up to (`end-at`) or before (`end-before`,
    /// which ignores the first line) the first line that contains the text.
    fn end_filter(&mut self, cx: &DirectiveContext<'_>) -> Result<(), String> {
        let (end, at) = match (text(cx, "end-at"), text(cx, "end-before")) {
            (Some(end), _) => (end, true),
            (None, Some(end)) => (end, false),
            (None, None) => return Ok(()),
        };
        let found = self
            .lines
            .iter()
            .enumerate()
            .position(|(i, l)| l.contains(&end) && (at || i > 0));
        let Some(index) = found else {
            let option = if at { "end-at" } else { "end-before" };
            return Err(format!("{option} pattern not found: {end}"));
        };
        self.lines.truncate(index + usize::from(at));
        Ok(())
    }

    /// `lines_filter`: the lines the `lines` option lists.
    fn lines_filter(&mut self, cx: &mut DirectiveContext<'_>) -> Result<(), String> {
        let Some(spec) = text(cx, "lines") else {
            return Ok(());
        };
        let total = self.lines.len();
        let ranges = parse_line_num_spec(&spec, total)
            .ok_or_else(|| format!("invalid line number spec: {}", repr(&spec)))?;
        let len = i64::try_from(total).unwrap_or(i64::MAX);
        if ranges.iter().any(|range| range.end > len) {
            let message = format!(
                "line number spec is out of range(1-{total}): {}",
                repr(&spec)
            );
            cx.diagnostic(Level::Warning, &message);
        }
        if self.lineno_match {
            // The numbers are consecutive if each item goes on where the
            // one before it ended (no item is empty).
            let consecutive = ranges.windows(2).all(|pair| match pair {
                [before, after] => after.start == before.end,
                _ => true,
            });
            if !consecutive {
                return Err("Cannot use \"lineno-match\" with a disjoint set of \"lines\"".into());
            }
            let first = ranges.first().map_or(0, |range| range.start);
            self.lineno_start = self.lineno_start.saturating_add(first);
        }
        // The spec can list the lines many times over (`1-,1-,...`); once
        // they outgrow what the document can still store, which the literal
        // block's text then fails on, there is no use in taking more.
        let budget = cx.document().remaining_bytes();
        let mut bytes = 0_usize;
        let mut lines = Vec::new();
        'ranges: for range in ranges {
            for n in range.start..range.end.min(len) {
                // Python counts negative indices from the end.
                let index = if n < 0 { n + len } else { n };
                let line = usize::try_from(index)
                    .ok()
                    .and_then(|i| self.lines.get(i))
                    .ok_or("list index out of range")?;
                lines.push(line.clone());
                bytes = bytes.saturating_add(line.len());
                if bytes > budget {
                    break 'ranges;
                }
            }
        }
        if lines.is_empty() {
            return Err(format!(
                "Line spec {}: no lines pulled from include file {}",
                repr(&spec),
                repr(&self.path)
            ));
        }
        self.lines = lines;
        Ok(())
    }

    /// `dedent_filter` (`dedent_lines`).
    fn dedent_filter(&mut self, cx: &mut DirectiveContext<'_>) {
        match cx.option("dedent") {
            Some(OptionValue::Int(n)) => {
                let n = usize::try_from(*n).unwrap_or(usize::MAX);
                if self.lines.iter().any(|l| !strip(prefix(l, n)).is_empty()) {
                    cx.diagnostic(Level::Warning, "non-whitespace stripped by dedent");
                }
                for line in &mut self.lines {
                    let rest = line.get(prefix(line, n).len()..).unwrap_or_default();
                    *line = if rest.is_empty() && line.ends_with('\n') {
                        "\n".to_owned()
                    } else {
                        rest.to_owned()
                    };
                }
            }
            // `textwrap.dedent(''.join(lines)).splitlines(True)`.
            Some(OptionValue::None) => {
                let text = self.lines.concat();
                let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
                dedent(&mut lines);
                self.lines = splitlines(&lines.join("\n"));
            }
            _ => {}
        }
    }
}

/// Python's `str.strip()`.
fn strip(text: &str) -> &str {
    rstx_core::__private::strip(text)
}

/// Python's `str.splitlines(True)`: the lines with their line ends.
fn splitlines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let end = match c {
            '\r' if chars.peek().is_some_and(|&(_, c)| c == '\n') => {
                chars.next();
                i + 2
            }
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}'
            | '\u{2029}' => i + c.len_utf8(),
            _ => continue,
        };
        lines.push(text.get(start..end).unwrap_or_default().to_owned());
        start = end;
    }
    if start < text.len() {
        lines.push(text.get(start..).unwrap_or_default().to_owned());
    }
    lines
}

/// Python's `str.expandtabs(width)`.
fn expand_tabs(text: &str, width: i64) -> String {
    let width = usize::try_from(width).unwrap_or(0);
    let mut out = String::with_capacity(text.len());
    let mut column = 0;
    for c in text.chars() {
        match c {
            '\t' => {
                if width > 0 {
                    let n = width - column % width;
                    out.extend(std::iter::repeat_n(' ', n));
                    column += n;
                }
            }
            '\n' | '\r' => {
                out.push(c);
                column = 0;
            }
            _ => {
                out.push(c);
                column += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_as_python() {
        assert_eq!(splitlines("a\nb\r\nc\rd"), ["a\n", "b\r\n", "c\r", "d"]);
        assert_eq!(splitlines("a\n"), ["a\n"]);
        assert_eq!(splitlines(""), [] as [String; 0]);
    }

    #[test]
    fn expands_tabs_as_python() {
        assert_eq!(expand_tabs("a\tb\n\tc", 4), "a   b\n    c");
        assert_eq!(expand_tabs("a\tb", 0), "ab");
    }
}
