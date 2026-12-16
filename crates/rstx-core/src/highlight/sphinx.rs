// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-FileCopyrightText: 2006-2025 the Pygments team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Code as Sphinx highlights it (`highlighting.PygmentsBridge`): the
//! lexer it picks for a language, the tokens of rubricator's lexers with
//! the classes Pygments' HTML formatter gives them, and the warnings Sphinx
//! logs about the language and lexing errors. Without the feature
//! `highlighting` all code stays plain, without warnings.

use std::borrow::Cow;

#[cfg(feature = "highlighting")]
use rubricator::{Lexer, Token};

/// A token type of a lexer: none without lexers.
#[cfg(not(feature = "highlighting"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {}

/// The languages Sphinx lexes with lexers of its own, which keep the line
/// ends at the start and the end of the code (`lexer_classes`, with
/// `stripnl` off).
const OWN_LEXERS: [&str; 5] = ["none", "python", "pycon", "rest", "c"];

/// Code split into tokens as Sphinx's `PygmentsBridge.highlight_block`
/// splits it, and the warnings Sphinx logs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Highlighted {
    /// The classes Pygments' HTML formatter gives each token (empty for
    /// plain text) and its text, which ends with a line end.
    pub(crate) tokens: Vec<(Cow<'static, str>, String)>,
    /// The warnings, in the order Sphinx logs them.
    pub(crate) warnings: Vec<String>,
}

/// How code in a language is lexed.
enum Lexing {
    /// With a lexer of rubricator.
    #[cfg(feature = "highlighting")]
    Lexer(Lexer),
    /// Not at all: Pygments' `TextLexer`, or a lexer that rubricator does
    /// not have.
    Plain,
}

/// Sphinx's `PygmentsBridge.highlight_block(source, lang, force=force)`:
/// the tokens of `source` in `language` and the warnings: about a language
/// Pygments does not know (whose code stays plain), and about an error
/// token unless `force` is set (the code is then highlighted with its error
/// tokens, Sphinx's relaxed mode; in the language `default`, which Sphinx
/// guesses, it stays plain without a warning).
///
/// In the language `guess`, the lexer is the one Pygments guesses from the
/// code (`guess_lexer`). Unlike Pygments, rubricator has no lexer for some
/// languages; their code stays plain, without a warning, as does all code
/// without the feature `highlighting`.
pub(crate) fn highlight_block(source: &str, language: &str, force: bool) -> Highlighted {
    let mut warnings = Vec::new();
    let (lexing, keep_newlines) = lexer(source, language, &mut warnings);
    let mut tokens = lex(source, &lexing, keep_newlines);
    let error = tokens.iter().find_map(|(token, text)| {
        token
            .is_some_and(is_error)
            .then(|| text.chars().next().unwrap_or_default())
    });
    if let Some(error) = error.filter(|_| !force) {
        if language == "default" {
            // Sphinx highlights it as `none`.
            tokens = lex(source, &Lexing::Plain, true);
        } else {
            // Pygments' `raiseonerror` filter raises at the first error
            // token, which its lexers make of a single character that no
            // rule matches; rubricator joins adjacent ones.
            warnings.push(format!(
                "Lexing literal_block {} as \"{language}\" resulted in an error at token: {}. \
                 Retrying in relaxed mode.",
                crate::py::repr(source),
                crate::py::repr(&error.to_string()),
            ));
        }
    }
    let tokens = tokens
        .into_iter()
        .map(|(token, text)| (token.map_or(Cow::Borrowed(""), css_classes), text))
        .collect();
    Highlighted { tokens, warnings }
}

