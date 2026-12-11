// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `MathML` elements of docutils' LaTeX converter as Typst math.
//!
//! Elements become Typst's functions (`frac`, `sqrt`, `attach`, `mat`,
//! `cases`, accents), so that grouping never depends on parentheses;
//! tokens are separated by spaces, so that letters stay variables of one
//! letter, and the characters with a meaning in Typst math are escaped.

use super::MathError;
use super::{Id, Result, Tag, Tree};

/// Nesting deeper than this is refused (the writer recurses).
const MAX_DEPTH: usize = 200;

/// The accents of `mover`, by the text of their `mo`, as Typst functions.
const ACCENTS: &[(&str, &str)] = &[
    ("ˆ", "hat"),
    ("^", "hat"),
    ("˜", "tilde"),
    ("~", "tilde"),
    ("¯", "macron"),
    ("˘", "breve"),
    ("˙", "dot"),
    ("¨", "dot.double"),
    ("⃛", "dot.triple"),
    ("ˇ", "caron"),
    ("´", "acute"),
    ("`", "grave"),
    ("˚", "circle"),
    ("→", "arrow"),
    ("←", "arrow.l"),
    ("↔", "arrow.l.r"),
];

/// The matrix delimiters of `mat`.
const DELIMITERS: &[(&str, &str)] = &[
    ("(", "\"(\""),
    ("[", "\"[\""),
    ("{", "\"{\""),
    ("|", "\"|\""),
    ("‖", "\"‖\""),
];

impl Tree {
    /// The children of `root` as Typst math.
    pub(super) fn to_typst(&self, root: Id) -> Result<String> {
        self.children_typst(root, 0)
    }

    fn children_typst(&self, id: Id, depth: usize) -> Result<String> {
        let children = self.el(id).map_or(&[][..], |e| e.children.as_slice());
        let mut parts = Vec::new();
        for &child in children {
            let part = self.typst(child, depth + 1)?;
            if !part.is_empty() {
                parts.push(part);
            }
        }
        Ok(parts.join(" "))
    }

    fn child(&self, id: Id, index: usize) -> Option<Id> {
        self.el(id).and_then(|e| e.children.get(index).copied())
    }

    /// `id` as an argument of a function: never empty.
    fn arg(&self, id: Option<Id>, depth: usize) -> Result<String> {
        let text = match id {
            Some(id) => self.typst(id, depth + 1)?,
            None => String::new(),
        };
        Ok(if text.is_empty() {
            "\"\"".to_owned()
        } else {
            text
        })
    }

    fn mo_text(&self, id: Option<Id>) -> Option<&str> {
        let id = id?;
        (self.tag(id) == Some(Tag::Mo)).then(|| self.text(id).unwrap_or_default())
    }

