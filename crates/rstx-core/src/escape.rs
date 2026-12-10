// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Backslash escapes, handled like docutils: `escape2null` turns each escape
//! into a NUL character followed by the escaped character, so patterns can
//! tell escaped from unescaped markup, and `unescape` removes them again.

/// docutils' `utils.escape2null`: a backslash and the character after it
/// become NUL and that character (a backslash at the end becomes NUL).
pub(crate) fn escape2null(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape2null_into(text, &mut out);
    out
}

/// Appends [`escape2null`]'s result for `text` to `out`.
pub(crate) fn escape2null_into(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('\\') {
        out.push_str(before);
        out.push('\0');
        let mut chars = after.chars();
        if let Some(next) = chars.next() {
            out.push(next);
        }
        rest = chars.as_str();
    }
    out.push_str(rest);
}

/// docutils' `nodes.unescape`: removes the NULs of escapes, together with
/// escaped spaces and newlines.
pub(crate) fn unescape(text: &str) -> String {
    if !text.contains('\0') {
        return text.to_owned();
    }
    text.replace("\0 ", "")
        .replace("\0\n", "")
        .replace('\0', "")
}

/// docutils' `utils.split_escaped_whitespace`: splits at escaped spaces and
/// newlines.
pub(crate) fn split_escaped_whitespace(text: &str) -> Vec<&str> {
    text.split("\0 ").flat_map(|s| s.split("\0\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes() {
        assert_eq!(escape2null(r"a\*b\\c\"), "a\0*b\0\\c\0");
        assert_eq!(unescape("a\0*b\0 c\0\nd"), "a*bcd");
        assert_eq!(unescape("\0\0  "), " ");
        assert_eq!(split_escaped_whitespace("a\0 b\0\nc d"), ["a", "b", "c d"]);
    }
}
