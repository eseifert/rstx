// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2006-2025 the Pygments team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Syntax highlighting: lexers that split code into the token types of
//! Pygments, ported from Pygments' lexers, so that code is highlighted as
//! docutils and Sphinx highlight it with Pygments and Pygments' style
//! sheets apply.
//!
//! The lexers are hand-written scanners instead of Pygments' regular
//! expressions: they take time linear in the length of the code and
//! never backtrack. [`Lexer::by_name`] knows Pygments' names and aliases
//! of the languages rstx has a lexer for; [`Lexer::highlight`] prepares the
//! code as Pygments does (line ends, leading and trailing blank lines) and
//! returns its tokens as docutils' `code_analyzer` gives them: adjacent
//! tokens of the same type joined, without the final line end.

use std::borrow::Cow;
use std::ops::Range;

mod python;
mod tables;
mod tex;

macro_rules! tokens {
    ($($variant:ident, $name:literal, $long:literal, $short:literal;)*) => {
        /// A token type of Pygments (`pygments.token`), with the names
        /// docutils and Pygments give it as classes.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum Token {
            $(
                #[doc = concat!("Pygments' `Token.", $name, "`.")]
                $variant,
            )*
        }

        impl Token {
            /// Pygments' name of the type in lowercase, without `token.`
            /// (`literal.string.double`).
            fn long(self) -> &'static str {
                match self {
                    $(Token::$variant => $long,)*
                }
            }

            /// Pygments' short class name (`s2`), as its HTML formatter and
            /// docutils' `short` token names use it; empty for plain text.
            pub fn short_name(self) -> &'static str {
                match self {
                    $(Token::$variant => $short,)*
                }
            }
        }
    };
}

tokens! {
    Text, "Text", "text", "";
    Whitespace, "Text.Whitespace", "text.whitespace", "w";
    Escape, "Escape", "escape", "esc";
    Error, "Error", "error", "err";
    Other, "Other", "other", "x";
    Keyword, "Keyword", "keyword", "k";
    KeywordConstant, "Keyword.Constant", "keyword.constant", "kc";
    KeywordDeclaration, "Keyword.Declaration", "keyword.declaration", "kd";
    KeywordNamespace, "Keyword.Namespace", "keyword.namespace", "kn";
    KeywordPseudo, "Keyword.Pseudo", "keyword.pseudo", "kp";
    KeywordReserved, "Keyword.Reserved", "keyword.reserved", "kr";
    KeywordType, "Keyword.Type", "keyword.type", "kt";
    Name, "Name", "name", "n";
    NameAttribute, "Name.Attribute", "name.attribute", "na";
    NameBuiltin, "Name.Builtin", "name.builtin", "nb";
    NameBuiltinPseudo, "Name.Builtin.Pseudo", "name.builtin.pseudo", "bp";
    NameClass, "Name.Class", "name.class", "nc";
    NameConstant, "Name.Constant", "name.constant", "no";
    NameDecorator, "Name.Decorator", "name.decorator", "nd";
    NameEntity, "Name.Entity", "name.entity", "ni";
    NameException, "Name.Exception", "name.exception", "ne";
    NameFunction, "Name.Function", "name.function", "nf";
    NameFunctionMagic, "Name.Function.Magic", "name.function.magic", "fm";
    NameProperty, "Name.Property", "name.property", "py";
    NameLabel, "Name.Label", "name.label", "nl";
    NameNamespace, "Name.Namespace", "name.namespace", "nn";
    NameOther, "Name.Other", "name.other", "nx";
    NameTag, "Name.Tag", "name.tag", "nt";
    NameVariable, "Name.Variable", "name.variable", "nv";
    NameVariableClass, "Name.Variable.Class", "name.variable.class", "vc";
    NameVariableGlobal, "Name.Variable.Global", "name.variable.global", "vg";
    NameVariableInstance, "Name.Variable.Instance", "name.variable.instance", "vi";
    NameVariableMagic, "Name.Variable.Magic", "name.variable.magic", "vm";
    Literal, "Literal", "literal", "l";
    Date, "Literal.Date", "literal.date", "ld";
    String, "Literal.String", "literal.string", "s";
    StringAffix, "Literal.String.Affix", "literal.string.affix", "sa";
    StringBacktick, "Literal.String.Backtick", "literal.string.backtick", "sb";
    StringChar, "Literal.String.Char", "literal.string.char", "sc";
    StringDelimiter, "Literal.String.Delimiter", "literal.string.delimiter", "dl";
    StringDoc, "Literal.String.Doc", "literal.string.doc", "sd";
    StringDouble, "Literal.String.Double", "literal.string.double", "s2";
    StringEscape, "Literal.String.Escape", "literal.string.escape", "se";
    StringHeredoc, "Literal.String.Heredoc", "literal.string.heredoc", "sh";
    StringInterpol, "Literal.String.Interpol", "literal.string.interpol", "si";
    StringOther, "Literal.String.Other", "literal.string.other", "sx";
    StringRegex, "Literal.String.Regex", "literal.string.regex", "sr";
    StringSingle, "Literal.String.Single", "literal.string.single", "s1";
    StringSymbol, "Literal.String.Symbol", "literal.string.symbol", "ss";
    Number, "Literal.Number", "literal.number", "m";
    NumberBin, "Literal.Number.Bin", "literal.number.bin", "mb";
    NumberFloat, "Literal.Number.Float", "literal.number.float", "mf";
    NumberHex, "Literal.Number.Hex", "literal.number.hex", "mh";
    NumberInteger, "Literal.Number.Integer", "literal.number.integer", "mi";
    NumberIntegerLong, "Literal.Number.Integer.Long", "literal.number.integer.long", "il";
    NumberOct, "Literal.Number.Oct", "literal.number.oct", "mo";
    Operator, "Operator", "operator", "o";
    OperatorWord, "Operator.Word", "operator.word", "ow";
    Punctuation, "Punctuation", "punctuation", "p";
    PunctuationMarker, "Punctuation.Marker", "punctuation.marker", "pm";
    Comment, "Comment", "comment", "c";
    CommentHashbang, "Comment.Hashbang", "comment.hashbang", "ch";
    CommentMultiline, "Comment.Multiline", "comment.multiline", "cm";
    CommentPreproc, "Comment.Preproc", "comment.preproc", "cp";
    CommentPreprocFile, "Comment.PreprocFile", "comment.preprocfile", "cpf";
    CommentSingle, "Comment.Single", "comment.single", "c1";
    CommentSpecial, "Comment.Special", "comment.special", "cs";
    Generic, "Generic", "generic", "g";
    GenericDeleted, "Generic.Deleted", "generic.deleted", "gd";
    GenericEmph, "Generic.Emph", "generic.emph", "ge";
    GenericError, "Generic.Error", "generic.error", "gr";
    GenericHeading, "Generic.Heading", "generic.heading", "gh";
    GenericInserted, "Generic.Inserted", "generic.inserted", "gi";
    GenericOutput, "Generic.Output", "generic.output", "go";
    GenericPrompt, "Generic.Prompt", "generic.prompt", "gp";
    GenericStrong, "Generic.Strong", "generic.strong", "gs";
    GenericSubheading, "Generic.Subheading", "generic.subheading", "gu";
    GenericEmphStrong, "Generic.EmphStrong", "generic.emphstrong", "ges";
    GenericTraceback, "Generic.Traceback", "generic.traceback", "gt";
}

