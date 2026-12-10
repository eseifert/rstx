// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Code blocks (Sphinx's `directives/code.py`): `code-block` (also
//! `sourcecode`) and `highlight`, and the transform that gives every
//! literal block a language (`transforms/post_transforms/code.py`).
//!
//! The code is not split into tokens here: the language is kept for the
//! writers, as Sphinx highlights code when it writes it. With
//! `syntax_highlight` on, the warnings Sphinx logs when it highlights the
//! code are reported here (`HighlightWarnings`), as the writers report
//! nothing.

use rstx_core::__private::{int, repr, sphinx_highlight, strip};
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, Extensions,
    OptionKind, OptionValue, TransformContext,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind, SyntaxHighlight};

/// The language of code blocks without one, Sphinx's default
/// `highlight_language`.
const DEFAULT_LANGUAGE: &str = "default";

/// Python's `sys.maxsize`, the line number threshold without one.
const MAX_SIZE: i64 = i64::MAX;

/// Registers the directives and the transform.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("highlight", Highlight);
    extensions.add_directive("code-block", CodeBlock);
    extensions.add_directive("sourcecode", CodeBlock);
    extensions.add_transform(HighlightLanguage);
    extensions.add_transform(HighlightWarnings);
}

/// The language the last `highlight` directive set, for the code blocks
/// after it (Sphinx's `env.current_document.highlight_language`).
#[derive(Default)]
struct CurrentLanguage(Option<String>);

/// Sphinx's `Highlight`: sets the language of later code blocks, and
/// leaves a `highlightlang` element for the literal blocks.
struct Highlight;

impl Directive for Highlight {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .option("force", OptionKind::Flag)
            .option("linenothreshold", OptionKind::PositiveInt)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let language = strip(cx.arguments().first().map_or("", String::as_str)).to_owned();
        let threshold = match cx.option("linenothreshold") {
            Some(OptionValue::Int(n)) => *n,
            _ => MAX_SIZE,
        };
        let force = cx.option("force").is_some();
        cx.with_data(|current: &mut CurrentLanguage| current.0 = Some(language.clone()));
        let Some(node) = cx.new_element(NodeKind::Highlightlang) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "lang", AttrValue::Str(language));
        cx.set_attr(node, "force", AttrValue::Bool(force));
        cx.set_attr(node, "linenothreshold", AttrValue::Int(threshold));
        Ok(vec![node])
    }
}

/// The language of the last `highlight` directive, or Sphinx's default.
pub(crate) fn current_language(cx: &mut DirectiveContext<'_>) -> String {
    cx.with_data(|current: &mut CurrentLanguage| current.0.clone())
        .unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned())
}

/// Sphinx's `CodeBlock`: a literal block with a language, line numbers,
/// emphasised lines and a caption.
struct CodeBlock;

impl Directive for CodeBlock {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(0, 1)
            .option("force", OptionKind::Flag)
            .option("linenos", OptionKind::Flag)
            .option("dedent", OptionKind::OptionalNonnegativeInt)
            .option("lineno-start", OptionKind::Int)
            .option("emphasize-lines", OptionKind::UnchangedRequired)
            .option("caption", OptionKind::UnchangedRequired)
            .option("class", OptionKind::Class)
            .option("name", OptionKind::Unchanged)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let mut lines = cx.content().to_vec();
        let hl_lines = match cx.option("emphasize-lines") {
            Some(OptionValue::Str(spec)) => {
                let spec = spec.clone();
                let total = lines.len();
                let Some(numbers) = parse_line_num_spec(&spec, total) else {
                    let message = format!("invalid line number spec: {}", repr(&spec));
                    return Ok(cx
                        .system_message(Level::Warning, &message)
                        .into_iter()
                        .collect());
                };
                let total = i64::try_from(total).unwrap_or(i64::MAX);
                if numbers.iter().any(|&n| n >= total) {
                    let message = format!(
                        "line number spec is out of range(1-{total}): {}",
                        repr(&spec)
                    );
                    cx.diagnostic(Level::Warning, &message);
                }
                let numbers: Vec<i64> = numbers
                    .into_iter()
                    .filter(|&n| n < total)
                    .map(|n| n + 1)
                    .collect();
                Some(numbers)
            }
            _ => None,
        };
        match cx.option("dedent") {
            Some(OptionValue::Int(n)) => {
                let n = usize::try_from(*n).unwrap_or(usize::MAX);
                if lines.iter().any(|l| !strip(prefix(l, n)).is_empty()) {
                    cx.diagnostic(Level::Warning, "non-whitespace stripped by dedent");
                }
                for line in &mut lines {
                    *line = line
                        .get(prefix(line, n).len()..)
                        .unwrap_or_default()
                        .to_owned();
                }
            }
            Some(OptionValue::None) => dedent(&mut lines),
            _ => {}
        }
        let code = lines.join("\n");
        let Some(literal) = cx.new_element(NodeKind::LiteralBlock) else {
            return Ok(Vec::new());
        };
        cx.set_attr(literal, "xml:space", AttrValue::Str("preserve".to_owned()));
        cx.append_text(literal, &code);
        if cx.option("linenos").is_some() || cx.option("lineno-start").is_some() {
            cx.set_attr(literal, "linenos", AttrValue::Bool(true));
        }
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(literal, &class);
            }
        }
        let force = cx.option("force").is_some();
        cx.set_attr(literal, "force", AttrValue::Bool(force));
        let language = match cx.arguments().first() {
            Some(language) => language.clone(),
            None => cx
                .with_data(|current: &mut CurrentLanguage| current.0.clone())
                .unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned()),
        };
        cx.set_attr(literal, "language", AttrValue::Str(language));
        let mut args = Vec::new();
        if let Some(lines) = hl_lines {
            let lines: Vec<String> = lines.iter().map(i64::to_string).collect();
            args.push(format!("'hl_lines': [{}]", lines.join(", ")));
        }
        if let Some(OptionValue::Int(start)) = cx.option("lineno-start") {
            args.push(format!("'linenostart': {start}"));
        }
        let args = format!("{{{}}}", args.join(", "));
        cx.set_attr(literal, "highlight_args", AttrValue::Str(args));
        let mut node = literal;
        if let Some(OptionValue::Str(caption)) = cx.option("caption") {
            let caption = caption.clone();
            let Some(wrapped) = container_wrapper(cx, literal, &caption) else {
                return Ok(Vec::new());
            };
            node = wrapped;
        }
        cx.add_name(node);
        Ok(vec![node])
    }
}

