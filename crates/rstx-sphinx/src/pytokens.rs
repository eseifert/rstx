// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A tokenizer of Python source code, as far as Sphinx's `DefinitionFinder`
//! (`pycode.rs`) needs it: the kinds of tokens Python's `tokenize` gives,
//! the text of names and operators, and the lines where tokens start and
//! end, with Python's `INDENT` and `DEDENT` tokens and its errors for
//! unterminated strings, bad indentation and open brackets at the end.
//!
//! Like `tokenize.generate_tokens` fed with `str.splitlines(True)`, each
//! line of [`split_lines`] is a line, whatever ends it. Strings, f-strings
//! (with nested strings, as Python 3.12 allows) and numbers are single
//! tokens of kind [`Kind::Other`]; operators other than `:=`, `->` and
//! `@=` are single characters, which is all that matters for finding
//! definitions. Characters Python rejects are taken as names or operators.

/// The kind of a token, as `tokenize` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Name,
    Op,
    Comment,
    Newline,
    /// A line end that does not end a statement.
    Nl,
    Indent,
    Dedent,
    /// Strings, numbers.
    Other,
    EndMarker,
}

/// A token: its kind, its text if a name or operator (else ""), and the
/// numbers of the lines where it starts and ends (from 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Token<'a> {
    pub(crate) kind: Kind,
    pub(crate) value: &'a str,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// Python's `TokenError`, `IndentationError` or `TabError`: the message
/// and the line.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TokenError {
    pub(crate) message: &'static str,
    pub(crate) line: usize,
}

/// The nesting of f-strings Python allows (`MAXFSTRINGLEVEL`), which also
/// bounds the recursion of the scanner.
const MAX_FSTRING_LEVEL: usize = 150;

/// The lines of `text` as Python's `str.splitlines(True)` splits them.
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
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
        lines.push(text.get(start..end).unwrap_or_default());
        start = end;
    }
    if start < text.len() {
        lines.push(text.get(start..).unwrap_or_default());
    }
    lines
}

/// The source whose lines are `lines` (with their line ends, as
/// [`split_lines`] gives them), with `\n` as their only line end, as
/// Python's tokenizer reads them.
pub(crate) fn join_lines(lines: &[&str]) -> String {
    let mut source = String::new();
    for line in lines {
        source.push_str(strip_line_end(line));
        source.push('\n');
    }
    source
}

/// The tokens of `source` (made by [`join_lines`]), ending with
/// [`Kind::EndMarker`].
pub(crate) fn tokenize(source: &str) -> Result<Vec<Token<'_>>, TokenError> {
    let mut tokenizer = Tokenizer {
        src: source.as_bytes(),
        pos: 0,
        line: 1,
        tokens: Vec::new(),
    };
    tokenizer.run()?;
    Ok(tokenizer.tokens)
}

/// A line without its line end.
fn strip_line_end(line: &str) -> &str {
    if let Some(line) = line.strip_suffix("\r\n") {
        return line;
    }
    match line.chars().next_back() {
        Some(
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}'
            | '\u{2029}',
        ) => line
            .char_indices()
            .next_back()
            .and_then(|(i, _)| line.get(..i))
            .unwrap_or_default(),
        _ => line,
    }
}

/// The state of the scanner over the joined lines.
struct Tokenizer<'a> {
    src: &'a [u8],
    pos: usize,
    line: usize,
    tokens: Vec<Token<'a>>,
}

impl<'a> Tokenizer<'a> {
    fn byte(&self, pos: usize) -> u8 {
        self.src.get(pos).copied().unwrap_or(0)
    }

