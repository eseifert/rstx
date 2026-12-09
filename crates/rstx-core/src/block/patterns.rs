// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hand-written matchers for the transition patterns of docutils' `Body`
//! state (`Body.patterns`). Each returns what the regular expression match
//! would: at least the end of the match, in characters.

/// docutils' `bullet` pattern, `[-+*•‣⁃]( +|$)`: the end.
pub(super) fn bullet(line: &str) -> Option<usize> {
    let mut chars = line.chars();
    let c = chars.next()?;
    if !matches!(c, '-' | '+' | '*' | '\u{2022}' | '\u{2023}' | '\u{2043}') {
        return None;
    }
    spaces_or_end(line, c.len_utf8()).map(|spaces| 1 + spaces)
}

/// `( +|$)` at byte `at`: the number of spaces (at least one), or 0 at the
/// end of the line.
fn spaces_or_end(line: &str, at: usize) -> Option<usize> {
    let rest = line.get(at..)?;
    if rest.is_empty() {
        return Some(0);
    }
    let n = rest.bytes().take_while(|&b| b == b' ').count();
    (n > 0).then_some(n)
}

/// Enumerator formats (docutils' `enum.formatinfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EnumFormat {
    /// `(1)`
    Parens,
    /// `1)`
    Rparen,
    /// `1.`
    Period,
}

impl EnumFormat {
    pub(super) fn prefix(self) -> &'static str {
        if self == EnumFormat::Parens { "(" } else { "" }
    }

    pub(super) fn suffix(self) -> &'static str {
        if self == EnumFormat::Period { "." } else { ")" }
    }
}

/// A match of docutils' `enumerator` pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EnumMatch<'a> {
    pub(super) format: EnumFormat,
    /// The enumerator without prefix and suffix, e.g. `"iv"` or `"#"`.
    pub(super) text: &'a str,
    /// End of the match (after the spaces), in characters.
    pub(super) end: usize,
}

const ROMAN_LOWER: &[u8] = b"ivxlcdm";
const ROMAN_UPPER: &[u8] = b"IVXLCDM";

/// docutils' `enumerator` pattern: `(1)`, `1)` or `1.` with an arabic
/// number, a letter, a Roman numeral or `#`, then spaces or the end.
pub(super) fn enumerator(line: &str) -> Option<EnumMatch<'_>> {
    let bytes = line.as_bytes();
    let parens = bytes.first() == Some(&b'(');
    let start = usize::from(parens);
    let first = *bytes.get(start)?;
    let len = if first == b'#' {
        1
    } else if first.is_ascii_digit() {
        bytes
            .get(start..)?
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    } else if first.is_ascii_alphabetic() {
        // One letter, or else a run of Roman numeral characters of one case.
        let next = bytes.get(start + 1).copied();
        if next.is_some_and(|b| b == b')' || b == b'.') {
            1
        } else {
            let set = if ROMAN_LOWER.contains(&first) {
                ROMAN_LOWER
            } else if ROMAN_UPPER.contains(&first) {
                ROMAN_UPPER
            } else {
                return None;
            };
            bytes
                .get(start..)?
                .iter()
                .take_while(|b| set.contains(b))
                .count()
        }
    } else {
        return None;
    };
    let text = line.get(start..start + len)?;
    let format = match (parens, bytes.get(start + len)) {
        (true, Some(b')')) => EnumFormat::Parens,
        (false, Some(b')')) => EnumFormat::Rparen,
        (false, Some(b'.')) => EnumFormat::Period,
        _ => return None,
    };
    let marker = start + len + 1;
    let spaces = spaces_or_end(line, marker)?;
    Some(EnumMatch {
        format,
        text,
        end: marker + spaces,
    })
}

/// A match of docutils' `field_marker` pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FieldMatch<'a> {
    /// The field name between the colons (escapes kept).
    pub(super) name: &'a str,
    /// End of the match (after the spaces), in characters.
    pub(super) end: usize,
}

