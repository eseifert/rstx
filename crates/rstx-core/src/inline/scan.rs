// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' inline markup patterns (`Inliner.patterns`) as hand-written
//! matchers over the characters of a text block.
//!
//! The text is escaped with `escape2null` first, so a NUL marks an escaped
//! character. Positions are character indices. docutils searches each
//! pattern in a fresh slice of the text, where `^` and the look-behind
//! assertions cannot see the characters before the slice; `slice_start`
//! parameters model that.
//!
//! Python's regular expressions backtrack, and some searches of docutils
//! take quadratic time on hostile input (many start-strings without an
//! end-string, long chains of names). The matchers here reproduce the
//! results, but cache the end of the last name chain and the result of the
//! last search for each end-string, so parsing stays linear.

use super::chars::{is_end_suffix, is_start_prefix};
use crate::lines::py_isspace;
use crate::unicode::is_alnum;

/// The simple start-strings of docutils' `initial` pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartKind {
    Strong,
    Emphasis,
    Literal,
    Target,
    Substitution,
}

/// A match of docutils' `initial` pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Initial {
    /// A start-string (`group('start')`) at `start..end`.
    Start {
        kind: StartKind,
        start: usize,
        end: usize,
    },
    /// A simple reference `name_` or `name__` (`group('whole')`).
    Reference {
        start: usize,
        name_end: usize,
        end: usize,
        anonymous: bool,
    },
    /// A footnote or citation reference `[label]_`; `label` is the range of
    /// the label.
    Footnote {
        start: usize,
        label: (usize, usize),
        end: usize,
        citation: bool,
    },
    /// Interpreted text or a phrase reference: an optional `:role:` prefix
    /// (`role` is the range of the role name) and a backquote ending at
    /// `end`.
    Backquote {
        start: usize,
        role: Option<(usize, usize)>,
        backquote: usize,
        end: usize,
    },
}

/// The end-string patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EndKind {
    Emphasis,
    Strong,
    Literal,
    Target,
    Substitution,
    Interpreted,
}

impl EndKind {
    const COUNT: usize = 6;

    fn index(self) -> usize {
        self as usize
    }
}

/// A match of an end-string pattern: group 1 is `start..end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EndMatch {
    pub(super) start: usize,
    pub(super) end: usize,
    /// Interpreted text: the range of a `:role:` suffix's name.
    pub(super) role: Option<(usize, usize)>,
}

/// The characters of a text block and the matchers' caches.
pub(super) struct Scanner {
    pub(super) s: Vec<char>,
    /// The text.
    text: String,
    /// Whether the text is ASCII: then character offsets are byte offsets,
    /// and parts of it are copied from it without encoding characters.
    ascii: bool,
    /// Where [`Scanner::initial`] stops looking: the end of the last
    /// character its matches need (0 if there is none), or in ASCII text,
    /// which is searched eight bytes at a time, the end of the text.
    markup_end: usize,
    /// The last name chain scanned: positions `.0..end` all end at `.1`.
    chain: (usize, usize),
    /// Per end pattern: the start of the last search and its result.
    ends: [Option<(usize, Option<EndMatch>)>; EndKind::COUNT],
}

/// Whether `c` is one of the characters a match of docutils' `initial`
/// pattern needs (see [`Scanner::initial`]).
fn is_markup(c: char) -> bool {
    matches!(c, '*' | '`' | '_' | '|' | '[' | ':')
}

/// The position of the first byte of ASCII text for which [`is_markup`] holds,
/// looked for eight bytes at a time.
fn find_markup_ascii(bytes: &[u8]) -> Option<usize> {
    const LOW7: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    const LOW: u64 = 0x0101_0101_0101_0101;
    // The high bit of each byte of the result is clear where `word` has
    // the byte `b` (adding 0x7f to the low seven bits of a byte that is
    // not 0 carries into its high bit, never into the next byte).
    let differs = |word: u64, b: u8| {
        let x = word ^ (LOW * u64::from(b));
        ((x & LOW7) + LOW7) | x
    };
    let (words, rest) = bytes.as_chunks::<8>();
    for (n, &word) in words.iter().enumerate() {
        let word = u64::from_le_bytes(word);
        let found = !(differs(word, b'*')
            & differs(word, b'`')
            & differs(word, b'_')
            & differs(word, b'|')
            & differs(word, b'[')
            & differs(word, b':'))
            & !LOW7;
        if found != 0 {
            return Some(n * 8 + (found.trailing_zeros() / 8) as usize);
        }
    }
    rest.iter()
        .position(|&b| is_markup(char::from(b)))
        .map(|i| words.len() * 8 + i)
}

