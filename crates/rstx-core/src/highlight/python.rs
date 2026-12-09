// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2006-2025 the Pygments team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Pygments' `PythonLexer` (`pygments/lexers/python.py`): its states and
//! rules in their order, each regular expression matched by hand.
//!
//! Pygments' `RegexLexer` tries the rules of the state on top of its stack
//! at the current position and takes the first that matches; if none does,
//! a line end resets the stack and any other character is an error token.
//! Rules that look for something further on (the end of a docstring, of
//! `\N{...}`) remember where they found it or that it is not there, so that
//! the lexer stays linear on any input.

use super::Out;
use super::Token as T;
use super::tables::{XID_CONTINUE, XID_START};
use crate::lines::py_isspace;

/// How deep `match` and `case` statements are lexed within each other
/// (Pygments' `using(this)`); beyond it, they are lexed as names.
const MAX_DEPTH: usize = 16;

/// The escape rules a string state starts with (Pygments' `combined`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Esc {
    /// Raw strings and bytes.
    None,
    /// Raw f-strings and t-strings: `{{` and `}}`.
    RawF,
    /// f-strings and t-strings: `{{`, `}}` and the string escapes.
    F,
    /// Strings: `\N{...}`, `\u`, `\U` and the bytes escapes.
    Str,
    /// Bytes: `\\`, `\n`, `\x..`, octal escapes, ...
    Bytes,
}

/// A string state (`dqs`, `tsqf`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Quoted {
    quote: u8,
    triple: bool,
    fstring: bool,
    esc: Esc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Root,
    FuncName,
    ClassName,
    Import,
    FromImport,
    SoftKeywordsInner,
    /// `expr-inside-fstring`.
    FExpr,
    /// `expr-inside-fstring-inner`.
    FExprInner,
    String(Quoted),
}

const KEYWORD: u16 = 1 << 0;
const EXPR_KEYWORD: u16 = 1 << 1;
const CONSTANT: u16 = 1 << 2;
const OPERATOR_WORD: u16 = 1 << 3;
const LOWER_KEYWORD: u16 = 1 << 4;
const BUILTIN: u16 = 1 << 5;
const PSEUDO: u16 = 1 << 6;
const EXCEPTION: u16 = 1 << 7;
const MAGIC_FUNC: u16 = 1 << 8;
const MAGIC_VAR: u16 = 1 << 9;

