// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `ModuleAnalyzer.find_tags` (`pycode/__init__.py`) with its
//! `DefinitionFinder` (`pycode/parser.py`): where the classes, functions
//! and methods of Python source code are defined, as `literalinclude`'s
//! `pyobject` option needs.
//!
//! Sphinx parses the code with Python's `ast` module first and fails on
//! code with syntax errors; rstx only tokenizes it (`pytokens.rs`), so it
//! fails on the errors of Python's tokenizer but finds definitions in
//! code with other syntax errors.

use rstx_core::hash::HashMap;

use rstx_core::__private::strip;

use crate::pytokens::{self, Kind, Token};

/// A definition: `class` or `def`, and its first and last lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) kind: &'static str,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// `find_tags`: the definitions in `code` by their dotted names
/// (`Class.method`), or the error that stopped Sphinx's parser.
pub(crate) fn find_tags(code: &str) -> Result<HashMap<String, Definition>, String> {
    // `filter_whitespace`.
    let code = code.replace('\x0c', " ");
    let lines = pytokens::split_lines(&code);
    let source = pytokens::join_lines(&lines);
    let tokens = pytokens::tokenize(&source)
        .map_err(|error| format!("{} (line {})", error.message, error.line))?;
    let mut finder = Finder {
        tokens: &tokens,
        next: 0,
        current: None,
        previous: None,
        decorator: None,
        context: Vec::new(),
        indents: Vec::new(),
        definitions: HashMap::default(),
        lines: &lines,
    };
    finder.parse()?;
    Ok(finder.definitions)
}

/// What `fetch_until` waits for: an operator or a kind of token.
#[derive(Clone, Copy)]
enum Until {
    Op(&'static str),
    Kind(Kind),
}

impl Until {
    fn matches(self, token: &Token<'_>) -> bool {
        match self {
            Until::Op(op) => token.kind == Kind::Op && token.value == op,
            Until::Kind(kind) => token.kind == kind,
        }
    }
}

/// A block: of a definition (its kind, dotted name and first line), or of
/// another statement (`None`).
type Block = Option<(&'static str, String, usize)>;

/// `DefinitionFinder`.
struct Finder<'t, 'a> {
    tokens: &'t [Token<'a>],
    next: usize,
    current: Option<Token<'a>>,
    previous: Option<Token<'a>>,
    decorator: Option<Token<'a>>,
    context: Vec<&'a str>,
    indents: Vec<Block>,
    definitions: HashMap<String, Definition>,
    lines: &'t [&'t str],
}

impl<'a> Finder<'_, 'a> {
    /// `fetch_token`.
    fn fetch_token(&mut self) -> Option<Token<'a>> {
        self.previous = self.current;
        self.current = self.tokens.get(self.next).copied();
        self.next += 1;
        self.current
    }

    /// `fetch_until`: fetches tokens up to `until`, skipping what is in
    /// brackets (with a stack instead of Sphinx's recursion).
    fn fetch_until(&mut self, until: Until) {
        let mut stack = vec![until];
        while let Some(token) = self.fetch_token() {
            if stack.last().is_some_and(|until| until.matches(&token)) {
                stack.pop();
                if stack.is_empty() {
                    return;
                }
                continue;
            }
            if token.kind == Kind::Op {
                match token.value {
                    "(" => stack.push(Until::Op(")")),
                    "{" => stack.push(Until::Op("}")),
                    "[" => stack.push(Until::Op("]")),
                    _ => {}
                }
            }
        }
    }

    /// `add_definition`: inner functions are left out.
    fn add_definition(&mut self, name: String, definition: Definition) {
        let in_def = matches!(self.indents.last(), Some(Some(("def", _, _))));
        if !(in_def && definition.kind == "def") {
            self.definitions.insert(name, definition);
        }
    }

    /// `parse`.
    fn parse(&mut self) -> Result<(), String> {
        while let Some(token) = self.fetch_token() {
            match (token.kind, token.value) {
                (Kind::Op, "@")
                    if self.previous.is_none_or(|p| {
                        matches!(
                            p.kind,
                            Kind::Newline | Kind::Nl | Kind::Indent | Kind::Dedent
                        )
                    }) =>
                {
                    if self.decorator.is_none() {
                        self.decorator = Some(token);
                    }
                }
                (Kind::Name, "class") => self.parse_definition("class")?,
                (Kind::Name, "def") => self.parse_definition("def")?,
                (Kind::Indent, _) => self.indents.push(None),
                (Kind::Dedent, _) => self.finalize_block()?,
                _ => {}
            }
        }
        Ok(())
    }

    /// `parse_definition`.
    fn parse_definition(&mut self, kind: &'static str) -> Result<(), String> {
        let name = self
            .fetch_token()
            .ok_or("'NoneType' object has no attribute 'value'")?;
        self.context.push(name.value);
        let full_name = self.context.join(".");
        let start = match self.decorator.take() {
            Some(decorator) => decorator.start,
            None => name.start,
        };
        self.fetch_until(Until::Op(":"));
        let next = self
            .fetch_token()
            .ok_or("'NoneType' object has no attribute 'match'")?;
        if matches!(next.kind, Kind::Comment | Kind::Newline) {
            self.fetch_until(Until::Kind(Kind::Indent));
            self.indents.push(Some((kind, full_name, start)));
        } else {
            // A definition on one line.
            let end = name.end;
            self.add_definition(full_name, Definition { kind, start, end });
            self.context.pop();
        }
        Ok(())
    }

    /// `finalize_block`: a definition ends before the token that ends its
    /// block, without the empty lines and comments before that.
    fn finalize_block(&mut self) -> Result<(), String> {
        let block = self.indents.pop().ok_or("pop from empty list")?;
        let Some((kind, name, start)) = block else {
            return Ok(());
        };
        let current = self.current.map_or(0, |t| t.end);
        let mut end = i64::try_from(current).unwrap_or(i64::MAX) - 1;
        while self.line(end).is_some_and(is_empty_line) {
            end -= 1;
        }
        if self.line(end).is_none() {
            return Err("list index out of range".to_owned());
        }
        let end = usize::try_from(end).unwrap_or_default();
        self.add_definition(name, Definition { kind, start, end });
        self.context.pop();
        Ok(())
    }

    /// `get_line`: line `number` (from 1, Python's negative indices from
    /// the end), or `None` for Python's `IndexError`.
    fn line(&self, number: i64) -> Option<&str> {
        let len = i64::try_from(self.lines.len()).ok()?;
        let index = if number - 1 < 0 {
            number - 1 + len
        } else {
            number - 1
        };
        usize::try_from(index)
            .ok()
            .and_then(|i| self.lines.get(i))
            .copied()
    }
}

