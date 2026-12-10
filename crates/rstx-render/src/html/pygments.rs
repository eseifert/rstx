// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2006-2025 the Pygments team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The lines of highlighted code as Pygments' `HtmlFormatter` writes them
//! for Sphinx: a `<span>` with the classes of each token, closed at the end
//! of each line and opened again on the next, and line numbers and
//! emphasised lines as Sphinx asks for them.

use std::borrow::Cow;
use std::fmt::Write as _;

/// `HtmlFormatter._format_lines`: the HTML of each line of the tokens
/// (their classes, empty for plain text, and their text), with its line
/// end. Adjacent tokens with the same classes share a `<span>`, and empty
/// parts of a line get none.
pub(super) fn format_lines(tokens: &[(Cow<'static, str>, String)]) -> Vec<String> {
    let mut lines = Vec::new();
    // The `<span>` the current line has open (`lspan`), and the line.
    let mut lspan = String::new();
    let mut line = String::new();
    for (classes, value) in tokens {
        let cspan = if classes.is_empty() {
            String::new()
        } else {
            format!("<span class=\"{classes}\">")
        };
        let close = |span: &str| if span.is_empty() { "" } else { "</span>" };
        let escaped = escape(value);
        let mut parts = escaped.split('\n').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_some() {
                // A part that ends a line.
                if !line.is_empty() {
                    if lspan != cspan && !part.is_empty() {
                        line.push_str(close(&lspan));
                        line.push_str(&cspan);
                        line.push_str(part);
                        line.push_str(close(&cspan));
                    } else {
                        line.push_str(part);
                        line.push_str(close(&lspan));
                    }
                    line.push('\n');
                    lines.push(std::mem::take(&mut line));
                } else if !part.is_empty() {
                    lines.push(format!("{cspan}{part}{}\n", close(&cspan)));
                } else {
                    lines.push("\n".to_owned());
                }
            } else if !part.is_empty() {
                // The last part, which the next token continues.
                if line.is_empty() {
                    line.push_str(&cspan);
                    lspan.clone_from(&cspan);
                } else if lspan != cspan {
                    line.push_str(close(&lspan));
                    line.push_str(&cspan);
                    lspan.clone_from(&cspan);
                }
                line.push_str(part);
            }
        }
    }
    if !line.is_empty() {
        line.push_str(if lspan.is_empty() { "" } else { "</span>" });
        line.push('\n');
        lines.push(line);
    }
    lines
}

/// Which of `count` lines the numbers in `hl_lines` (from 1) emphasise,
/// found in time linear in the lines and the numbers.
pub(super) fn emphasised(hl_lines: &[i64], count: usize) -> Vec<bool> {
    let mut emphasis = vec![false; count];
    for &number in hl_lines {
        if let Some(flag) = number
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| emphasis.get_mut(i))
        {
            *flag = true;
        }
    }
    emphasis
}

/// `HtmlFormatter.format` with Sphinx's options: the lines with inline
/// line numbers from `start` if `linenos` is set (`_wrap_inlinelinenos`),
/// and the lines numbered in `hl_lines` (from 1) emphasised
/// (`_highlight_lines`).
pub(super) fn number_and_emphasise(
    lines: Vec<String>,
    linenos: bool,
    start: i64,
    hl_lines: &[i64],
) -> String {
    let count = i64::try_from(lines.len()).unwrap_or(i64::MAX);
    let width = start.saturating_add(count - 1).to_string().len();
    let emphasis = emphasised(hl_lines, lines.len());
    let mut out = String::new();
    for ((number, line), emphasised) in (1_i64..).zip(lines).zip(emphasis) {
        if emphasised {
            out.push_str("<span class=\"hll\">");
        }
        if linenos {
            let lineno = start.saturating_add(number - 1);
            let _ = write!(out, "<span class=\"linenos\">{lineno:>width$}</span>");
        }
        out.push_str(&line);
        if emphasised {
            out.push_str("</span>");
        }
    }
    out
}

/// Pygments' escaping of token text (`html.escape` without quotes).
fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(tokens: &[(&'static str, &str)]) -> Vec<(Cow<'static, str>, String)> {
        tokens
            .iter()
            .map(|&(classes, text)| (Cow::Borrowed(classes), text.to_owned()))
            .collect()
    }

    #[test]
    fn spans_close_at_line_ends() {
        let lines = format_lines(&tokens(&[
            ("s", "\"a\nb\""),
            ("p", ";"),
            ("", "\n\n"),
            ("k", "x"),
            ("k", "<y>"),
            ("", "\n"),
        ]));
        assert_eq!(
            lines,
            [
                "<span class=\"s\">\"a</span>\n",
                "<span class=\"s\">b\"</span><span class=\"p\">;</span>\n",
                "\n",
                "<span class=\"k\">x&lt;y&gt;</span>\n",
            ]
        );
    }

    #[test]
    fn numbers_and_emphasis() {
        let lines = vec!["a\n".to_owned(), "b\n".to_owned()];
        assert_eq!(
            number_and_emphasise(lines, true, 9, &[2]),
            "<span class=\"linenos\"> 9</span>a\n\
             <span class=\"hll\"><span class=\"linenos\">10</span>b\n</span>"
        );
    }
}
