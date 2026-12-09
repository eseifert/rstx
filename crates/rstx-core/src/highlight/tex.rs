// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2006-2025 the Pygments team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Pygments' `TexLexer` (`pygments/lexers/markup.py`), for TeX and LaTeX.

use super::Out;
use super::Token as T;
use crate::lines::py_isspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Root,
    InlineMath,
    DisplayMath,
    EnvironmentMath,
    Command,
}

/// The math environments of `\begin{...}`, longest first.
const MATH_ENVIRONMENTS: &[&str] = &[
    "displaymath",
    "math",
    "equation*",
    "equation",
    "align*",
    "align",
];

pub(super) fn lex(text: &str, out: &mut Out) {
    let mut lexer = Lexer {
        s: text,
        b: text.as_bytes(),
        pos: 0,
        stack: vec![State::Root],
        out,
        bracket: None,
    };
    while lexer.pos < lexer.b.len() {
        let state = lexer.stack.last().copied().unwrap_or(State::Root);
        let matched = match state {
            State::Root => lexer.root(),
            State::InlineMath => lexer.inline_math(),
            State::DisplayMath => lexer.display_math(),
            State::EnvironmentMath => lexer.environment_math(),
            State::Command => lexer.command(),
        };
        if !matched {
            lexer.fallback();
        }
    }
}

struct Lexer<'t, 'o> {
    s: &'t str,
    b: &'t [u8],
    pos: usize,
    stack: Vec<State>,
    out: &'o mut Out,
    /// The last search for the `]` of `[...]` on a line: where it started,
    /// where it stopped and the `]` (see the Python lexer's caches).
    bracket: Option<(usize, usize, Option<usize>)>,
}

impl Lexer<'_, '_> {
    fn byte(&self, i: usize) -> Option<u8> {
        self.b.get(i).copied()
    }

    fn starts(&self, i: usize, prefix: &str) -> bool {
        self.b
            .get(i..)
            .is_some_and(|rest| rest.starts_with(prefix.as_bytes()))
    }

    fn take(&mut self, token: T, end: usize) -> bool {
        self.out.push(token, self.pos, end);
        self.pos = end;
        true
    }

    fn take_push(&mut self, token: T, end: usize, state: State) -> bool {
        self.stack.push(state);
        self.take(token, end)
    }

    fn take_pop(&mut self, token: T, end: usize) -> bool {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
        self.take(token, end)
    }

    fn fallback(&mut self) {
        let Some(c) = self.s.get(self.pos..).and_then(|r| r.chars().next()) else {
            self.pos = self.b.len();
            return;
        };
        if c == '\n' {
            self.stack.truncate(1);
            if let Some(root) = self.stack.first_mut() {
                *root = State::Root;
            }
            self.take(T::Whitespace, self.pos + 1);
        } else {
            self.take(T::Error, self.pos + c.len_utf8());
        }
    }

    /// `\\(LETTERS+|\S?)`: the end of a backslash, then letters or one
    /// character that is not whitespace (or nothing).
    fn control(&self, p: usize, letter: fn(u8) -> bool) -> usize {
        let rest = self.b.get(p + 1..).unwrap_or_default();
        let letters = rest.iter().take_while(|&&b| letter(b)).count();
        if letters > 0 {
            return p + 1 + letters;
        }
        match self.s.get(p + 1..).and_then(|r| r.chars().next()) {
            Some(c) if !py_isspace(c) => p + 1 + c.len_utf8(),
            _ => p + 1,
        }
    }

    /// `(\\begin)(\{)(ENVIRONMENT)(\})` (or `\end`): the ends of the
    /// command and of the environment's name.
    fn environment(&self, p: usize, command: &str) -> Option<(usize, usize)> {
        if !self.starts(p, command) || self.byte(p + command.len()) != Some(b'{') {
            return None;
        }
        let name = p + command.len() + 1;
        MATH_ENVIRONMENTS.iter().find_map(|env| {
            (self.starts(name, env) && self.byte(name + env.len()) == Some(b'}'))
                .then_some((p + command.len(), name + env.len()))
        })
    }

    /// The rules of `general`.
    fn general(&mut self) -> bool {
        let p = self.pos;
        match self.byte(p) {
            Some(b'%') => {
                // %.*?\n (the text always ends with a line end)
                let rest = self.b.get(p..).unwrap_or_default();
                match rest.iter().position(|&b| b == b'\n') {
                    Some(n) => self.take(T::Comment, p + n + 1),
                    None => false,
                }
            }
            Some(b'{' | b'}' | b'&' | b'_' | b'^') => self.take(T::NameBuiltin, p + 1),
            _ => false,
        }
    }