impl Token {
    /// The classes of docutils' `long` token names: the parts of the type's
    /// name in lowercase (`literal`, `string`, `double`), without `text`.
    pub fn long_classes(self) -> impl Iterator<Item = &'static str> {
        self.long().split('.').filter(|part| *part != "text")
    }
}

/// Code split into tokens (see [`Lexer::highlight`]).
#[derive(Debug, Clone)]
pub struct Highlighted<'a> {
    text: Cow<'a, str>,
    tokens: Vec<(Token, Range<usize>)>,
}

impl Highlighted<'_> {
    /// The tokens and their text, in order.
    pub fn iter(&self) -> impl Iterator<Item = (Token, &str)> {
        self.tokens
            .iter()
            .map(|(token, range)| (*token, self.text.get(range.clone()).unwrap_or_default()))
    }
}

/// A lexer of a language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lexer(Language);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Python,
    Tex,
    /// Pygments' `TextLexer`: the code as one plain token.
    Text,
}

impl Lexer {
    /// The lexer of a language by one of Pygments' names for it
    /// (`get_lexer_by_name`, ignoring case), if rstx has one.
    pub fn by_name(name: &str) -> Option<Lexer> {
        let language = match name.to_lowercase().as_str() {
            "python" | "py" | "sage" | "python3" | "py3" | "bazel" | "starlark" | "pyi" => {
                Language::Python
            }
            "tex" | "latex" => Language::Tex,
            "text" => Language::Text,
            _ => return None,
        };
        Some(Lexer(language))
    }

    /// Splits `code` into tokens.
    ///
    /// Like Pygments, the lexer removes a byte order mark, turns `\r\n` and
    /// `\r` into `\n`, removes line ends at the start and the end and adds
    /// one at the end; like docutils, it joins adjacent tokens of the same
    /// type and removes that final line end again.
    pub fn highlight(self, code: &str) -> Highlighted<'_> {
        let text = prepare(code);
        let mut out = Out::default();
        match self.0 {
            Language::Python => python::lex(&text, 0, &mut out, 0),
            Language::Tex => tex::lex(&text, &mut out),
            Language::Text => out.push(Token::Text, 0, text.len()),
        }
        let mut tokens = out.tokens;
        // docutils removes the line end Pygments adds (`removesuffix`).
        if let Some((_, range)) = tokens.last_mut()
            && text.get(range.clone()).is_some_and(|t| t.ends_with('\n'))
        {
            range.end -= 1;
            if range.start == range.end {
                tokens.pop();
            }
        }
        Highlighted { text, tokens }
    }
}

