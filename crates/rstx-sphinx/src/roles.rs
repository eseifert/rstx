// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's text roles (`roles.py`) that do not refer to anything:
//! `command`, `dfn`, `mailheader`, `makevar`, `mimetype`, `newsgroup`,
//! `program`, `regexp`, `guilabel`, `menuselection`, `file`, `samp`,
//! `abbr`, `kbd` and `manpage`.

use rstx_core::__private::is_py_word;
use rstx_core::extension::{Extensions, Role, RoleContext, RoleError};
use rstx_core::{AttrValue, NodeId, NodeKind};

/// Registers the roles.
pub(crate) fn register(extensions: &mut Extensions) {
    for (name, kind) in [
        ("command", NodeKind::LiteralStrong),
        ("dfn", NodeKind::Emphasis),
        ("mailheader", NodeKind::LiteralEmphasis),
        ("makevar", NodeKind::LiteralStrong),
        ("mimetype", NodeKind::LiteralEmphasis),
        ("newsgroup", NodeKind::LiteralEmphasis),
        ("program", NodeKind::LiteralStrong),
        ("regexp", NodeKind::Literal),
    ] {
        extensions.add_role(name, Generic { name, kind });
    }
    extensions.add_role("guilabel", GuiLabel { menu: false });
    extensions.add_role("menuselection", GuiLabel { menu: true });
    extensions.add_role("file", EmphasizedLiteral);
    extensions.add_role("samp", EmphasizedLiteral);
    extensions.add_role("abbr", Abbreviation);
    extensions.add_role("kbd", Keyboard);
    extensions.add_role("manpage", Manpage);
}

/// The role's name as Sphinx's roles have it (lowercase).
fn role_name(cx: &RoleContext<'_>) -> String {
    cx.name().to_lowercase()
}

/// An element of `kind` with `text`.
fn text_element(cx: &mut RoleContext<'_>, kind: NodeKind, text: &str) -> Option<NodeId> {
    let node = cx.new_element(kind)?;
    if !text.is_empty() {
        cx.append_text(node, text);
    }
    Some(node)
}

/// docutils' `GenericRole` with the role's name as class (or those of a
/// custom role based on it), as Sphinx registers its `generic_docroles`.
struct Generic {
    name: &'static str,
    kind: NodeKind,
}

impl Role for Generic {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let text = cx.text().to_owned();
        let Some(node) = text_element(cx, self.kind, &text) else {
            return Ok(Vec::new());
        };
        let classes = cx.classes().map(<[String]>::to_vec);
        let classes = classes.unwrap_or_else(|| vec![self.name.to_owned()]);
        for class in classes {
            cx.add_class(node, &class);
        }
        Ok(vec![node])
    }
}

/// Sphinx's `GUILabel` and `MenuSelection`: the text in an `inline`, with
/// the letters after single `&`s as accelerators; in a menu selection,
/// `-->` becomes a triangular bullet.
struct GuiLabel {
    menu: bool,
}

impl Role for GuiLabel {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let mut text = cx.text().to_owned();
        if self.menu {
            text = text.replace("-->", "\u{2023}");
        }
        let name = role_name(cx);
        let Some(node) = cx.new_element(NodeKind::Inline) else {
            return Ok(Vec::new());
        };
        cx.add_class(node, &name);
        let raw_text = cx.raw_text().to_owned();
        cx.set_attr(node, "rawtext", AttrValue::Str(raw_text));
        let mut spans = split_accelerators(&text).into_iter();
        if let Some(first) = spans.next() {
            cx.append_text(node, &first);
        }
        for span in spans {
            let span = span.replace("&&", "&");
            let mut chars = span.chars();
            let letter = chars.next().map(String::from).unwrap_or_default();
            if let Some(accelerator) = cx.append_element(node, NodeKind::Inline) {
                cx.add_class(accelerator, "accelerator");
                cx.append_text(accelerator, &letter);
            }
            cx.append_text(node, chars.as_str());
        }
        Ok(vec![node])
    }
}