/// docutils' `field_marker` pattern,
/// ``:(?![: ])([^:\\]|\\.|:(?!([ `]|$)))*(?<! ):( +|$)``.
pub(super) fn field_marker(line: &str) -> Option<FieldMatch<'_>> {
    let mut chars = line.char_indices().peekable();
    if chars.next()?.1 != ':' {
        return None;
    }
    if matches!(chars.peek(), None | Some((_, ':' | ' '))) {
        return None;
    }
    let mut prev = ' ';
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                let (_, escaped) = chars.next()?;
                prev = escaped;
            }
            ':' => match chars.peek().map(|&(_, n)| n) {
                None | Some(' ') => {
                    if prev == ' ' {
                        return None;
                    }
                    let spaces = spaces_or_end(line, i + 1)?;
                    let name = line.get(1..i)?;
                    let end = crate::lines::char_len(line.get(..=i)?) + spaces;
                    return Some(FieldMatch { name, end });
                }
                Some('`') => return None,
                Some(_) => prev = ':',
            },
            _ => prev = c,
        }
    }
    None
}

/// docutils' `option_marker` pattern: one or more options separated by
/// ", ", then two or more spaces or the end of the line. Returns the end.
///
/// The regular expression prefers an option with its argument, and more
/// options over fewer. That preference order is evaluated from the last
/// reachable option backwards, which takes linear time without recursion.
pub(super) fn option_marker(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    // Most lines are tried and do not start like an option; they are
    // rejected without allocating.
    if !matches!(bytes.first(), Some(b'-' | b'+' | b'/')) {
        return None;
    }
    // Forward: the option start positions reachable from 0 via ", ".
    let mut options: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut next = Some(0);
    while let Some(at) = next.take() {
        let ends = option_ends(bytes, at);
        // At most one end is followed by ", " (an argument never starts
        // with a comma), so the reachable options form a chain.
        next = ends
            .iter()
            .find(|&&e| bytes.get(e..e + 2) == Some(b", "))
            .map(|&e| e + 2);
        options.push((at, ends));
    }
    // Backward: the match end of the sequence starting at each option.
    let mut tail: Option<(usize, Option<usize>)> = None;
    for (at, ends) in options.into_iter().rev() {
        let mut result = None;
        for &e in &ends {
            if bytes.get(e..e + 2) == Some(b", ")
                && let Some((tail_at, Some(tail_end))) = tail
                && tail_at == e + 2
            {
                result = Some(tail_end);
                break;
            }
            if let Some(t) = terminator(bytes, e) {
                result = Some(t);
                break;
            }
        }
        tail = Some((at, result));
    }
    tail.and_then(|(_, end)| end)
}

/// `(  +| ?$)` at `at`: the end of the match.
fn terminator(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = bytes.get(at..)?;
    let spaces = rest.iter().take_while(|&&b| b == b' ').count();
    if spaces >= 2 {
        Some(at + spaces)
    } else if spaces == rest.len() && spaces <= 1 {
        Some(bytes.len())
    } else {
        None
    }
}

/// The possible ends of one option at `at`, most preferred first: with its
/// argument, then without.
fn option_ends(bytes: &[u8], at: usize) -> Vec<usize> {
    let alphanum = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_alphanumeric);
    let plus = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-';
    let mut ends = Vec::new();
    let (name_end, arg_seps): (usize, &[&[u8]]) = match bytes.get(at..at + 2) {
        Some(b"--") if alphanum(at + 2) => {
            let n = bytes
                .get(at + 3..)
                .map_or(0, |r| r.iter().take_while(|b| plus(b)).count());
            (at + 3 + n, &[b" ", b"="])
        }
        Some([b'/', _]) if alphanum(at + 1) => {
            let n = bytes
                .get(at + 2..)
                .map_or(0, |r| r.iter().take_while(|b| plus(b)).count());
            (at + 2 + n, &[b" ", b"="])
        }
        Some([b'-' | b'+', _]) if alphanum(at + 1) => (at + 2, &[b" ", b""]),
        _ => return ends,
    };
    for sep in arg_seps {
        if bytes.get(name_end..name_end + sep.len()) == Some(sep)
            && let Some(arg_end) = option_argument(bytes, name_end + sep.len())
        {
            ends.push(arg_end);
            break;
        }
    }
    ends.push(name_end);
    ends
}