/// The word lists of Pygments' rules a word is in (`KEYWORD`, `BUILTIN`, ...):
/// `keywords`, `expr-keywords` (with their constants), the operator words,
/// Python's `keyword.kwlist` in lowercase (for `soft-keywords`),
/// `builtins`, `magicfuncs` and `magicvars`.
#[rustfmt::skip]
fn lists(word: &str) -> u16 {
    match word {
        "await" | "else" | "for" | "if" | "lambda" | "yield" => KEYWORD | EXPR_KEYWORD | LOWER_KEYWORD,
        "assert" | "async" | "break" | "continue" | "del" | "elif" | "except" | "finally" | "global" | "pass" | "raise" | "nonlocal" | "return" | "try" | "while" | "as" | "with" => KEYWORD | LOWER_KEYWORD,
        "True" | "False" | "None" => CONSTANT,
        "in" | "is" | "and" | "or" | "not" => OPERATOR_WORD | LOWER_KEYWORD,
        "class" | "def" | "from" | "import" => LOWER_KEYWORD,
        "__import__" | "abs" | "aiter" | "all" | "any" | "bin" | "bool" | "bytearray" | "breakpoint" | "bytes" | "callable" | "chr" | "classmethod" | "compile" | "complex" | "delattr" | "dict" | "dir" | "divmod" | "enumerate" | "eval" | "filter" | "float" | "format" | "frozendict" | "frozenset" | "getattr" | "globals" | "hasattr" | "hash" | "hex" | "id" | "input" | "int" | "isinstance" | "issubclass" | "iter" | "len" | "list" | "locals" | "map" | "max" | "memoryview" | "min" | "next" | "object" | "oct" | "open" | "ord" | "pow" | "print" | "property" | "range" | "repr" | "reversed" | "round" | "sentinel" | "set" | "setattr" | "slice" | "sorted" | "staticmethod" | "str" | "sum" | "super" | "tuple" | "type" | "vars" | "zip" => BUILTIN,
        "self" | "Ellipsis" | "NotImplemented" | "cls" => PSEUDO,
        "ArithmeticError" | "AssertionError" | "AttributeError" | "BaseException" | "BufferError" | "BytesWarning" | "DeprecationWarning" | "EOFError" | "EnvironmentError" | "Exception" | "FloatingPointError" | "FutureWarning" | "GeneratorExit" | "IOError" | "ImportError" | "ImportWarning" | "IndentationError" | "IndexError" | "KeyError" | "KeyboardInterrupt" | "LookupError" | "MemoryError" | "NameError" | "NotImplementedError" | "OSError" | "OverflowError" | "PendingDeprecationWarning" | "ReferenceError" | "ResourceWarning" | "RuntimeError" | "RuntimeWarning" | "StopIteration" | "SyntaxError" | "SyntaxWarning" | "SystemError" | "SystemExit" | "TabError" | "TypeError" | "UnboundLocalError" | "UnicodeDecodeError" | "UnicodeEncodeError" | "UnicodeError" | "UnicodeTranslateError" | "UnicodeWarning" | "UserWarning" | "ValueError" | "VMSError" | "Warning" | "WindowsError" | "ZeroDivisionError" | "BlockingIOError" | "ChildProcessError" | "ConnectionError" | "BrokenPipeError" | "ConnectionAbortedError" | "ConnectionRefusedError" | "ConnectionResetError" | "FileExistsError" | "FileNotFoundError" | "InterruptedError" | "IsADirectoryError" | "NotADirectoryError" | "PermissionError" | "ProcessLookupError" | "TimeoutError" | "StopAsyncIteration" | "ModuleNotFoundError" | "RecursionError" | "EncodingWarning" => EXCEPTION,
        "__abs__" | "__add__" | "__aenter__" | "__aexit__" | "__aiter__" | "__and__" | "__anext__" | "__await__" | "__bool__" | "__bytes__" | "__call__" | "__complex__" | "__contains__" | "__del__" | "__delattr__" | "__delete__" | "__delitem__" | "__dir__" | "__divmod__" | "__enter__" | "__eq__" | "__exit__" | "__float__" | "__floordiv__" | "__format__" | "__ge__" | "__get__" | "__getattr__" | "__getattribute__" | "__getitem__" | "__gt__" | "__hash__" | "__iadd__" | "__iand__" | "__ifloordiv__" | "__ilshift__" | "__imatmul__" | "__imod__" | "__imul__" | "__index__" | "__init__" | "__instancecheck__" | "__int__" | "__invert__" | "__ior__" | "__ipow__" | "__irshift__" | "__isub__" | "__iter__" | "__itruediv__" | "__ixor__" | "__le__" | "__len__" | "__length_hint__" | "__lshift__" | "__lt__" | "__matmul__" | "__missing__" | "__mod__" | "__mul__" | "__ne__" | "__neg__" | "__new__" | "__next__" | "__or__" | "__pos__" | "__pow__" | "__prepare__" | "__radd__" | "__rand__" | "__rdivmod__" | "__repr__" | "__reversed__" | "__rfloordiv__" | "__rlshift__" | "__rmatmul__" | "__rmod__" | "__rmul__" | "__ror__" | "__round__" | "__rpow__" | "__rrshift__" | "__rshift__" | "__rsub__" | "__rtruediv__" | "__rxor__" | "__set__" | "__setattr__" | "__setitem__" | "__str__" | "__sub__" | "__subclasscheck__" | "__truediv__" | "__xor__" => MAGIC_FUNC,
        "__annotations__" | "__bases__" | "__class__" | "__closure__" | "__code__" | "__defaults__" | "__dict__" | "__doc__" | "__file__" | "__func__" | "__globals__" | "__kwdefaults__" | "__module__" | "__mro__" | "__name__" | "__objclass__" | "__qualname__" | "__self__" | "__slots__" | "__weakref__" => MAGIC_VAR,
        _ => 0,
    }
}

/// Lexes `text`, whose offset in the highlighted code is `base`, starting
/// in the root state. `depth` counts the `using(this)` calls around it.
pub(super) fn lex(text: &str, base: usize, out: &mut Out, depth: usize) {
    let mut lexer = Lexer {
        s: text,
        b: text.as_bytes(),
        pos: 0,
        stack: vec![State::Root],
        out,
        base,
        depth,
        docstring_ends: [text.rfind("\"\"\""), text.rfind("'''")],
        line_brace: None,
        bracket: None,
        last_word: None,
    };
    lexer.run();
}

struct Lexer<'t, 'o> {
    s: &'t str,
    b: &'t [u8],
    pos: usize,
    stack: Vec<State>,
    out: &'o mut Out,
    base: usize,
    depth: usize,
    /// For `"""` and `'''`: the start of the last occurrence in the text,
    /// if there is one; a docstring cannot end after it.
    docstring_ends: [Option<usize>; 2],
    /// The last search for the `}` of `\N{...}`: where it started, where
    /// it stopped (at the `}`, the line end or the end) and the `}`. A
    /// search from between the two has the same result.
    line_brace: Option<(usize, usize, Option<usize>)>,
    /// Likewise for the `]` of a format field's `[...]`.
    bracket: Option<(usize, usize, Option<usize>)>,
    /// The last word looked up: its start and end.
    last_word: Option<(usize, usize)>,
}

/// Python's `\w` in regular expressions.
fn is_word(c: char) -> bool {
    c == '_' || crate::unicode::is_alnum(c)
}

fn in_table(c: char, table: &[(u32, u32)]) -> bool {
    let c = u32::from(c);
    let i = table.partition_point(|&(_, hi)| hi < c);
    table.get(i).is_some_and(|&(lo, _)| lo <= c)
}

fn is_xid_start(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphabetic() || c == '_';
    }
    in_table(c, XID_START)
}

fn is_xid_continue(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    in_table(c, XID_CONTINUE)
}

/// A token type and its digits.
type Radix = (T, fn(char) -> bool);

/// Python's `\d`: a Unicode decimal digit.
fn is_decimal(c: char) -> bool {
    c.is_ascii_digit() || (!c.is_ascii() && crate::unicode::decimal(c).is_some())
}

fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