/// `re.split(r'(?<!&)&(?![&\s])', text)`: the text split at `&`s that
/// follow no `&` and precede neither `&` nor whitespace.
fn split_accelerators(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans = vec![String::new()];
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|j| chars.get(j));
        let after = chars.get(i + 1);
        let split = c == '&'
            && before != Some(&'&')
            && after.is_some_and(|&a| a != '&' && !a.is_whitespace());
        if split {
            spans.push(String::new());
        } else if let Some(span) = spans.last_mut() {
            span.push(c);
        }
    }
    spans
}

/// Sphinx's `EmphasizedLiteral` (`file` and `samp`): a literal in which
/// `{variable}` parts are emphasised; `\{`, `\}` and `\\` are escapes.
struct EmphasizedLiteral;

impl Role for EmphasizedLiteral {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let name = role_name(cx);
        let parts = parse_emphasized(cx.text());
        let Some(node) = cx.new_element(NodeKind::Literal) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "role", AttrValue::Str(name.clone()));
        cx.add_class(node, &name);
        for (emphasised, text) in parts {
            if emphasised {
                if let Some(emphasis) = cx.append_element(node, NodeKind::Emphasis) {
                    cx.append_text(emphasis, &text);
                }
            } else {
                cx.append_text(node, &text);
            }
        }
        Ok(vec![node])
    }
}

/// `EmphasizedLiteral.parse`: the parts of `text` and whether each is
/// emphasised.
fn parse_emphasized(text: &str) -> Vec<(bool, String)> {
    // `re.split(r'(\\\\|\\{|\\}|{|})', text)`: tokens and the text
    // between them.
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let token = match (c, chars.peek()) {
            ('\\', Some(&next @ ('\\' | '{' | '}'))) => {
                chars.next();
                Some(format!("\\{next}"))
            }
            ('{' | '}', _) => Some(c.to_string()),
            _ => None,
        };
        match token {
            Some(token) => {
                parts.push(std::mem::take(&mut current));
                parts.push(token);
            }
            None => current.push(c),
        }
    }
    parts.push(current);

    let mut result = Vec::new();
    let mut stack: Vec<String> = vec![String::new()];
    for part in parts {
        match part.as_str() {
            "\\\\" => push_last(&mut stack, "\\"),
            "{" => {
                if stack.len() >= 2 && stack.get(stack.len() - 2).is_some_and(|s| s == "{") {
                    push_last(&mut stack, "{");
                } else {
                    stack.push("{".to_owned());
                    stack.push(String::new());
                }
            }
            "}" => {
                if stack.len() == 3
                    && stack.get(1).is_some_and(|s| s == "{")
                    && stack.get(2).is_some_and(|s| !s.is_empty())
                {
                    let before = stack.first().cloned().unwrap_or_default();
                    if !before.is_empty() {
                        result.push((false, before));
                    }
                    result.push((true, stack.get(2).cloned().unwrap_or_default()));
                    stack = vec![String::new()];
                } else {
                    stack.push("}".to_owned());
                    stack = vec![stack.concat()];
                }
            }
            "\\{" => push_last(&mut stack, "{"),
            "\\}" => push_last(&mut stack, "}"),
            other => push_last(&mut stack, other),
        }
    }
    let rest = stack.concat();
    if !rest.is_empty() {
        result.push((false, rest));
    }
    result
}

/// Appends `text` to the last string of `stack`.
fn push_last(stack: &mut [String], text: &str) {
    if let Some(last) = stack.last_mut() {
        last.push_str(text);
    }
}

/// Sphinx's `Abbreviation`: an `abbreviation` with the text before a final
/// parenthesis, which becomes its `explanation`.
struct Abbreviation;

impl Role for Abbreviation {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let text = cx.text().to_owned();
        // `re.search(r'\((.*)\)$', text, re.DOTALL)`: from the first `(`
        // to a final `)`.
        let explained = text
            .strip_suffix(')')
            .and_then(|rest| rest.find('(').map(|i| (i, rest)));
        let (shown, explanation) = match explained {
            Some((i, rest)) => (
                rest.get(..i).unwrap_or_default().trim(),
                rest.get(i + 1..).map(str::to_owned),
            ),
            None => (text.as_str(), None),
        };
        let Some(node) = text_element(cx, NodeKind::Abbreviation, shown) else {
            return Ok(Vec::new());
        };
        if let Some(explanation) = explanation {
            cx.set_attr(node, "explanation", AttrValue::Str(explanation));
        }
        for class in cx.classes().unwrap_or_default().to_vec() {
            cx.add_class(node, &class);
        }
        Ok(vec![node])
    }
}