    fn text(&self, start: usize, end: usize) -> &'a str {
        self.src
            .get(start..end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    fn push(&mut self, kind: Kind, value: &'a str, start: usize) {
        self.tokens.push(Token {
            kind,
            value,
            start,
            end: self.line,
        });
    }

    fn error(&self, message: &'static str) -> TokenError {
        TokenError {
            message,
            line: self.line,
        }
    }

    /// Scans the whole source.
    fn run(&mut self) -> Result<(), TokenError> {
        // The indentation levels (see `indentation`).
        let mut indents: Vec<(usize, usize)> = vec![(0, 0)];
        // The open brackets.
        let mut depth = 0usize;
        let mut line_start = true;
        let mut continued = false;
        while self.pos < self.src.len() {
            // Indentation counts only at the start of a statement's first
            // line.
            let indentation = line_start && depth == 0 && !continued;
            line_start = false;
            if indentation && !self.indentation(&mut indents)? {
                line_start = true;
                continue;
            }
            continued = false;
            let start = self.pos;
            let c = self.byte(start);
            match c {
                b' ' | b'\t' | b'\x0c' => self.pos += 1,
                b'\n' => {
                    let kind = if depth > 0 { Kind::Nl } else { Kind::Newline };
                    self.push(kind, "", self.line);
                    self.pos += 1;
                    self.line += 1;
                    line_start = true;
                }
                b'#' => self.comment(),
                b'\\' => {
                    if self.byte(start + 1) != b'\n' {
                        return Err(
                            self.error("unexpected character after line continuation character")
                        );
                    }
                    self.pos += 2;
                    self.line += 1;
                    if self.pos >= self.src.len() {
                        return Err(self.error("unexpected EOF in multi-line statement"));
                    }
                    continued = true;
                    line_start = true;
                }
                b'"' | b'\'' => {
                    let line = self.line;
                    self.pos = self.string(start, Prefix::default(), 0)?;
                    self.push(Kind::Other, "", line);
                }
                c if c.is_ascii_digit() || (c == b'.' && self.byte(start + 1).is_ascii_digit()) => {
                    while self
                        .src
                        .get(self.pos)
                        .is_some_and(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
                    {
                        self.pos += 1;
                    }
                    self.push(Kind::Other, "", self.line);
                }
                c if is_name_start(c) => {
                    let line = self.line;
                    let end = self.name_end(start);
                    let name = self.text(start, end);
                    let quote = self.byte(end);
                    if (quote == b'"' || quote == b'\'') && is_string_prefix(name) {
                        self.pos = self.string(end, Prefix::of(name), 0)?;
                        self.push(Kind::Other, "", line);
                    } else {
                        self.pos = end;
                        self.push(Kind::Name, name, line);
                    }
                }
                _ => {
                    let len = match (c, self.byte(start + 1)) {
                        (b':' | b'@', b'=') | (b'-', b'>') => 2,
                        _ => 1,
                    };
                    match c {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    self.pos += len;
                    let value = self.text(start, self.pos);
                    self.push(Kind::Op, value, self.line);
                }
            }
        }
        if depth > 0 {
            return Err(self.error("unexpected EOF in multi-line statement"));
        }
        for _ in 1..indents.len() {
            self.push(Kind::Dedent, "", self.line);
        }
        self.push(Kind::EndMarker, "", self.line);
        Ok(())
    }

    /// Reads the indentation at the start of a line and gives the
    /// `INDENT` or `DEDENT` tokens it makes; or reads a blank line or a
    /// comment, which have no indentation, and returns `false`.
    /// `indents` are the columns of the indentation levels, with tabs as
    /// eight columns and as one (`altcol`, for Python's `TabError`).
    fn indentation(&mut self, indents: &mut Vec<(usize, usize)>) -> Result<bool, TokenError> {
        let (mut col, mut alt) = (0, 0);
        while let Some(&c) = self.src.get(self.pos) {
            match c {
                b' ' => (col, alt) = (col + 1, alt + 1),
                b'\t' => (col, alt) = ((col / 8 + 1) * 8, alt + 1),
                b'\x0c' => (col, alt) = (0, 0),
                _ => break,
            }
            self.pos += 1;
        }
        let c = self.byte(self.pos);
        if c == b'#' || c == b'\n' {
            if c == b'#' {
                self.comment();
            }
            self.push(Kind::Nl, "", self.line);
            self.pos += 1;
            self.line += 1;
            return Ok(false);
        }
        let inconsistent = "inconsistent use of tabs and spaces in indentation";
        let &(top, top_alt) = indents.last().unwrap_or(&(0, 0));
        if col > top {
            if alt <= top_alt {
                return Err(self.error(inconsistent));
            }
            indents.push((col, alt));
            self.push(Kind::Indent, "", self.line);
            return Ok(true);
        }
        while indents.last().is_some_and(|&(c, _)| col < c) {
            indents.pop();
            self.push(Kind::Dedent, "", self.line);
        }
        match indents.last() {
            Some(&(c, a)) if c == col && a == alt => Ok(true),
            Some(&(c, _)) if c == col => Err(self.error(inconsistent)),
            _ => Err(self.error("unindent does not match any outer indentation level")),
        }
    }

    /// A comment from `#` to the end of the line.
    fn comment(&mut self) {
        while self.src.get(self.pos).is_some_and(|&c| c != b'\n') {
            self.pos += 1;
        }
        self.push(Kind::Comment, "", self.line);
    }

    /// The end of the name that starts at `start`.
    fn name_end(&self, start: usize) -> usize {
        let mut end = start;
        while self
            .src
            .get(end)
            .is_some_and(|&c| is_name_start(c) || c.is_ascii_digit())
        {
            end += 1;
        }
        end
    }

    /// Scans the string literal whose quote is at `start` (after its
    /// `prefix`), counting lines; returns the position after it. `level`
    /// is the nesting of f-strings.
    fn string(&mut self, start: usize, prefix: Prefix, level: usize) -> Result<usize, TokenError> {
        if level > MAX_FSTRING_LEVEL {
            return Err(self.error("too many nested f-strings"));
        }
        let first_line = self.line;
        let quote = self.byte(start);
        let triple = self.byte(start + 1) == quote && self.byte(start + 2) == quote;
        let mut i = start + if triple { 3 } else { 1 };
        let unterminated = if triple {
            "unterminated triple-quoted string literal"
        } else {
            "unterminated string literal"
        };
        loop {
            let Some(&c) = self.src.get(i) else {
                return Err(TokenError {
                    message: unterminated,
                    line: first_line,
                });
            };
            match c {
                // In f-strings, a backslash does not escape braces, but
                // `\N{...}` is a name.
                b'\\' if prefix.fstring && matches!(self.byte(i + 1), b'{' | b'}') => i += 1,
                b'\\' if prefix.fstring && !prefix.raw && self.byte(i + 1) == b'N' => {
                    i += 2;
                    if self.byte(i) == b'{' {
                        while !matches!(self.byte(i), b'}' | b'\n' | 0) {
                            i += 1;
                        }
                        i += usize::from(self.byte(i) == b'}');
                    }
                }
                b'\\' => {
                    if self.byte(i + 1) == b'\n' {
                        self.line += 1;
                    }
                    i += 2;
                }
                b'\n' if !triple => return Err(self.error(unterminated)),
                b'\n' => {
                    self.line += 1;
                    i += 1;
                }
                c if c == quote
                    && (!triple || (self.byte(i + 1) == quote && self.byte(i + 2) == quote)) =>
                {
                    return Ok(i + if triple { 3 } else { 1 });
                }
                b'{' if prefix.fstring && self.byte(i + 1) == b'{' => i += 2,
                b'{' if prefix.fstring => i = self.replacement_field(i + 1, level)?,
                _ => i += 1,
            }
        }
    }

    /// Scans the replacement field of an f-string whose expression starts
    /// at `start`; returns the position after its `}`.
    fn replacement_field(&mut self, start: usize, level: usize) -> Result<usize, TokenError> {
        let mut i = start;
        let mut depth = 0usize;
        loop {
            let Some(&c) = self.src.get(i) else {
                return Err(self.error("unterminated f-string"));
            };
            match c {
                b'"' | b'\'' => i = self.string(i, Prefix::default(), level + 1)?,
                c if is_name_start(c) => {
                    let end = self.name_end(i);
                    let name = self.text(i, end);
                    let quote = self.byte(end);
                    i = if (quote == b'"' || quote == b'\'') && is_string_prefix(name) {
                        self.string(end, Prefix::of(name), level + 1)?
                    } else {
                        end
                    };
                }
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    i += 1;
                }
                b'}' if depth == 0 => return Ok(i + 1),
                b')' | b']' | b'}' => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                }
                b':' if depth == 0 => return self.format_spec(i + 1, level),
                b'#' => {
                    while self.src.get(i).is_some_and(|&c| c != b'\n') {
                        i += 1;
                    }
                }
                b'\n' => {
                    self.line += 1;
                    i += 1;
                }
                _ => i += 1,
            }
        }
    }

    /// Scans the format specification of a replacement field from
    /// `start`; returns the position after the field's `}`.
    fn format_spec(&mut self, start: usize, level: usize) -> Result<usize, TokenError> {
        let mut i = start;
        loop {
            let Some(&c) = self.src.get(i) else {
                return Err(self.error("unterminated f-string"));
            };
            match c {
                b'{' => i = self.replacement_field(i + 1, level + 1)?,
                b'}' => return Ok(i + 1),
                b'\n' => {
                    self.line += 1;
                    i += 1;
                }
                _ => i += 1,
            }
        }
    }
}

/// Whether `c` can start a name: ASCII letters, `_` and the bytes of
/// characters that are not ASCII.
fn is_name_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

/// Whether `name` is a prefix of string literals (`r`, `b`, `f`, `rb`,
/// `t`, ...).
fn is_string_prefix(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "r" | "u" | "b" | "f" | "t" | "br" | "rb" | "fr" | "rf" | "tr" | "rt"
    )
}