impl<'t> Lexer<'t, '_> {
    fn run(&mut self) {
        while self.pos < self.b.len() {
            let state = self.stack.last().copied().unwrap_or(State::Root);
            let matched = match state {
                State::Root => self.root(),
                State::FuncName => self.funcname(),
                State::ClassName => self.classname(),
                State::Import => self.import(),
                State::FromImport => self.fromimport(),
                State::SoftKeywordsInner => self.soft_keywords_inner(),
                State::FExpr => self.fexpr(),
                State::FExprInner => self.fexpr_inner(),
                State::String(q) => self.string(q),
            };
            if !matched {
                self.fallback();
            }
        }
    }

    // ---- helpers ----

    fn emit(&mut self, token: T, start: usize, end: usize) {
        self.out.push(token, self.base + start, self.base + end);
    }

    /// Emits `token` up to `end` and moves there.
    fn take(&mut self, token: T, end: usize) -> bool {
        self.emit(token, self.pos, end);
        self.pos = end;
        true
    }

    fn push(&mut self, state: State) {
        self.stack.push(state);
    }

    /// `#pop` (the root state stays).
    fn pop(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.s.get(i..)?.chars().next()
    }

    fn byte(&self, i: usize) -> Option<u8> {
        self.b.get(i).copied()
    }

    fn starts(&self, i: usize, prefix: &str) -> bool {
        self.b
            .get(i..)
            .is_some_and(|rest| rest.starts_with(prefix.as_bytes()))
    }

    /// `^` with `re.MULTILINE`.
    fn at_line_start(&self, i: usize) -> bool {
        i == 0 || self.byte(i - 1) == Some(b'\n')
    }

    /// Whether `\b` holds at `i` after a word character: no word
    /// character follows.
    fn boundary(&self, i: usize) -> bool {
        !self.char_at(i).is_some_and(is_word)
    }

    /// The end of the run of word characters (`\w`) at `i`.
    fn word_end(&self, i: usize) -> usize {
        let rest = self.b.get(i..).unwrap_or_default();
        let ascii = rest
            .iter()
            .position(|&b| !(b.is_ascii_alphanumeric() || b == b'_'))
            .unwrap_or(rest.len());
        if rest.get(ascii).is_none_or(u8::is_ascii) {
            return i + ascii;
        }
        let rest = self.s.get(i + ascii..).unwrap_or_default();
        i + ascii + rest.find(|c: char| !is_word(c)).unwrap_or(rest.len())
    }

    /// The word at `i` (`\w+`), and its end; the last one is remembered, as
    /// several rules look at the same word.
    fn word(&mut self, i: usize) -> (&'t str, usize) {
        let end = match self.last_word {
            Some((start, end)) if start == i => end,
            _ => {
                let end = self.word_end(i);
                self.last_word = Some((i, end));
                end
            }
        };
        (self.s.get(i..end).unwrap_or_default(), end)
    }

    /// `uni_name`: the end of an identifier at `i`.
    fn name_end(&self, i: usize) -> Option<usize> {
        let rest = self.s.get(i..)?;
        let mut chars = rest.char_indices();
        let (_, first) = chars.next()?;
        if !is_xid_start(first) {
            return None;
        }
        let len = chars
            .find(|&(_, c)| !is_xid_continue(c))
            .map_or(rest.len(), |(n, _)| n);
        Some(i + len)
    }

    /// The end of the whitespace (`\s`) at `i`.
    fn space_end(&self, i: usize) -> usize {
        let rest = self.s.get(i..).unwrap_or_default();
        i + rest.find(|c: char| !py_isspace(c)).unwrap_or(rest.len())
    }

    /// `(?:\s|\\\s)+`: the end, if there is any.
    fn space_seq_end(&self, i: usize) -> Option<usize> {
        let mut end = i;
        loop {
            match self.char_at(end) {
                Some(c) if py_isspace(c) => end += c.len_utf8(),
                Some('\\') => match self.char_at(end + 1) {
                    Some(c) if py_isspace(c) => end += 1 + c.len_utf8(),
                    _ => break,
                },
                _ => break,
            }
        }
        (end > i).then_some(end)
    }

    /// `words((...), suffix=r'\b')`: the end of a word of the list `list`
    /// at `i`.
    fn one_of(&mut self, i: usize, list: u16) -> Option<usize> {
        let (word, end) = self.word(i);
        (lists(word) & list != 0).then_some(end)
    }

    /// `(?<!\.)`: whether the character before `i` is not a dot.
    fn not_after_dot(&self, i: usize) -> bool {
        i == 0 || self.byte(i - 1) != Some(b'.')
    }

    /// What the `RegexLexer` does when no rule matches.
    fn fallback(&mut self) {
        let Some(c) = self.char_at(self.pos) else {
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

    // ---- states ----

    fn root(&mut self) -> bool {
        let p = self.pos;
        let Some(c) = self.byte(p) else {
            return false;
        };
        if c == b'\n' {
            return self.take(T::Whitespace, p + 1);
        }
        if self.at_line_start(p) && self.docstring(p) {
            return true;
        }
        if p == 0 && self.starts(p, "#!") && !matches!(self.byte(p + 2), None | Some(b'\n')) {
            let end = self.line_end(p);
            return self.take(T::CommentHashbang, end);
        }
        if c == b'#' {
            let end = self.line_end(p);
            return self.take(T::CommentSingle, end);
        }
        if c == b'\\' {
            let end = if self.byte(p + 1) == Some(b'\n') {
                p + 2
            } else {
                p + 1
            };
            return self.take(T::Text, end);
        }
        if self.keywords(p, KEYWORD, true) {
            return true;
        }
        if self.at_line_start(p) && self.depth < MAX_DEPTH && self.soft_keyword(p) {
            return true;
        }
        for (word, token, state) in [
            ("def", T::Keyword, State::FuncName),
            ("class", T::Keyword, State::ClassName),
        ] {
            if self.starts(p, word)
                && let Some(end) = self.space_seq_end(p + word.len())
            {
                self.emit(token, p, p + word.len());
                self.emit(T::Whitespace, p + word.len(), end);
                self.pos = end;
                self.push(state);
                return true;
            }
        }
        if self.at_line_start(p)
            && self.starts(p, "lazy")
            && let Some(space) = self.space_seq_end(p + 4)
        {
            for (word, state) in [("from", State::FromImport), ("import", State::Import)] {
                if self.starts(space, word)
                    && let Some(end) = self.space_seq_end(space + word.len())
                {
                    self.emit(T::KeywordNamespace, p, p + 4);
                    self.emit(T::Whitespace, p + 4, space);
                    self.emit(T::KeywordNamespace, space, space + word.len());
                    self.emit(T::Whitespace, space + word.len(), end);
                    self.pos = end;
                    self.push(state);
                    return true;
                }
            }
        }
        for (word, state) in [("from", State::FromImport), ("import", State::Import)] {
            if self.starts(p, word)
                && let Some(end) = self.space_seq_end(p + word.len())
            {
                self.emit(T::KeywordNamespace, p, p + word.len());
                self.emit(T::Whitespace, p + word.len(), end);
                self.pos = end;
                self.push(state);
                return true;
            }
        }
        self.expr()
    }

    /// The end of the line at `i` (`.*$`).
    fn line_end(&self, i: usize) -> usize {
        let rest = self.b.get(i..).unwrap_or_default();
        i + rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())
    }

    /// `^(\s*)([rRuUbB]{,2})("""[\s\S]*?""")` and its `'''` twin.
    fn docstring(&mut self, p: usize) -> bool {
        let space = self.space_end(p);
        let mut prefix = space;
        while prefix - space < 2
            && matches!(
                self.byte(prefix),
                Some(b'r' | b'R' | b'u' | b'U' | b'b' | b'B')
            )
        {
            prefix += 1;
        }
        for (n, quotes) in [(0, "\"\"\""), (1, "'''")] {
            if !self.starts(prefix, quotes) {
                continue;
            }
            let from = prefix + 3;
            let Some(last) = self.docstring_ends.get(n).copied().flatten() else {
                return false;
            };
            if last < from {
                return false;
            }
            let Some(close) = self.s.get(from..).and_then(|rest| rest.find(quotes)) else {
                return false;
            };
            let end = from + close + 3;
            self.emit(T::Whitespace, p, space);
            self.emit(T::StringAffix, space, prefix);
            self.emit(T::StringDoc, prefix, end);
            self.pos = end;
            return true;
        }
        false
    }

    /// The `keywords` (or `expr-keywords`) rules: a keyword of the list
    /// `list` (`yield from` included) or a constant.
    fn keywords(&mut self, p: usize, list: u16, root: bool) -> bool {
        let (word, end) = self.word(p);
        if word.is_empty() {
            return false;
        }
        let flags = lists(word);
        // `yield from`, and in expressions `async for`.
        for (first, second) in [("yield", " from"), ("async", " for")] {
            if word == first && (first == "yield" || !root) && self.starts(end, second) {
                let end2 = end + second.len();
                if self.boundary(end2) {
                    return self.take(T::Keyword, end2);
                }
            }
        }
        if flags & list != 0 {
            return self.take(T::Keyword, end);
        }
        if flags & CONSTANT != 0 {
            return self.take(T::KeywordConstant, end);
        }
        false
    }

    /// `soft-keywords`: `match` or `case` starting a statement.
    fn soft_keyword(&mut self, p: usize) -> bool {
        let indent = p + self
            .b
            .get(p..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
        let (word, end) = self.word(indent);
        if word != "match" && word != "case" {
            return false;
        }
        // (?![ \t]*(?:[:,;=^&|@~)\]}]|(?:LOWER_KEYWORDS)\b))
        let next = end
            + self
                .b
                .get(end..)
                .unwrap_or_default()
                .iter()
                .take_while(|&&b| b == b' ' || b == b'\t')
                .count();
        if matches!(
            self.byte(next),
            Some(b':' | b',' | b';' | b'=' | b'^' | b'&' | b'|' | b'@' | b'~' | b')' | b']' | b'}')
        ) || lists(self.word(next).0) & LOWER_KEYWORD != 0
        {
            return false;
        }
        self.emit(T::Text, p, indent);
        self.emit(T::Keyword, indent, end);
        self.pos = end;
        self.push(State::SoftKeywordsInner);
        true
    }

    /// `soft-keywords-inner`: `(\s+)([^\n_]*)(_\b)`, the middle lexed on its
    /// own (`using(this)`), else `#pop`.
    fn soft_keywords_inner(&mut self) -> bool {
        let p = self.pos;
        let space = self.space_end(p);
        if space > p {
            let rest = self.b.get(space..).unwrap_or_default();
            let stop = space
                + rest
                    .iter()
                    .position(|&b| b == b'\n' || b == b'_')
                    .unwrap_or(rest.len());
            if self.byte(stop) == Some(b'_') && self.boundary(stop + 1) {
                self.emit(T::Whitespace, p, space);
                let inner = self.s.get(space..stop).unwrap_or_default();
                lex(inner, self.base + space, self.out, self.depth + 1);
                self.emit(T::Keyword, stop, stop + 1);
                self.pos = stop + 1;
                return true;
            }
        }
        self.pop();
        true
    }

    fn funcname(&mut self) -> bool {
        let p = self.pos;
        if let Some(end) = self.one_of(p, MAGIC_FUNC) {
            return self.take(T::NameFunctionMagic, end);
        }
        if let Some(end) = self.name_end(p) {
            self.take(T::NameFunction, end);
        }
        self.pop();
        true
    }

    fn classname(&mut self) -> bool {
        let Some(end) = self.name_end(self.pos) else {
            return false;
        };
        self.take(T::NameClass, end);
        self.pop();
        true
    }

    fn import(&mut self) -> bool {
        let p = self.pos;
        // (\s+)(as)(\s+)
        let space = self.space_end(p);
        if space > p && self.starts(space, "as") {
            let after = self.space_end(space + 2);
            if after > space + 2 {
                self.emit(T::Whitespace, p, space);
                self.emit(T::Keyword, space, space + 2);
                return self.take_from(T::Whitespace, space + 2, after);
            }
        }
        if self.byte(p) == Some(b'.') {
            return self.take(T::NameNamespace, p + 1);
        }
        if let Some(end) = self.name_end(p) {
            return self.take(T::NameNamespace, end);
        }
        // (\s*)(,)(\s*)
        if self.byte(space) == Some(b',') {
            let after = self.space_end(space + 1);
            self.emit(T::Whitespace, p, space);
            self.emit(T::Operator, space, space + 1);
            return self.take_from(T::Whitespace, space + 1, after);
        }
        self.pop();
        true
    }

    /// Emits `token` from `start` to `end` and moves to `end`.
    fn take_from(&mut self, token: T, start: usize, end: usize) -> bool {
        self.emit(token, start, end);
        self.pos = end;
        true
    }

    fn fromimport(&mut self) -> bool {
        let p = self.pos;
        let space = self.space_end(p);
        if space > p && self.starts(space, "import") && self.boundary(space + 6) {
            self.emit(T::Whitespace, p, space);
            self.take_from(T::KeywordNamespace, space, space + 6);
            self.pop();
            return true;
        }
        if self.byte(p) == Some(b'.') {
            return self.take(T::NameNamespace, p + 1);
        }
        if self.starts(p, "None") && self.boundary(p + 4) {
            self.take(T::KeywordConstant, p + 4);
            self.pop();
            return true;
        }
        if let Some(end) = self.name_end(p) {
            return self.take(T::NameNamespace, end);
        }
        self.pop();
        true
    }

    /// `expr-inside-fstring`.
    fn fexpr(&mut self) -> bool {
        let p = self.pos;
        if matches!(self.byte(p), Some(b'{' | b'(' | b'[')) {
            self.take(T::Punctuation, p + 1);
            self.push(State::FExprInner);
            return true;
        }
        // (=\s*)?(\![sraf])?\}  and the same with `:`
        let mut q = p;
        if self.byte(q) == Some(b'=') {
            q = self.space_end(q + 1);
        }
        if self.byte(q) == Some(b'!') && matches!(self.byte(q + 1), Some(b's' | b'r' | b'a' | b'f'))
        {
            q += 2;
        }
        if matches!(self.byte(q), Some(b'}' | b':')) {
            self.take(T::StringInterpol, q + 1);
            self.pop();
            return true;
        }
        let space = self.space_end(p);
        if space > p {
            return self.take(T::Whitespace, space);
        }
        self.expr()
    }

    /// `expr-inside-fstring-inner`.
    fn fexpr_inner(&mut self) -> bool {
        let p = self.pos;
        match self.byte(p) {
            Some(b'{' | b'(' | b'[') => {
                self.take(T::Punctuation, p + 1);
                self.push(State::FExprInner);
                return true;
            }
            Some(b'}' | b')' | b']') => {
                self.take(T::Punctuation, p + 1);
                self.pop();
                return true;
            }
            _ => {}
        }
        let space = self.space_end(p);
        if space > p {
            return self.take(T::Whitespace, space);
        }
        self.expr()
    }

    fn expr(&mut self) -> bool {
        let p = self.pos;
        if self.string_start(p) {
            return true;
        }
        // [^\S\n]+
        let rest = self.s.get(p..).unwrap_or_default();
        let blank = rest
            .find(|c: char| c == '\n' || !py_isspace(c))
            .unwrap_or(rest.len());
        if blank > 0 {
            return self.take(T::Text, p + blank);
        }
        if self.number(p) {
            return true;
        }
        let Some(c) = self.byte(p) else {
            return false;
        };
        let two = self.b.get(p..p + 2).unwrap_or_default();
        if matches!(two, b"!=" | b"==" | b"<<" | b">>" | b":=") {
            return self.take(T::Operator, p + 2);
        }
        if b"-~+/*%=<>&^|.".contains(&c) {
            return self.take(T::Operator, p + 1);
        }
        if b"[]{}:(),;".contains(&c) {
            return self.take(T::Punctuation, p + 1);
        }
        if let Some(end) = self.one_of(p, OPERATOR_WORD) {
            return self.take(T::OperatorWord, end);
        }
        if self.keywords(p, EXPR_KEYWORD, false) {
            return true;
        }
        let (word, end) = self.word(p);
        let flags = lists(word);
        let builtin = if self.not_after_dot(p) { flags } else { 0 };
        for (flag, token) in [
            (builtin & BUILTIN, T::NameBuiltin),
            (builtin & PSEUDO, T::NameBuiltinPseudo),
            (builtin & EXCEPTION, T::NameException),
            (flags & MAGIC_FUNC, T::NameFunctionMagic),
            (flags & MAGIC_VAR, T::NameVariableMagic),
        ] {
            if flag != 0 {
                return self.take(token, end);
            }
        }
        if c == b'@' {
            return match self.name_end(p + 1) {
                Some(end) => self.take(T::NameDecorator, end),
                None => self.take(T::Operator, p + 1),
            };
        }
        if let Some(end) = self.name_end(p) {
            return self.take(T::Name, end);
        }
        false
    }

    /// `\d(?:_?\d)*`: the end of the digits at `i`, if there are any.
    fn digits(&self, i: usize) -> Option<usize> {
        self.digits_where(i, is_decimal)
    }

    fn digits_where(&self, i: usize, digit: fn(char) -> bool) -> Option<usize> {
        let first = self.char_at(i).filter(|&c| digit(c))?;
        let mut end = i + first.len_utf8();
        loop {
            let under = usize::from(self.byte(end) == Some(b'_'));
            match self.char_at(end + under) {
                Some(c) if digit(c) => end += under + c.len_utf8(),
                _ => return Some(end),
            }
        }
    }

    /// `numbers`.
    fn number(&mut self, p: usize) -> bool {
        // Floats with a point: digits, a point and optional digits, or
        // optional digits, a point and digits; an optional exponent.
        let int = self.digits(p);
        let point = int.unwrap_or(p);
        if self.byte(point) == Some(b'.') {
            let fraction = self.digits(point + 1);
            if int.is_some() || fraction.is_some() {
                let end = fraction.unwrap_or(point + 1);
                let end = self.exponent(end).unwrap_or(end);
                return self.take(T::NumberFloat, end);
            }
        }
        if let Some(int) = int
            && let Some(end) = self.exponent(int)
        {
            let end = end + usize::from(self.byte(end) == Some(b'j'));
            return self.take(T::NumberFloat, end);
        }
        if self.byte(p) == Some(b'0') {
            let radix: Option<Radix> = match self.byte(p + 1) {
                Some(b'o' | b'O') => Some((T::NumberOct, |c| matches!(c, '0'..='7'))),
                Some(b'b' | b'B') => Some((T::NumberBin, |c| matches!(c, '0' | '1'))),
                Some(b'x' | b'X') => Some((T::NumberHex, |c| c.is_ascii_hexdigit())),
                _ => None,
            };
            // 0[oO](?:_?[0-7])+: the first digit may follow an underscore.
            if let Some((token, digit)) = radix {
                let start = p + 2 + usize::from(self.byte(p + 2) == Some(b'_'));
                if let Some(end) = self.digits_where(start, digit) {
                    return self.take(token, end);
                }
            }
        }
        if let Some(end) = int {
            return self.take(T::NumberInteger, end);
        }
        false
    }

    /// `[eE][+-]?\d(?:_?\d)*` at `i`: its end.
    fn exponent(&self, i: usize) -> Option<usize> {
        if !matches!(self.byte(i), Some(b'e' | b'E')) {
            return None;
        }
        let sign = usize::from(matches!(self.byte(i + 1), Some(b'+' | b'-')));
        self.digits(i + 1 + sign)
    }

    /// The string rules of `expr`: a prefix and a quote.
    fn string_start(&mut self, p: usize) -> bool {
        let mut k = 0;
        while k < 3
            && matches!(
                self.byte(p + k),
                Some(b'r' | b'R' | b'f' | b'F' | b't' | b'T' | b'b' | b'B' | b'u' | b'U')
            )
        {
            k += 1;
        }
        let Some(quote @ (b'"' | b'\'')) = self.byte(p + k) else {
            return false;
        };
        let lower = |i: usize| self.byte(i).map(|b| b.to_ascii_lowercase());
        let prefix = match k {
            0 => [None, None],
            1 => [lower(p), None],
            2 => [lower(p), lower(p + 1)],
            _ => return false,
        };
        let (esc, fstring) = match prefix {
            [Some(b'r'), Some(b'f' | b't')] | [Some(b'f' | b't'), Some(b'r')] => (Esc::RawF, true),
            [Some(b'f' | b't'), None] => (Esc::F, true),
            [Some(b'r'), Some(b'b') | None] | [Some(b'b'), Some(b'r')] => (Esc::None, false),
            [Some(b'u') | None, None] => (Esc::Str, false),
            [Some(b'b'), None] => (Esc::Bytes, false),
            _ => return false,
        };
        let q = p + k;
        let triple = self.byte(q + 1) == Some(quote) && self.byte(q + 2) == Some(quote);
        let token = if quote == b'"' {
            T::StringDouble
        } else {
            T::StringSingle
        };
        self.emit(T::StringAffix, p, q);
        let end = q + if triple { 3 } else { 1 };
        self.take_from(token, q, end);
        self.push(State::String(Quoted {
            quote,
            triple,
            fstring,
            esc,
        }));
        true
    }

    fn string(&mut self, q: Quoted) -> bool {
        let p = self.pos;
        let Some(c) = self.byte(p) else {
            return false;
        };
        let next = self.byte(p + 1);
        if matches!(q.esc, Esc::RawF | Esc::F)
            && matches!((c, next), (b'{', Some(b'{')) | (b'}', Some(b'}')))
        {
            return self.take(T::StringEscape, p + 2);
        }
        if c == b'\\' {
            if matches!(q.esc, Esc::F | Esc::Str)
                && let Some(end) = self.unicode_escape(p)
            {
                return self.take(T::StringEscape, end);
            }
            if matches!(q.esc, Esc::F | Esc::Str | Esc::Bytes)
                && let Some(end) = self.bytes_escape(p)
            {
                return self.take(T::StringEscape, end);
            }
        }
        let token = if q.quote == b'"' {
            T::StringDouble
        } else {
            T::StringSingle
        };
        if q.triple {
            if c == q.quote && next == Some(q.quote) && self.byte(p + 2) == Some(q.quote) {
                self.take(token, p + 3);
                self.pop();
                return true;
            }
        } else {
            if c == q.quote {
                self.take(token, p + 1);
                self.pop();
                return true;
            }
            if c == b'\\' && (next == Some(b'\\') || next == Some(q.quote) || next == Some(b'\n')) {
                return self.take(T::StringEscape, p + 2);
            }
        }
        if q.fstring {
            match c {
                b'}' => return self.take(T::StringInterpol, p + 1),
                b'{' => {
                    self.take(T::StringInterpol, p + 1);
                    self.push(State::FExpr);
                    return true;
                }
                _ => {}
            }
            let run = self.plain_run(p, b"\\'\"{}\n");
            if run > p {
                return self.take(token, run);
            }
        } else {
            if c == b'%'
                && let Some(end) = self.percent_format(p)
            {
                return self.take(T::StringInterpol, end);
            }
            if c == b'{'
                && let Some(end) = self.brace_format(p)
            {
                return self.take(T::StringInterpol, end);
            }
            let run = self.plain_run(p, b"\\'\"%{\n");
            if run > p {
                return self.take(token, run);
            }
        }
        if matches!(c, b'\'' | b'"' | b'\\') {
            return self.take(token, p + 1);
        }
        if !q.fstring {
            match c {
                b'%' => return self.take(token, p + 1),
                b'{' => {
                    let n = if next == Some(b'{') { 2 } else { 1 };
                    return self.take(token, p + n);
                }
                _ => {}
            }
        }
        if q.triple && c == b'\n' {
            return self.take(token, p + 1);
        }
        false
    }

    /// The end of the run of bytes at `i` that are not in `stop`.
    fn plain_run(&self, i: usize, stop: &[u8]) -> usize {
        let rest = self.b.get(i..).unwrap_or_default();
        i + rest
            .iter()
            .position(|b| stop.contains(b))
            .unwrap_or(rest.len())
    }

    /// `\\(N\{.*?\}|u[a-fA-F0-9]{4}|U[a-fA-F0-9]{8})`: its end.
    fn unicode_escape(&mut self, p: usize) -> Option<usize> {
        let hex = |from: usize, n: usize| {
            self.b
                .get(from..from + n)
                .is_some_and(|h| h.iter().all(|&b| is_hex(b)))
                .then_some(from + n)
        };
        match self.byte(p + 1)? {
            b'N' if self.byte(p + 2) == Some(b'{') => self.close_on_line(p + 3).map(|c| c + 1),
            b'u' => hex(p + 2, 4),
            b'U' => hex(p + 2, 8),
            _ => None,
        }
    }

    /// The first `}` from `i` on the line, remembering the search.
    fn close_on_line(&mut self, i: usize) -> Option<usize> {
        if let Some((from, stop, found)) = self.line_brace
            && from <= i
            && i <= stop
        {
            return found;
        }
        let rest = self.b.get(i..).unwrap_or_default();
        let stop = i + rest
            .iter()
            .position(|&b| b == b'}' || b == b'\n')
            .unwrap_or(rest.len());
        let found = (self.byte(stop) == Some(b'}')).then_some(stop);
        self.line_brace = Some((i, stop, found));
        found
    }

    /// `\\([\\abfnrtv"\']|\n|x[a-fA-F0-9]{2}|[0-7]{1,3})`: its end.
    fn bytes_escape(&self, p: usize) -> Option<usize> {
        match self.byte(p + 1)? {
            b'\\' | b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'"' | b'\'' | b'\n' => {
                Some(p + 2)
            }
            b'x' => self
                .b
                .get(p + 2..p + 4)
                .is_some_and(|h| h.iter().all(|&b| is_hex(b)))
                .then_some(p + 4),
            b'0'..=b'7' => {
                let n = self
                    .b
                    .get(p + 1..)
                    .unwrap_or_default()
                    .iter()
                    .take(3)
                    .take_while(|b| (b'0'..=b'7').contains(b))
                    .count();
                Some(p + 1 + n)
            }
            _ => None,
        }
    }

    /// The old string formatting:
    /// `%(\(\w+\))?[-#0 +]*([0-9]+|[*])?(\.([0-9]+|[*]))?[hlL]?[E-GXc-giorsaux%]`.
    fn percent_format(&self, p: usize) -> Option<usize> {
        let mut i = p + 1;
        if self.byte(i) == Some(b'(') {
            let end = self.word_end(i + 1);
            if end > i + 1 && self.byte(end) == Some(b')') {
                i = end + 1;
            }
        }
        while matches!(self.byte(i), Some(b'-' | b'#' | b'0' | b' ' | b'+')) {
            i += 1;
        }
        i = self.width(i);
        if self.byte(i) == Some(b'.') {
            let end = self.width(i + 1);
            if end > i + 1 {
                i = end;
            }
        }
        if matches!(self.byte(i), Some(b'h' | b'l' | b'L')) {
            i += 1;
        }
        let conversion = self.byte(i)?;
        (matches!(conversion, b'E'..=b'G' | b'X' | b'c'..=b'g' | b'i' | b'o' | b'r' | b's' | b'a' | b'u' | b'x' | b'%'))
            .then_some(i + 1)
    }

    /// `([0-9]+|[*])?` at `i`: its end.
    fn width(&self, i: usize) -> usize {
        if self.byte(i) == Some(b'*') {
            return i + 1;
        }
        i + self
            .b
            .get(i..)
            .unwrap_or_default()
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    }

    /// The new string formatting: `\{` field `(\![sra])?` spec `\}`.
    fn brace_format(&mut self, p: usize) -> Option<usize> {
        // ((\w+)((\.\w+)|(\[[^\]]+\]))*)?
        let mut i = p + 1;
        let word = self.word_end(i);
        if word > i {
            i = word;
            loop {
                if self.byte(i) == Some(b'.') {
                    let end = self.word_end(i + 1);
                    if end > i + 1 {
                        i = end;
                        continue;
                    }
                } else if self.byte(i) == Some(b'[')
                    && self.byte(i + 1).is_some_and(|b| b != b']')
                    && let Some(close) = self.close_bracket(i + 1)
                {
                    i = close + 1;
                    continue;
                }
                break;
            }
        }
        if self.byte(i) == Some(b'!') && matches!(self.byte(i + 1), Some(b's' | b'r' | b'a')) {
            i += 2;
        }
        if self.byte(i) == Some(b'}') {
            return Some(i + 1);
        }
        if self.byte(i) != Some(b':') {
            return None;
        }
        // (.?[<>=\^])? tried as: a character and an alignment, an
        // alignment, nothing; then the rest of the format specification.
        let spec = i + 1;
        let align = |b: Option<u8>| matches!(b, Some(b'<' | b'>' | b'=' | b'^'));
        let mut starts = Vec::with_capacity(3);
        if let Some(c) = self.char_at(spec).filter(|&c| c != '\n')
            && align(self.byte(spec + c.len_utf8()))
        {
            starts.push(spec + c.len_utf8() + 1);
        }
        if align(self.byte(spec)) {
            starts.push(spec + 1);
        }
        starts.push(spec);
        starts.into_iter().find_map(|start| {
            let end = self.format_spec_rest(start);
            (self.byte(end) == Some(b'}')).then_some(end + 1)
        })
    }

    /// `[-+ ]?#?0?(\d+)?,?(\.\d+)?[E-GXb-gnosx%]?` at `i`: its end.
    fn format_spec_rest(&self, mut i: usize) -> usize {
        if matches!(self.byte(i), Some(b'-' | b'+' | b' ')) {
            i += 1;
        }
        if self.byte(i) == Some(b'#') {
            i += 1;
        }
        if self.byte(i) == Some(b'0') {
            i += 1;
        }
        i = self.decimal_end(i);
        if self.byte(i) == Some(b',') {
            i += 1;
        }
        if self.byte(i) == Some(b'.') {
            let end = self.decimal_end(i + 1);
            if end > i + 1 {
                i = end;
            }
        }
        if matches!(
            self.byte(i),
            Some(b'E'..=b'G' | b'X' | b'b'..=b'g' | b'n' | b'o' | b's' | b'x' | b'%')
        ) {
            i += 1;
        }
        i
    }

    /// `\d*` at `i`: its end.
    fn decimal_end(&self, i: usize) -> usize {
        let rest = self.s.get(i..).unwrap_or_default();
        i + rest.find(|c: char| !is_decimal(c)).unwrap_or(rest.len())
    }

    /// The first `]` from `i` on (`[^\]]+\]`), remembering the search.
    fn close_bracket(&mut self, i: usize) -> Option<usize> {
        if let Some((from, stop, found)) = self.bracket
            && from <= i
            && i <= stop
        {
            return found;
        }
        let rest = self.b.get(i..).unwrap_or_default();
        let stop = i + rest.iter().position(|&b| b == b']').unwrap_or(rest.len());
        let found = (self.byte(stop) == Some(b']')).then_some(stop);
        self.bracket = Some((i, stop, found));
        found
    }
}
