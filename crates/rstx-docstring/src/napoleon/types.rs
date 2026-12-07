// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! napoleon's preprocessing of types (`napoleon_preprocess_types`):
//! `_convert_type_spec` and its helpers.

use std::collections::VecDeque;

use super::regex::{self, is_decimal, is_space};

/// `_SINGLETONS`.
const SINGLETONS: [&str; 5] = ["None", "True", "False", "Ellipsis", "..."];

/// The value of `key` in `translations`, a Python dictionary given as
/// pairs (the last pair of a key wins).
pub(super) fn translate<'a>(translations: &'a [(String, String)], key: &str) -> Option<&'a str> {
    translations
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// `_recombine_set_tokens`: the tokens of a value set (`{'a', 'b'}`) as
/// one token.
fn recombine_set_tokens(tokens: Vec<String>) -> Vec<String> {
    let mut queue: VecDeque<String> = tokens.into();
    let mut combined = Vec::new();
    // `combine_set`
    while let Some(token) = queue.pop_front() {
        if token == "{" {
            queue.push_front(token);
            combined.push(takewhile_set(&mut queue).concat());
        } else {
            combined.push(token);
        }
    }
    combined
}

/// `takewhile_set` of `_recombine_set_tokens`: the tokens of a set.
fn takewhile_set(queue: &mut VecDeque<String>) -> Vec<String> {
    let mut taken = Vec::new();
    let mut open_braces = 0i64;
    let mut previous = None;
    while let Some(token) = queue.pop_front() {
        if token == ", " {
            previous = Some(token);
            continue;
        }
        if py_strip(&token).is_empty() {
            continue;
        }
        if token == "optional" || token == "default" {
            queue.push_front(token);
            if let Some(previous) = previous {
                queue.push_front(previous);
            }
            break;
        }
        if let Some(previous) = previous.take() {
            taken.push(previous);
        }
        if token == "{" {
            open_braces += 1;
        } else if token == "}" {
            open_braces -= 1;
        }
        taken.push(token);
        if open_braces == 0 {
            break;
        }
    }
    taken
}

/// Python's `str.strip()`.
pub(super) fn py_strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `_tokenize_type_spec`.
fn tokenize_type_spec(spec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for raw in regex::token_split(spec) {
        // `postprocess`: `default` separated from its value.
        if regex::default(&raw) {
            tokens.push("default".to_owned());
            tokens.push(" ".to_owned());
            tokens.push(raw.chars().skip(8).collect());
        } else {
            tokens.push(raw);
        }
    }
    tokens.retain(|t| !t.is_empty());
    tokens
}

/// The kinds of tokens of `_token_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenType {
    Delimiter,
    Literal,
    Control,
    Reference,
    Obj,
}

/// `_token_type`, with its warnings added to `warnings`.
fn token_type(token: &str, warnings: &mut Vec<String>) -> TokenType {
    let quoted = |q: char| token.starts_with(q) && token.ends_with(q);
    if token.starts_with(' ') || token.ends_with(' ') {
        TokenType::Delimiter
    } else if is_numeric(token)
        || (token.starts_with('{') && token.ends_with('}'))
        || quoted('"')
        || quoted('\'')
    {
        TokenType::Literal
    } else if token.starts_with('{') {
        warnings.push(format!(
            "invalid value set (missing closing brace): {token}"
        ));
        TokenType::Literal
    } else if token.ends_with('}') {
        warnings.push(format!(
            "invalid value set (missing opening brace): {token}"
        ));
        TokenType::Literal
    } else if token.starts_with(['\'', '"']) {
        warnings.push(format!(
            "malformed string literal (missing closing quote): {token}"
        ));
        TokenType::Literal
    } else if token.ends_with(['\'', '"']) {
        warnings.push(format!(
            "malformed string literal (missing opening quote): {token}"
        ));
        TokenType::Literal
    } else if token == "optional" || token == "default" {
        TokenType::Control
    } else if regex::xref(token) {
        TokenType::Reference
    } else {
        TokenType::Obj
    }
}

/// `_convert_type_spec`: a type as cross-references (`int` as
/// ``:py:class:`int` ``), literals and keywords.
pub(super) fn convert_type_spec(
    spec: &str,
    translations: &[(String, String)],
    warnings: &mut Vec<String>,
) -> String {
    let tokens = recombine_set_tokens(tokenize_type_spec(spec));
    let mut converted = String::new();
    for token in &tokens {
        match token_type(token, warnings) {
            TokenType::Literal => {
                converted.push_str("``");
                converted.push_str(token);
                converted.push_str("``");
            }
            TokenType::Obj => converted.push_str(&convert_type_spec_obj(token, translations)),
            TokenType::Control => {
                converted.push('*');
                converted.push_str(token);
                converted.push('*');
            }
            TokenType::Delimiter | TokenType::Reference => converted.push_str(token),
        }
    }
    converted
}