/// Sphinx's `Keyboard`: a `kbd` literal for each key of a combination such
/// as `Ctrl+X`, with the separators between them.
struct Keyboard;

/// The keys whose names have two words.
const MULTI_WORD_KEYS: &[(&str, &str)] = &[
    ("back", "space"),
    ("caps", "lock"),
    ("num", "lock"),
    ("page", "down"),
    ("page", "up"),
    ("scroll", "lock"),
    ("sys", "rq"),
];

impl Role for Keyboard {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let text = cx.text().to_owned();
        let mut classes = vec!["kbd".to_owned()];
        classes.extend(cx.classes().unwrap_or_default().iter().cloned());
        let mut parts = split_keys(&text);
        if parts.len() == 1 || is_multi_word_key(&parts) {
            let Some(node) = text_element(cx, NodeKind::Literal, &text) else {
                return Ok(Vec::new());
            };
            for class in &classes {
                cx.add_class(node, class);
            }
            return Ok(vec![node]);
        }
        let mut nodes = Vec::new();
        while !parts.is_empty() {
            let key = if is_multi_word_key(&parts) {
                parts.drain(..3).collect::<String>()
            } else {
                parts.remove(0)
            };
            if let Some(node) = text_element(cx, NodeKind::Literal, &key) {
                for class in &classes {
                    cx.add_class(node, class);
                }
                nodes.push(node);
            }
            if parts.is_empty() {
                break;
            }
            let separator = parts.remove(0);
            nodes.extend(cx.new_text(&separator));
        }
        Ok(nodes)
    }
}

/// `Keyboard._is_multi_word_key`.
fn is_multi_word_key(parts: &[String]) -> bool {
    let [first, space, second, ..] = parts else {
        return false;
    };
    if space.is_empty() || !space.chars().all(char::is_whitespace) {
        return false;
    }
    let name = (first.to_lowercase(), second.to_lowercase());
    MULTI_WORD_KEYS
        .iter()
        .any(|&(a, b)| name.0 == a && name.1 == b)
}

/// `re.split(r'(?<=.)([\-+^]| +)(?=.)', text)`: the keys and the
/// separators between them (`-`, `+`, `^` or spaces), which have a
/// character other than a line break on both sides.
fn split_keys(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let is_char = |i: usize| chars.get(i).is_some_and(|&c| c != '\n');
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let after_char = i > 0 && is_char(i - 1);
        let separator = if !after_char {
            None
        } else if matches!(c, '-' | '+' | '^') {
            is_char(i + 1).then_some(1)
        } else if c == ' ' {
            let run = chars
                .get(i..)
                .map_or(0, |rest| rest.iter().take_while(|&&c| c == ' ').count());
            // The greedy ` +` gives back spaces until a character follows.
            (1..=run).rev().find(|&n| is_char(i + n))
        } else {
            None
        };
        if let Some(n) = separator {
            parts.push(std::mem::take(&mut current));
            parts.push(chars.get(i..i + n).unwrap_or_default().iter().collect());
            i += n;
        } else {
            current.push(c);
            i += 1;
        }
    }
    parts.push(current);
    parts
}

/// Sphinx's `Manpage` (without `manpages_url`): a `manpage` element with
/// the page's path, name and section.
struct Manpage;

impl Role for Manpage {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let (title, target) = reference_parts(cx.source_text());
        let disabled = cx.source_text().starts_with('!');
        let manpage = collapse_whitespace(&target);
        let (page, section) = match parse_manpage(&manpage) {
            Some((page, section)) => (page.to_owned(), section.map(str::to_owned)),
            None => (manpage.clone(), Some(String::new())),
        };
        let name = role_name(cx);
        let Some(node) = cx.new_element(NodeKind::Manpage) else {
            return Ok(Vec::new());
        };
        cx.add_class(node, &name);
        cx.set_attr(node, "xml:space", AttrValue::Str("preserve".to_owned()));
        cx.set_attr(node, "path", AttrValue::Str(manpage));
        cx.set_attr(node, "page", AttrValue::Str(page));
        // An unmatched group is Python's `None`.
        let section = section.unwrap_or_else(|| "None".to_owned());
        cx.set_attr(node, "section", AttrValue::Str(section));
        let title = if disabled {
            title.chars().skip(1).collect()
        } else {
            title
        };
        cx.append_text(node, &title);
        Ok(vec![node])
    }
}

