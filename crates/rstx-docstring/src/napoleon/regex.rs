// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! napoleon's regular expressions as hand-written matchers, with Python's
//! semantics: `\s` is `str.isspace()`, `\w` Python's Unicode word
//! characters, `.` anything but `\n`, and `re.match` anchors only at the
//! start. Matchers that search a line work in linear time.

/// Python's `str.isspace()` for one character (and `\s`).
pub(super) fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

/// Python's `\w`.
fn is_word(c: char) -> bool {
    rstx_core::__private::is_py_word(c)
}

/// Python's `\d`: a Unicode decimal digit.
pub(super) fn is_decimal(c: char) -> bool {
    let mut buf = [0; 4];
    !matches!(c, '+' | '-' | '_') && rstx_core::__private::int(c.encode_utf8(&mut buf)).is_some()
}

/// The characters of `text`.
fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// The characters `c[a..b]` as a string.
fn string(c: &[char], a: usize, b: usize) -> String {
    c.get(a..b).map(|s| s.iter().collect()).unwrap_or_default()
}

/// The byte offset in `text` of its character `index` (its length if
/// there are fewer characters).
pub(super) fn byte_offset(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(i, _)| i)
}

/// Whether all characters from `i` on are whitespace (Python's `\s*$`).
fn blank_from(c: &[char], i: usize) -> bool {
    c.get(i..)
        .is_none_or(|rest| rest.iter().all(|&ch| is_space(ch)))
}

/// `_directive_regex.match(line)`: `\.\. \S+::`.
pub(super) fn directive(line: &str) -> bool {
    let Some(rest) = line.strip_prefix(".. ") else {
        return false;
    };
    // The non-whitespace run after `.. `, which must contain `::` after
    // its first character.
    let run: Vec<char> = rest.chars().take_while(|&c| !is_space(c)).collect();
    run.windows(2).skip(1).any(|w| w == [':', ':'])
}

/// `_google_section_regex.match(line)`: `^(\s|\w)+:\s*$`.
pub(super) fn google_section(line: &str) -> bool {
    let c = chars(line);
    let k = c
        .iter()
        .position(|&ch| !is_space(ch) && !is_word(ch))
        .unwrap_or(c.len());
    k >= 1 && c.get(k) == Some(&':') && blank_from(&c, k + 1)
}

/// `_numpy_section_regex.match(line)`: ``^[=\-`:\'"~^_*+#<>]{2,}\s*$``.
pub(super) fn numpy_section(line: &str) -> bool {
    let c = chars(line);
    let k = c
        .iter()
        .position(|ch| !"=-`:'\"~^_*+#<>".contains(*ch))
        .unwrap_or(c.len());
    k >= 2 && blank_from(&c, k)
}

/// `_single_colon_regex.search(text)`: `(?<!:):(?!:)`, as the byte offset
/// of the colon.
pub(super) fn single_colon(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    (0..bytes.len()).find(|&i| {
        bytes.get(i) == Some(&b':')
            && (i == 0 || bytes.get(i - 1) != Some(&b':'))
            && bytes.get(i + 1) != Some(&b':')
    })
}

/// The tail of `_bullet_list_regex` and `_enumerated_list_regex` from `i`
/// on: `(\s+\S|\s*$)`.
fn list_tail(c: &[char], i: usize) -> bool {
    match c.get(i) {
        Some(&ch) if is_space(ch) => true,
        Some(_) => false,
        None => true,
    }
}

/// `_bullet_list_regex.match(line)`: `^(\*|\+|\-)(\s+\S|\s*$)`.
pub(super) fn bullet_list(line: &str) -> bool {
    // `\s+\S` or `\s*$`: after the bullet, whitespace (followed by
    // anything) or the end.
    let c = chars(line);
    matches!(c.first(), Some('*' | '+' | '-')) && list_tail(&c, 1)
}