/// `_convert_type_spec_obj`.
fn convert_type_spec_obj(obj: &str, translations: &[(String, String)]) -> String {
    let translation = translate(translations, obj).unwrap_or(obj);
    if regex::xref(translation) {
        return translation.to_owned();
    }
    if translation == "..." {
        return ":py:obj:`... <Ellipsis>`".to_owned();
    }
    if SINGLETONS.contains(&translation) {
        return format!(":py:obj:`{translation}`");
    }
    format!(":py:class:`{translation}`")
}

/// `is_numeric` of `_token_type`: whether Python's `complex(token)`
/// succeeds.
fn is_numeric(token: &str) -> bool {
    // `_PyUnicode_TransformDecimalAndSpaceToASCII`: non-ASCII decimal
    // digits and whitespace become ASCII; other non-ASCII characters are
    // invalid.
    let mut ascii = Vec::with_capacity(token.len());
    for c in token.chars() {
        if c < '\u{7f}' {
            ascii.push(c as u8);
        } else if is_space(c) {
            ascii.push(b' ');
        } else if is_decimal(c) {
            let mut buf = [0; 4];
            let digit = rstx_core::__private::int(c.encode_utf8(&mut buf)).unwrap_or(0);
            ascii.push(b'0' + u8::try_from(digit).unwrap_or(0));
        } else {
            return false;
        }
    }
    // `_Py_string_to_number_with_underscores`: underscores only between
    // digits, then removed.
    let digit = |i: Option<usize>| i.and_then(|i| ascii.get(i)).is_some_and(u8::is_ascii_digit);
    for (i, &b) in ascii.iter().enumerate() {
        if b == b'_' && !(digit(i.checked_sub(1)) && digit(Some(i + 1))) {
            return false;
        }
    }
    ascii.retain(|&b| b != b'_');
    complex_from_string(&ascii)
}

/// The end of a float (`PyOS_string_to_double`) at the start of `s`, if
/// there is one.
fn float_prefix(s: &[u8]) -> Option<usize> {
    let mut i = usize::from(matches!(s.first(), Some(b'+' | b'-')));
    let rest = s.get(i..)?;
    for word in [&b"infinity"[..], b"inf", b"nan"] {
        if rest.len() >= word.len() && rest.get(..word.len())?.eq_ignore_ascii_case(word) {
            return Some(i + word.len());
        }
    }
    let digits = |s: &[u8], from: usize| {
        s.get(from..)
            .map_or(0, |r| r.iter().take_while(|b| b.is_ascii_digit()).count())
    };
    let int = digits(s, i);
    i += int;
    let mut frac = 0;
    if s.get(i) == Some(&b'.') {
        frac = digits(s, i + 1);
        if int + frac > 0 {
            i += 1 + frac;
        }
    }
    if int + frac == 0 {
        return None;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(s.get(i + 1), Some(b'+' | b'-')));
        let exp = digits(s, i + 1 + sign);
        if exp > 0 {
            i += 1 + sign + exp;
        }
    }
    Some(i)
}

/// Whether Python's `complex()` accepts the ASCII string `s`.
fn complex_from_string(s: &[u8]) -> bool {
    let space = |b: &u8| b.is_ascii_whitespace() || *b == b'\x0b';
    let mut i = s.iter().take_while(|b| space(b)).count();
    let bracket = s.get(i) == Some(&b'(');
    if bracket {
        i += 1;
        i += s
            .get(i..)
            .map_or(0, |r| r.iter().take_while(|b| space(b)).count());
    }
    let is_j = |i: usize| matches!(s.get(i), Some(b'j' | b'J'));
    let rest = s.get(i..).unwrap_or_default();
    if let Some(end) = float_prefix(rest) {
        i += end;
        if matches!(s.get(i), Some(b'+' | b'-')) {
            // `<float><signed-float>j` or `<float><sign>j`
            match float_prefix(s.get(i..).unwrap_or_default()) {
                Some(end) => i += end,
                None => i += 1,
            }
            if !is_j(i) {
                return false;
            }
            i += 1;
        } else if is_j(i) {
            i += 1;
        }
    } else {
        // `<sign>j` or `j`
        if matches!(s.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if !is_j(i) {
            return false;
        }
        i += 1;
    }
    i += s
        .get(i..)
        .map_or(0, |r| r.iter().take_while(|b| space(b)).count());
    if bracket {
        if s.get(i) != Some(&b')') {
            return false;
        }
        i += 1;
        i += s
            .get(i..)
            .map_or(0, |r| r.iter().take_while(|b| space(b)).count());
    }
    i == s.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_numbers_as_complex() {
        for ok in [
            "1_0",
            "1e1_0",
            "j",
            "+j",
            "1+j",
            " (1+2j) ",
            "( 1 )",
            "inf",
            "-Infinityj",
        ] {
            assert!(is_numeric(ok), "{ok}");
        }
        for ok in ["nan", ".5", "5.", "1.5e3j", "١٢", "1E5J"] {
            assert!(is_numeric(ok), "{ok}");
        }
        for err in [
            "1__0", "_1", "1_", "1_.5", "1._5", "1 +2j", "1e", "1e+", ".", "(1)j",
        ] {
            assert!(!is_numeric(err), "{err}");
        }
        for err in ["1j1", "in", "1_j", "0x10", "int", ""] {
            assert!(!is_numeric(err), "{err}");
        }
    }
}