/// `re.sub(r'\s+', ' ', text)`.
fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

/// `^(?P<path>(?P<page>.+)[(.](?P<section>[1-9]\w*)?\)?)$`: the page and
/// the section (`None` if the group did not match) of a manual page.
fn parse_manpage(text: &str) -> Option<(&str, Option<&str>)> {
    // The greedy `.+` takes the last `(` or `.` after which the rest
    // matches.
    for (i, c) in text.char_indices().rev() {
        if !matches!(c, '(' | '.') || i == 0 {
            continue;
        }
        let page = text.get(..i)?;
        let rest = text.get(i + 1..)?;
        let rest_no_paren = rest.strip_suffix(')').unwrap_or(rest);
        if rest_no_paren.is_empty() {
            return Some((page, None));
        }
        let mut chars = rest_no_paren.chars();
        let first = chars.next()?;
        if ('1'..='9').contains(&first) && chars.all(is_py_word) {
            return Some((page, Some(rest_no_paren)));
        }
    }
    None
}

/// `ReferenceRole`'s title and target of `text` (as written, with
/// backslashes): `title <target>`, or the text for both. A NUL marks an
/// escaped character in docutils; here an escaped `<` is one preceded by a
/// backslash.
fn reference_parts(text: &str) -> (String, String) {
    let unescape = |s: &str| unescape(s);
    if let Some(stripped) = text.strip_suffix('>')
        && let Some(open) = find_unescaped_open(stripped)
    {
        // `\s*` before the `<` is not part of the title.
        let title = stripped.get(..open).unwrap_or_default().trim_end();
        let title = if title.is_empty() {
            stripped.get(..open).unwrap_or_default()
        } else {
            title
        };
        let target = stripped.get(open + 1..).unwrap_or_default();
        return (unescape(title), unescape(target));
    }
    (unescape(text), unescape(text))
}

/// The byte offset of the first `<` after the first character that is
/// not escaped by a backslash.
fn find_unescaped_open(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '<' if !escaped && i > 0 => return Some(i),
            _ => escaped = false,
        }
    }
    None
}

/// docutils' `unescape` of text as written: backslash escapes resolved,
/// escaped whitespace removed.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some(next) if next.is_whitespace() => {}
                Some(next) => out.push(next),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerators() {
        assert_eq!(split_accelerators("&File"), ["", "File"]);
        assert_eq!(split_accelerators("A && B &C& D"), ["A && B ", "C& D"]);
    }

    #[test]
    fn emphasized_literals() {
        let parts = parse_emphasized("rm {file} \\{x\\} {a{b}c}");
        assert_eq!(
            parts,
            [
                (false, "rm ".to_owned()),
                (true, "file".to_owned()),
                (false, " {x} ".to_owned()),
                (true, "a{b".to_owned()),
                (false, "c}".to_owned()),
            ]
        );
        assert_eq!(parse_emphasized("{}"), [(false, "{}".to_owned())]);
    }

    #[test]
    fn keys() {
        assert_eq!(split_keys("Ctrl+X"), ["Ctrl", "+", "X"]);
        assert_eq!(split_keys("Caps Lock"), ["Caps", " ", "Lock"]);
        assert_eq!(split_keys("-"), ["-"]);
        assert_eq!(split_keys("a  "), ["a", " ", " "]);
        assert_eq!(split_keys("C-x  M-y"), ["C", "-", "x", "  ", "M", "-", "y"]);
    }

    #[test]
    fn manual_pages() {
        assert_eq!(parse_manpage("ls(1)"), Some(("ls", Some("1"))));
        assert_eq!(parse_manpage("ls.1"), Some(("ls", Some("1"))));
        assert_eq!(parse_manpage("ls("), Some(("ls", None)));
        assert_eq!(parse_manpage("foo.bar"), None);
        assert_eq!(parse_manpage("a.b(3x)"), Some(("a.b", Some("3x"))));
    }
}