/// `_enumerated_list_regex.match(line)`: an enumerator (`\d+`, `#`, Roman
/// numerals or a letter) in parentheses, or followed by a period, then
/// `(\s+\S|\s*$)`.
pub(super) fn enumerated_list(line: &str) -> bool {
    let c = chars(line);
    let paren = c.first() == Some(&'(');
    let start = usize::from(paren);
    let terminator = if paren { ')' } else { '.' };
    // No class of the enumerator contains the terminator, so it ends at
    // the first one.
    let Some(end) = c
        .iter()
        .skip(start)
        .position(|&ch| ch == terminator)
        .map(|i| i + start)
    else {
        return false;
    };
    let Some(enumerator) = c.get(start..end) else {
        return false;
    };
    let valid = !enumerator.is_empty()
        && (enumerator.iter().all(|&ch| is_decimal(ch))
            || enumerator == ['#']
            || enumerator.iter().all(|ch| "ivxlcdm".contains(*ch))
            || enumerator.iter().all(|ch| "IVXLCDM".contains(*ch))
            || (enumerator.len() == 1 && enumerator.iter().all(char::is_ascii_alphabetic)));
    valid && list_tail(&c, end + 1)
}

/// `[a-zA-Z0-9]` of the role patterns.
fn is_role_alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// `[\-_+:.]` of the role patterns.
fn is_role_punct(c: char) -> bool {
    matches!(c, '-' | '_' | '+' | ':' | '.')
}

/// Where `(?:[a-zA-Z0-9]+[\-_+:.])*[a-zA-Z0-9]+:` followed by a backtick
/// matches from `b` on: the backtick's index.
fn role_chain(c: &[char], b: usize) -> Option<usize> {
    if !c.get(b).copied().is_some_and(is_role_alnum) {
        return None;
    }
    // The matched part runs to the backtick, which is in neither class:
    // alphanumeric runs separated by single punctuation characters,
    // ending with an alphanumeric character and a colon.
    let mut i = b;
    let mut previous_punct = false;
    loop {
        match c.get(i).copied() {
            Some(ch) if is_role_alnum(ch) => previous_punct = false,
            Some(ch) if is_role_punct(ch) => {
                if previous_punct {
                    return None;
                }
                previous_punct = true;
            }
            Some('`') => break,
            _ => return None,
        }
        i += 1;
    }
    let ends_well = i >= b + 2
        && c.get(i - 1) == Some(&':')
        && c.get(i - 2).copied().is_some_and(is_role_alnum);
    ends_well.then_some(i)
}

/// `_xref_regex.match(text)`:
/// ``(?:(?::(?:[a-zA-Z0-9]+[\-_+:.])*[a-zA-Z0-9]+:)?`.+?`)``.
pub(super) fn xref(text: &str) -> bool {
    let c = chars(text);
    let open = match c.first() {
        Some(':') => match role_chain(&c, 1) {
            Some(open) => open,
            None => return false,
        },
        Some('`') => 0,
        _ => return false,
    };
    // `.+?` then a backtick, on one line.
    let mut i = open + 1;
    if matches!(c.get(i), None | Some('\n')) {
        return false;
    }
    i += 1;
    while let Some(&ch) = c.get(i) {
        match ch {
            '`' => return true,
            '\n' => return false,
            _ => i += 1,
        }
    }
    false
}

