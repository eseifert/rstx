// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Python expressions and parameter lists, as far as Sphinx's Python domain
//! needs them: Sphinx parses a signature's parameters with Python's `ast`
//! (`signature_from_str`) and writes defaults and annotations back with
//! its own unparser (`pycode/ast.py`). This parses the expression grammar
//! (without comprehensions, which then count as syntax errors) into an
//! [`Expr`], and [`unparse`] writes it as Sphinx does.

use std::fmt::Write as _;

use rstx_core::__private::{is_py_word, repr};

/// The deepest nesting parsed; deeper input is a syntax error.
const MAX_DEPTH: usize = 64;

/// A Python expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Expr {
    Name(String),
    Constant(Constant),
    Attribute(Box<Expr>, String),
    BinOp(Box<Expr>, &'static str, Box<Expr>),
    BoolOp(&'static str, Vec<Expr>),
    UnaryOp(&'static str, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>, Vec<(Option<String>, Expr)>),
    Subscript(Box<Expr>, Box<Expr>),
    Slice(Option<Box<Expr>>, Option<Box<Expr>>, Option<Box<Expr>>),
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Set(Vec<Expr>),
    /// Items; a `None` key is `**mapping`.
    Dict(Vec<(Option<Expr>, Expr)>),
    Starred(Box<Expr>),
    Lambda(Vec<Param>),
    /// A construct Sphinx's unparser does not know, by its `ast` class
    /// name (`Compare`, `IfExp`, `JoinedStr`, ...).
    Other(&'static str),
}

/// A constant.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Constant {
    Str(String),
    Bytes(Vec<u8>),
    /// An integer, as written.
    Int(String),
    /// A float or complex number, as written.
    Float(String),
    True,
    False,
    None,
    Ellipsis,
}

/// The kind of a parameter (`inspect.Parameter.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    PositionalOnly,
    PositionalOrKeyword,
    VarPositional,
    KeywordOnly,
    VarKeyword,
}

/// A parameter of a function.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Param {
    pub(crate) kind: Kind,
    pub(crate) name: String,
    pub(crate) annotation: Option<Expr>,
    pub(crate) default: Option<Expr>,
}

/// Why a parameter list cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Error {
    /// Python's `SyntaxError` (or what rstx does not parse).
    Syntax,
    /// Sphinx's unparser does not know a construct
    /// (`NotImplementedError`), or names repeat (`ValueError`): the
    /// message.
    Unsupported(String),
}

/// A token.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Name(String),
    Number(String),
    /// A string literal: its value, whether it is bytes, and whether it
    /// is an f-string.
    Str(String, bool, bool),
    Op(&'static str),
}

/// The operators, longest first.
const OPERATORS: &[&str] = &[
    "**=", "//=", ">>=", "<<=", "...", "->", "**", "//", "<<", ">>", "<=", ">=", "==", "!=", ":=",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "@=", "(", ")", "[", "]", "{", "}", ",", ":",
    ";", ".", "+", "-", "*", "/", "%", "@", "|", "&", "^", "~", "<", ">", "=",
];

/// Python's keywords, which are not names.
const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// The tokens of `text`, or `None` for what Python cannot tokenize.
fn tokenize(text: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            rest = rest.get(c.len_utf8()..)?;
            continue;
        }
        if c == '\\' && rest.get(1..)?.starts_with('\n') {
            rest = rest.get(2..)?;
            continue;
        }
        let number_start = c.is_ascii_digit()
            || (c == '.' && rest.get(1..)?.starts_with(|d: char| d.is_ascii_digit()));
        if number_start {
            let end = number_end(rest);
            tokens.push(Token::Number(rest.get(..end)?.to_owned()));
            rest = rest.get(end..)?;
            continue;
        }
        if is_py_word(c) {
            let end = rest.find(|c: char| !is_py_word(c)).unwrap_or(rest.len());
            let word = rest.get(..end)?;
            // String prefixes.
            let prefix = word.to_ascii_lowercase();
            let quoted = rest.get(end..).is_some_and(|r| r.starts_with(['\'', '"']));
            if quoted && ["r", "u", "b", "br", "rb", "f", "fr", "rf"].contains(&prefix.as_str()) {
                let (token, len) = string(rest.get(end..)?, &prefix)?;
                tokens.push(token);
                rest = rest.get(end + len..)?;
                continue;
            }
            tokens.push(Token::Name(word.to_owned()));
            rest = rest.get(end..)?;
            continue;
        }
        if c == '\'' || c == '"' {
            let (token, len) = string(rest, "")?;
            tokens.push(token);
            rest = rest.get(len..)?;
            continue;
        }
        let op = OPERATORS.iter().find(|op| rest.starts_with(**op))?;
        tokens.push(Token::Op(op));
        rest = rest.get(op.len()..)?;
    }
    Some(tokens)
}

