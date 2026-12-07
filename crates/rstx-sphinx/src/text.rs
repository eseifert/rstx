// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Text handling Sphinx's roles share (`util/docutils.py`).

/// The title and target of a reference role's text.
pub(crate) struct ReferenceParts {
    pub(crate) title: String,
    pub(crate) target: String,
    /// Whether the title was given (`title <target>`).
    pub(crate) explicit: bool,
}

/// `ReferenceRole`'s title and target of `text` (as written, with
/// backslashes): `title <target>`, or the text for both. A NUL marks an
/// escaped character in docutils; here an escaped `<` is one preceded by a
/// backslash.
pub(crate) fn reference_parts(text: &str) -> ReferenceParts {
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
        return ReferenceParts {
            title: unescape(title),
            target: unescape(target),
            explicit: true,
        };
    }
    ReferenceParts {
        title: unescape(text),
        target: unescape(text),
        explicit: false,
    }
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
pub(crate) fn unescape(text: &str) -> String {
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

/// `re.sub(r'\s+', ' ', text)`.
pub(crate) fn collapse_whitespace(text: &str) -> String {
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