/// The first `n` characters of `line`.
pub(crate) fn prefix(line: &str, n: usize) -> &str {
    let end = line.char_indices().nth(n).map_or(line.len(), |(i, _)| i);
    line.get(..end).unwrap_or(line)
}

/// Python's `textwrap.dedent`: removes the leading whitespace all lines
/// with text have in common; lines of only whitespace become empty.
pub(crate) fn dedent(lines: &mut [String]) {
    let is_space = |c: char| c == ' ' || c == '\t';
    let mut margin: Option<&str> = None;
    for line in lines.iter() {
        if line.chars().all(char::is_whitespace) {
            continue;
        }
        let indent = line
            .get(..line.len() - line.trim_start_matches(is_space).len())
            .unwrap_or_default();
        margin = Some(match margin {
            None => indent,
            Some(margin) => {
                let common = margin
                    .char_indices()
                    .zip(indent.chars())
                    .find(|((_, a), b)| a != b)
                    .map_or(margin.len().min(indent.len()), |((i, _), _)| i);
                margin.get(..common).unwrap_or_default()
            }
        });
    }
    let margin = margin.unwrap_or_default().len();
    for line in lines.iter_mut() {
        *line = if line.chars().all(char::is_whitespace) {
            String::new()
        } else {
            line.get(margin..).unwrap_or_default().to_owned()
        };
    }
}

/// Sphinx's `parse_line_num_spec`: the 0-based line numbers of a spec such
/// as `1,3-5` (`0` and negative numbers give negative ones, which no line
/// has), or `None` if it is invalid.
pub(crate) fn parse_line_num_spec(spec: &str, total: usize) -> Option<Vec<i64>> {
    let number = |s: &str| int(s).and_then(|n| i64::try_from(n).ok());
    let mut items = Vec::new();
    for part in spec.split(',') {
        let begend: Vec<&str> = strip(part).split('-').collect();
        match begend.as_slice() {
            ["", ""] => return None,
            [single] => items.push(number(single)? - 1),
            [begin, end] => {
                let start = if begin.is_empty() { 1 } else { number(begin)? };
                let total = i64::try_from(total).unwrap_or(i64::MAX);
                let end = if end.is_empty() {
                    start.max(total)
                } else {
                    number(end)?
                };
                if start > end {
                    return None;
                }
                // A range longer than the content is cut off: the lines
                // beyond it are left out anyway.
                items.extend((start - 1..end).take(usize::try_from(total).unwrap_or(0) + 1));
            }
            _ => return None,
        }
    }
    Some(items)
}

/// Sphinx's `container_wrapper`: a `literal-block-wrapper` container with
/// the caption, parsed for inline markup, and the literal block.
pub(crate) fn container_wrapper(
    cx: &mut DirectiveContext<'_>,
    literal: NodeId,
    caption: &str,
) -> Option<NodeId> {
    let container = cx.new_element(NodeKind::Container)?;
    cx.add_class(container, "literal-block-wrapper");
    cx.set_attr(container, "literal_block", AttrValue::Bool(true));
    let caption_node = cx.append_element(container, NodeKind::Caption)?;
    // Sphinx parses the caption as a document fragment and drops the
    // messages about it, which stay diagnostics.
    let _ = cx.parse_inline(caption_node, caption);
    cx.append_child(container, literal);
    Some(container)
}

/// Sphinx's `HighlightLanguageTransform`: gives literal blocks without a
/// language the one of the last `highlight` directive before them (or
/// `default`), line numbers if they have as many lines as its threshold,
/// and removes the `highlightlang` elements.
struct HighlightLanguage;

