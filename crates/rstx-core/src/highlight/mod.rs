// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Code analysis as docutils does it with Pygments (`utils.code_analyzer`):
//! the tokens of rubricator's lexers (Pygments' lexers compiled to Rust)
//! with the classes docutils gives them, and its line numbers; and code as
//! Sphinx highlights it (`sphinx`).

pub(crate) mod sphinx;

/// The classes of a token of docutils' code analysis
/// (`utils.code_analyzer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeClass {
    /// Text that was not analysed.
    Plain,
    /// A line number of `NumberLines` (the class `ln`).
    LineNumber,
    /// A token of a lexer.
    Token(rubricator::Token),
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
    match rubricator::Lexer::by_name(language) {
        Some(lexer) => Ok(lexer
            .highlight(code)
            .iter()
            .map(|(token, text)| (CodeClass::Token(token), text.to_owned()))
            .collect()),
        None if rubricator::is_pygments_name(language) => plain(),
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