    #[allow(clippy::too_many_lines)]
    fn typst(&self, id: Id, depth: usize) -> Result<String> {
        if depth > MAX_DEPTH {
            return Err(MathError("Math nested too deeply.".to_owned()));
        }
        let Some(tag) = self.tag(id) else {
            return Ok(String::new());
        };
        let text = self.text(id).unwrap_or_default();
        Ok(match tag {
            Tag::Mi => identifier(text, self.get(id, "mathvariant")),
            Tag::Mn => escape(text),
            Tag::Mo => {
                if text == "\u{2061}" || text == "\u{2062}" {
                    String::new()
                } else if text.chars().count() > 1 && text.chars().all(char::is_alphabetic) {
                    let limits = if self.get(id, "movablelimits") == Some("true") {
                        ", limits: #true"
                    } else {
                        ""
                    };
                    format!("op({}{limits})", string(text))
                } else {
                    escape(text)
                }
            }
            Tag::Mtext => {
                if text.is_empty() {
                    String::new()
                } else {
                    string(text)
                }
            }
            Tag::Mspace => self
                .get(id, "width")
                .and_then(length)
                .map_or_else(String::new, |w| format!("#h({w})")),
            Tag::Math | Tag::Mtd | Tag::Mtr => self.children_typst(id, depth)?,
            Tag::Mrow => self.row(id, depth)?,
            Tag::Mfrac => format!(
                "frac({}, {})",
                self.arg(self.child(id, 0), depth)?,
                self.arg(self.child(id, 1), depth)?
            ),
            Tag::Msqrt => format!("sqrt({})", self.arg_row(id, depth)?),
            Tag::Mroot => format!(
                "root({}, {})",
                self.arg(self.child(id, 1), depth)?,
                self.arg(self.child(id, 0), depth)?
            ),
            Tag::Menclose => format!(
                "#box(stroke: 0.5pt, inset: 2pt, ${}$)",
                self.arg_row(id, depth)?
            ),
            Tag::Mphantom => format!("#hide(${}$)", self.arg_row(id, depth)?),
            Tag::Msub | Tag::Msup => {
                let base = self.child(id, 0);
                let script = self.arg(self.child(id, 1), depth)?;
                // Braces with their label.
                let brace = base.and_then(|b| {
                    let (inner, mark) = (self.child(b, 0), self.mo_text(self.child(b, 1)));
                    match (self.tag(b), mark, tag) {
                        (Some(Tag::Munder), Some("⏟"), Tag::Msub) => Some(("underbrace", inner)),
                        (Some(Tag::Mover), Some("⏞"), Tag::Msup) => Some(("overbrace", inner)),
                        _ => None,
                    }
                });
                if let Some((function, inner)) = brace {
                    format!("{function}({}, {script})", self.arg(inner, depth)?)
                } else {
                    let key = if tag == Tag::Msub { "b" } else { "t" };
                    format!("attach({}, {key}: {script})", self.arg(base, depth)?)
                }
            }
            Tag::Msubsup | Tag::Munderover => format!(
                "attach({}, b: {}, t: {})",
                self.arg(self.child(id, 0), depth)?,
                self.arg(self.child(id, 1), depth)?,
                self.arg(self.child(id, 2), depth)?
            ),
            Tag::Munder | Tag::Mover => self.under_over(id, tag, depth)?,
            Tag::Mtable => self.table(id, None, depth)?,
        })
    }

    /// The content of a row element as one argument.
    fn arg_row(&self, id: Id, depth: usize) -> Result<String> {
        let text = self.children_typst(id, depth)?;
        Ok(if text.is_empty() {
            "\"\"".to_owned()
        } else {
            text
        })
    }

    /// A row: matrices and cases with their delimiters, `\left` and
    /// `\right` as `lr`.
    fn row(&self, id: Id, depth: usize) -> Result<String> {
        let children = self.el(id).map_or(&[][..], |e| e.children.as_slice());
        if self.get(id, "class") == Some("binom")
            && let Some(&fraction) = children.iter().find(|&&c| self.tag(c) == Some(Tag::Mfrac))
        {
            return Ok(format!(
                "binom({}, {})",
                self.arg(self.child(fraction, 0), depth)?,
                self.arg(self.child(fraction, 1), depth)?
            ));
        }
        if let [open, table, rest @ ..] = children
            && self.tag(*table) == Some(Tag::Mtable)
            && rest.len() <= 1
        {
            let open_text = self.mo_text(Some(*open));
            let close_text = rest.first().and_then(|&c| self.mo_text(Some(c)));
            if self.get(*table, "class") == Some("cases") && rest.is_empty() {
                return self.table(*table, Some("cases"), depth);
            }
            if let Some(delim) =
                open_text.and_then(|o| DELIMITERS.iter().find(|(d, _)| *d == o).map(|(_, t)| *t))
                && close_text.is_some()
            {
                return self.table(*table, Some(delim), depth);
            }
        }
        let fenced = children.len() >= 2
            && children.first().is_some_and(|&c| {
                self.tag(c) == Some(Tag::Mo) && self.get(c, "stretchy") != Some("false")
            })
            && children.last().is_some_and(|&c| {
                self.tag(c) == Some(Tag::Mo) && self.get(c, "stretchy") != Some("false")
            })
            && children
                .first()
                .and_then(|&c| self.text(c))
                .is_some_and(|t| matches!(t, "(" | "[" | "{" | "|" | "‖" | "⟨" | "⌊" | "⌈" | ""));
        let inner = self.children_typst(id, depth)?;
        if self.get(id, "class") == Some("boldsymbol") {
            return Ok(format!(
                "bold({})",
                if inner.is_empty() { "\"\"" } else { &inner }
            ));
        }
        if fenced {
            return Ok(format!("lr({inner})"));
        }
        Ok(inner)
    }

