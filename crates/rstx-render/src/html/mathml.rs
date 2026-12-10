// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2005 Jens Jørgen Mortensen
// SPDX-FileCopyrightText: 2010-2025 Günter Milde
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! LaTeX math to presentation `MathML`: a port of docutils'
//! `utils/math/latex2mathml.py` and of the elements of
//! `utils/math/mathml_elements.py` that it uses (both under the 2-Clause
//! BSD license).
//!
//! The converter reads the LaTeX from left to right and appends elements
//! to an "insertion point", which moves into new elements and back out of
//! them as they fill up (an element knows how many children it takes) or
//! as groups close. The elements live in an arena; the output is
//! `ElementTree`'s, indented by two spaces as `ElementTree.indent` does.
//!
//! Where docutils fails with a Python exception other than its `MathError`
//! (such as `&` outside a matrix), the port reports a [`MathError`] too.
//! Arguments that are parsed on their own (`\text{$...$}`, `\sqrt[...]`)
//! nest at most [`MAX_DEPTH`] deep, and elements at most
//! [`MAX_TREE_DEPTH`], which docutils does not limit.

use super::math_tables::{
    ALPHABETS, FUNCTIONS, LETTERS, NEGATED, OPERATORS, ORDINARY, STRETCHABLES,
};
use rstx_core::__private::{is_py_alpha, is_py_digit};

mod typst;

/// Why LaTeX could not be converted (docutils' `MathError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MathError(pub(crate) String);

type Result<T> = std::result::Result<T, MathError>;

fn error<T>(message: impl Into<String>) -> Result<T> {
    Err(MathError(message.into()))
}

/// The most nested parses of arguments.
pub(crate) const MAX_DEPTH: usize = 32;

/// The deepest element. docutils has no limit, but its output indents each
/// line by its depth, so that without one it would grow with the square of
/// the input (`{{{{...`).
pub(crate) const MAX_TREE_DEPTH: usize = 64;

/// The value in a table sorted by key.
fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    let i = table.binary_search_by(|&(k, _)| k.cmp(key)).ok()?;
    table.get(i).map(|&(_, v)| v)
}

/// Capital Greek letters, upright in TeX (`greek_capitals`).
const GREEK_CAPITALS: &[&str] = &[
    "Delta", "Gamma", "Lambda", "Omega", "Phi", "Pi", "Psi", "Sigma", "Theta", "Upsilon", "Xi",
];

/// `modulo_functions`: binary, named, parentheses, padding.
fn modulo_function(name: &str) -> Option<(bool, bool, bool, &'static str)> {
    Some(match name {
        "bmod" => (true, true, false, "0.278em"),
        "pmod" => (false, true, true, "0.444em"),
        "mod" => (false, true, false, "0.667em"),
        "pod" => (false, false, true, "0.444em"),
        _ => return None,
    })
}

/// `math_alphabets`: whether `name` is a font command.
fn is_math_alphabet(name: &str) -> bool {
    matches!(
        name,
        "mathbb"
            | "mathbf"
            | "mathbfit"
            | "mathcal"
            | "mathfrak"
            | "mathit"
            | "mathrm"
            | "mathscr"
            | "mathsf"
            | "mathbfsfit"
            | "mathsfbfit"
            | "mathsfit"
            | "mathtt"
    )
}

/// `thick_operators`.
fn thick_operator(name: &str) -> Option<&'static str> {
    match name {
        "thicksim" => Some("\u{223C}"),
        "thickapprox" => Some("\u{2248}"),
        _ => None,
    }
}

/// `small_operators`.
fn small_operator(name: &str) -> Option<&'static str> {
    Some(match name {
        "shortmid" => "\u{2223}",
        "shortparallel" => "\u{2225}",
        "nshortmid" => "\u{2224}",
        "nshortparallel" => "\u{2226}",
        "smallfrown" => "\u{2322}",
        "smallsmile" => "\u{2323}",
        "smallint" => "\u{222b}",
        _ => return None,
    })
}

/// `movablelimits`: operators and functions with limits above and below.
const MOVABLE_LIMITS: &[&str] = &[
    "bigcap",
    "bigcup",
    "bigodot",
    "bigoplus",
    "bigotimes",
    "bigsqcup",
    "biguplus",
    "bigvee",
    "bigwedge",
    "coprod",
    "intop",
    "ointop",
    "prod",
    "sum",
    "lim",
    "max",
    "min",
    "sup",
    "inf",
];

/// `spaces`: horizontal space.
fn space(name: &str) -> Option<&'static str> {
    Some(match name {
        "qquad" => "2em",
        "quad" => "1em",
        "thickspace" | ";" => "0.2778em",
        " " | "\n" => "0.25em",
        "medspace" | ":" => "0.2222em",
        "thinspace" | "," => "0.1667em",
        "negthinspace" | "!" => "-0.1667em",
        "negmedspace" => "-0.2222em",
        "negthickspace" => "-0.2778em",
        _ => return None,
    })
}

/// `accents`.
fn accent(name: &str) -> Option<&'static str> {
    Some(match name {
        "acute" => "´",
        "bar" => "ˉ",
        "breve" => "˘",
        "check" => "ˇ",
        "dot" => "˙",
        "ddot" => "¨",
        "dddot" => "˙˙˙",
        "ddddot" => "˙˙˙˙",
        "grave" => "`",
        "hat" => "ˆ",
        "mathring" => "˚",
        "tilde" => "~",
        "vec" => "→",
        _ => return None,
    })
}

/// `over`: the character over the argument.
fn over(name: &str) -> Option<&'static str> {
    Some(match name {
        "overbrace" => "\u{23DE}",
        "overleftarrow" => "\u{2190}",
        "overleftrightarrow" => "\u{2194}",
        "overline" => "_",
        "overrightarrow" => "\u{2192}",
        "widehat" => "^",
        "widetilde" => "~",
        _ => return None,
    })
}

/// `under`: the character under the argument.
fn under(name: &str) -> Option<&'static str> {
    Some(match name {
        "underbrace" => "\u{23DF}",
        "underleftarrow" => "\u{2190}",
        "underleftrightarrow" => "\u{2194}",
        "underline" => "_",
        "underrightarrow" => "\u{2192}",
        _ => return None,
    })
}

/// `anomalous_chars`: characters with a preferred form in math.
fn anomalous(c: char) -> Option<&'static str> {
    match c {
        '-' => Some("\u{2212}"),
        ':' => Some("\u{2236}"),
        '~' => Some("\u{a0}"),
        _ => None,
    }
}

/// `matrices`: the fences of matrix environments.
fn matrix(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "matrix" | "smallmatrix" | "aligned" => ("", ""),
        "pmatrix" => ("(", ")"),
        "bmatrix" => ("[", "]"),
        "Bmatrix" => ("{", "}"),
        "vmatrix" => ("|", "|"),
        "Vmatrix" => ("\u{2016}", "\u{2016}"),
        "cases" => ("{", ""),
        _ => return None,
    })
}

/// `layout_styles`: `displaystyle` and `scriptlevel`.
fn layout_style(name: &str) -> Option<[(&'static str, &'static str); 2]> {
    let (display, level) = match name {
        "displaystyle" => ("true", "0"),
        "textstyle" => ("false", "0"),
        "scriptstyle" => ("false", "1"),
        "scriptscriptstyle" => ("false", "2"),
        _ => return None,
    };
    Some([("displaystyle", display), ("scriptlevel", level)])
}