impl DocumentTransform for HighlightLanguage {
    fn priority(&self) -> u32 {
        400
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut language = DEFAULT_LANGUAGE.to_owned();
        let mut force = false;
        let mut threshold = MAX_SIZE;
        let mut settings = Vec::new();
        let mut removed = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get(id) else {
                continue;
            };
            match node.kind() {
                NodeKind::Highlightlang => {
                    if let Some(AttrValue::Str(lang)) = node.attr("lang") {
                        lang.clone_into(&mut language);
                    }
                    force = matches!(node.attr("force"), Some(AttrValue::Bool(true)));
                    threshold = match node.attr("linenothreshold") {
                        Some(AttrValue::Int(n)) => *n,
                        _ => MAX_SIZE,
                    };
                    removed.push(id);
                }
                NodeKind::LiteralBlock => {
                    let set_language = node.attr("language").is_none();
                    let linenos = node.attr("linenos").is_none().then(|| {
                        let lines = i64::try_from(newlines(doc, id)).unwrap_or(i64::MAX);
                        lines >= threshold.saturating_sub(1)
                    });
                    settings.push((id, set_language.then(|| (language.clone(), force)), linenos));
                }
                _ => {}
            }
            let children: Vec<NodeId> = doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        for (id, language, linenos) in settings {
            if let Some((language, force)) = language {
                cx.set_attr(id, "language", AttrValue::Str(language));
                cx.set_attr(id, "force", AttrValue::Bool(force));
            }
            if let Some(linenos) = linenos {
                cx.set_attr(id, "linenos", AttrValue::Bool(linenos));
            }
        }
        for id in removed {
            cx.remove(id);
        }
    }
}

/// The warnings Sphinx logs when it highlights code (`PygmentsBridge`):
/// about languages Pygments does not know and about code with error
/// tokens, for the code blocks (literal blocks with a language and only
/// text) and the code roles with a language that the HTML writer
/// highlights, if `syntax_highlight` is on. Sphinx logs them when it writes
/// the page, after its transforms.
struct HighlightWarnings;

impl DocumentTransform for HighlightWarnings {
    fn priority(&self) -> u32 {
        999
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        if cx.options().syntax_highlight == SyntaxHighlight::None {
            return;
        }
        let doc = cx.document();
        let mut warnings = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get(id) else {
                continue;
            };
            let language = match node.attr("language") {
                Some(AttrValue::Str(language)) => language.as_str(),
                _ => "",
            };
            let code = match node.kind() {
                NodeKind::LiteralBlock
                    if node.attr("language").is_some()
                        && doc
                            .children(id)
                            .all(|c| doc.get(c).is_some_and(|n| n.kind() == NodeKind::Text)) =>
                {
                    true
                }
                NodeKind::Literal => {
                    !language.is_empty()
                        && matches!(node.attr("classes"), Some(AttrValue::List(classes))
                            if classes.iter().any(|c| c == "code"))
                }
                _ => false,
            };
            if code {
                let force = matches!(node.attr("force"), Some(AttrValue::Bool(true)));
                let (_, found) =
                    sphinx_highlight(&crate::glossary::astext(doc, id), language, force);
                warnings.extend(found.into_iter().map(|warning| (id, warning)));
            } else {
                let children: Vec<NodeId> = doc.children(id).collect();
                stack.extend(children.into_iter().rev());
            }
        }
        for (id, warning) in warnings {
            cx.diagnostic(Level::Warning, &warning, id);
        }
    }
}

/// The number of line breaks in the text of `id` and its descendants.
fn newlines(doc: &rstx_core::Document, id: NodeId) -> usize {
    let mut count = 0;
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        if let Some(text) = doc.get(id).and_then(|n| n.text()) {
            count += text.matches('\n').count();
        }
        stack.extend(doc.children(id));
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_number_specs() {
        assert_eq!(parse_line_num_spec("1,3-4", 5), Some(vec![0, 2, 3]));
        assert_eq!(parse_line_num_spec(" 2 , -2", 5), Some(vec![1, 0, 1]));
        assert_eq!(parse_line_num_spec("4-", 5), Some(vec![3, 4]));
        assert_eq!(parse_line_num_spec("7-", 5), Some(vec![6]));
        assert_eq!(parse_line_num_spec("3-1", 5), None);
        assert_eq!(parse_line_num_spec("-", 5), None);
        assert_eq!(parse_line_num_spec("x", 5), None);
        assert_eq!(parse_line_num_spec("1-2-3", 5), None);
        assert_eq!(parse_line_num_spec("0", 5), Some(vec![-1]));
        // A huge range does not take huge memory.
        assert_eq!(
            parse_line_num_spec("1-99999999999", 2).map(|v| v.len()),
            Some(3)
        );
    }

    #[test]
    fn dedents_like_textwrap() {
        let mut lines: Vec<String> = ["    a", "", "      b", "  "].map(str::to_owned).to_vec();
        dedent(&mut lines);
        assert_eq!(lines, ["a", "", "  b", ""]);
    }
}