/// `emptyline_re` (`^\s*(#.*)?$`): blank lines and comments.
fn is_empty_line(line: &str) -> bool {
    let rest = strip(line);
    rest.is_empty() || rest.starts_with('#')
}

/// The encoding a coding cookie in the first two lines of `text` names, as
/// Python's `tokenize.detect_encoding` reads it (normalised for UTF-8
/// and Latin-1), if there is one.
pub(crate) fn coding_cookie(text: &str) -> Option<String> {
    let mut lines = pytokens::split_lines(text).into_iter();
    let first = lines.next()?;
    if let Some(encoding) = cookie(first) {
        return Some(encoding);
    }
    // `blank_re`: the second line counts only after a blank or comment.
    let rest = first.trim_start_matches([' ', '\t', '\x0c']);
    if !(rest.is_empty() || rest.starts_with(['#', '\r', '\n'])) {
        return None;
    }
    cookie(lines.next()?)
}

/// `cookie_re` (`^[ \t\f]*#.*?coding[:=][ \t]*([-\w.]+)`, over bytes) with
/// `_get_normal_name`.
fn cookie(line: &str) -> Option<String> {
    let comment = line
        .trim_start_matches([' ', '\t', '\x0c'])
        .strip_prefix('#')?;
    let comment = comment.split(['\n', '\r']).next().unwrap_or_default();
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut search = comment;
    while let Some(index) = search.find("coding") {
        let after = search.get(index + 6..).unwrap_or_default();
        if let Some(value) = after.strip_prefix([':', '=']) {
            let value = value.trim_start_matches([' ', '\t']);
            let end = value.find(|c| !is_name(c)).unwrap_or(value.len());
            if end > 0 {
                return Some(normal_name(value.get(..end).unwrap_or_default()));
            }
        }
        search = after;
    }
    None
}

/// `_get_normal_name`: UTF-8 and Latin-1 by their canonical names.
pub(crate) fn normal_name(name: &str) -> String {
    let short: String = name
        .chars()
        .take(12)
        .map(|c| match c {
            '_' => '-',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    if short == "utf-8" || short.starts_with("utf-8-") {
        return "utf-8".to_owned();
    }
    let latin = ["latin-1", "iso-8859-1", "iso-latin-1"];
    if latin
        .iter()
        .any(|l| short == *l || short.starts_with(&format!("{l}-")))
    {
        return "iso-8859-1".to_owned();
    }
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(code: &str) -> Vec<(String, &'static str, usize, usize)> {
        let mut tags: Vec<_> = find_tags(code)
            .unwrap_or_default()
            .into_iter()
            .map(|(name, d)| (name, d.kind, d.start, d.end))
            .collect();
        tags.sort();
        tags
    }

    #[test]
    fn finds_definitions_as_sphinx() {
        // As ModuleAnalyzer.for_string(code, '').find_tags().
        let code = "\
import os

@decorator(
    x)
class Greeter(Base):
    \"\"\"Greets.\"\"\"

    def greet(self, name):
        def inner():
            pass
        class Inner: pass
        return name

    # The end.

def one(): return 1

async def two(x: dict[str, int] = {}):  # comment
    pass
";
        let tag = |name: &str, kind, start, end| (name.to_owned(), kind, start, end);
        assert_eq!(
            tags(code),
            [
                tag("Greeter", "class", 3, 12),
                tag("Greeter.greet", "def", 8, 12),
                tag("Greeter.greet.Inner", "class", 11, 11),
                tag("one", "def", 16, 16),
                tag("two", "def", 18, 19),
            ]
        );
    }

    #[test]
    fn reports_errors_of_the_tokenizer() {
        assert_eq!(
            find_tags("def f():\n    '''x\n"),
            Err("unterminated triple-quoted string literal (line 2)".to_owned())
        );
    }

    #[test]
    fn reads_coding_cookies_as_python() {
        assert_eq!(
            coding_cookie("# -*- coding: latin-1 -*-\n").as_deref(),
            Some("iso-8859-1")
        );
        assert_eq!(
            coding_cookie("#!/usr/bin/python\n# vim: set fileencoding=UTF_8 :\n").as_deref(),
            Some("utf-8")
        );
        assert_eq!(coding_cookie("import os\n# coding: latin-1\n"), None);
        assert_eq!(
            coding_cookie("# coding:\n# coding=cp1252\n").as_deref(),
            Some("cp1252")
        );
    }
}