/// `_default_regex.match(item)`: `^default[^_0-9A-Za-z].*$`.
pub(super) fn default(item: &str) -> bool {
    let Some(rest) = item.strip_prefix("default") else {
        return false;
    };
    let mut rest = rest.chars();
    match rest.next() {
        Some(c) if c != '_' && !c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    // `.*$`: no newline but a final one.
    let rest = rest.as_str();
    !rest.strip_suffix('\n').unwrap_or(rest).contains('\n')
}

/// For each index of `c` (and its length), the first index from it on
/// where `pred` holds, or the length.
fn next_where(c: &[char], pred: impl Fn(usize) -> bool) -> Vec<usize> {
    let n = c.len();
    let mut next = vec![n; n + 1];
    for i in (0..n).rev() {
        let value = if pred(i) {
            i
        } else {
            next.get(i + 1).copied().unwrap_or(n)
        };
        if let Some(slot) = next.get_mut(i) {
            *slot = value;
        }
    }
    next
}

/// A line prepared for `_xref_or_code_regex`: its characters and, for
/// each index, where the next of several things is, so that every
/// attempt to match takes constant time.
struct XrefScan {
    c: Vec<char>,
    newline: Vec<usize>,
    backtick: Vec<usize>,
    double_backtick: Vec<usize>,
    /// `>` and a backtick.
    close: Vec<usize>,
    /// `<` not preceded by NUL (`(?<!\x00)<`).
    open: Vec<usize>,
    colon: Vec<usize>,
    /// The next character that is not whitespace.
    non_space: Vec<usize>,
    /// The next character in neither class of the role patterns.
    role_end: Vec<usize>,
    /// The next index whose character and the one before are both
    /// punctuation of the role patterns.
    double_punct: Vec<usize>,
}

impl XrefScan {
    fn new(line: &str) -> Self {
        let c = chars(line);
        let at = |i: usize| c.get(i).copied();
        let is = |i: usize, ch: char| at(i) == Some(ch);
        XrefScan {
            newline: next_where(&c, |i| is(i, '\n')),
            backtick: next_where(&c, |i| is(i, '`')),
            double_backtick: next_where(&c, |i| is(i, '`') && is(i + 1, '`')),
            close: next_where(&c, |i| is(i, '>') && is(i + 1, '`')),
            open: next_where(&c, |i| is(i, '<') && (i == 0 || !is(i - 1, '\0'))),
            colon: next_where(&c, |i| is(i, ':')),
            non_space: next_where(&c, |i| at(i).is_some_and(|ch| !is_space(ch))),
            role_end: next_where(&c, |i| {
                at(i).is_some_and(|ch| !is_role_alnum(ch) && !is_role_punct(ch))
            }),
            double_punct: next_where(&c, |i| {
                i >= 1 && at(i).is_some_and(is_role_punct) && at(i - 1).is_some_and(is_role_punct)
            }),
            c,
        }
    }

    fn len(&self) -> usize {
        self.c.len()
    }

    fn at(&self, i: usize) -> Option<char> {
        self.c.get(i).copied()
    }

    fn get(&self, table: &[usize], i: usize) -> usize {
        table.get(i).copied().unwrap_or(self.len())
    }

    /// ``:(?:[a-zA-Z0-9]+[\-_+:.])*[a-zA-Z0-9]+:`.+?` `` at `s`.
    fn role(&self, s: usize) -> Option<usize> {
        let b = s + 1;
        if self.at(s) != Some(':') || !self.at(b).is_some_and(is_role_alnum) {
            return None;
        }
        let e = self.get(&self.role_end, b);
        if self.at(e) != Some('`') || self.get(&self.double_punct, b + 1) < e {
            return None;
        }
        if e < b + 2 || self.at(e - 1) != Some(':') || !self.at(e - 2).is_some_and(is_role_alnum) {
            return None;
        }
        self.lazy_until(e + 1, &self.backtick, 1)
    }

    /// `.+?` from `p` on, then the match of `table` (of `width`
    /// characters) on the same line: the end of the match.
    fn lazy_until(&self, p: usize, table: &[usize], width: usize) -> Option<usize> {
        if matches!(self.at(p), None | Some('\n')) {
            return None;
        }
        let q = self.get(table, p + 1);
        (q < self.len() && self.get(&self.newline, p) >= q).then_some(q + width)
    }

    /// ``` ``.+?`` ``` at `s`.
    fn code(&self, s: usize) -> Option<usize> {
        if self.at(s) != Some('`') || self.at(s + 1) != Some('`') {
            return None;
        }
        self.lazy_until(s + 2, &self.double_backtick, 2)
    }

    /// `:meta .+:.*` at `s`.
    fn meta(&self, s: usize) -> Option<usize> {
        let p = s + 6;
        if self.c.get(s..p) != Some(&[':', 'm', 'e', 't', 'a', ' ']) {
            return None;
        }
        if matches!(self.at(p), None | Some('\n')) {
            return None;
        }
        let newline = self.get(&self.newline, p);
        (self.get(&self.colon, p + 1) < newline).then_some(newline)
    }

    /// ``.*?>` `` from `x + 1` on, on one line: the end of the match.
    fn closing(&self, x: usize) -> Option<usize> {
        let y = self.get(&self.close, x + 1);
        (y < self.len() && self.get(&self.newline, x + 1) >= y).then_some(y + 2)
    }

    /// ``` `.+?\s*(?<!\x00)<.*?>` ``` at `s`.
    fn link(&self, s: usize) -> Option<usize> {
        let p = s + 1;
        if self.at(s) != Some('`') || matches!(self.at(p), None | Some('\n')) {
            return None;
        }
        let newline = self.get(&self.newline, p);
        // The first `<` on the line after at least one character: when
        // `>`` does not follow it, it follows no later one on the line.
        let x = self.get(&self.open, p + 1);
        if x < newline
            && let Some(end) = self.closing(x)
        {
            return Some(end);
        }
        // `\s*` can run past the end of the line to a `<`.
        if newline < self.len() {
            let x = self.get(&self.non_space, newline);
            if self.at(x) == Some('<') {
                return self.closing(x);
            }
        }
        None
    }

    /// `_xref_or_code_regex` at `s`: the end of its match.
    fn match_at(&self, s: usize) -> Option<usize> {
        self.role(s)
            .or_else(|| self.code(s))
            .or_else(|| self.meta(s))
            .or_else(|| self.link(s))
    }
}

/// `_xref_or_code_regex.split(line)`: the text between cross-references,
/// code and links, and those (at the odd indices).
pub(super) fn xref_or_code_split(line: &str) -> Vec<String> {
    let scan = XrefScan::new(line);
    split_with(&scan.c, |_, s| scan.match_at(s))
}

/// Python's `re.split` with a pattern of one group around it all: the
/// pieces between matches and the matches. `matcher` gives the end of a
/// match at an index, or `None`.
fn split_with(c: &[char], matcher: impl Fn(&[char], usize) -> Option<usize>) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut last = 0;
    let mut s = 0;
    while s < c.len() {
        match matcher(c, s) {
            Some(end) if end > s => {
                pieces.push(string(c, last, s));
                pieces.push(string(c, s, end));
                last = end;
                s = end;
            }
            _ => s += 1,
        }
    }
    pieces.push(string(c, last, c.len()));
    pieces
}