/// docutils' `optarg`, `([a-zA-Z][a-zA-Z0-9_-]*|<[^<>]+>)`: its end.
fn option_argument(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at)? {
        b if b.is_ascii_alphabetic() => {
            let n = bytes.get(at + 1..).map_or(0, |r| {
                r.iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'-')
                    .count()
            });
            Some(at + 1 + n)
        }
        b'<' => {
            let n = bytes
                .get(at + 1..)?
                .iter()
                .take_while(|&&b| b != b'<' && b != b'>')
                .count();
            (n > 0 && bytes.get(at + 1 + n) == Some(&b'>')).then_some(at + n + 2)
        }
        _ => None,
    }
}

/// docutils' `doctest` pattern, `>>>( +|$)`.
pub(super) fn doctest(line: &str) -> bool {
    line.starts_with(">>>") && spaces_or_end(line, 3).is_some()
}

/// docutils' `line_block` pattern, `\|( +|$)`: the number of spaces.
pub(super) fn line_block(line: &str) -> Option<usize> {
    if !line.starts_with('|') {
        return None;
    }
    spaces_or_end(line, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bullets() {
        assert_eq!(bullet("- a"), Some(2));
        assert_eq!(bullet("*   a"), Some(4));
        assert_eq!(bullet("\u{2022} a"), Some(2));
        assert_eq!(bullet("-"), Some(1));
        assert_eq!(bullet("-a"), None);
    }

    #[test]
    fn enumerators() {
        let m = enumerator("(iv) x").unwrap();
        assert_eq!((m.format, m.text, m.end), (EnumFormat::Parens, "iv", 5));
        let m = enumerator("12. x").unwrap();
        assert_eq!((m.format, m.text, m.end), (EnumFormat::Period, "12", 4));
        let m = enumerator("a)").unwrap();
        assert_eq!((m.format, m.text, m.end), (EnumFormat::Rparen, "a", 2));
        assert_eq!(enumerator("#. x").unwrap().text, "#");
        assert_eq!(enumerator("ab. x"), None);
        assert_eq!(enumerator("iV. x"), None);
        assert_eq!(enumerator("(a. x"), None);
        assert_eq!(enumerator("1.x"), None);
    }

    #[test]
    fn field_markers() {
        let m = field_marker(":name: body").unwrap();
        assert_eq!((m.name, m.end), ("name", 7));
        assert_eq!(field_marker(":a:b: c").unwrap().name, "a:b");
        assert_eq!(field_marker(r":a\: b: c").unwrap().name, r"a\: b");
        assert_eq!(field_marker(":a:").unwrap().end, 3);
        assert_eq!(field_marker(": a: b"), None);
        assert_eq!(field_marker("::"), None);
        assert_eq!(field_marker(":a :"), None);
        assert_eq!(field_marker(":a:`b`: c"), None);
        assert_eq!(field_marker(":ä: b").unwrap().end, 4);
    }

    #[test]
    fn option_markers() {
        assert_eq!(option_marker("-a  desc"), Some(4));
        assert_eq!(option_marker("-a"), Some(2));
        assert_eq!(option_marker("-a FILE  desc"), Some(9));
        assert_eq!(option_marker("-aFILE  desc"), Some(8));
        assert_eq!(option_marker("--long=ARG, -b  desc"), Some(16));
        assert_eq!(option_marker("/V  desc"), Some(4));
        assert_eq!(option_marker("-f <a b>  desc"), Some(10));
        assert_eq!(option_marker("-a b desc"), None);
        assert_eq!(option_marker("-a, -b"), Some(6));
        assert_eq!(option_marker("--"), None);
    }

    #[test]
    fn simple_markers() {
        assert!(doctest(">>> 1"));
        assert!(doctest(">>>"));
        assert!(!doctest(">>>1"));
        assert_eq!(line_block("| a"), Some(1));
        assert_eq!(line_block("|"), Some(0));
        assert_eq!(line_block("|a"), None);
    }
}