/// Whether `c` may be part of a name chain (`simplename`): a letter, a
/// digit or a separator.
fn is_name_char(c: char) -> bool {
    is_alnum(c) || matches!(c, '-' | '.' | '_' | '+' | ':')
}

/// The memory of a [`Scanner`], kept from one text block to the next so
/// that it is used again.
#[derive(Debug, Default)]
pub(crate) struct Buffers {
    text: String,
    chars: Vec<char>,
}

impl Scanner {
    #[cfg(test)]
    pub(super) fn new(text: &str) -> Self {
        Self::escaped(text, Buffers::default())
    }

    /// A scanner of `text` after `escape2null`, in `buffers`.
    pub(super) fn escaped(text: &str, buffers: Buffers) -> Self {
        let Buffers {
            text: mut escaped,
            mut chars,
        } = buffers;
        escaped.clear();
        crate::escape::escape2null_into(text, &mut escaped);
        chars.clear();
        let ascii = escaped.is_ascii();
        let markup_end = if ascii {
            chars.extend(escaped.bytes().map(char::from));
            escaped.len()
        } else {
            chars.extend(escaped.chars());
            chars
                .iter()
                .rposition(|&c| is_markup(c))
                .map_or(0, |i| i + 1)
        };
        Scanner {
            s: chars,
            text: escaped,
            ascii,
            markup_end,
            chain: (0, 0),
            ends: [None; EndKind::COUNT],
        }
    }