    fn under_over(&self, id: Id, tag: Tag, depth: usize) -> Result<String> {
        let base = self.child(id, 0);
        let mark = self.mo_text(self.child(id, 1));
        let accent = self.get(id, "accent") == Some("true");
        if tag == Tag::Mover
            && let Some(mark) = mark
        {
            if accent && let Some((_, function)) = ACCENTS.iter().find(|(m, _)| *m == mark) {
                return Ok(format!("{function}({})", self.arg(base, depth)?));
            }
            match mark {
                "_" | "‾" | "¯" => return Ok(format!("overline({})", self.arg(base, depth)?)),
                "⏞" => return Ok(format!("overbrace({})", self.arg(base, depth)?)),
                _ => {}
            }
        }
        if tag == Tag::Munder
            && let Some(mark) = mark
        {
            match mark {
                "_" | "‾" | "¯" => return Ok(format!("underline({})", self.arg(base, depth)?)),
                "⏟" => return Ok(format!("underbrace({})", self.arg(base, depth)?)),
                _ => {}
            }
        }
        let key = if tag == Tag::Munder { "b" } else { "t" };
        Ok(format!(
            "attach(limits({}), {key}: {})",
            self.arg(base, depth)?,
            self.arg(self.child(id, 1), depth)?
        ))
    }