/// Sphinx's `PygmentsBridge.get_lexer`: the lexing of `language` and
/// whether its lexer keeps the line ends at the start and the end.
fn lexer(source: &str, language: &str, warnings: &mut Vec<String>) -> (Lexing, bool) {
    let language = match language {
        "py" | "python" | "py3" | "python3" | "default" if source.starts_with(">>>") => "pycon",
        "py" | "python" | "py3" | "python3" | "default" => "python",
        "pycon3" => "pycon",
        language => language,
    };
    let own = OWN_LEXERS.contains(&language);
    if language == "none" {
        return (Lexing::Plain, own);
    }
    // Without lexers, code in any language stays plain, as in a language
    // that Pygments knows but rubricator has no lexer for.
    #[cfg(not(feature = "highlighting"))]
    return {
        let _ = warnings;
        (Lexing::Plain, own)
    };
    #[cfg(feature = "highlighting")]
    let lexer = if language == "guess" {
        // Pygments' guess always finds a lexer, if only `TextLexer`, so
        // none means one that is not built in.
        Lexer::guess(source)
    } else {
        Lexer::by_name(language)
    };
    #[cfg(feature = "highlighting")]
    match lexer {
        Some(lexer) => (Lexing::Lexer(lexer), own),
        None if own || language == "guess" || rubricator::is_pygments_name(language) => {
            (Lexing::Plain, own)
        }
        None => {
            warnings.push(format!(
                "Pygments lexer name {} is not known",
                crate::py::repr(language)
            ));
            // Sphinx's `none`.
            (Lexing::Plain, true)
        }
    }
}

/// The tokens of `source` (`None` for plain text) as Pygments' lexer gives
/// them, after the preparation of its input (`_preprocess_lexer_input`): a
/// byte order mark removed, line ends turned into `\n`, those at the start
/// and the end removed unless `keep_newlines` is set, and one added at the
/// end if there is none.
fn lex(source: &str, lexing: &Lexing, keep_newlines: bool) -> Vec<(Option<Token>, String)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let text = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut text = if keep_newlines {
        text
    } else {
        text.trim_matches('\n').to_owned()
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    match lexing {
        #[cfg(feature = "highlighting")]
        Lexing::Lexer(lexer) => lexer_tokens(*lexer, &text),
        Lexing::Plain => vec![(None, text)],
    }
}

/// The tokens of `text`, prepared for the lexer, as `lexer` gives them.
#[cfg(feature = "highlighting")]
fn lexer_tokens(lexer: Lexer, text: &str) -> Vec<(Option<Token>, String)> {
    // rubricator removes the line ends at the start and the end, which
    // become plain text: Pygments' HTML formatter writes empty lines the
    // same, whatever their token.
    let code = text.trim_start_matches('\n');
    let leading = text.len() - code.len();
    let code = code.trim_end_matches('\n');
    let trailing = text.len() - leading - code.len();
    let mut tokens = Vec::new();
    if leading > 0 {
        tokens.push((None, "\n".repeat(leading)));
    }
    tokens.extend(
        lexer
            .highlight(code)
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(token, text)| (Some(token), text.to_owned())),
    );
    tokens.push((None, "\n".repeat(trailing)));
    tokens
}

/// Whether the token is Pygments' `Error`.
#[cfg(feature = "highlighting")]
fn is_error(token: Token) -> bool {
    token == Token::Error
}

/// Whether the token is Pygments' `Error`: there are no tokens.
#[cfg(not(feature = "highlighting"))]
fn is_error(token: Token) -> bool {
    match token {}
}

/// Pygments' `HtmlFormatter._get_css_classes`: the short class names of
/// the token's type and, for a type that is not one of Pygments' standard
/// types (`s-Multiline`), those of its parents up to a standard one
/// (`s s-Multiline`).
#[cfg(feature = "highlighting")]
fn css_classes(token: Token) -> Cow<'static, str> {
    let name = token.short_name();
    if !name.contains('-') {
        return Cow::Borrowed(name);
    }
    let mut classes = String::new();
    for (i, _) in name.match_indices('-') {
        classes.push_str(name.get(..i).unwrap_or_default());
        classes.push(' ');
    }
    classes.push_str(name);
    Cow::Owned(classes)
}

/// Pygments' `HtmlFormatter._get_css_classes`: there are no tokens.
#[cfg(not(feature = "highlighting"))]
fn css_classes(token: Token) -> Cow<'static, str> {
    match token {}
}

#[cfg(all(test, feature = "highlighting"))]
mod tests {
    use super::*;

    fn classes(source: &str, language: &str) -> Vec<(String, String)> {
        highlight_block(source, language, false)
            .tokens
            .into_iter()
            .map(|(classes, text)| (classes.into_owned(), text))
            .collect()
    }