/// `fractions`: the attributes of `mfrac`.
fn fraction(name: &str) -> Option<Vec<(&'static str, String)>> {
    let attrs: &[(&str, &str)] = match name {
        "frac" => &[],
        "cfrac" => &[
            ("displaystyle", "true"),
            ("scriptlevel", "0"),
            ("class", "cfrac"),
        ],
        "dfrac" => &[("displaystyle", "true"), ("scriptlevel", "0")],
        "tfrac" => &[("displaystyle", "false"), ("scriptlevel", "0")],
        "binom" => &[("linethickness", "0")],
        "dbinom" => &[
            ("displaystyle", "true"),
            ("scriptlevel", "0"),
            ("linethickness", "0"),
        ],
        "tbinom" => &[
            ("displaystyle", "false"),
            ("scriptlevel", "0"),
            ("linethickness", "0"),
        ],
        _ => return None,
    };
    Some(attrs.iter().map(|&(k, v)| (k, v.to_owned())).collect())
}

/// `bigdelimiters` with `delimiter_sizes`: the size of a delimiter.
fn big_delimiter(name: &str) -> Option<&'static str> {
    Some(match name {
        "left" | "right" => "",
        "bigl" | "bigr" => "1.2em",
        "Bigl" | "Bigr" => "1.623em",
        "biggl" | "biggr" => "2.047em",
        "Biggl" | "Biggr" => "2.470em",
        _ => return None,
    })
}

/// `MathML` elements (the classes of `mathml_elements` that the converter
/// uses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tag {
    Math,
    Mtext,
    Mi,
    Mn,
    Mo,
    Mspace,
    Mrow,
    Mfrac,
    Msqrt,
    Mroot,
    Menclose,
    Mphantom,
    Msub,
    Msup,
    Msubsup,
    Munder,
    Mover,
    Munderover,
    Mtable,
    Mtr,
    Mtd,
}

impl Tag {
    fn name(self) -> &'static str {
        match self {
            Tag::Math => "math",
            Tag::Mtext => "mtext",
            Tag::Mi => "mi",
            Tag::Mn => "mn",
            Tag::Mo => "mo",
            Tag::Mspace => "mspace",
            Tag::Mrow => "mrow",
            Tag::Mfrac => "mfrac",
            Tag::Msqrt => "msqrt",
            Tag::Mroot => "mroot",
            Tag::Menclose => "menclose",
            Tag::Mphantom => "mphantom",
            Tag::Msub => "msub",
            Tag::Msup => "msup",
            Tag::Msubsup => "msubsup",
            Tag::Munder => "munder",
            Tag::Mover => "mover",
            Tag::Munderover => "munderover",
            Tag::Mtable => "mtable",
            Tag::Mtr => "mtr",
            Tag::Mtd => "mtd",
        }
    }

    /// The class attribute `nchildren`.
    fn nchildren(self) -> Option<usize> {
        match self {
            Tag::Mtext | Tag::Mi | Tag::Mn | Tag::Mo | Tag::Mspace => Some(0),
            Tag::Msqrt | Tag::Menclose | Tag::Mphantom => Some(1),
            Tag::Mfrac | Tag::Mroot | Tag::Msub | Tag::Msup | Tag::Munder | Tag::Mover => Some(2),
            Tag::Msubsup | Tag::Munderover => Some(3),
            Tag::Math | Tag::Mrow | Tag::Mtable | Tag::Mtr | Tag::Mtd => None,
        }
    }

    /// A `MathRow`: content treated as one row.
    fn is_row(self) -> bool {
        matches!(
            self,
            Tag::Math
                | Tag::Mrow
                | Tag::Msqrt
                | Tag::Menclose
                | Tag::Mphantom
                | Tag::Mtr
                | Tag::Mtd
        )
    }

    /// A `MathSchema`: children in a fixed order.
    fn is_schema(self) -> bool {
        matches!(
            self,
            Tag::Mfrac
                | Tag::Mroot
                | Tag::Msub
                | Tag::Msup
                | Tag::Msubsup
                | Tag::Munder
                | Tag::Mover
                | Tag::Munderover
        )
    }
}

type Id = usize;

/// An element.
#[derive(Debug, Clone)]
struct El {
    tag: Tag,
    attrs: Vec<(String, String)>,
    /// The text of a token element.
    text: Option<String>,
    children: Vec<Id>,
    parent: Option<Id>,
    /// How many children the element takes (`None`: any number).
    nchildren: Option<usize>,
    /// The last two children are in reversed order until the element is
    /// full (`MathSchema.switch`).
    switch: bool,
}

/// The elements.
#[derive(Debug, Default)]
struct Tree {
    els: Vec<El>,
}

/// The element of a token (`MathToken`) with `text`.
fn token(tag: Tag, text: &str) -> (Tag, Option<String>) {
    (tag, Some(text.to_owned()))
}

impl Tree {
    fn el(&self, id: Id) -> Option<&El> {
        self.els.get(id)
    }

    fn el_mut(&mut self, id: Id) -> Result<&mut El> {
        match self.els.get_mut(id) {
            Some(el) => Ok(el),
            None => error("Internal error: no such element."),
        }
    }

    /// A new element without children.
    fn element(&mut self, tag: Tag, text: Option<String>, attrs: &[(&str, &str)]) -> Id {
        self.els.push(El {
            tag,
            attrs: attrs
                .iter()
                .map(|&(k, v)| (k.to_ascii_lowercase(), v.to_owned()))
                .collect(),
            text,
            children: Vec::new(),
            parent: None,
            nchildren: tag.nchildren(),
            switch: false,
        });
        self.els.len() - 1
    }

    /// A new element with `children` appended (`MathElement.__init__`).
    fn with(&mut self, tag: Tag, attrs: &[(&str, &str)], children: &[Id]) -> Result<Id> {
        let id = self.element(tag, None, attrs);
        for &child in children {
            self.append(id, child)?;
        }
        Ok(id)
    }

    /// A token element.
    fn token(&mut self, (tag, text): (Tag, Option<String>), attrs: &[(&str, &str)]) -> Id {
        self.element(tag, text, attrs)
    }

    fn tag(&self, id: Id) -> Option<Tag> {
        self.el(id).map(|e| e.tag)
    }

    fn len(&self, id: Id) -> usize {
        self.el(id).map_or(0, |e| e.children.len())
    }

    fn get(&self, id: Id, key: &str) -> Option<&str> {
        let el = self.el(id)?;
        el.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn set(&mut self, id: Id, key: &str, value: &str) -> Result<()> {
        let el = self.el_mut(id)?;
        match el.attrs.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => value.clone_into(v),
            None => el.attrs.push((key.to_owned(), value.to_owned())),
        }
        Ok(())
    }

    fn text(&self, id: Id) -> Option<&str> {
        self.el(id).and_then(|e| e.text.as_deref())
    }

    fn is_full(&self, id: Id) -> bool {
        self.el(id)
            .is_some_and(|e| e.nchildren.is_some_and(|n| e.children.len() >= n))
    }

    /// `close()`: marks the element full and returns the first ancestor
    /// that is not full; an `mrow` with one child gives way to it.
    fn close(&mut self, id: Id) -> Result<Option<Id>> {
        let parent = self.el(id).and_then(|e| e.parent);
        if self.tag(id) == Some(Tag::Mrow)
            && let Some(parent) = parent
            && self.len(id) == 1
        {
            let child = self.el(id).and_then(|e| e.children.first().copied());
            let index = self
                .el(parent)
                .and_then(|p| p.children.iter().position(|&c| c == id));
            let (Some(child), Some(index)) = (child, index) else {
                return Ok(None);
            };
            if let Some(slot) = self.el_mut(parent)?.children.get_mut(index) {
                *slot = child;
            }
            self.el_mut(child)?.parent = Some(parent);
            self.transfer_attributes(id, child)?;
        }
        let len = self.len(id);
        self.el_mut(id)?.nchildren = Some(len);
        let mut ancestor = parent;
        while let Some(a) = ancestor
            && self.is_full(a)
        {
            ancestor = self.el(a).and_then(|e| e.parent);
        }
        Ok(ancestor)
    }