/// The classes of a token of docutils' code analysis
/// (`utils.code_analyzer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeClass {
    /// Text that was not analysed.
    Plain,
    /// A line number of `NumberLines` (the class `ln`).
    LineNumber,
    /// A token of a lexer.
    Token(Token),
}

impl CodeClass {
    /// The classes docutils gives the token's element; none for text.
    pub(crate) fn classes(self, names: crate::options::SyntaxHighlight) -> Vec<String> {
        match self {
            CodeClass::Plain => Vec::new(),
            CodeClass::LineNumber => vec!["ln".to_owned()],
            CodeClass::Token(token) => match names {
                crate::options::SyntaxHighlight::Short => Some(token.short_name())
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
                _ => token.long_classes().map(str::to_owned).collect(),
            },
        }
    }
}

/// docutils' `Lexer(code, language, tokennames)`: the tokens of `code`, or
/// the message of its `LexerError` for a language Pygments has no lexer
/// for. Code in a language that Pygments knows but rstx has no lexer for
/// is not analysed, without a message.
pub(crate) fn analyze(
    code: &str,
    language: &str,
    names: crate::options::SyntaxHighlight,
) -> Result<Vec<(CodeClass, String)>, String> {
    let plain = || Ok(vec![(CodeClass::Plain, code.to_owned())]);
    if language.is_empty() || language == "text" || names == crate::options::SyntaxHighlight::None {
        return plain();
    }
    match Lexer::by_name(language) {
        Some(lexer) => Ok(lexer
            .highlight(code)
            .iter()
            .map(|(token, text)| (CodeClass::Token(token), text.to_owned()))
            .collect()),
        None if pygments_knows(language) => plain(),
        None => Err(format!(
            "Cannot analyze code. No Pygments lexer found for \"{language}\"."
        )),
    }
}

/// docutils' `NumberLines`: a line number token before each line of the
/// tokens (splitting tokens of several lines), formatted to the width of
/// `end`.
pub(crate) fn number_lines(
    tokens: Vec<(CodeClass, String)>,
    start: i64,
    end: i64,
) -> Vec<(CodeClass, String)> {
    let width = end.to_string().len();
    let mut lineno = start;
    let mut out = vec![(CodeClass::LineNumber, format!("{lineno:>width$} "))];
    for (class, value) in tokens {
        let mut lines = value.split('\n').peekable();
        while let Some(line) = lines.next() {
            if lines.peek().is_none() {
                out.push((class, line.to_owned()));
            } else {
                out.push((class, format!("{line}\n")));
                lineno += 1;
                out.push((CodeClass::LineNumber, format!("{lineno:>width$} ")));
            }
        }
    }
    out
}

/// Whether Pygments has a lexer of this name (ignoring case): docutils,
/// with Pygments, highlights code in such a language and warns about others.
pub(crate) fn pygments_knows(name: &str) -> bool {
    let name = name.to_lowercase();
    tables::PYGMENTS_NAMES.binary_search(&name.as_str()).is_ok()
}

/// Pygments' `_preprocess_lexer_input` with its default options
/// (`stripnl` and `ensurenl`).
fn prepare(code: &str) -> Cow<'_, str> {
    let code = code.strip_prefix('\u{feff}').unwrap_or(code);
    let mut text = if code.contains('\r') {
        Cow::Owned(code.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(code)
    };
    let trimmed = text.trim_matches('\n');
    // Borrowed if it starts with no line end and ends with exactly one.
    let prepared = !text.starts_with('\n') && text.len() == trimmed.len() + 1;
    if !prepared {
        let mut owned = String::with_capacity(trimmed.len() + 1);
        owned.push_str(trimmed);
        owned.push('\n');
        text = Cow::Owned(owned);
    }
    text
}

/// The tokens a lexer makes, adjacent ones of the same type joined (as
/// docutils' `Lexer.merge` joins them).
#[derive(Debug, Default)]
struct Out {
    tokens: Vec<(Token, Range<usize>)>,
}

impl Out {
    fn push(&mut self, token: Token, start: usize, end: usize) {
        if start >= end {
            return;
        }
        if let Some((last, range)) = self.tokens.last_mut()
            && *last == token
            && range.end == start
        {
            range.end = end;
            return;
        }
        self.tokens.push((token, start..end));
    }
}