    fn root(&mut self) -> bool {
        let p = self.pos;
        if let Some((brace, name)) = self.environment(p, "\\begin") {
            self.out.push(T::Keyword, p, brace);
            self.out.push(T::NameBuiltin, brace, name + 1);
            self.pos = name + 1;
            self.stack.push(State::EnvironmentMath);
            return true;
        }
        if self.starts(p, "\\[") {
            return self.take_push(T::StringBacktick, p + 2, State::DisplayMath);
        }
        if self.starts(p, "\\(") {
            return self.take_push(T::String, p + 2, State::InlineMath);
        }
        if self.starts(p, "$$") {
            return self.take_push(T::StringBacktick, p + 2, State::DisplayMath);
        }
        if self.byte(p) == Some(b'$') {
            return self.take_push(T::String, p + 1, State::InlineMath);
        }
        if self.byte(p) == Some(b'\\') {
            let end = self.control(p, |b| {
                b.is_ascii_alphabetic() || matches!(b, b'@' | b'_' | b':')
            });
            return self.take_push(T::Keyword, end, State::Command);
        }
        if self.general() {
            return true;
        }
        let rest = self.b.get(p..).unwrap_or_default();
        let run = rest
            .iter()
            .position(|b| b"\\$%&_^{}".contains(b))
            .unwrap_or(rest.len());
        run > 0 && self.take(T::Text, p + run)
    }

    /// `math`.
    fn math(&mut self) -> bool {
        let p = self.pos;
        if self.byte(p) == Some(b'\\') {
            let end = self.control(p, |b| b.is_ascii_alphabetic());
            return self.take(T::NameVariable, end);
        }
        if self.general() {
            return true;
        }
        let rest = self.b.get(p..).unwrap_or_default();
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 {
            return self.take(T::Number, p + digits);
        }
        if rest.first().is_some_and(|b| b"-=!+*/()[]".contains(b)) {
            return self.take(T::Operator, p + 1);
        }
        let run = rest
            .iter()
            .position(|b| b"=!+*/()[]\\$%&_^{}0123456789-".contains(b))
            .unwrap_or(rest.len());
        run > 0 && self.take(T::NameBuiltin, p + run)
    }

    fn inline_math(&mut self) -> bool {
        let p = self.pos;
        if self.starts(p, "\\)") {
            return self.take_pop(T::String, p + 2);
        }
        if self.byte(p) == Some(b'$') {
            return self.take_pop(T::String, p + 1);
        }
        self.math()
    }

    fn display_math(&mut self) -> bool {
        let p = self.pos;
        if self.starts(p, "\\]") {
            return self.take_pop(T::String, p + 2);
        }
        if self.starts(p, "$$") {
            return self.take_pop(T::String, p + 2);
        }
        if self.byte(p) == Some(b'$') {
            return self.take(T::NameBuiltin, p + 1);
        }
        self.math()
    }

    fn environment_math(&mut self) -> bool {
        let p = self.pos;
        if let Some((brace, name)) = self.environment(p, "\\end") {
            self.out.push(T::Keyword, p, brace);
            self.pos = brace;
            return self.take_pop(T::NameBuiltin, name + 1);
        }
        self.math()
    }

    fn command(&mut self) -> bool {
        let p = self.pos;
        if self.byte(p) == Some(b'[')
            && let Some(close) = self.close_bracket(p + 1)
        {
            return self.take(T::NameAttribute, close + 1);
        }
        if self.byte(p) == Some(b'*') {
            return self.take(T::Keyword, p + 1);
        }
        if self.stack.len() > 1 {
            self.stack.pop();
        }
        true
    }

    /// The first `]` on the line from `i` on (`.*?\]`), remembering the
    /// search.
    fn close_bracket(&mut self, i: usize) -> Option<usize> {
        if let Some((from, stop, found)) = self.bracket
            && from <= i
            && i <= stop
        {
            return found;
        }
        let rest = self.b.get(i..).unwrap_or_default();
        let stop = i + rest
            .iter()
            .position(|&b| b == b']' || b == b'\n')
            .unwrap_or(rest.len());
        let found = (self.byte(stop) == Some(b']')).then_some(stop);
        self.bracket = Some((i, stop, found));
        found
    }
}