/// The length of the number at the start of `text`.
fn number_end(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut i = 0;
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    if at(0) == b'0' && matches!(at(1), b'x' | b'X' | b'o' | b'O' | b'b' | b'B') {
        i = 2;
        while at(i).is_ascii_hexdigit() || at(i) == b'_' {
            i += 1;
        }
        return i;
    }
    while at(i).is_ascii_digit() || at(i) == b'_' {
        i += 1;
    }
    if at(i) == b'.' {
        i += 1;
        while at(i).is_ascii_digit() || at(i) == b'_' {
            i += 1;
        }
    }
    if matches!(at(i), b'e' | b'E')
        && (at(i + 1).is_ascii_digit()
            || (matches!(at(i + 1), b'+' | b'-') && at(i + 2).is_ascii_digit()))
    {
        i += 2;
        while at(i).is_ascii_digit() || at(i) == b'_' {
            i += 1;
        }
    }
    if matches!(at(i), b'j' | b'J') {
        i += 1;
    }
    i
}

/// The string literal at the start of `text` (after its prefix): the token
/// and the length of the literal.
fn string(text: &str, prefix: &str) -> Option<(Token, usize)> {
    let quote = text.chars().next()?;
    let triple: String = std::iter::repeat_n(quote, 3).collect();
    let delimiter = if text.starts_with(&triple) {
        triple
    } else {
        quote.to_string()
    };
    let raw = prefix.contains('r');
    let mut value = String::new();
    let mut chars = text.get(delimiter.len()..)?.char_indices();
    while let Some((i, c)) = chars.next() {
        let at = delimiter.len() + i;
        if text.get(at..)?.starts_with(&delimiter) {
            let token = Token::Str(value, prefix.contains('b'), prefix.contains('f'));
            return Some((token, at + delimiter.len()));
        }
        if c == '\n' && delimiter.len() == 1 {
            return None;
        }
        if c != '\\' {
            value.push(c);
            continue;
        }
        let (_, next) = chars.next()?;
        if raw {
            value.push('\\');
            value.push(next);
            continue;
        }
        match next {
            '\n' => {}
            'n' => value.push('\n'),
            't' => value.push('\t'),
            'r' => value.push('\r'),
            '0'..='7' => {
                let mut code = next.to_digit(8)?;
                for _ in 0..2 {
                    let rest = chars.as_str();
                    match rest.chars().next().and_then(|d| d.to_digit(8)) {
                        Some(d) => {
                            code = code * 8 + d;
                            chars.next();
                        }
                        None => break,
                    }
                }
                value.push(char::from_u32(code)?);
            }
            'x' | 'u' | 'U' => {
                let len = match next {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let digits: String = chars.as_str().chars().take(len).collect();
                if digits.len() != len {
                    return None;
                }
                for _ in 0..len {
                    chars.next();
                }
                value.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
            }
            'a' => value.push('\u{7}'),
            'b' => value.push('\u{8}'),
            'f' => value.push('\u{c}'),
            'v' => value.push('\u{b}'),
            '\\' | '\'' | '"' => value.push(next),
            other => {
                value.push('\\');
                value.push(other);
            }
        }
    }
    None
}

/// A parser over tokens.
struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

type Parsed<T> = Result<T, Error>;

/// The positional and keyword arguments of a call.
type Arguments = (Vec<Expr>, Vec<(Option<String>, Expr)>);

impl Parser {
    fn new(text: &str) -> Parsed<Self> {
        Ok(Parser {
            tokens: tokenize(text).ok_or(Error::Syntax)?,
            pos: 0,
            depth: 0,
        })
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Token::Op(o)) if *o == op)
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self.peek(), Some(Token::Name(n)) if n == name)
    }

    fn eat_op(&mut self, op: &str) -> bool {
        let found = self.is_op(op);
        if found {
            self.pos += 1;
        }
        found
    }

    fn eat_name(&mut self, name: &str) -> bool {
        let found = self.is_name(name);
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect_op(&mut self, op: &str) -> Parsed<()> {
        if self.eat_op(op) {
            Ok(())
        } else {
            Err(Error::Syntax)
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    /// A name that is not a keyword.
    fn identifier(&mut self) -> Parsed<String> {
        match self.peek() {
            Some(Token::Name(name)) if !KEYWORDS.contains(&name.as_str()) => {
                let name = name.clone();
                self.pos += 1;
                Ok(name)
            }
            _ => Err(Error::Syntax),
        }
    }

    fn enter(&mut self) -> Parsed<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::Syntax);
        }
        Ok(())
    }

    /// `expression`: a lambda, or a disjunction with an optional
    /// `if ... else ...`.
    fn expression(&mut self) -> Parsed<Expr> {
        self.enter()?;
        let result = self.expression_inner();
        self.depth -= 1;
        result
    }

    fn expression_inner(&mut self) -> Parsed<Expr> {
        if self.eat_name("lambda") {
            let params = self.params(":", false)?;
            self.expect_op(":")?;
            self.expression()?;
            return Ok(Expr::Lambda(params));
        }
        let expr = self.disjunction()?;
        if self.eat_name("if") {
            self.disjunction()?;
            if !self.eat_name("else") {
                return Err(Error::Syntax);
            }
            self.expression()?;
            return Ok(Expr::Other("IfExp"));
        }
        Ok(expr)
    }

    fn disjunction(&mut self) -> Parsed<Expr> {
        self.bool_op("or", Self::conjunction)
    }

    fn conjunction(&mut self) -> Parsed<Expr> {
        self.bool_op("and", Self::inversion)
    }

    fn bool_op(&mut self, op: &'static str, next: fn(&mut Self) -> Parsed<Expr>) -> Parsed<Expr> {
        let first = next(self)?;
        if !self.is_name(op) {
            return Ok(first);
        }
        let mut values = vec![first];
        while self.eat_name(op) {
            values.push(next(self)?);
        }
        Ok(Expr::BoolOp(op, values))
    }

    fn inversion(&mut self) -> Parsed<Expr> {
        if self.eat_name("not") {
            self.enter()?;
            let operand = self.inversion();
            self.depth -= 1;
            return Ok(Expr::UnaryOp("not", Box::new(operand?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Parsed<Expr> {
        let first = self.binary(0)?;
        let mut compared = false;
        loop {
            let op = ["==", "!=", "<=", ">=", "<", ">"]
                .into_iter()
                .find(|op| self.is_op(op));
            if let Some(op) = op {
                self.eat_op(op);
            } else if self.eat_name("in") || self.eat_name("is") {
                self.eat_name("not");
            } else if self.is_name("not")
                && matches!(self.peek_at(1), Some(Token::Name(n)) if n == "in")
            {
                self.pos += 2;
            } else {
                break;
            }
            self.binary(0)?;
            compared = true;
        }
        Ok(if compared {
            Expr::Other("Compare")
        } else {
            first
        })
    }

    /// The binary operators by precedence, loosest first.
    const LEVELS: &'static [&'static [&'static str]] = &[
        &["|"],
        &["^"],
        &["&"],
        &["<<", ">>"],
        &["+", "-"],
        &["*", "/", "//", "%", "@"],
    ];

    fn binary(&mut self, level: usize) -> Parsed<Expr> {
        let Some(ops) = Self::LEVELS.get(level) else {
            return self.factor();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(op) = ops.iter().find(|op| self.is_op(op)) {
            self.pos += 1;
            let right = self.binary(level + 1)?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn factor(&mut self) -> Parsed<Expr> {
        let op = ["+", "-", "~"].into_iter().find(|op| self.is_op(op));
        if let Some(op) = op {
            self.pos += 1;
            self.enter()?;
            let operand = self.factor();
            self.depth -= 1;
            return Ok(Expr::UnaryOp(op, Box::new(operand?)));
        }
        let base = self.primary()?;
        if self.eat_op("**") {
            self.enter()?;
            let exponent = self.factor();
            self.depth -= 1;
            return Ok(Expr::BinOp(Box::new(base), "**", Box::new(exponent?)));
        }
        Ok(base)
    }

    fn primary(&mut self) -> Parsed<Expr> {
        if self.eat_name("await") {
            self.primary()?;
            return Ok(Expr::Other("Await"));
        }
        let mut expr = self.atom()?;
        loop {
            if self.eat_op(".") {
                expr = Expr::Attribute(Box::new(expr), self.identifier()?);
            } else if self.eat_op("(") {
                let (args, keywords) = self.arguments()?;
                expr = Expr::Call(Box::new(expr), args, keywords);
            } else if self.eat_op("[") {
                let slice = self.slices()?;
                self.expect_op("]")?;
                expr = Expr::Subscript(Box::new(expr), Box::new(slice));
            } else {
                return Ok(expr);
            }
        }
    }

    /// The arguments of a call, after `(`, and the `)`.
    fn arguments(&mut self) -> Parsed<Arguments> {
        let mut args = Vec::new();
        let mut keywords = Vec::new();
        while !self.eat_op(")") {
            if self.eat_op("*") {
                args.push(Expr::Starred(Box::new(self.expression()?)));
            } else if self.eat_op("**") {
                keywords.push((None, self.expression()?));
            } else if matches!(self.peek(), Some(Token::Name(_)))
                && matches!(self.peek_at(1), Some(Token::Op("=")))
            {
                let name = self.identifier()?;
                self.pos += 1;
                keywords.push((Some(name), self.expression()?));
            } else {
                args.push(self.expression()?);
            }
            if !self.eat_op(",") {
                self.expect_op(")")?;
                break;
            }
        }
        Ok((args, keywords))
    }

    /// A subscript: a slice, an expression, or a tuple of them.
    fn slices(&mut self) -> Parsed<Expr> {
        let first = self.slice()?;
        if !self.is_op(",") {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.eat_op(",") && !self.is_op("]") {
            items.push(self.slice()?);
        }
        Ok(Expr::Tuple(items))
    }

    fn slice(&mut self) -> Parsed<Expr> {
        if self.eat_op("*") {
            return Ok(Expr::Starred(Box::new(self.binary(0)?)));
        }
        let lower = if self.is_op(":") {
            None
        } else {
            Some(self.expression()?)
        };
        if !self.eat_op(":") {
            return lower.ok_or(Error::Syntax);
        }
        let bound = |p: &mut Self| -> Parsed<Option<Box<Expr>>> {
            if p.is_op(":") || p.is_op(",") || p.is_op("]") {
                Ok(None)
            } else {
                Ok(Some(Box::new(p.expression()?)))
            }
        };
        let upper = bound(self)?;
        let step = if self.eat_op(":") { bound(self)? } else { None };
        Ok(Expr::Slice(lower.map(Box::new), upper, step))
    }

    fn atom(&mut self) -> Parsed<Expr> {
        let token = self.peek().cloned().ok_or(Error::Syntax)?;
        self.pos += 1;
        match token {
            Token::Name(name) => Ok(match name.as_str() {
                "True" => Expr::Constant(Constant::True),
                "False" => Expr::Constant(Constant::False),
                "None" => Expr::Constant(Constant::None),
                _ if KEYWORDS.contains(&name.as_str()) => return Err(Error::Syntax),
                _ => Expr::Name(name),
            }),
            Token::Number(text) => {
                let float = text.contains(['.', 'j', 'J'])
                    || (!text.starts_with("0x")
                        && !text.starts_with("0X")
                        && text.contains(['e', 'E']));
                Ok(Expr::Constant(if float {
                    Constant::Float(text)
                } else {
                    Constant::Int(text)
                }))
            }
            Token::Str(value, bytes, fstring) => {
                // Adjacent literals are one.
                let (mut value, mut fstring) = (value, fstring);
                while let Some(Token::Str(more, more_bytes, more_f)) = self.peek().cloned() {
                    if more_bytes != bytes {
                        return Err(Error::Syntax);
                    }
                    value.push_str(&more);
                    fstring |= more_f;
                    self.pos += 1;
                }
                Ok(if fstring {
                    Expr::Other("JoinedStr")
                } else if bytes {
                    Expr::Constant(Constant::Bytes(
                        value
                            .chars()
                            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                            .collect(),
                    ))
                } else {
                    Expr::Constant(Constant::Str(value))
                })
            }
            Token::Op("...") => Ok(Expr::Constant(Constant::Ellipsis)),
            Token::Op("(") => {
                self.enter()?;
                let result = self.sequence(")", |items, tuple| {
                    if tuple {
                        Expr::Tuple(items)
                    } else {
                        items.into_iter().next().unwrap_or(Expr::Tuple(Vec::new()))
                    }
                });
                self.depth -= 1;
                result
            }
            Token::Op("[") => {
                self.enter()?;
                let result = self.sequence("]", |items, _| Expr::List(items));
                self.depth -= 1;
                result
            }
            Token::Op("{") => {
                self.enter()?;
                let result = self.braces();
                self.depth -= 1;
                result
            }
            Token::Op(_) => Err(Error::Syntax),
        }
    }

    /// The items of a parenthesized or bracketed sequence up to `close`;
    /// `make` gets them and whether a comma made a tuple.
    fn sequence(&mut self, close: &str, make: fn(Vec<Expr>, bool) -> Expr) -> Parsed<Expr> {
        let mut items = Vec::new();
        let mut comma = false;
        while !self.eat_op(close) {
            if self.eat_op("*") {
                items.push(Expr::Starred(Box::new(self.binary(0)?)));
            } else {
                items.push(self.expression()?);
            }
            if self.is_name("for") || self.is_op(":=") {
                return Err(Error::Syntax);
            }
            if self.eat_op(",") {
                comma = true;
            } else {
                self.expect_op(close)?;
                break;
            }
        }
        // `()` is an empty tuple.
        let tuple =
            comma || items.is_empty() || items.iter().any(|i| matches!(i, Expr::Starred(_)));
        Ok(make(items, tuple))
    }

    /// A dict or set, after `{`.
    fn braces(&mut self) -> Parsed<Expr> {
        let mut items: Vec<(Option<Expr>, Expr)> = Vec::new();
        let mut set = Vec::new();
        while !self.eat_op("}") {
            if self.eat_op("**") {
                items.push((None, self.binary(0)?));
            } else if self.eat_op("*") {
                set.push(Expr::Starred(Box::new(self.binary(0)?)));
            } else {
                let key = self.expression()?;
                if self.eat_op(":") {
                    items.push((Some(key), self.expression()?));
                } else {
                    set.push(key);
                }
            }
            if self.is_name("for") {
                return Err(Error::Syntax);
            }
            if !self.eat_op(",") {
                self.expect_op("}")?;
                break;
            }
        }
        match (items.is_empty(), set.is_empty()) {
            (_, true) => Ok(Expr::Dict(items)),
            (true, false) => Ok(Expr::Set(set)),
            (false, false) => Err(Error::Syntax),
        }
    }

    /// The parameters of a `def` (`lambda` with `annotations` false) up
    /// to `end` (not consumed), with Python's rules.
    fn params(&mut self, end: &str, annotations: bool) -> Parsed<Vec<Param>> {
        let mut params: Vec<Param> = Vec::new();
        let mut star = false;
        let mut bare_star = false;
        let mut slash = false;
        let mut var_keyword = false;
        let mut seen_default = false;
        while !self.at_end() && !self.is_op(end) {
            if var_keyword {
                return Err(Error::Syntax);
            }
            if self.eat_op("/") {
                if slash || star || params.is_empty() {
                    return Err(Error::Syntax);
                }
                slash = true;
                for param in &mut params {
                    param.kind = Kind::PositionalOnly;
                }
            } else if self.eat_op("**") {
                let name = self.identifier()?;
                let annotation = self.annotation(annotations)?;
                params.push(Param {
                    kind: Kind::VarKeyword,
                    name,
                    annotation,
                    default: None,
                });
                var_keyword = true;
            } else if self.eat_op("*") {
                if star {
                    return Err(Error::Syntax);
                }
                star = true;
                if self.is_op(",") || self.is_op(end) || self.at_end() {
                    bare_star = true;
                } else {
                    let name = self.identifier()?;
                    let annotation = if annotations && self.eat_op(":") {
                        if self.eat_op("*") {
                            Some(Expr::Starred(Box::new(self.expression()?)))
                        } else {
                            Some(self.expression()?)
                        }
                    } else {
                        None
                    };
                    params.push(Param {
                        kind: Kind::VarPositional,
                        name,
                        annotation,
                        default: None,
                    });
                }
            } else {
                let name = self.identifier()?;
                let annotation = self.annotation(annotations)?;
                let default = if self.eat_op("=") {
                    Some(self.expression()?)
                } else {
                    None
                };
                if star {
                    bare_star = false;
                } else if default.is_some() {
                    seen_default = true;
                } else if seen_default {
                    return Err(Error::Syntax);
                }
                params.push(Param {
                    kind: if star {
                        Kind::KeywordOnly
                    } else {
                        Kind::PositionalOrKeyword
                    },
                    name,
                    annotation,
                    default,
                });
            }
            if !self.eat_op(",") {
                break;
            }
            if bare_star && (self.is_op(end) || self.at_end()) {
                return Err(Error::Syntax);
            }
        }
        if bare_star {
            return Err(Error::Syntax);
        }
        Ok(params)
    }

    fn annotation(&mut self, annotations: bool) -> Parsed<Option<Expr>> {
        if annotations && self.eat_op(":") {
            Ok(Some(self.expression()?))
        } else {
            Ok(None)
        }
    }
}

/// `signature_from_str('(%s)' % arglist)`: the parameters of a parameter
/// list.
///
/// # Errors
///
/// [`Error::Syntax`] if Python would not parse it as the parameters of a
/// function, [`Error::Unsupported`] for repeated names.
pub(crate) fn parse_params(arglist: &str) -> Result<Vec<Param>, Error> {
    let mut parser = Parser::new(arglist)?;
    let params = parser.params(")", true)?;
    if !parser.at_end() {
        return Err(Error::Syntax);
    }
    for (i, param) in params.iter().enumerate() {
        if params.iter().take(i).any(|p| p.name == param.name) {
            return Err(Error::Unsupported(format!(
                "duplicate parameter name: {}",
                repr(&param.name)
            )));
        }
    }
    Ok(params)
}

/// `ast.parse(text)` of an expression statement, such as an annotation.
///
/// # Errors
///
/// [`Error::Syntax`] if it is not one.
pub(crate) fn parse_expression(text: &str) -> Result<Expr, Error> {
    let mut parser = Parser::new(text)?;
    let first = parser.expression()?;
    if parser.at_end() {
        return Ok(first);
    }
    // A tuple without parentheses.
    let mut items = vec![first];
    while parser.eat_op(",") {
        if parser.at_end() {
            break;
        }
        items.push(parser.expression()?);
    }
    if parser.at_end() {
        Ok(Expr::Tuple(items))
    } else {
        Err(Error::Syntax)
    }
}

/// Sphinx's `ast.unparse`, or the class name of what it cannot unparse.
pub(crate) fn unparse(expr: &Expr) -> Result<String, String> {
    let all =
        |items: &[Expr]| -> Result<Vec<String>, String> { items.iter().map(unparse).collect() };
    Ok(match expr {
        Expr::Name(name) => name.clone(),
        Expr::Constant(Constant::Ellipsis) => "...".to_owned(),
        Expr::Constant(constant) => constant_repr(constant),
        Expr::Attribute(value, attr) => format!("{}.{attr}", unparse(value)?),
        Expr::BinOp(left, "**", right) => format!("{}**{}", unparse(left)?, unparse(right)?),
        Expr::BinOp(left, op, right) => format!("{} {op} {}", unparse(left)?, unparse(right)?),
        Expr::BoolOp(op, values) => all(values)?.join(&format!(" {op} ")),
        Expr::UnaryOp("not", operand) => format!("not {}", unparse(operand)?),
        Expr::UnaryOp(op, operand) => format!("{op}{}", unparse(operand)?),
        Expr::Call(func, args, keywords) => {
            let mut parts = all(args)?;
            for (name, value) in keywords {
                let name = name.as_deref().unwrap_or("None");
                parts.push(format!("{name}={}", unparse(value)?));
            }
            format!("{}({})", unparse(func)?, parts.join(", "))
        }
        Expr::Subscript(value, slice) => match slice.as_ref() {
            Expr::Tuple(items)
                if !items.is_empty() && !items.iter().any(|i| matches!(i, Expr::Starred(_))) =>
            {
                format!("{}[{}]", unparse(value)?, all(items)?.join(", "))
            }
            slice => format!("{}[{}]", unparse(value)?, unparse(slice)?),
        },
        Expr::Slice(lower, upper, step) => {
            let part = |e: &Option<Box<Expr>>| e.as_ref().map_or(Ok(String::new()), |e| unparse(e));
            match (lower, upper, step) {
                (None, None, None) => ":".to_owned(),
                (_, _, None) => format!("{}:{}", part(lower)?, part(upper)?),
                _ => format!("{}:{}:{}", part(lower)?, part(upper)?, part(step)?),
            }
        }
        Expr::Tuple(items) => match items.as_slice() {
            [] => "()".to_owned(),
            [one] => format!("({},)", unparse(one)?),
            items => format!("({})", all(items)?.join(", ")),
        },
        Expr::List(items) => format!("[{}]", all(items)?.join(", ")),
        Expr::Set(items) => format!("{{{}}}", all(items)?.join(", ")),
        Expr::Dict(items) => {
            // `**mapping` items are left out, as Sphinx's unparser does.
            let mut parts = Vec::new();
            let values: Vec<&Expr> = items.iter().map(|(_, v)| v).collect();
            let keys: Vec<&Expr> = items.iter().filter_map(|(k, _)| k.as_ref()).collect();
            for (key, value) in keys.iter().zip(values) {
                parts.push(format!("{}: {}", unparse(key)?, unparse(value)?));
            }
            format!("{{{}}}", parts.join(", "))
        }
        Expr::Starred(value) => format!("*{}", unparse(value)?),
        Expr::Lambda(params) => format!("lambda {}: ...", unparse_params(params)?),
        Expr::Other(name) => return Err((*name).to_owned()),
    })
}

/// `visit_arguments`: parameters as Sphinx's unparser writes them.
fn unparse_params(params: &[Param]) -> Result<String, String> {
    let mut parts = Vec::new();
    let mut star = false;
    for (i, param) in params.iter().enumerate() {
        if param.kind == Kind::KeywordOnly && !star {
            parts.push("*".to_owned());
            star = true;
        }
        let mut text = match param.kind {
            Kind::VarPositional => {
                star = true;
                format!("*{}", param.name)
            }
            Kind::VarKeyword => format!("**{}", param.name),
            _ => param.name.clone(),
        };
        if let Some(annotation) = &param.annotation {
            text = format!("{text}: {}", unparse(annotation)?);
        }
        if let Some(default) = &param.default {
            let sep = if param.annotation.is_some() {
                " = "
            } else {
                "="
            };
            text = format!("{text}{sep}{}", unparse(default)?);
        }
        parts.push(text);
        let next = params.get(i + 1).map(|p| p.kind);
        if param.kind == Kind::PositionalOnly && next != Some(Kind::PositionalOnly) {
            parts.push("/".to_owned());
        }
    }
    Ok(parts.join(", "))
}

/// Python's `repr` of a constant (numbers as written).
pub(crate) fn constant_repr(constant: &Constant) -> String {
    match constant {
        Constant::Str(value) => repr(value),
        Constant::Bytes(bytes) => bytes_repr(bytes),
        Constant::Int(text) | Constant::Float(text) => text.clone(),
        Constant::True => "True".to_owned(),
        Constant::False => "False".to_owned(),
        Constant::None => "None".to_owned(),
        Constant::Ellipsis => "Ellipsis".to_owned(),
    }
}

/// Python's `repr` of an integer literal's value, if it is one.
pub(crate) fn int_value(text: &str) -> Option<String> {
    let digits = text.replace('_', "");
    let (radix, digits) = match digits.get(..2) {
        Some("0x" | "0X") => (16, digits.get(2..)?.to_owned()),
        Some("0o" | "0O") => (8, digits.get(2..)?.to_owned()),
        Some("0b" | "0B") => (2, digits.get(2..)?.to_owned()),
        _ => (10, digits),
    };
    if radix == 10 {
        let trimmed = digits.trim_start_matches('0');
        return Some(if trimmed.is_empty() { "0" } else { trimmed }.to_owned());
    }
    u128::from_str_radix(&digits, radix)
        .ok()
        .map(|n| n.to_string())
}

/// Python's `repr` of bytes.
fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut out = format!("b{quote}");
    for &b in bytes {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            b if char::from(b) == quote => {
                out.push('\\');
                out.push(quote);
            }
            0x20..=0x7e => out.push(char::from(b)),
            b => {
                let _ = write!(out, "\\x{b:02x}");
            }
        }
    }
    out.push(quote);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(text: &str) -> String {
        unparse(&parse_expression(text).unwrap()).unwrap()
    }

    #[test]
    fn unparses_as_sphinx() {
        assert_eq!(roundtrip("[1,2]"), "[1, 2]");
        assert_eq!(roundtrip("\"x\""), "'x'");
        assert_eq!(roundtrip("(a+b)*c"), "a + b * c");
        assert_eq!(roundtrip("-x**2"), "-x**2");
        assert_eq!(roundtrip("f(a, *b, k=1, **d)"), "f(a, *b, k=1, None=d)");
        assert_eq!(roundtrip("Dict[str,int]"), "Dict[str, int]");
        assert_eq!(roundtrip("x[1:2, ::3]"), "x[1:2, ::3]");
        assert_eq!(roundtrip("(1,)"), "(1,)");
        assert_eq!(roundtrip("{'a': 1, **b}"), "{'a': 1}");
        assert_eq!(roundtrip("lambda x, *, y=1: x"), "lambda x, *, y=1: ...");
        assert_eq!(roundtrip("0x10"), "0x10");
        assert_eq!(roundtrip("'a' 'b'"), "'ab'");
        assert_eq!(roundtrip("not a or b and c"), "not a or b and c");
        assert_eq!(roundtrip("int, str"), "(int, str)");
        assert_eq!(roundtrip("b'\\x00'"), "b'\\x00'");
        assert_eq!(
            unparse(&parse_expression("a < b").unwrap()),
            Err("Compare".to_owned())
        );
        assert_eq!(
            unparse(&parse_expression("f'{x}'").unwrap()),
            Err("JoinedStr".to_owned())
        );
    }

    #[test]
    fn parses_parameters_as_python() {
        use Kind::*;
        let kinds = |text: &str| -> Vec<Kind> {
            parse_params(text)
                .unwrap()
                .into_iter()
                .map(|p| p.kind)
                .collect()
        };
        assert_eq!(
            kinds("a, /, b, *c, d, **e"),
            [
                PositionalOnly,
                PositionalOrKeyword,
                VarPositional,
                KeywordOnly,
                VarKeyword
            ]
        );
        assert_eq!(kinds("a, *, b=1"), [PositionalOrKeyword, KeywordOnly]);
        assert_eq!(
            kinds("a: int = 1, b: list[str] = [],"),
            [PositionalOrKeyword; 2]
        );
        for bad in [
            "a=1, b", "*", "a, *,", "/, a", "**k, a", "def", "a, b c", "[x]", "a=(", "x for",
        ] {
            assert_eq!(parse_params(bad), Err(Error::Syntax), "{bad}");
        }
        assert!(matches!(parse_params("a, a"), Err(Error::Unsupported(_))));
        // Deep nesting is refused, not a stack overflow.
        let deep = format!("a={}{}", "[".repeat(10_000), "]".repeat(10_000));
        assert_eq!(parse_params(&deep), Err(Error::Syntax));
    }

    /// The parameters of `text` (name, kind, default and annotation), or
    /// the error.
    fn show(text: &str) -> Vec<String> {
        let text_of = |e: &Option<Expr>| {
            e.as_ref().map_or_else(
                || "-".to_owned(),
                |e| unparse(e).unwrap_or_else(|name| format!("!{name}")),
            )
        };
        match parse_params(text) {
            Ok(params) => params
                .iter()
                .map(|p| {
                    let (default, annotation) = (text_of(&p.default), text_of(&p.annotation));
                    format!("{} {:?} {default} {annotation}", p.name, p.kind)
                })
                .collect(),
            Err(e) => vec![format!("{e:?}")],
        }
    }

    /// What Sphinx's `signature_from_str` makes of the parameters
    /// (default and annotation as text), generated with Sphinx 9.2.
    #[test]
    fn agrees_with_sphinx() {
        let cases: &[(&str, &[&str])] = &[
            (
                "a, b=1, *args, c: int = 2, **kw",
                &[
                    "a PositionalOrKeyword - -",
                    "b PositionalOrKeyword 1 -",
                    "args VarPositional - -",
                    "c KeywordOnly 2 int",
                    "kw VarKeyword - -",
                ],
            ),
            (
                "x=[1,2], y={'a':(1,)}, z=-1.5e3",
                &[
                    "x PositionalOrKeyword [1, 2] -",
                    "y PositionalOrKeyword {'a': (1,)} -",
                    "z PositionalOrKeyword -1.5e3 -",
                ],
            ),
            (
                "f=lambda a, *b, c=1, **d: 0, g=None",
                &[
                    "f PositionalOrKeyword lambda a, *b, c=1, **d: ... -",
                    "g PositionalOrKeyword None -",
                ],
            ),
            (
                "s='it''s', t=\"q\\\"\", u=b'\\x00'",
                &[
                    "s PositionalOrKeyword 'its' -",
                    "t PositionalOrKeyword 'q\"' -",
                    "u PositionalOrKeyword b'\\x00' -",
                ],
            ),
            (
                "p: Dict[str, List[int]] = {}, q: 'Fwd' = ...",
                &[
                    "p PositionalOrKeyword {} Dict[str, List[int]]",
                    "q PositionalOrKeyword ... 'Fwd'",
                ],
            ),
            (
                "a, /, b, *, c",
                &[
                    "a PositionalOnly - -",
                    "b PositionalOrKeyword - -",
                    "c KeywordOnly - -",
                ],
            ),
            (
                "n=0o17, m=1_000, k=0b1",
                &[
                    "n PositionalOrKeyword 0o17 -",
                    "m PositionalOrKeyword 1_000 -",
                    "k PositionalOrKeyword 0b1 -",
                ],
            ),
            (
                "h=x.y.z(1, k=2)[0:3], i=not a, j=a or b and c",
                &[
                    "h PositionalOrKeyword x.y.z(1, k=2)[0:3] -",
                    "i PositionalOrKeyword not a -",
                    "j PositionalOrKeyword a or b and c -",
                ],
            ),
            ("r=a if b else c", &["r PositionalOrKeyword !IfExp -"]),
            ("v=a < b", &["v PositionalOrKeyword !Compare -"]),
            (
                "w=(a+b)*c, x2=2**-1, y2=~1",
                &[
                    "w PositionalOrKeyword a + b * c -",
                    "x2 PositionalOrKeyword 2**-1 -",
                    "y2 PositionalOrKeyword ~1 -",
                ],
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(show(text), *expected, "{text}");
        }
    }
}