/// What the prefix of a string literal says about it.
#[derive(Clone, Copy, Default)]
struct Prefix {
    /// An f-string or t-string.
    fstring: bool,
    raw: bool,
}

impl Prefix {
    fn of(name: &str) -> Self {
        let has = |a: u8| name.bytes().any(|c| c.eq_ignore_ascii_case(&a));
        Prefix {
            fstring: has(b'f') || has(b't'),
            raw: has(b'r'),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<(Kind, String, usize, usize)> {
        tokenize(&join_lines(&split_lines(source)))
            .unwrap_or_default()
            .into_iter()
            .map(|t| (t.kind, t.value.to_owned(), t.start, t.end))
            .collect()
    }

    fn expected(tokens: &[(Kind, &str, usize, usize)]) -> Vec<(Kind, String, usize, usize)> {
        tokens
            .iter()
            .map(|&(kind, value, start, end)| (kind, value.to_owned(), start, end))
            .collect()
    }

    #[test]
    fn tokenizes_blocks_as_python() {
        use Kind::*;
        // As Python's tokenize, with the values the finder looks for.
        assert_eq!(
            kinds("class A:\n    def f(self):\n        pass\n\n# c\nx = 1"),
            expected(&[
                (Name, "class", 1, 1),
                (Name, "A", 1, 1),
                (Op, ":", 1, 1),
                (Newline, "", 1, 1),
                (Indent, "", 2, 2),
                (Name, "def", 2, 2),
                (Name, "f", 2, 2),
                (Op, "(", 2, 2),
                (Name, "self", 2, 2),
                (Op, ")", 2, 2),
                (Op, ":", 2, 2),
                (Newline, "", 2, 2),
                (Indent, "", 3, 3),
                (Name, "pass", 3, 3),
                (Newline, "", 3, 3),
                (Nl, "", 4, 4),
                (Comment, "", 5, 5),
                (Nl, "", 5, 5),
                (Dedent, "", 6, 6),
                (Dedent, "", 6, 6),
                (Name, "x", 6, 6),
                (Op, "=", 6, 6),
                (Other, "", 6, 6),
                (Newline, "", 6, 6),
                (EndMarker, "", 7, 7),
            ])
        );
    }

    #[test]
    fn tokenizes_strings_and_brackets() {
        use Kind::*;
        assert_eq!(
            kinds("x = ('''a\nb''',\n f\"{'}'}{x:{y}}\", rb'\\'')\n"),
            expected(&[
                (Name, "x", 1, 1),
                (Op, "=", 1, 1),
                (Op, "(", 1, 1),
                (Other, "", 1, 2),
                (Op, ",", 2, 2),
                (Nl, "", 2, 2),
                (Other, "", 3, 3),
                (Op, ",", 3, 3),
                (Other, "", 3, 3),
                (Op, ")", 3, 3),
                (Newline, "", 3, 3),
                (EndMarker, "", 4, 4),
            ])
        );
    }

    #[test]
    fn reports_errors_as_python() {
        let error = |source: &str| {
            tokenize(&join_lines(&split_lines(source)))
                .err()
                .map(|e| e.message)
        };
        assert_eq!(error("x = 'a\n"), Some("unterminated string literal"));
        assert_eq!(
            error("x = '''a\n"),
            Some("unterminated triple-quoted string literal")
        );
        assert_eq!(
            error("x = (1\n"),
            Some("unexpected EOF in multi-line statement")
        );
        assert_eq!(
            error("if 1:\n  x\n y\n"),
            Some("unindent does not match any outer indentation level")
        );
        assert_eq!(
            error("if 1:\n\tif 2:\n        x\n"),
            Some("inconsistent use of tabs and spaces in indentation")
        );
        assert_eq!(error(&"f'{".repeat(200)), Some("too many nested f-strings"));
    }
}