    /// A table: a matrix with `delim`, cases, or aligned rows.
    fn table(&self, id: Id, kind: Option<&str>, depth: usize) -> Result<String> {
        let rows = self.el(id).map_or(&[][..], |e| e.children.as_slice());
        let mut lines = Vec::new();
        for &row in rows {
            let cells = self.el(row).map_or(&[][..], |e| e.children.as_slice());
            let mut parts = Vec::new();
            for &cell in cells {
                parts.push(self.children_typst(cell, depth + 1)?);
            }
            lines.push(parts);
        }
        Ok(match kind {
            Some("cases") => {
                let rows: Vec<String> = lines.iter().map(|cells| cells.join(" & ")).collect();
                format!("cases({})", rows.join(", "))
            }
            Some(delim) => {
                let rows: Vec<String> = lines
                    .iter()
                    .map(|cells| {
                        cells
                            .iter()
                            .map(|c| {
                                if c.is_empty() {
                                    "\"\"".to_owned()
                                } else {
                                    c.clone()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect();
                format!("mat(delim: {delim}, {})", rows.join("; "))
            }
            None if self.get(id, "class") == Some("ams-align") || lines.len() > 1 => {
                // Aligned rows.
                let rows: Vec<String> = lines.iter().map(|cells| cells.join(" & ")).collect();
                rows.join(" \\ ")
            }
            None => {
                let rows: Vec<String> = lines
                    .iter()
                    .map(|cells| {
                        cells
                            .iter()
                            .map(|c| {
                                if c.is_empty() {
                                    "\"\"".to_owned()
                                } else {
                                    c.clone()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect();
                format!("mat(delim: #none, {})", rows.join("; "))
            }
        })
    }
}

/// A Typst length for a `MathML` width such as `0.1667em`.
fn length(width: &str) -> Option<String> {
    let width = width.trim();
    let split = width
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(width.len());
    let (number, unit) = width.split_at(split);
    let number: f64 = number.parse().ok()?;
    let (number, unit) = match unit {
        "em" | "pt" | "mm" | "cm" | "in" => (number, unit),
        "ex" => (number / 2.0, "em"),
        "mu" => (number / 18.0, "em"),
        "" | "px" => (number * 0.75, "pt"),
        _ => return None,
    };
    let number = format!("{number:.4}");
    Some(format!(
        "{}{unit}",
        number.trim_end_matches('0').trim_end_matches('.')
    ))
}

/// An identifier: a letter, or a name in upright type.
fn identifier(text: &str, variant: Option<&str>) -> String {
    if text.is_empty() {
        return String::new();
    }
    let single = text.chars().count() == 1;
    let base = if single { escape(text) } else { string(text) };
    match variant {
        Some("normal") if !single => format!("op({})", string(text)),
        Some("normal") => format!("upright({base})"),
        Some("bold") => format!("bold(upright({base}))"),
        Some("italic") => format!("italic({base})"),
        Some("bold-italic") => format!("bold({base})"),
        Some("double-struck") => format!("bb({base})"),
        Some("script") => format!("cal({base})"),
        Some("fraktur") => format!("frak({base})"),
        Some("sans-serif") => format!("sans({base})"),
        Some("monospace") => format!("mono({base})"),
        _ if !single => format!("op({})", string(text)),
        _ => base,
    }
}

/// `text` with the characters Typst math gives a meaning escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if crate::typst::is_newline(c) {
            out.push(' ');
            continue;
        }
        if matches!(
            c,
            '\\' | '/'
                | '^'
                | '_'
                | '&'
                | '#'
                | '$'
                | '"'
                | ','
                | ';'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '~'
                | '@'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` as a string in math (upright text).
fn string(text: &str) -> String {
    crate::typst::string(text)
}

#[cfg(test)]
mod tests {
    use super::super::tex2typst;

    fn typst(tex: &str) -> String {
        tex2typst(tex, false).unwrap()
    }

    #[test]
    fn converts() {
        let cases = [
            (r"\frac{a}{b}", "frac(a, b)"),
            (r"x^2_i", "attach(x, b: i, t: 2)"),
            (r"\sqrt[3]{x+1}", "root(3, x + 1)"),
            (
                r"\sum_{i=1}^n x_i",
                "attach(∑, b: i = 1, t: n) attach(x, b: i)",
            ),
            (r"\hat{x} \overline{ab}", "hat(x) overline(a b)"),
            (
                r"\sin x \operatorname{rank} A",
                "op(\"sin\") x op(\"rank\") A",
            ),
            (r"\left( \frac{a}{b} \right)", "lr(\\( frac(a, b) \\))"),
            (
                r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
                "mat(delim: \"(\", a, b; c, d)",
            ),
            (
                r"\begin{cases} 1 & x>0 \\ 0 & \text{else}\end{cases}",
                "cases(1 & x > 0, 0 & \"else\")",
            ),
            (
                r"\lim_{x\to 0} f",
                "attach(limits(op(\"lim\", limits: #true)), b: x → 0) f",
            ),
            (r"\underbrace{x}_{n}", "underbrace(x, n)"),
            (r"\text{a, b} f(x) a, b", "\"a, b\" f \\( x \\) a \\, b"),
            (r"\binom{n}{k} x\,dx", "binom(n, k) x #h(0.1667em) d x"),
        ];
        for (tex, expected) in cases {
            assert_eq!(typst(tex), expected, "{tex}");
        }
    }

    #[test]
    fn aligns_rows_of_displays() {
        assert_eq!(
            super::super::tex2typst(r"a &= b \\ c &= d", true).unwrap(),
            "a & = b \\ c & = d"
        );
    }
}