/// Whether `c[i..]` starts with `word` between two whitespace characters.
fn spaced_word(c: &[char], i: usize, word: &str) -> Option<usize> {
    if !c.get(i).copied().is_some_and(is_space) {
        return None;
    }
    let mut j = i + 1;
    for w in word.chars() {
        if c.get(j) != Some(&w) {
            return None;
        }
        j += 1;
    }
    c.get(j).copied().is_some_and(is_space).then_some(j + 1)
}

/// A string in `quote`s from `s` on: `"(?:\\"|[^"])*"`, with its
/// backtracking: unclosed, it ends at the last escaped quote.
fn quoted(c: &[char], s: usize, quote: char) -> Option<usize> {
    let mut i = s + 1;
    let mut last_escape = None;
    while let Some(&ch) = c.get(i) {
        if ch == '\\' && c.get(i + 1) == Some(&quote) {
            last_escape = Some(i);
            i += 2;
        } else if ch == quote {
            return Some(i + 1);
        } else {
            i += 1;
        }
    }
    last_escape.map(|b| b + 2)
}

/// `_token_regex` at `s`: the end of its match.
fn token_at(c: &[char], s: usize) -> Option<usize> {
    let comma = c.get(s) == Some(&',');
    let space_after = |i: usize| c.get(i).copied().is_some_and(is_space);
    if comma && let Some(end) = spaced_word(c, s + 1, "or") {
        return Some(end);
    }
    if let Some(end) = spaced_word(c, s, "or").or_else(|| spaced_word(c, s, "of")) {
        return Some(end);
    }
    if c.get(s) == Some(&':') && space_after(s + 1) {
        return Some(s + 2);
    }
    if let Some(end) = spaced_word(c, s, "to") {
        return Some(end);
    }
    if comma && let Some(end) = spaced_word(c, s + 1, "and") {
        return Some(end);
    }
    if let Some(end) = spaced_word(c, s, "and") {
        return Some(end);
    }
    if comma && space_after(s + 1) {
        return Some(s + 2);
    }
    match c.get(s) {
        Some('{' | '}') => Some(s + 1),
        Some(&quote @ ('"' | '\'')) => quoted(c, s, quote),
        _ => None,
    }
}