    /// `mrow.transfer_attributes`: class and style are joined with those
    /// of `other`, the others replace them.
    fn transfer_attributes(&mut self, from: Id, to: Id) -> Result<()> {
        let attrs = self.el(from).map(|e| e.attrs.clone()).unwrap_or_default();
        for (key, mut value) in attrs {
            let delimiter = match key.as_str() {
                "class" => Some(" "),
                "style" => Some("; "),
                _ => None,
            };
            if let Some(delimiter) = delimiter
                && !value.is_empty()
                && let Some(existing) = self.get(to, &key).filter(|v| !v.is_empty())
            {
                let trimmed = existing.trim_end_matches(|c| delimiter.contains(c));
                value = format!("{trimmed}{delimiter}{value}");
            }
            self.set(to, &key, &value)?;
        }
        Ok(())
    }

    /// `append()`: appends `child` and returns the new insertion point.
    fn append(&mut self, id: Id, child: Id) -> Result<Option<Id>> {
        if self.is_full(id) {
            let name = self.tag(id).map_or("?", Tag::name);
            return match self.el(id).and_then(|e| e.nchildren) {
                Some(0) | None => error(format!("Element \"{name}\" does not take children.")),
                Some(n) => error(format!("Element \"{name}\" takes only {n} children.")),
            };
        }
        let mut depth = 0;
        let mut ancestor = Some(id);
        while let Some(a) = ancestor {
            depth += 1;
            if depth > MAX_TREE_DEPTH {
                return error("Math nested too deeply.");
            }
            ancestor = self.el(a).and_then(|e| e.parent);
        }
        self.el_mut(id)?.children.push(child);
        self.el_mut(child)?.parent = Some(id);
        let current = if self.is_full(id) {
            self.close(id)?
        } else {
            Some(id)
        };
        // `MathSchema.append`: put switched children in order.
        if self.tag(id).is_some_and(Tag::is_schema)
            && self.el(id).is_some_and(|e| e.switch)
            && self.is_full(id)
        {
            let el = self.el_mut(id)?;
            let n = el.children.len();
            if n >= 2 {
                el.children.swap(n - 1, n - 2);
            }
            el.switch = false;
        }
        Ok(current)
    }

    /// Removes and returns the last child.
    fn pop(&mut self, id: Id) -> Result<Id> {
        match self.el_mut(id)?.children.pop() {
            Some(child) => Ok(child),
            None => error("Script or limit without a base."),
        }
    }

    /// `in_block()`: whether the element or an ancestor is displayed.
    fn in_block(&self, id: Id) -> bool {
        let mut current = Some(id);
        while let Some(id) = current {
            if let Some(display) = self.get(id, "display") {
                return display == "block";
            }
            current = self.el(id).and_then(|e| e.parent);
        }
        false
    }

    /// The element and its descendants in document order (`iter()`).
    fn descendants(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            out.push(id);
            if let Some(el) = self.el(id) {
                stack.extend(el.children.iter().rev());
            }
        }
        out
    }

    /// The XML of the element, indented as by `ElementTree.indent` and
    /// written by `tostring` without short empty elements, with the
    /// function application character as `&ApplyFunction;`.
    fn to_xml(&self, root: Id) -> String {
        enum Step {
            Open(Id, usize),
            Close(Id, Option<String>),
        }
        let mut out = String::new();
        let mut stack = vec![Step::Close(root, None), Step::Open(root, 0)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Open(id, level) => {
                    let Some(el) = self.el(id) else {
                        continue;
                    };
                    out.push('<');
                    out.push_str(el.tag.name());
                    for (key, value) in &el.attrs {
                        out.push(' ');
                        out.push_str(key);
                        out.push_str("=\"");
                        escape_attribute(&mut out, value);
                        out.push('"');
                    }
                    out.push('>');
                    if el.children.is_empty() {
                        if let Some(text) = &el.text {
                            escape_text(&mut out, text);
                        }
                        continue;
                    }
                    let inner = format!("\n{}", "  ".repeat(level + 1));
                    let outer = format!("\n{}", "  ".repeat(level));
                    out.push_str(&inner);
                    let last = el.children.len() - 1;
                    for (i, &child) in el.children.iter().enumerate().rev() {
                        let tail = if i == last { &outer } else { &inner };
                        stack.push(Step::Close(child, Some(tail.clone())));
                        stack.push(Step::Open(child, level + 1));
                    }
                }
                Step::Close(id, tail) => {
                    out.push_str("</");
                    out.push_str(self.tag(id).map_or("", Tag::name));
                    out.push('>');
                    if let Some(tail) = tail {
                        out.push_str(&tail);
                    }
                }
            }
        }
        out.replace('\u{2061}', "&ApplyFunction;")
    }
}

/// `ElementTree`'s escaping of text.
fn escape_text(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

/// `ElementTree`'s escaping of attribute values.
fn escape_attribute(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#09;"),
            _ => out.push(c),
        }
    }
}

/// Python's `str.isspace()` for one character.
fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// The first character of `s` and the rest.
fn split_first(s: &str) -> (&str, &str) {
    let len = s.chars().next().map_or(0, char::len_utf8);
    (
        s.get(..len).unwrap_or_default(),
        s.get(len..).unwrap_or_default(),
    )
}

/// `tex_cmdname`: a command name (letters, then spaces and newlines are
/// skipped) or one character, and the rest.
fn tex_cmdname(s: &str) -> (&str, &str) {
    let letters = s.bytes().take_while(u8::is_ascii_alphabetic).count();
    if letters > 0 {
        let rest = s.get(letters..).unwrap_or_default();
        return (
            s.get(..letters).unwrap_or_default(),
            rest.trim_start_matches([' ', '\n']),
        );
    }
    split_first(s)
}

