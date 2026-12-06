// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2010-2023 Günter Milde
// SPDX-FileCopyrightText: 2003 John Gruber
// SPDX-FileCopyrightText: 2004, 2007 Chad Miller
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! A port of docutils' `utils/smartquotes.py` (itself an adaption of
//! `SmartyPants`), as far as docutils' `SmartQuotes` transform uses it: ASCII
//! quotation marks become the typographic ones of a language, `--` and
//! `---` become dashes and `...` an ellipsis (`SmartyPants`' `qDe`). The
//! regular expressions are hand-written scanners with Python's character
//! classes, so the result matches docutils exactly.

use crate::lines::py_isspace;
use crate::unicode::{decimal, is_alnum};

/// `smartchars.quotes`: the quotation marks of each language (opening and
/// closing primary, opening and closing secondary).
const QUOTES: &[(&str, [&str; 4])] = &[
    ("af", ["“", "”", "‘", "’"]),
    ("af-x-altquot", ["„", "”", "‚", "’"]),
    ("bg", ["„", "“", "‚", "‘"]),
    ("ca", ["«", "»", "“", "”"]),
    ("ca-x-altquot", ["“", "”", "‘", "’"]),
    ("cs", ["„", "“", "‚", "‘"]),
    ("cs-x-altquot", ["»", "«", "›", "‹"]),
    ("da", ["»", "«", "›", "‹"]),
    ("da-x-altquot", ["„", "“", "‚", "‘"]),
    ("de", ["„", "“", "‚", "‘"]),
    ("de-x-altquot", ["»", "«", "›", "‹"]),
    ("de-ch", ["«", "»", "‹", "›"]),
    ("el", ["«", "»", "“", "”"]),
    ("en", ["“", "”", "‘", "’"]),
    ("en-uk-x-altquot", ["‘", "’", "“", "”"]),
    ("eo", ["“", "”", "‘", "’"]),
    ("es", ["«", "»", "“", "”"]),
    ("es-x-altquot", ["“", "”", "‘", "’"]),
    ("et", ["„", "“", "‚", "‘"]),
    ("et-x-altquot", ["«", "»", "‹", "›"]),
    ("eu", ["«", "»", "‹", "›"]),
    ("fi", ["”", "”", "’", "’"]),
    ("fi-x-altquot", ["»", "»", "›", "›"]),
    // Full no-break spaces.
    ("fr", ["«\u{a0}", "\u{a0}»", "“", "”"]),
    // Narrow no-break spaces.
    ("fr-x-altquot", ["«\u{202f}", "\u{202f}»", "“", "”"]),
    ("fr-ch", ["«", "»", "‹", "›"]),
    (
        "fr-ch-x-altquot",
        ["«\u{202f}", "\u{202f}»", "‹\u{202f}", "\u{202f}›"],
    ),
    ("gl", ["«", "»", "“", "”"]),
    ("he", ["”", "“", "»", "«"]),
    ("he-x-altquot", ["„", "”", "‚", "’"]),
    ("hr", ["„", "”", "‘", "’"]),
    ("hr-x-altquot", ["»", "«", "›", "‹"]),
    ("hsb", ["„", "“", "‚", "‘"]),
    ("hsb-x-altquot", ["»", "«", "›", "‹"]),
    ("hu", ["„", "”", "«", "»"]),
    ("is", ["„", "“", "‚", "‘"]),
    ("it", ["«", "»", "“", "”"]),
    ("it-ch", ["«", "»", "‹", "›"]),
    ("it-x-altquot", ["“", "”", "‘", "’"]),
    ("ja", ["「", "」", "『", "』"]),
    ("ko", ["“", "”", "‘", "’"]),
    ("lt", ["„", "“", "‚", "‘"]),
    ("lv", ["„", "“", "‚", "‘"]),
    ("mk", ["„", "“", "‚", "‘"]),
    ("nl", ["“", "”", "‘", "’"]),
    ("nl-x-altquot", ["„", "”", "‚", "’"]),
    ("nb", ["«", "»", "’", "’"]),
    ("nn", ["«", "»", "’", "’"]),
    ("nn-x-altquot", ["«", "»", "‘", "’"]),
    ("no", ["«", "»", "’", "’"]),
    ("no-x-altquot", ["«", "»", "‘", "’"]),
    ("pl", ["„", "”", "«", "»"]),
    ("pl-x-altquot", ["«", "»", "‚", "’"]),
    ("pt", ["«", "»", "“", "”"]),
    ("pt-br", ["“", "”", "‘", "’"]),
    ("ro", ["„", "”", "«", "»"]),
    ("ru", ["«", "»", "„", "“"]),
    ("sh", ["„", "”", "‚", "’"]),
    ("sh-x-altquot", ["»", "«", "›", "‹"]),
    ("sk", ["„", "“", "‚", "‘"]),
    ("sk-x-altquot", ["»", "«", "›", "‹"]),
    ("sl", ["„", "“", "‚", "‘"]),
    ("sl-x-altquot", ["»", "«", "›", "‹"]),
    ("sq", ["«", "»", "‹", "›"]),
    ("sq-x-altquot", ["“", "„", "‘", "‚"]),
    ("sr", ["„", "”", "’", "’"]),
    ("sr-x-altquot", ["»", "«", "›", "‹"]),
    ("sv", ["”", "”", "’", "’"]),
    ("sv-x-altquot", ["»", "»", "›", "›"]),
    ("tr", ["“", "”", "‘", "’"]),
    ("tr-x-altquot", ["«", "»", "‹", "›"]),
    ("uk", ["«", "»", "„", "“"]),
    ("uk-x-altquot", ["„", "“", "‚", "‘"]),
    ("zh-cn", ["“", "”", "‘", "’"]),
    ("zh-tw", ["「", "」", "『", "』"]),
];