    /// The scanner's memory, for the next one.
    pub(super) fn into_buffers(self) -> Buffers {
        Buffers {
            text: self.text,
            chars: self.s,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.s.len()
    }

    fn at(&self, i: usize) -> Option<char> {
        self.s.get(i).copied()
    }

    fn is(&self, i: usize, c: char) -> bool {
        self.at(i) == Some(c)
    }

    fn space(&self, i: usize) -> bool {
        self.at(i).is_some_and(py_isspace)
    }

    fn alnum(&self, i: usize) -> bool {
        self.at(i).is_some_and(is_alnum)
    }

    /// The bytes of `start..end` if the text is ASCII.
    pub(super) fn ascii_bytes(&self, start: usize, end: usize) -> Option<&[u8]> {
        self.text.as_bytes().get(start..end).filter(|_| self.ascii)
    }

    /// The text of `start..end` (clamped).
    pub(super) fn text(&self, start: usize, end: usize) -> String {
        let end = end.min(self.s.len());
        if self.ascii {
            return self
                .text
                .get(start.min(end)..end)
                .unwrap_or_default()
                .to_owned();
        }
        self.s
            .get(start.min(end)..end)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    /// The greedy end of docutils' `simplename` starting at `i`.
    pub(super) fn simplename(&mut self, i: usize) -> Option<usize> {
        if !self.alnum(i) {
            return None;
        }
        if self.chain.0 <= i && i < self.chain.1 {
            return Some(self.chain.1);
        }
        let mut end = i;
        loop {
            while self.alnum(end) {
                end += 1;
            }
            let separator = matches!(self.at(end), Some('-' | '.' | '_' | '+' | ':'));
            if separator && self.alnum(end + 1) {
                end += 1;
            } else {
                break;
            }
        }
        self.chain = (i, end);
        Some(end)
    }

    /// `end_string_suffix`: the end of the text, or a character that may
    /// follow an end-string.
    fn suffix_ok(&self, i: usize) -> bool {
        self.at(i).is_none_or(is_end_suffix)
    }

    /// Searches docutils' `initial` pattern in the slice starting at `r`.
    ///
    /// Every match has one of the characters `` *`_|[: `` at its start or,
    /// as a reference, after its name, so a match starts at one of them or
    /// in the run of name characters (letters, digits and the separators
    /// of names) before it. Only these positions are tried, in order: most
    /// of the text of a paragraph has no inline markup.
    pub(super) fn initial(&mut self, r: usize) -> Option<Initial> {
        let mut p = r;
        while p < self.markup_end {
            let t = p + if self.ascii {
                find_markup_ascii(self.text.as_bytes().get(p..self.markup_end)?)?
            } else {
                self.s
                    .get(p..self.markup_end)?
                    .iter()
                    .position(|&c| is_markup(c))?
            };
            let mut b = t;
            while b > p && self.at(b - 1).is_some_and(is_name_char) {
                b -= 1;
            }
            if let Some(m) = (b..=t).find_map(|q| self.initial_at(r, q)) {
                return Some(m);
            }
            p = t + 1;
        }
        None
    }

    /// The `initial` pattern at position `p` of the slice starting at `r`.
    fn initial_at(&mut self, r: usize, p: usize) -> Option<Initial> {
        // `start_string_prefix`: `^` or a look-behind for whitespace, an
        // opener or a delimiter.
        if p > r && !self.at(p - 1).is_some_and(is_start_prefix) {
            return None;
        }
        let c = self.at(p)?;
        // Simple start-strings, followed by a non-whitespace character.
        let start = |kind, len| Initial::Start {
            kind,
            start: p,
            end: p + len,
        };
        match c {
            '*' if self.is(p + 1, '*') => {
                if !self.space(p + 2) {
                    return Some(start(StartKind::Strong, 2));
                }
                return None;
            }
            '*' if !self.space(p + 1) => return Some(start(StartKind::Emphasis, 1)),
            '`' if self.is(p + 1, '`') && !self.space(p + 2) => {
                return Some(start(StartKind::Literal, 2));
            }
            '_' if self.is(p + 1, '`') && !self.space(p + 2) => {
                return Some(start(StartKind::Target, 2));
            }
            '|' if !self.is(p + 1, '|') && !self.space(p + 1) => {
                return Some(start(StartKind::Substitution, 1));
            }
            _ => {}
        }
        // Whole constructs, followed by `end_string_suffix`.
        if let Some(e) = self.simplename(p) {
            if self.is(e, '_') && self.is(e + 1, '_') && self.suffix_ok(e + 2) {
                return Some(Initial::Reference {
                    start: p,
                    name_end: e,
                    end: e + 2,
                    anonymous: true,
                });
            }
            if self.is(e, '_') && self.suffix_ok(e + 1) {
                return Some(Initial::Reference {
                    start: p,
                    name_end: e,
                    end: e + 1,
                    anonymous: false,
                });
            }
        }
        if c == '['
            && let Some(m) = self.footnote_at(p)
        {
            return Some(m);
        }
        // Interpreted text or phrase reference, with an optional role.
        if c == ':'
            && let Some(e) = self.simplename(p + 1)
            && self.is(e, ':')
            && self.is(e + 1, '`')
            && !self.is(e + 2, '`')
            && !self.space(e + 2)
        {
            return Some(Initial::Backquote {
                start: p,
                role: Some((p + 1, e)),
                backquote: e + 1,
                end: e + 2,
            });
        }
        if c == '`' && !self.is(p + 1, '`') && !self.space(p + 1) {
            return Some(Initial::Backquote {
                start: p,
                role: None,
                backquote: p,
                end: p + 1,
            });
        }
        None
    }

    /// `\[(LABEL)\]_` at `p` followed by `end_string_suffix`, where LABEL is
    /// tried as docutils orders the alternatives: digits, `#` with an
    /// optional name, `*`, a citation name.
    fn footnote_at(&mut self, p: usize) -> Option<Initial> {
        let q = p + 1;
        let close = |sc: &Self, e: usize| sc.is(e, ']') && sc.is(e + 1, '_') && sc.suffix_ok(e + 2);
        let found = |e: usize, citation| Initial::Footnote {
            start: p,
            label: (q, e),
            end: e + 2,
            citation,
        };
        let digits = self
            .s
            .get(q..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits > 0 && close(self, q + digits) {
            return Some(found(q + digits, false));
        }
        if self.is(q, '#') {
            if let Some(e) = self.simplename(q + 1)
                && close(self, e)
            {
                return Some(found(e, false));
            }
            if close(self, q + 1) {
                return Some(found(q + 1, false));
            }
        }
        if self.is(q, '*') && close(self, q + 1) {
            return Some(found(q + 1, false));
        }
        if let Some(e) = self.simplename(q)
            && close(self, e)
        {
            return Some(found(e, true));
        }
        None
    }

    /// Searches end pattern `kind` in the slice starting at `from`, like
    /// `end_pattern.search(string[from:])` followed by docutils' check that
    /// the match does not start the slice (`endmatch.start(1)`).
    pub(super) fn end(&mut self, kind: EndKind, from: usize) -> Option<EndMatch> {
        if self.end_at(kind, from, from).is_some() {
            return None;
        }
        if let Some((cached_from, result)) = self.ends.get(kind.index()).copied().flatten()
            && cached_from <= from
            && result.is_none_or(|m| m.start > from)
        {
            return result;
        }
        let result = (from + 1..=self.s.len()).find_map(|q| self.end_at(kind, q, from));
        if let Some(slot) = self.ends.get_mut(kind.index()) {
            *slot = Some((from, result));
        }
        result
    }

    /// End pattern `kind` at position `q` of the slice starting at
    /// `slice_start`.
    fn end_at(&mut self, kind: EndKind, q: usize, slice_start: usize) -> Option<EndMatch> {
        let prev = if q > slice_start {
            self.at(q - 1)
        } else {
            None
        };
        // `non_whitespace_escape_before` and `non_whitespace_before`
        let space_or_escape_before = prev.is_some_and(|c| c == '\0' || py_isspace(c));
        let space_before = prev.is_some_and(py_isspace);
        let simple = |m: EndMatch| Some(m);
        match kind {
            EndKind::Emphasis | EndKind::Target => {
                let c = if kind == EndKind::Emphasis { '*' } else { '`' };
                if space_or_escape_before || !self.is(q, c) || !self.suffix_ok(q + 1) {
                    return None;
                }
                simple(EndMatch {
                    start: q,
                    end: q + 1,
                    role: None,
                })
            }
            EndKind::Strong => {
                if space_or_escape_before
                    || !self.is(q, '*')
                    || !self.is(q + 1, '*')
                    || !self.suffix_ok(q + 2)
                {
                    return None;
                }
                simple(EndMatch {
                    start: q,
                    end: q + 2,
                    role: None,
                })
            }
            EndKind::Literal => {
                if space_before
                    || !self.is(q, '`')
                    || !self.is(q + 1, '`')
                    || !self.suffix_ok(q + 2)
                {
                    return None;
                }
                simple(EndMatch {
                    start: q,
                    end: q + 2,
                    role: None,
                })
            }
            EndKind::Substitution => {
                if space_or_escape_before || !self.is(q, '|') {
                    return None;
                }
                // `\|_{0,2}`, longest first.
                let underscores = (1..=2).take_while(|&k| self.is(q + k, '_')).count();
                (0..=underscores).rev().find_map(|k| {
                    self.suffix_ok(q + 1 + k).then_some(EndMatch {
                        start: q,
                        end: q + 1 + k,
                        role: None,
                    })
                })
            }
            EndKind::Interpreted => {
                // `non_unescaped_whitespace_escape_before`: no whitespace or
                // escape before, unless that is itself escaped.
                if space_or_escape_before {
                    let escaped = q >= slice_start + 2 && self.is(q - 2, '\0');
                    if !escaped {
                        return None;
                    }
                }
                if !self.is(q, '`') {
                    return None;
                }
                // `(?P<role>:name:)?(?P<refend>__?)?`, longest first.
                let mut suffixes = Vec::with_capacity(2);
                if self.is(q + 1, ':')
                    && let Some(e) = self.simplename(q + 2)
                    && self.is(e, ':')
                {
                    suffixes.push((Some((q + 2, e)), e + 1));
                }
                suffixes.push((None, q + 1));
                suffixes.into_iter().find_map(|(role, p)| {
                    let underscores = (0..2).take_while(|&k| self.is(p + k, '_')).count();
                    (0..=underscores).rev().find_map(|k| {
                        self.suffix_ok(p + k).then_some(EndMatch {
                            start: q,
                            end: p + k,
                            role,
                        })
                    })
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn initial(text: &str) -> Option<Initial> {
        Scanner::new(text).initial(0)
    }

    #[test]
    fn markup_bytes_are_found_in_words() {
        let text: Vec<u8> = (0u8..128).cycle().take(1000).collect();
        for start in 0..text.len() {
            for end in [
                start,
                start + 1,
                start + 7,
                start + 8,
                start + 9,
                text.len(),
            ] {
                let Some(bytes) = text.get(start..end.min(text.len())) else {
                    continue;
                };
                let expected = bytes.iter().position(|&b| is_markup(char::from(b)));
                assert_eq!(find_markup_ascii(bytes), expected, "{start}..{end}");
            }
        }
    }

    #[test]
    fn start_strings() {
        assert_eq!(
            initial("a *b*"),
            Some(Initial::Start {
                kind: StartKind::Emphasis,
                start: 2,
                end: 3
            })
        );
        assert_eq!(initial("a* b"), None);
        assert_eq!(initial("a ** b"), None);
        assert!(matches!(
            initial("**b"),
            Some(Initial::Start {
                kind: StartKind::Strong,
                ..
            })
        ));
        assert!(matches!(
            initial("(``x``)"),
            Some(Initial::Start {
                kind: StartKind::Literal,
                start: 1,
                ..
            })
        ));
        assert_eq!(initial("||"), None);
    }

    #[test]
    fn whole_constructs() {
        assert_eq!(
            initial("see name_."),
            Some(Initial::Reference {
                start: 4,
                name_end: 8,
                end: 9,
                anonymous: false
            })
        );
        assert!(matches!(
            initial("a-b__"),
            Some(Initial::Reference {
                start: 0,
                anonymous: true,
                ..
            })
        ));
        assert_eq!(initial("name_x"), None);
        assert_eq!(
            initial("[12]_"),
            Some(Initial::Footnote {
                start: 0,
                label: (1, 3),
                end: 5,
                citation: false
            })
        );
        assert!(matches!(
            initial("[1a]_"),
            Some(Initial::Footnote { citation: true, .. })
        ));
        assert!(matches!(
            initial("[#]_ [*]_"),
            Some(Initial::Footnote { label: (1, 2), .. })
        ));
    }

    #[test]
    fn backquotes() {
        assert_eq!(
            initial(":py:func:`f`"),
            Some(Initial::Backquote {
                start: 0,
                role: Some((1, 8)),
                backquote: 9,
                end: 10
            })
        );
        assert!(matches!(
            initial("`x`"),
            Some(Initial::Backquote { role: None, .. })
        ));
        assert_eq!(initial("` x`"), None);
    }

    #[test]
    fn end_strings() {
        let mut sc = Scanner::new("*a*b* c*");
        assert_eq!(sc.end(EndKind::Emphasis, 1).map(|m| m.start), Some(4));
        let mut sc = Scanner::new("``a ``b`` c");
        assert_eq!(sc.end(EndKind::Literal, 2).map(|m| m.start), Some(7));
        let mut sc = Scanner::new("|a|__ b");
        assert_eq!(sc.end(EndKind::Substitution, 1).map(|m| m.end), Some(5));
        let mut sc = Scanner::new("`a`:r:_ b");
        let m = sc.end(EndKind::Interpreted, 1).unwrap();
        assert_eq!((m.start, m.end, m.role), (2, 7, Some((4, 5))));
        // An end-string right at the start of the slice is no end-string.
        let mut sc = Scanner::new("**");
        assert_eq!(sc.end(EndKind::Emphasis, 1), None);
    }
}