/// `tex_number`: a number (digits with `.` and `,` inside) and the rest.
fn tex_number(s: &str) -> (&str, &str) {
    let run = s
        .bytes()
        .take_while(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
        .count();
    let run = s.get(..run).unwrap_or_default();
    // The number ends with a digit.
    let len = run.trim_end_matches(['.', ',']).len();
    if len == 0 {
        return ("", s);
    }
    (
        s.get(..len).unwrap_or_default(),
        s.get(len..).unwrap_or_default(),
    )
}

/// `tex_token`: a command with the whitespace after it, an escaped
/// character, or one character; and the rest.
fn tex_token(s: &str) -> (&str, &str) {
    if let Some(after) = s.strip_prefix('\\') {
        let letters = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        if letters > 0 {
            let rest = after.get(letters..).unwrap_or_default();
            return (
                s.get(..=letters).unwrap_or_default(),
                rest.trim_start_matches(is_py_space),
            );
        }
        let (c, rest) = split_first(after);
        if !c.is_empty() {
            return (s.get(..1 + c.len()).unwrap_or_default(), rest);
        }
    }
    split_first(s)
}

/// `tex_group`: the content of the group that starts `s`, or its first
/// character; and the rest.
fn tex_group(s: &str) -> Result<(&str, &str)> {
    if !s.starts_with('{') {
        return Ok(split_first(s));
    }
    let mut level = 0usize;
    let mut escape = false;
    for (i, c) in s.char_indices() {
        if escape {
            escape = false;
        } else if c == '\\' {
            escape = true;
        } else if c == '{' {
            level += 1;
        } else if c == '}' {
            level = level.saturating_sub(1);
        }
        if level == 0 {
            let end = i + c.len_utf8();
            return Ok((
                s.get(1..end - 1).unwrap_or_default(),
                s.get(end..).unwrap_or_default(),
            ));
        }
    }
    error("Group without closing bracket!")
}

/// `tex_token_or_group`.
fn tex_token_or_group(s: &str) -> Result<(&str, &str)> {
    let (token, rest) = tex_token(s);
    if token == "{" {
        return tex_group(s);
    }
    Ok((token, rest))
}

/// `tex_optarg`: the content of an optional argument (`[...]`, after
/// whitespace) and the rest; nothing if there is none.
fn tex_optarg(s: &str) -> Result<(&str, &str)> {
    let trimmed = s.trim_start_matches(is_py_space);
    let found = trimmed.strip_prefix('[').and_then(|inner| {
        // `(\\]|[^\[\]])*\]`, greedy: an escaped `]` is content unless
        // the argument ends nowhere else.
        let bytes = inner.as_bytes();
        let mut last_escaped = None;
        let mut i = 0;
        while let Some(&b) = bytes.get(i) {
            match b {
                b'[' => break,
                b']' => return Some(i),
                b'\\' if bytes.get(i + 1) == Some(&b']') => {
                    last_escaped = Some(i + 1);
                    i += 2;
                }
                _ => i += 1,
            }
        }
        last_escaped
    });
    match found {
        Some(end) => {
            let inner = trimmed.get(1..).unwrap_or_default();
            Ok((
                inner.get(..end).unwrap_or_default(),
                inner.get(end + 1..).unwrap_or_default(),
            ))
        }
        None if s.starts_with('[') => {
            error(format!("Could not extract optional argument from \"{s}\"!"))
        }
        None => Ok(("", s)),
    }
}

/// `toplevel_code`: the code without environments.
fn toplevel_code(code: &str) -> String {
    code.split("\\begin{")
        .map(|chunk| chunk.rsplit("\\end{").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\\begin{")
}

/// Python's `str()` of a float.
fn py_float(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0" } else { "0.0" }.to_owned();
    }
    // The shortest digits that round-trip, as Python's repr finds them.
    let scientific = format!("{x:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if (-4..16).contains(&exponent) {
        let mut s = format!("{x}");
        if !s.contains('.') {
            s.push_str(".0");
        }
        return s;
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.unsigned_abs())
}

/// Python's `float()` of a string.
fn py_parse_float(s: &str) -> Option<f64> {
    let s = s.trim_matches(is_py_space);
    // Underscores may separate digits.
    let bytes = s.as_bytes();
    let mut clean = String::with_capacity(s.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'_' {
            let digit =
                |j: Option<usize>| j.and_then(|j| bytes.get(j)).is_some_and(u8::is_ascii_digit);
            if !digit(i.checked_sub(1)) || !digit(Some(i + 1)) {
                return None;
            }
            continue;
        }
        clean.push(char::from(b));
    }
    if !s.is_ascii() {
        return None;
    }
    let lower = clean.to_ascii_lowercase();
    let unsigned = lower.trim_start_matches(['+', '-']);
    if unsigned.starts_with("inf") || unsigned.starts_with("nan") {
        return match unsigned {
            "inf" | "infinity" | "nan" => clean.parse().ok(),
            _ => None,
        };
    }
    clean.parse().ok()
}

/// The converter: the elements and how deep arguments nest.
struct Converter {
    tree: Tree,
    depth: usize,
}

/// The insertion point after a step: `None` if no element takes more.
type Point = Option<Id>;

/// What a command did: the new insertion point and the rest of the input.
type Step<'s> = (Point, &'s str);

/// The insertion point, or the error for its absence (docutils fails with
/// an `AttributeError`).
fn point(node: Point) -> Result<Id> {
    match node {
        Some(id) => Ok(id),
        None => error("No insertion point. Unbalanced braces or environments?"),
    }
}

impl Converter {
    /// `parse_latex_math`: appends the `MathML` of `source` to `root`.
    fn parse(&mut self, root: Id, source: &str) -> Result<Id> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return error("Arguments nested too deeply.");
        }
        let result = self.parse_inner(root, source);
        self.depth -= 1;
        result
    }

    fn parse_inner(&mut self, root: Id, source: &str) -> Result<Id> {
        let mut string = source;
        let mut node = root;
        while let Some(c) = string.chars().next() {
            string = string.get(c.len_utf8()..).unwrap_or_default();
            let next = match c {
                ' ' | '\n' => continue,
                '\\' => {
                    let (name, rest) = tex_cmdname(string);
                    let (next, rest) = self.command(name, node, rest)?;
                    string = rest;
                    next
                }
                '_' | '^' => Some(self.script_or_limit(node, c, "")?),
                '{' => {
                    let tag = self.tree.tag(node);
                    let one = self.tree.el(node).and_then(|e| e.nchildren) == Some(1);
                    if tag.is_some_and(Tag::is_row) && one {
                        self.tree.el_mut(node)?.nchildren = None;
                        Some(node)
                    } else {
                        let row = self.tree.element(Tag::Mrow, None, &[]);
                        self.tree.append(node, row)?;
                        Some(row)
                    }
                }
                '}' => self.tree.close(node)?,
                '&' => {
                    let cell = self.tree.element(Tag::Mtd, None, &[]);
                    let row = point(self.tree.close(node)?)?;
                    self.tree.append(row, cell)?;
                    Some(cell)
                }
                _ if is_py_alpha(c) => {
                    let mi = self.tree.token(token(Tag::Mi, &c.to_string()), &[]);
                    self.tree.append(node, mi)?
                }
                _ if is_py_digit(c) => {
                    let (number, rest) = tex_number(string);
                    string = rest;
                    let mn = self
                        .tree
                        .token(token(Tag::Mn, &format!("{c}{number}")), &[]);
                    self.tree.append(node, mn)?
                }
                _ if anomalous(c).is_some() => {
                    let mut attrs: Vec<(&str, &str)> = Vec::new();
                    if c == '-'
                        && let Some(&previous) = self.tree.el(node).and_then(|e| e.children.last())
                    {
                        let text = self.tree.text(previous).unwrap_or_default();
                        if (!text.is_empty() && "([=".contains(text))
                            || self.tree.get(previous, "class") == Some("mathopen")
                        {
                            attrs.push(("form", "prefix"));
                        }
                    }
                    let mo = self
                        .tree
                        .token(token(Tag::Mo, anomalous(c).unwrap_or_default()), &attrs);
                    self.tree.append(node, mo)?
                }
                '/' | '(' | ')' | '[' | ']' | '|' => {
                    let mo = self
                        .tree
                        .token(token(Tag::Mo, &c.to_string()), &[("stretchy", "false")]);
                    self.tree.append(node, mo)?
                }
                '+' | '*' | '=' | '<' | '>' | ',' | '.' | '!' | '?' | '`' | '\'' | ';' | '@' => {
                    let mo = self.tree.token(token(Tag::Mo, &c.to_string()), &[]);
                    self.tree.append(node, mo)?
                }
                _ => return error(format!("Unsupported character: \"{c}\"!")),
            };
            match next {
                Some(next) => node = next,
                None if string.is_empty() => return Ok(root),
                None => {
                    let done = source
                        .get(..source.len() - string.len())
                        .unwrap_or_default();
                    return error(format!(
                        "No insertion point for \"{string}\". Unbalanced braces in \"{done}\"?"
                    ));
                }
            }
        }
        let el = self.tree.el(node);
        if el.is_some_and(|e| e.nchildren.is_some_and(|n| n > 0 && e.children.len() < n)) {
            return error("Last node missing children. Source incomplete?");
        }
        Ok(root)
    }

    /// Appends a token `(tag, text)` with `attrs` to `node`.
    fn push(
        &mut self,
        node: Id,
        token: (Tag, Option<String>),
        attrs: &[(&str, &str)],
    ) -> Result<Point> {
        let id = self.tree.token(token, attrs);
        self.tree.append(node, id)
    }

    /// `handle_cmd`: the command `name`, followed by `string`.
    #[allow(clippy::too_many_lines)] // as long as docutils' function
    fn command<'s>(&mut self, name: &str, node: Id, string: &'s str) -> Result<Step<'s>> {
        if let Some(letter) = lookup(LETTERS, name) {
            let attrs: &[(&str, &str)] = if GREEK_CAPITALS.contains(&name) {
                &[("class", "capital-greek")]
            } else {
                &[]
            };
            return Ok((self.push(node, token(Tag::Mi, letter), attrs)?, string));
        }
        if let Some(symbol) = lookup(ORDINARY, name) {
            return Ok((self.push(node, token(Tag::Mi, symbol), &[])?, string));
        }
        let function = lookup(FUNCTIONS, name);
        if function.is_some() || name == "operatorname" {
            let mut string = string;
            let mut new = if let Some(text) = function {
                self.tree.token(token(Tag::Mi, text), &[])
            } else {
                let (arg, rest) = tex_token_or_group(string)?;
                string = rest;
                self.tree
                    .token(token(Tag::Mi, arg), &[("mathvariant", "normal")])
            };
            new = match name {
                "varliminf" => {
                    let mo = self.tree.token(token(Tag::Mo, "_"), &[]);
                    self.tree.with(Tag::Munder, &[], &[new, mo])?
                }
                "varlimsup" => {
                    let mo = self.tree.token(token(Tag::Mo, "¯"), &[]);
                    self.tree
                        .with(Tag::Mover, &[("accent", "false")], &[new, mo])?
                }
                "varprojlim" => {
                    let mo = self.tree.token(token(Tag::Mo, "\u{2190}"), &[]);
                    self.tree.with(Tag::Munder, &[], &[new, mo])?
                }
                "varinjlim" => {
                    let mo = self.tree.token(token(Tag::Mo, "\u{2192}"), &[]);
                    self.tree.with(Tag::Munder, &[], &[new, mo])?
                }
                _ => new,
            };
            let mut next = self.tree.append(node, new)?;
            if !string.is_empty() && !string.starts_with(['^', '_']) {
                next = self.push(point(next)?, token(Tag::Mo, "\u{2061}"), &[])?;
            }
            return Ok((next, string));
        }
        if let Some((binary, named, parentheses, padding)) = modulo_function(name) {
            if binary {
                let attrs = [("lspace", padding), ("rspace", padding)];
                return Ok((self.push(node, token(Tag::Mo, "mod"), &attrs)?, string));
            }
            let padding = if self.tree.in_block(node) {
                "1em"
            } else {
                padding
            };
            let space = self.tree.element(Tag::Mspace, None, &[("width", padding)]);
            let mut node = point(self.tree.append(node, space)?)?;
            if parentheses {
                node = point(self.push(node, token(Tag::Mo, "("), &[("stretchy", "false")])?)?;
            }
            if named {
                node = point(self.push(node, token(Tag::Mi, "mod"), &[])?)?;
                let space = self
                    .tree
                    .element(Tag::Mspace, None, &[("width", "0.333em")]);
                node = point(self.tree.append(node, space)?)?;
            }
            let (arg, string) = tex_token_or_group(string)?;
            node = self.parse(node, arg)?;
            let mut next = Some(node);
            if parentheses {
                next = self.push(node, token(Tag::Mo, ")"), &[("stretchy", "false")])?;
            }
            return Ok((next, string));
        }
        if matches!(name, "boldsymbol" | "pmb") {
            let row = self
                .tree
                .element(Tag::Mrow, None, &[("class", "boldsymbol")]);
            self.tree.append(node, row)?;
            return Ok((Some(row), string));
        }
        if is_math_alphabet(name) {
            return self.math_alphabet(name, node, string);
        }
        if name == "colon" {
            let attrs = [("form", "postfix"), ("lspace", "0"), ("rspace", "0.28em")];
            return Ok((self.push(node, token(Tag::Mo, ":"), &attrs)?, string));
        }
        if name == "idotsint" {
            let node = self.parse(node, "\\int\\dotsi\\int")?;
            return Ok((Some(node), string));
        }
        if let Some(symbol) = thick_operator(name) {
            let attrs = [("style", "font-weight: bold")];
            return Ok((self.push(node, token(Tag::Mo, symbol), &attrs)?, string));
        }
        if let Some(symbol) = small_operator(name) {
            let attrs = [("mathsize", "75%")];
            return Ok((self.push(node, token(Tag::Mo, symbol), &attrs)?, string));
        }
        if let Some(symbol) = lookup(OPERATORS, name) {
            let mut attrs: Vec<(&str, &str)> = Vec::new();
            if MOVABLE_LIMITS.contains(&name) && string.starts_with([' ', '_', '^']) {
                attrs.push(("movablelimits", "true"));
            } else if matches!(name, "lvert" | "lVert") {
                attrs.push(("class", "mathopen"));
            }
            return Ok((self.push(node, token(Tag::Mo, symbol), &attrs)?, string));
        }
        if let Some(size) = big_delimiter(name) {
            let (delimiter, string) = tex_token_or_group(string)?;
            let delimiter = if "()[]/|.".contains(delimiter) {
                delimiter
            } else {
                match lookup(STRETCHABLES, delimiter.trim_start_matches('\\')) {
                    Some(d) => d,
                    None => {
                        return error(format!(
                            "Unsupported \"\\{name}\" delimiter \"{delimiter}\"!"
                        ));
                    }
                }
            };
            let mut attrs: Vec<(&str, &str)> = Vec::new();
            if !size.is_empty() {
                attrs = vec![("maxsize", size), ("minsize", size), ("symmetric", "true")];
            }
            let mut node = Some(node);
            if name == "left" || name.ends_with('l') {
                let row = self.tree.element(Tag::Mrow, None, &[]);
                self.tree.append(point(node)?, row)?;
                node = Some(row);
            }
            if delimiter != "." {
                self.push(point(node)?, token(Tag::Mo, delimiter), &attrs)?;
            }
            if name == "right" || name.ends_with('r') {
                node = self.tree.close(point(node)?)?;
            }
            return Ok((node, string));
        }
        if name == "not" {
            return self.negate(node, string);
        }
        if matches!(name, "text" | "mbox" | "textrm") {
            let (arg, string) = tex_token_or_group(string)?;
            let mut next = Some(node);
            for (i, part) in arg.split('$').enumerate() {
                if i % 2 == 0 {
                    let text = nbsp_margins(part);
                    next = self.push(point(next)?, token(Tag::Mtext, &text), &[])?;
                } else {
                    self.parse(point(next)?, part)?;
                }
            }
            return Ok((next, string));
        }
        if let Some(width) = space(name) {
            let space = self.tree.element(Tag::Mspace, None, &[("width", width)]);
            return Ok((self.tree.append(node, space)?, string));
        }
        if matches!(name, "hspace" | "mspace") {
            let (arg, string) = tex_group(string)?;
            let width = match arg.strip_suffix("mu") {
                Some(number) => match py_parse_float(number) {
                    Some(value) => format!("{}em", py_float(value / 18.0)),
                    None => {
                        return error(format!("could not convert string to float: {number:?}"));
                    }
                },
                None => arg.to_owned(),
            };
            let space = self.tree.element(Tag::Mspace, None, &[("width", &width)]);
            return Ok((self.tree.append(node, space)?, string));
        }
        if name == "phantom" {
            let new = self.tree.element(Tag::Mphantom, None, &[]);
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if name == "boxed" {
            let attrs = [("notation", "box"), ("class", "boxed")];
            let new = self.tree.element(Tag::Menclose, None, &attrs);
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if name == "sqrt" {
            let (radix, string) = tex_optarg(string)?;
            let new = if radix.is_empty() {
                self.tree.element(Tag::Msqrt, None, &[])
            } else {
                let index = self.tree.element(Tag::Mrow, None, &[]);
                let root = self.tree.with(Tag::Mroot, &[], &[index])?;
                self.tree.el_mut(root)?.switch = true;
                self.parse(index, radix)?;
                self.tree.close(index)?;
                root
            };
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if let Some(mut attrs) = fraction(name) {
            let mut string = string;
            if name == "cfrac" {
                let (optarg, rest) = tex_optarg(string)?;
                string = rest;
                let align = match optarg {
                    "l" => Some("left"),
                    "r" => Some("right"),
                    _ => None,
                };
                if let Some(align) = align {
                    attrs.push(("numalign", align.to_owned()));
                    for (key, value) in &mut attrs {
                        if *key == "class" {
                            value.push_str(" numalign-");
                            value.push_str(align);
                        }
                    }
                }
            }
            let borrowed: Vec<(&str, &str)> = attrs.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let frac = self.tree.element(Tag::Mfrac, None, &borrowed);
            let mut new = frac;
            if name.ends_with("binom") {
                let open = self.tree.token(token(Tag::Mo, "("), &[]);
                let close = self.tree.token(token(Tag::Mo, ")"), &[]);
                new = self
                    .tree
                    .with(Tag::Mrow, &[("class", "binom")], &[open, frac, close])?;
                self.tree.el_mut(new)?.nchildren = Some(3);
            }
            self.tree.append(node, new)?;
            return Ok((Some(frac), string));
        }
        if name == "\\" {
            let entry = self.tree.element(Tag::Mtd, None, &[]);
            let row = self.tree.with(Tag::Mtr, &[], &[entry])?;
            let cell = point(self.tree.close(node)?)?;
            let table = point(self.tree.close(cell)?)?;
            self.tree.append(table, row)?;
            return Ok((Some(entry), string));
        }
        if let Some(symbol) = accent(name) {
            let mut attrs = vec![("stretchy", "false")];
            if name == "vec" {
                attrs.push(("scriptlevel", "+1"));
            }
            let mo = self.tree.token(token(Tag::Mo, symbol), &attrs);
            let new = self.tree.with(Tag::Mover, &[("accent", "true")], &[mo])?;
            self.tree.el_mut(new)?.switch = true;
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if let Some(symbol) = over(name) {
            let mo = self
                .tree
                .token(token(Tag::Mo, symbol), &[("accent", "true")]);
            let new = self.tree.with(Tag::Mover, &[("accent", "false")], &[mo])?;
            self.tree.el_mut(new)?.switch = true;
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if let Some(symbol) = under(name) {
            let mo = self.tree.token(token(Tag::Mo, symbol), &[]);
            let new = self.tree.with(Tag::Munder, &[], &[mo])?;
            self.tree.el_mut(new)?.switch = true;
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if matches!(name, "overset" | "underset") {
            let tag = if name == "overset" {
                Tag::Mover
            } else {
                Tag::Munder
            };
            let new = self.tree.element(tag, None, &[]);
            self.tree.el_mut(new)?.switch = true;
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if matches!(name, "xleftarrow" | "xrightarrow") {
            let (subscript, string) = tex_optarg(string)?;
            let long = format!("long{}", name.get(1..).unwrap_or_default());
            let base = self.tree.token(
                token(Tag::Mo, lookup(OPERATORS, &long).unwrap_or_default()),
                &[],
            );
            let new = if subscript.is_empty() {
                self.tree.with(Tag::Mover, &[], &[base])?
            } else {
                let new = self.tree.with(Tag::Munderover, &[], &[base])?;
                let row = self.tree.element(Tag::Mrow, None, &[]);
                self.parse(row, subscript)?;
                let sub = match self.tree.el(row).map(|e| e.children.as_slice()) {
                    Some(&[only]) => only,
                    _ => row,
                };
                self.tree.append(new, sub)?;
                new
            };
            self.tree.append(node, new)?;
            return Ok((Some(new), string));
        }
        if let Some(style) = layout_style(name) {
            if self.tree.len(node) > 0 {
                return error(format!(
                    "Declaration \"\\{name}\" must be first command in a group!"
                ));
            }
            for (key, value) in style {
                self.tree.set(node, key, value)?;
            }
            return Ok((Some(node), string));
        }
        if name.ends_with("limits") {
            let (arg, rest) = tex_token(string);
            if "_^".contains(arg) {
                let c = arg.chars().next();
                let Some(c) = c else {
                    return error(format!("\"\\{name}\" without a script."));
                };
                let new = self.script_or_limit(node, c, name)?;
                return Ok((Some(new), rest));
            }
            return Ok((Some(node), string));
        }
        if name == "begin" {
            return self.begin_environment(node, string);
        }
        if name == "end" {
            return self.end_environment(node, string);
        }
        error(format!("Unknown LaTeX command \"\\{name}\"."))
    }

    /// `\not`: the next symbol with a solidus over it.
    fn negate<'s>(&mut self, node: Id, string: &'s str) -> Result<Step<'s>> {
        let mut node = node;
        let mut string = string;
        loop {
            let (arg, rest) = tex_token(string);
            if arg == "{" {
                // docutils reads `{\not ` instead: the group opens, and
                // `\not` applies inside it.
                string = rest;
                let tag = self.tree.tag(node);
                let one = self.tree.el(node).and_then(|e| e.nchildren) == Some(1);
                if tag.is_some_and(Tag::is_row) && one {
                    self.tree.el_mut(node)?.nchildren = None;
                } else {
                    let row = self.tree.element(Tag::Mrow, None, &[]);
                    self.tree.append(node, row)?;
                    node = row;
                }
                continue;
            }
            let symbol = match arg.strip_prefix('\\') {
                Some(command) => match lookup(OPERATORS, command) {
                    Some(symbol) => symbol,
                    None => return error(format!("\"\\not\" cannot negate: \"{arg}\"!")),
                },
                None => arg,
            };
            let negated =
                lookup(NEGATED, symbol).map_or_else(|| format!("{symbol}\u{338}"), str::to_owned);
            let next = self.push(node, (Tag::Mo, Some(negated)), &[])?;
            return Ok((next, rest));
        }
    }

    /// `handle_math_alphabet`: a font command such as `\mathbf`.
    fn math_alphabet<'s>(&mut self, name: &str, node: Id, string: &'s str) -> Result<Step<'s>> {
        let attrs: &[(&str, &str)] = if name == "mathscr" {
            &[("class", "mathscr")]
        } else {
            &[]
        };
        let (arg, string) = tex_token_or_group(string)?;
        if name == "mathrm" && arg.chars().count() > 1 && arg.chars().all(is_py_alpha) {
            return Ok((self.push(node, token(Tag::Mi, arg), &[])?, string));
        }
        let container = self.tree.element(Tag::Mrow, None, attrs);
        self.tree.append(node, container)?;
        self.parse(container, arg)?;
        let key = match name {
            "mathscr" => "mathcal",
            "mathbfsfit" => "mathsfbfit",
            other => other,
        };
        let alphabet: &[(&str, &str)] = ALPHABETS
            .iter()
            .find(|(n, _)| *n == key)
            .map_or(&[], |(_, t)| t);
        let map = |s: &str| lookup(alphabet, s).unwrap_or(s).to_owned();
        for id in self.tree.descendants(container) {
            let Some(el) = self.tree.el(id) else {
                continue;
            };
            let text = el.text.clone().unwrap_or_default();
            match el.tag {
                Tag::Mn => {
                    let mapped: String = text
                        .chars()
                        .map(|c| map(c.encode_utf8(&mut [0; 4])))
                        .collect();
                    self.tree.el_mut(id)?.text = Some(mapped);
                }
                Tag::Mi => {
                    let mapped = map(&text);
                    let alpha = !mapped.is_empty() && mapped.chars().all(is_py_alpha);
                    self.tree.el_mut(id)?.text = Some(mapped);
                    if name == "mathrm" && alpha {
                        self.tree.set(id, "mathvariant", "normal")?;
                    }
                }
                _ => {}
            }
        }
        Ok((self.tree.close(container)?, string))
    }

    /// `handle_script_or_limit`: `_` or `^` after an element.
    fn script_or_limit(&mut self, node: Id, c: char, limits: &str) -> Result<Id> {
        let child = self.tree.pop(node)?;
        if limits == "limits" {
            self.tree.set(child, "movablelimits", "false")?;
        } else if limits == "movablelimits"
            || self
                .tree
                .text(child)
                .is_some_and(|t| MOVABLE_LIMITS.contains(&t))
        {
            self.tree.set(child, "movablelimits", "true")?;
        }
        let tag = self.tree.tag(child);
        let limit = matches!(limits, "limits" | "movablelimits")
            || (limits.is_empty()
                && self
                    .tree
                    .get(child, "movablelimits")
                    .is_some_and(|v| !v.is_empty()));
        let children = self
            .tree
            .el(child)
            .map(|e| e.children.clone())
            .unwrap_or_default();
        let new = match (c, tag) {
            ('_', Some(Tag::Mover)) => {
                let new = self.tree.with(Tag::Munderover, &[], &children)?;
                self.tree.el_mut(new)?.switch = true;
                new
            }
            ('_', Some(Tag::Msup)) => {
                let new = self.tree.with(Tag::Msubsup, &[], &children)?;
                self.tree.el_mut(new)?.switch = true;
                new
            }
            ('_', _) if limit => self.tree.with(Tag::Munder, &[], &[child])?,
            ('_', _) => self.tree.with(Tag::Msub, &[], &[child])?,
            ('^', Some(Tag::Munder)) => self.tree.with(Tag::Munderover, &[], &children)?,
            ('^', Some(Tag::Msub)) => self.tree.with(Tag::Msubsup, &[], &children)?,
            ('^', _) if limit => self.tree.with(Tag::Mover, &[], &[child])?,
            ('^', _) => self.tree.with(Tag::Msup, &[], &[child])?,
            _ => return error(format!("\"{c}\" is not a script.")),
        };
        self.tree.append(node, new)?;
        Ok(new)
    }

    /// `begin_environment`.
    fn begin_environment<'s>(&mut self, node: Id, string: &'s str) -> Result<Step<'s>> {
        let (name, string) = tex_group(string)?;
        let Some((left, _)) = matrix(name) else {
            return error(format!("Environment \"{name}\" not supported!"));
        };
        let mut node = node;
        let mut attrs: Vec<(&str, &str)> = Vec::new();
        if !left.is_empty() {
            let mo = if name == "cases" {
                attrs = vec![("columnalign", "left"), ("class", "cases")];
                self.tree
                    .token(token(Tag::Mo, left), &[("rspace", "0.17em")])
            } else {
                self.tree.token(token(Tag::Mo, left), &[])
            };
            let wrapper = self.tree.with(Tag::Mrow, &[], &[mo])?;
            self.tree.append(node, wrapper)?;
            node = wrapper;
        } else if name == "smallmatrix" {
            attrs = vec![
                ("rowspacing", "0.02em"),
                ("columnspacing", "0.333em"),
                ("scriptlevel", "1"),
            ];
        } else if name == "aligned" {
            attrs = vec![("class", "ams-align")];
        }
        let entry = self.tree.element(Tag::Mtd, None, &[]);
        let row = self.tree.with(Tag::Mtr, &[], &[entry])?;
        let table = self.tree.with(Tag::Mtable, &attrs, &[row])?;
        self.tree.append(node, table)?;
        Ok((Some(entry), string))
    }

    /// `end_environment`.
    fn end_environment<'s>(&mut self, node: Id, string: &'s str) -> Result<Step<'s>> {
        let (name, string) = tex_group(string)?;
        let Some((_, right)) = matrix(name) else {
            return error(format!("Environment \"{name}\" not supported!"));
        };
        let mut node = Some(node);
        for _ in 0..3 {
            node = self.tree.close(point(node)?)?;
        }
        if !right.is_empty() {
            node = self.push(point(node)?, token(Tag::Mo, right), &[])?;
            node = self.tree.close(point(node)?)?;
        } else if name == "cases" {
            node = self.tree.close(point(node)?)?;
        }
        Ok((node, string))
    }
}