/// `_token_regex.split(spec)`.
pub(super) fn token_split(spec: &str) -> Vec<String> {
    split_with(&chars(spec), token_at)
}

/// A match of `GoogleDocstring._name_rgx` (a verbose pattern):
/// ``^\s*((?::(?P<role>\S+):)?`(?P<name>~?[a-zA-Z0-9_.-]+)`|(?P<name2>~?[a-zA-Z0-9_.-]+))\s*``.
pub(super) struct NameMatch {
    pub(super) role: Option<String>,
    pub(super) name: Option<String>,
    pub(super) name2: Option<String>,
    /// The byte offset of the end of the match.
    pub(super) end: usize,
}

/// `~?[a-zA-Z0-9_.-]+` from `t` on: its end.
fn name_body(c: &[char], t: usize) -> Option<usize> {
    let start = if c.get(t) == Some(&'~') { t + 1 } else { t };
    let end = (start..=c.len())
        .find(|&i| {
            !c.get(i)
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || "_.-".contains(*ch))
        })
        .unwrap_or(c.len());
    (end > start).then_some(end)
}

/// `_name_rgx.match(text)`.
pub(super) fn name_rgx(text: &str) -> Option<NameMatch> {
    let c = chars(text);
    let s = c.iter().position(|&ch| !is_space(ch)).unwrap_or(c.len());
    let (role, name, name2, end) = name_alternatives(&c, s)?;
    let end = (end..=c.len())
        .find(|&i| !c.get(i).copied().is_some_and(is_space))
        .unwrap_or(c.len());
    Some(NameMatch {
        role,
        name,
        name2,
        end: byte_offset(text, end),
    })
}

/// The groups of `_name_rgx`'s alternatives at `s`, and their end.
type NameGroups = (Option<String>, Option<String>, Option<String>, usize);

/// The alternatives of `_name_rgx` at `s`.
fn name_alternatives(c: &[char], s: usize) -> Option<NameGroups> {
    let backticked = |t: usize| {
        let end = name_body(c, t)?;
        (c.get(end) == Some(&'`')).then_some(end)
    };
    if c.get(s) == Some(&':') {
        // `(?P<role>\S+)` is greedy: the last `:`` in the run of
        // non-whitespace that a name and a backtick follow.
        let run_end = (s + 1..=c.len())
            .find(|&i| c.get(i).copied().is_none_or(is_space))
            .unwrap_or(c.len());
        for e in (s + 2..run_end).rev() {
            if c.get(e) == Some(&':')
                && c.get(e + 1) == Some(&'`')
                && let Some(end) = backticked(e + 2)
            {
                return Some((
                    Some(string(c, s + 1, e)),
                    Some(string(c, e + 2, end)),
                    None,
                    end + 1,
                ));
            }
        }
    }
    if c.get(s) == Some(&'`')
        && let Some(end) = backticked(s + 1)
    {
        return Some((None, Some(string(c, s + 1, end)), None, end + 1));
    }
    let end = name_body(c, s)?;
    Some((None, None, Some(string(c, s, end)), end))
}