    #[test]
    fn tokens_with_pygments_classes() {
        assert_eq!(
            classes("import os", "python"),
            [
                ("kn".to_owned(), "import".to_owned()),
                ("w".to_owned(), " ".to_owned()),
                ("nn".to_owned(), "os".to_owned()),
                (String::new(), "\n".to_owned()),
            ]
        );
        assert_eq!(css_classes(Token::StringMultiline), "s s-Multiline");
        assert_eq!(css_classes(Token::ScalarPlain), "l l-Scalar l-Scalar-Plain");
        assert_eq!(css_classes(Token::Keyword), "k");
    }

    #[test]
    fn languages_as_sphinx_picks_them() {
        // `default` is Python, or a Python session.
        assert_eq!(classes("x", "default")[0].0, "n");
        assert_eq!(classes(">>> x", "default")[0].0, "gp");
        assert_eq!(classes(">>> x", "pycon3")[0].0, "gp");
        // Plain text, without a warning.
        for language in ["none", "text", "guess"] {
            let highlighted = highlight_block("x\n", language, false);
            assert!(
                highlighted
                    .tokens
                    .iter()
                    .all(|(classes, _)| classes.is_empty())
            );
            let text: String = highlighted.tokens.into_iter().map(|t| t.1).collect();
            assert_eq!(text, "x\n");
            assert_eq!(highlighted.warnings, Vec::<String>::new());
        }
        // `guess` is the lexer Pygments guesses: by a shebang, a Vim
        // modeline, ...
        assert_eq!(
            classes("#!/usr/bin/env python\nimport os\n", "guess")[2].0,
            "kn"
        );
        assert_eq!(classes("# vim: ft=ruby\nputs 1\n", "guess")[0].0, "c1");
        let unknown = highlight_block("\nx\n\n", "nolang", false);
        assert_eq!(unknown.tokens, [(Cow::Borrowed(""), "\nx\n\n".to_owned())]);
        assert_eq!(
            unknown.warnings,
            ["Pygments lexer name 'nolang' is not known"]
        );
    }

    #[test]
    fn line_ends_at_the_start_and_the_end() {
        // Sphinx's own lexers keep them, Pygments' others do not.
        let python = classes("\nx\n\n", "python");
        assert_eq!(python.first().map(|t| t.1.as_str()), Some("\n"));
        assert_eq!(python.last().map(|t| t.1.as_str()), Some("\n\n"));
        let rust = classes("\nx\n\n", "rust");
        assert_eq!(rust.first().map(|t| t.1.as_str()), Some("x"));
        assert_eq!(rust.last().map(|t| t.1.as_str()), Some("\n"));
    }

    #[test]
    fn errors() {
        let relaxed = highlight_block("x = $y", "python", false);
        assert!(relaxed.tokens.iter().any(|(c, t)| c == "err" && t == "$"));
        assert_eq!(
            relaxed.warnings,
            [
                "Lexing literal_block 'x = $y' as \"python\" resulted in an error at token: \
                 '$'. Retrying in relaxed mode."
            ]
        );
        let forced = highlight_block("x = $y", "python", true);
        assert_eq!(forced.tokens, relaxed.tokens);
        assert_eq!(forced.warnings, Vec::<String>::new());
        let guessed = highlight_block("$ ls", "default", false);
        assert_eq!(guessed.tokens, [(Cow::Borrowed(""), "$ ls\n".to_owned())]);
        assert_eq!(guessed.warnings, Vec::<String>::new());
    }
}

#[cfg(all(test, not(feature = "highlighting")))]
mod tests_without_lexers {
    use super::*;

    #[test]
    fn code_stays_plain_without_warnings() {
        // Sphinx's own lexers keep the line ends at the start and the end,
        // Pygments' others do not.
        for (language, text) in [
            ("python", "\nx = $y\n\n"),
            ("rust", "x = $y\n"),
            ("nolang", "x = $y\n"),
        ] {
            let highlighted = highlight_block("\nx = $y\n\n", language, false);
            assert_eq!(highlighted.tokens, [(Cow::Borrowed(""), text.to_owned())]);
            assert_eq!(highlighted.warnings, Vec::<String>::new());
        }
    }
}