/// `\text`'s margins: a space or line end at either end becomes a
/// no-break space (`re.sub('(^[ \n]|[ \n]$)', '\u00a0', part)`).
fn nbsp_margins(part: &str) -> String {
    let chars: Vec<char> = part.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(part.len() + 2);
    for (i, &c) in chars.iter().enumerate() {
        let margin = matches!(c, ' ' | '\n');
        // `$` matches at the end and before a line end that ends the text.
        let at_end = i + 1 == n || (i + 2 == n && chars.get(n - 1) == Some(&'\n'));
        if margin && (i == 0 || at_end) {
            out.push('\u{a0}');
        } else {
            out.push(c);
        }
    }
    out
}

/// `tex2mathml`: the `MathML` of `tex`, displayed if `block`.
pub(crate) fn tex2mathml(tex: &str, block: bool) -> std::result::Result<String, MathError> {
    let (tree, root) = parse_tex(tex, block)?;
    Ok(tree.to_xml(root))
}

/// The Typst math of `tex`, displayed if `block`, converted as
/// [`tex2mathml`] converts it.
pub(crate) fn tex2typst(tex: &str, block: bool) -> std::result::Result<String, MathError> {
    let (tree, root) = parse_tex(tex, block)?;
    tree.to_typst(root)
}

/// The `MathML` tree of `tex` and its root.
fn parse_tex(tex: &str, block: bool) -> std::result::Result<(Tree, Id), MathError> {
    let mut converter = Converter {
        tree: Tree::default(),
        depth: 0,
    };
    let tree = &mut converter.tree;
    let root = tree.element(
        Tag::Math,
        None,
        &[("xmlns", "http://www.w3.org/1998/Math/MathML")],
    );
    let mut node = root;
    if block {
        tree.set(root, "display", "block")?;
        if toplevel_code(tex).contains("\\\\") {
            node = tree.element(Tag::Mtd, None, &[]);
            let row = tree.with(Tag::Mtr, &[], &[node])?;
            let attrs = [("class", "ams-align"), ("displaystyle", "true")];
            let table = tree.with(Tag::Mtable, &attrs, &[row])?;
            tree.append(root, table)?;
        }
    }
    converter.parse(node, tex)?;
    Ok((converter.tree, root))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mathml(tex: &str) -> String {
        tex2mathml(tex, false).unwrap()
    }

    #[test]
    fn scanners() {
        assert_eq!(tex_cmdname("name\nnext"), ("name", "next"));
        assert_eq!(tex_cmdname("name_2"), ("name", "_2"));
        assert_eq!(tex_cmdname(" next"), (" ", "next"));
        assert_eq!(tex_cmdname("1\n2\t3"), ("1", "\n2\t3"));
        assert_eq!(tex_cmdname(""), ("", ""));
        assert_eq!(tex_number(" 23.4b"), ("", " 23.4b"));
        assert_eq!(tex_number("23,400/2"), ("23,400", "/2"));
        assert_eq!(tex_number("23. 4/2"), ("23", ". 4/2"));
        assert_eq!(tex_number("4, 2"), ("4", ", 2"));
        assert_eq!(tex_token("{opening"), ("{", "opening"));
        assert_eq!(tex_token("\\skip whitespace"), ("\\skip", "whitespace"));
        assert_eq!(tex_token(". but"), (".", " but"));
        assert_eq!(tex_token(""), ("", ""));
        assert_eq!(tex_token("\\{escaped"), ("\\{", "escaped"));
        assert_eq!(tex_group("{} empty").unwrap(), ("", " empty"));
        assert_eq!(
            tex_group("{group with {nested} group} ").unwrap(),
            ("group with {nested} group", " ")
        );
        assert_eq!(
            tex_group("{group with \\{escaped\\} brackets}").unwrap(),
            ("group with \\{escaped\\} brackets", "")
        );
        assert_eq!(tex_group("No group").unwrap(), ("N", "o group"));
        assert!(tex_group("{open").is_err());
        assert_eq!(
            tex_optarg(" [optional argument] after").unwrap(),
            ("optional argument", " after")
        );
        assert!(tex_optarg("[missing right bracket").is_err());
        assert!(tex_optarg("[group with [nested group]]").is_err());
        assert_eq!(tex_optarg("[a\\]b] c").unwrap(), ("a\\]b", " c"));
        assert_eq!(tex_optarg("[a\\]").unwrap(), ("a\\", ""));
        assert_eq!(tex_optarg("no").unwrap(), ("", "no"));
    }

    #[test]
    fn floats_as_python_writes_them() {
        assert_eq!(py_float(3.0 / 18.0), "0.16666666666666666");
        assert_eq!(py_float(1.0), "1.0");
        assert_eq!(py_float(0.0001 / 18.0), "5.555555555555556e-06");
        assert_eq!(py_float(1e300 / 18.0), "5.555555555555556e+298");
        assert_eq!(py_float(1e16), "1e+16");
        assert_eq!(py_float(-0.5), "-0.5");
        assert_eq!(py_parse_float(" 1_0 "), Some(10.0));
        assert_eq!(py_parse_float("x"), None);
        assert_eq!(py_parse_float("1__0"), None);
    }

    #[test]
    fn converts() {
        assert_eq!(
            mathml("\\sqrt 2 \\ne 3"),
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\">\n  <msqrt>\n    <mn>2</mn>\n  </msqrt>\n  <mo>≠</mo>\n  <mn>3</mn>\n</math>"
        );
        assert_eq!(
            mathml("x^j_i"),
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\">\n  <msubsup>\n    <mi>x</mi>\n    <mi>i</mi>\n    <mi>j</mi>\n  </msubsup>\n</math>"
        );
        assert_eq!(
            mathml(""),
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"></math>"
        );
        assert_eq!(nbsp_margins(" a b "), "\u{a0}a b\u{a0}");
        assert_eq!(nbsp_margins("x \n"), "x\u{a0}\u{a0}");
        assert_eq!(nbsp_margins(" "), "\u{a0}");
    }

    /// docutils' `MathML` for LaTeX (`tests/corpus/mathml/cases.json`, from
    /// `scripts/gen_mathml_cases.py`).
    #[test]
    fn matches_docutils() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/mathml/cases.json"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let cases: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
        let mut failures = Vec::new();
        for case in &cases {
            let tex = case["tex"].as_str().unwrap();
            let block = case["block"].as_bool().unwrap();
            let actual = tex2mathml(tex, block);
            let ok = match (&actual, case["mathml"].as_str(), case["error"].as_str()) {
                (Ok(mathml), Some(expected), _) => mathml == expected,
                (Err(error), _, Some(expected)) => error.0 == expected,
                // docutils fails with another exception.
                (Err(_), None, None) => true,
                _ => false,
            };
            if !ok {
                failures.push(format!("{tex:?} (block: {block})\n{case}\n{actual:?}"));
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} cases differ:\n\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n\n")
        );
    }

    #[test]
    fn never_panics_on_random_latex() {
        const PIECES: &[&str] = &[
            "x",
            "1.5",
            " ",
            "\n",
            "{",
            "}",
            "&",
            "\\\\",
            "^",
            "_",
            "-",
            "(",
            "]",
            "|",
            "'",
            "\\frac",
            "\\sqrt",
            "[3]",
            "[",
            "\\left",
            "\\right",
            "\\bigl",
            ".",
            "\\not",
            "\\text{",
            "$",
            "\\mathbf",
            "\\mathrm",
            "\\begin{pmatrix}",
            "\\end{pmatrix}",
            "\\begin{cases}",
            "\\end{cases}",
            "\\sum",
            "\\limits",
            "\\lim",
            "\\sin",
            "\\operatorname",
            "\\pmod",
            "\\hat",
            "\\overbrace",
            "\\xrightarrow",
            "\\binom",
            "\\cfrac[l]",
            "\\displaystyle",
            "\\hspace{2mu}",
            "\\boxed",
            "\\phantom",
            "\\alpha",
            "\\{",
            "é",
            "⌘",
            "²",
            "\\",
            "\\underset",
            "\\idotsint",
        ];
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };
        for _ in 0..20_000 {
            let mut tex = String::new();
            for _ in 0..next() % 24 {
                tex.push_str(PIECES[(next() % PIECES.len() as u64) as usize]);
            }
            let _ = tex2mathml(&tex, false);
            let _ = tex2mathml(&tex, true);
        }
    }

    #[test]
    fn hostile_latex_is_fast() {
        for tex in [
            "{".repeat(50_000),
            "}".repeat(50_000),
            "\\sqrt".repeat(20_000),
            "x^".repeat(20_000),
            "\\not{".repeat(20_000),
            "\\left(".repeat(20_000),
            "\\begin{pmatrix}".repeat(5_000),
            "\\mathbf{".repeat(5_000),
            "\\text{$".repeat(5_000),
            "a\\\\".repeat(20_000),
            "\\frac".repeat(20_000) + &"{x}".repeat(40_000),
        ] {
            let start = std::time::Instant::now();
            let _ = tex2mathml(&tex, true);
            assert!(start.elapsed().as_secs() < 2, "{:?}...", tex.get(..20));
        }
    }

    #[test]
    fn reports_errors() {
        let message = |tex| tex2mathml(tex, false).unwrap_err().0;
        assert_eq!(message("2⌘"), "Unsupported character: \"⌘\"!");
        assert_eq!(
            message("23}x"),
            "No insertion point for \"x\". Unbalanced braces in \"23}\"?"
        );
        assert_eq!(
            message("\\frac{2}"),
            "Last node missing children. Source incomplete?"
        );
        assert!(tex2mathml("a & b", false).is_err());
        assert!(tex2mathml("^2", false).is_err());
        assert!(tex2mathml("\\limits", false).is_err());
        let deep = "\\text{$".repeat(100);
        assert!(tex2mathml(&deep, false).is_err());
    }
}