/// `_google_typed_arg_regex.match(text)`: `(.+?)\(\s*(.*[^\s]+)\s*\)`,
/// its two groups.
pub(super) fn google_typed_arg(text: &str) -> Option<(String, String)> {
    let c = chars(text);
    let first_newline = c.iter().position(|&ch| ch == '\n').unwrap_or(c.len());
    // `(.+?)`: the first `(` after at least one character, on the first
    // line. If the rest fails there, it fails at every later `(` but one
    // that only whitespace up to a newline follows.
    let first = (1..first_newline).find(|&i| c.get(i) == Some(&'('))?;
    if let Some(groups) = typed_arg_rest(&c, first) {
        return Some(groups);
    }
    let last = (0..first_newline)
        .rev()
        .find(|&i| !c.get(i).copied().is_some_and(is_space))?;
    if last > first && c.get(last) == Some(&'(') && first_newline < c.len() {
        typed_arg_rest(&c, last)
    } else {
        None
    }
}

/// The groups of `_google_typed_arg_regex` with its `\(` at `p`.
fn typed_arg_rest(c: &[char], open: usize) -> Option<(String, String)> {
    let len = c.len();
    let space = |at: usize| c.get(at).copied().is_some_and(is_space);
    // `\s*` takes all whitespace: with less, the group would start with
    // whitespace but match the same.
    let group_start = (open + 1..len).find(|&at| !space(at))?;
    let line_end = (group_start..len)
        .find(|&at| c.get(at) == Some(&'\n'))
        .unwrap_or(len);
    // `.*[^\s]+` ends in the last run of non-whitespace (on the line)
    // that `\s*\)` can follow: after the run, or at a `)` in it.
    let mut at = line_end;
    while at > group_start {
        while at > group_start && space(at - 1) {
            at -= 1;
        }
        let run_end = at;
        while at > group_start && !space(at - 1) {
            at -= 1;
        }
        let run_start = at;
        let after = (run_end..len).find(|&k| !space(k)).unwrap_or(len);
        if c.get(after) == Some(&')') {
            return Some((string(c, 0, open), string(c, group_start, run_end)));
        }
        if let Some(close) = (run_start + 1..run_end)
            .rev()
            .find(|&k| c.get(k) == Some(&')'))
        {
            return Some((string(c, 0, open), string(c, group_start, close)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_python() {
        assert_eq!(
            xref_or_code_split("a :py:class:`b` : ``c:d`` x"),
            ["a ", ":py:class:`b`", " : ", "``c:d``", " x"]
        );
        assert_eq!(xref_or_code_split("`a <b>`_ : c"), ["", "`a <b>`", "_ : c"]);
        assert_eq!(xref_or_code_split(":meta a: b"), ["", ":meta a: b", ""]);
        assert_eq!(
            token_split("int, or str of {'a', \"b\"}"),
            [
                "int", ", or ", "str", " of ", "", "{", "", "'a'", "", ", ", "", "\"b\"", "", "}",
                ""
            ]
        );
    }

    #[test]
    fn matches_typed_args() {
        let typed = |t: &str| google_typed_arg(t);
        assert_eq!(typed("arg (int)"), Some(("arg ".into(), "int".into())));
        assert_eq!(typed("arg( int )"), Some(("arg".into(), "int".into())));
        assert_eq!(typed("a (b) (c)"), Some(("a ".into(), "b) (c".into())));
        assert_eq!(typed("a (b))x"), Some(("a ".into(), "b)".into())));
        assert_eq!(typed("a ( )"), None);
        assert_eq!(typed("(int)"), None);
    }

    #[test]
    fn matches_names() {
        let m = name_rgx(" :py:func:`a.b` : x").unwrap();
        assert_eq!(
            (m.role.as_deref(), m.name.as_deref(), m.end),
            (Some("py:func"), Some("a.b"), 16)
        );
        let m = name_rgx("`a`").unwrap();
        assert_eq!(
            (m.role, m.name.as_deref(), m.name2),
            (None, Some("a"), None)
        );
        assert!(name_rgx("(a)").is_none());
    }

    #[test]
    fn matches_lists() {
        assert!(bullet_list("* a") && bullet_list("-") && !bullet_list("-a"));
        assert!(enumerated_list("1. a") && enumerated_list("(iv) a") && enumerated_list("#."));
        assert!(!enumerated_list("ab. a") && !enumerated_list("1) a"));
    }
}
