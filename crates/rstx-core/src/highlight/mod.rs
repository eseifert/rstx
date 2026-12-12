// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Code analysis as docutils does it with Pygments (`utils.code_analyzer`):
//! the tokens of rubricator's lexers (Pygments' lexers compiled to Rust)
//! with the classes docutils gives them, and its line numbers; and code as
//! Sphinx highlights it (`sphinx`). Without the feature `highlighting`
//! there are no lexers, as for docutils without Pygments.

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
    #[cfg(feature = "highlighting")]
    Token(rubricator::Token),
}

impl CodeClass {
    /// The classes docutils gives the token's element; none for text.
    #[cfg_attr(
        not(feature = "highlighting"),
        expect(unused_variables, reason = "only tokens have names")
    )]
    pub(crate) fn classes(self, names: crate::options::SyntaxHighlight) -> Vec<String> {
        match self {
            CodeClass::Plain => Vec::new(),
            CodeClass::LineNumber => vec!["ln".to_owned()],
            #[cfg(feature = "highlighting")]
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
/// is not analysed, without a message. Without the feature `highlighting`,
/// code in a language is an error, as without Pygments.
pub(crate) fn analyze(
    code: &str,
    language: &str,
    names: crate::options::SyntaxHighlight,
) -> Result<Vec<(CodeClass, String)>, String> {
    let plain = || Ok(vec![(CodeClass::Plain, code.to_owned())]);
    if language.is_empty() || language == "text" || names == crate::options::SyntaxHighlight::None {
        return plain();
    }
    #[cfg(not(feature = "highlighting"))]
    return Err("Cannot analyze code. Pygments package not found.".to_owned());
    #[cfg(feature = "highlighting")]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{ParseOptions, SyntaxHighlight};

    #[test]
    fn code_without_a_language_or_highlighting_stays_plain() {
        for (language, names) in [
            ("", SyntaxHighlight::Long),
            ("text", SyntaxHighlight::Short),
            ("python", SyntaxHighlight::None),
        ] {
            assert_eq!(
                analyze("x = 1", language, names),
                Ok(vec![(CodeClass::Plain, "x = 1".to_owned())])
            );
        }
    }

    /// The warnings of `src` parsed with `syntax_highlight` `long`.
    fn warnings(src: &str) -> Vec<String> {
        let opts = ParseOptions {
            syntax_highlight: SyntaxHighlight::Long,
            ..ParseOptions::default()
        };
        let doc = crate::parse(src, &opts).unwrap();
        doc.diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect()
    }

    const CODE: &str = ".. code:: python\n\n   x = 1\n\n\
                        .. role:: py(code)\n   :language: python\n\n:py:`x`\n";

    #[cfg(feature = "highlighting")]
    #[test]
    fn code_in_a_language_is_highlighted() {
        let tokens = analyze("x = 1", "python", SyntaxHighlight::Long).unwrap();
        assert!(tokens.iter().any(|(class, _)| *class != CodeClass::Plain));
        assert_eq!(warnings(CODE), Vec::<String>::new());
    }

    #[cfg(not(feature = "highlighting"))]
    #[test]
    fn without_lexers_code_in_a_language_is_reported_as_without_pygments() {
        let message = "Cannot analyze code. Pygments package not found.";
        assert_eq!(
            analyze("x = 1", "python", SyntaxHighlight::Long),
            Err(message.to_owned())
        );
        // The directive and the role both report it.
        assert_eq!(warnings(CODE), [message, message]);
    }
}