/// `smartchars.apostrophe`.
const APOSTROPHE: &str = "’";

/// The quotation marks of language `tag`: those of `locales` (docutils'
/// `smartquotes_locales`, which update `smartchars.quotes`) or of docutils'
/// table.
pub(crate) fn quotes<'a>(tag: &str, locales: &'a [(String, [String; 4])]) -> Option<[&'a str; 4]> {
    if let Some((_, q)) = locales.iter().rev().find(|(t, _)| t == tag) {
        return Some(q.each_ref().map(String::as_str));
    }
    QUOTES.iter().find(|(t, _)| *t == tag).map(|&(_, q)| q)
}

/// A token of [`educate_tokens`]: text to educate, or literal text that
/// only provides context.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Token<'t> {
    Plain(&'t str),
    Literal(&'t str),
}

/// `educate_tokens(tokens, attr='qDe', language)`: the tokens with quotes,
/// dashes and ellipses educated. `quotes` are the language's quotation
/// marks (ASCII ones if `None`); `language` is the tag they were found
/// for.
pub(crate) fn educate_tokens(
    tokens: &[Token<'_>],
    quotes: Option<[&str; 4]>,
    language: &str,
) -> Vec<String> {
    let quotes = quotes.unwrap_or(["\"", "\"", "'", "'"]);
    let mut prev_last_char: Option<char> = Some(' ');
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        let text = match *token {
            Token::Plain(text) | Token::Literal(text) if text.is_empty() => {
                out.push(String::new());
                continue;
            }
            Token::Literal(text) => {
                prev_last_char = text.chars().next_back();
                out.push(text.to_owned());
                continue;
            }
            Token::Plain(text) => text,
        };
        let last_char = text.chars().next_back();
        let mut text = process_escapes(text);
        // educateDashesOldSchool, educateEllipses
        text = text.replace("---", "—").replace("--", "–");
        text = text.replace("...", "…").replace(". . .", "…");
        // Plain quotes as context would become two characters in French.
        let context = match prev_last_char {
            Some('"' | '\'') => ';',
            Some(c) => c,
            None => ' ',
        };
        let mut chars: Vec<char> = Vec::with_capacity(text.len() + 1);
        chars.push(context);
        chars.extend(text.chars());
        let educated = educate_quotes(chars, quotes, language);
        text = educated.iter().skip(1).collect();
        prev_last_char = last_char;
        out.push(restore_escapes(&text));
    }
    out
}

/// `processEscapes`: backslash escapes become character references.
fn process_escapes(text: &str) -> String {
    text.replace("\\\\", "&#92;")
        .replace("\\\"", "&#34;")
        .replace("\\'", "&#39;")
        .replace("\\.", "&#46;")
        .replace("\\-", "&#45;")
        .replace("\\`", "&#96;")
}

/// `processEscapes(text, restore=True)`.
fn restore_escapes(text: &str) -> String {
    text.replace("&#92;", "\\")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#46;", ".")
        .replace("&#45;", "-")
        .replace("&#96;", "`")
}

/// Python's `\w`.
fn is_word(c: char) -> bool {
    c == '_' || is_alnum(c)
}

/// The class `punct` of `SmartyPants`' regular expressions (which includes
/// the space).
fn is_punct(c: char) -> bool {
    matches!(
        c,
        '-' | '!'
            | '"'
            | ' '
            | '#'
            | '$'
            | '%'
            | '\''
            | '('
            | ')'
            | '*'
            | '+'
            | ','
            | '.'
            | '/'
            | ':'
            | ';'
            | '<'
            | '='
            | '>'
            | '?'
            | '@'
            | '['
            | '\\'
            | ']'
            | '^'
            | '_'
            | '`'
            | '{'
            | '|'
            | '}'
            | '~'
    )
}

/// The class `open`: opening brackets.
fn is_open(c: char) -> bool {
    matches!(c, '(' | '[' | '{')
}

/// The class `dash`.
fn is_dash(c: char) -> bool {
    matches!(c, '-' | '–' | '—')
}

/// The class `sep`: whitespace, zero width space and non-joiner.
fn is_sep(c: char) -> bool {
    py_isspace(c) || matches!(c, '\u{200b}' | '\u{200c}')
}

/// `re.sub` for a pattern that `at` matches at a position: the number of
/// characters the match consumes and their replacement. Matches do not
/// overlap; the scan continues after each.
fn sub(text: &[char], at: impl Fn(&[char], usize) -> Option<(usize, String)>) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while let Some(&c) = text.get(i) {
        if let Some((n, replacement)) = at(text, i) {
            out.extend(replacement.chars());
            i += n.max(1);
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Whether character `i` of `text` exists and satisfies `f`.
fn has(text: &[char], i: usize, f: impl Fn(char) -> bool) -> bool {
    text.get(i).is_some_and(|&c| f(c))
}

/// Whether the character before `i` exists and satisfies `f` (a look-behind).
fn before(text: &[char], i: usize, f: impl Fn(char) -> bool) -> bool {
    i.checked_sub(1).is_some_and(|j| has(text, j, f))
}

/// `educateQuotes(text, language)`.
fn educate_quotes(text: Vec<char>, quotes: [&str; 4], language: &str) -> Vec<char> {
    let [op, cp, os, cs] = quotes;
    if !text.iter().any(|&c| matches!(c, '-' | '"' | '\'')) {
        return text;
    }
    let is = |c: char| move |x: char| x == c;
    // START_SINGLE, START_DOUBLE: `^'(?=punct\B)`, a quote followed by
    // punctuation at a non-word-break gets the closing quote.
    let start = |q: char, r: &str| {
        let r = r.to_owned();
        move |t: &[char], i: usize| {
            let boundary = has(t, 1, is_word) != has(t, 2, is_word);
            (i == 0 && has(t, 0, is(q)) && has(t, 1, is_punct) && !boundary).then(|| (1, r.clone()))
        }
    };
    let text = sub(&text, start('\'', cs));
    let text = sub(&text, start('"', cp));
    // ADJACENT_1, ADJACENT_2: `"'(?=\w)` and `'"(?=\w)`.
    let adjacent = |a: char, b: char, r: String| {
        move |t: &[char], i: usize| {
            (has(t, i, is(a)) && has(t, i + 1, is(b)) && has(t, i + 2, is_word))
                .then(|| (2, r.clone()))
        }
    };
    let text = sub(&text, adjacent('"', '\'', format!("{op}{os}")));
    let text = sub(&text, adjacent('\'', '"', format!("{os}{op}")));
    // OPEN_SINGLE, OPEN_DOUBLE: `(open|dash)'(?=punct? )` gets the closing
    // quote.
    let open = |q: char, r: &str| {
        let r = r.to_owned();
        move |t: &[char], i: usize| {
            let lookahead =
                has(t, i + 2, is(' ')) || (has(t, i + 2, is_punct) && has(t, i + 3, is(' ')));
            let c = *t.get(i)?;
            ((is_open(c) || is_dash(c)) && has(t, i + 1, is(q)) && lookahead)
                .then(|| (2, format!("{c}{r}")))
        }
    };
    let text = sub(&text, open('\'', cs));
    let mut text = sub(&text, open('"', cp));
    // DECADE: `'(?=\d{2}s)` (the '80s).
    if language.starts_with("en") {
        let digit = |c: char| decimal(c).is_some();
        text = sub(&text, |t, i| {
            (has(t, i, is('\''))
                && has(t, i + 1, digit)
                && has(t, i + 2, digit)
                && has(t, i + 3, is('s')))
            .then(|| (1, APOSTROPHE.to_owned()))
        });
    }
    // OPENING_SECONDARY, OPENING_PRIMARY: `(sep|open|dash)'(?=\w|punct)`.
    let opening = |q: char, r: &str| {
        let r = r.to_owned();
        move |t: &[char], i: usize| {
            let c = *t.get(i)?;
            let lookahead = has(t, i + 2, |n| is_word(n) || is_punct(n));
            ((is_sep(c) || is_open(c) || is_dash(c)) && has(t, i + 1, is(q)) && lookahead)
                .then(|| (2, format!("{c}{r}")))
        }
    };
    let mut text = sub(&text, opening('\'', os));
    // APOSTROPHE: `(?<=(\w|\d))'(?=\w)`, where the closing secondary quote
    // is not the apostrophe.
    if cs != APOSTROPHE {
        text = sub(&text, |t, i| {
            (has(t, i, is('\'')) && before(t, i, is_word) && has(t, i + 1, is_word))
                .then(|| (1, APOSTROPHE.to_owned()))
        });
    }
    // CLOSING_SECONDARY: `(?<!\s)'`.
    let text = sub(&text, |t, i| {
        (has(t, i, is('\'')) && !before(t, i, py_isspace)).then(|| (1, cs.to_owned()))
    });
    let text = sub(&text, |t, i| {
        has(t, i, is('\'')).then(|| (1, os.to_owned()))
    });
    let text = sub(&text, opening('"', op));
    // CLOSING_PRIMARY: `(?<!\s)"|"(?=\s)`.
    let text = sub(&text, |t, i| {
        let closing = !before(t, i, py_isspace) || has(t, i + 1, py_isspace);
        (has(t, i, is('"')) && closing).then(|| (1, cp.to_owned()))
    });
    sub(&text, |t, i| has(t, i, is('"')).then(|| (1, op.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn educate(text: &str, language: &str) -> String {
        let quotes = quotes(language, &[]);
        educate_tokens(&[Token::Plain(text)], quotes, language).concat()
    }

    #[test]
    fn educates_like_smartypants() {
        assert_eq!(educate("\"Isn't this fun?\"", "en"), "“Isn’t this fun?”");
        assert_eq!(
            educate("'nested' -- and --- ...", "en"),
            "‘nested’ – and — …"
        );
        assert_eq!(educate("the '80s", "en"), "the ’80s");
        assert_eq!(educate("\"a\" 'b'", "de"), "„a“ ‚b‘");
        assert_eq!(educate("\"a\"", "fr"), "«\u{a0}a\u{a0}»");
        assert_eq!(educate("\\\"x\\\" \\-\\-", "en"), "\"x\" --");
        assert_eq!(educate("\"a\"", "xx"), "\"a\"");
    }

    #[test]
    fn literal_tokens_give_context() {
        let tokens = [Token::Literal("code"), Token::Plain("'s end")];
        assert_eq!(
            educate_tokens(&tokens, quotes("en", &[]), "en"),
            ["code", "’s end"]
        );
    }

    #[test]
    fn locales_override_the_table() {
        let locales = [("de".to_owned(), ["«", "»", "(", ")"].map(str::to_owned))];
        assert_eq!(quotes("de", &locales), Some(["«", "»", "(", ")"]));
        assert_eq!(quotes("nl", &locales), Some(["“", "”", "‘", "’"]));
    }
}
