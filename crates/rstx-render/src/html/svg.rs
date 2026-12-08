// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2016 David Goodger, Günter Milde
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! SVG images embedded in HTML, as docutils' HTML writer embeds them: the
//! file is parsed as Python's `xml.etree.ElementTree` parses it (with
//! expat), the root element gets the image's size, classes and title
//! ([`prepare`], a port of docutils' `prepare_svg`), and the tree is
//! written as `ElementTree.tostring` writes it (namespaces declared on the
//! root, with `ElementTree`'s prefixes and docutils' registered ones;
//! comments, processing instructions and the document type left out).
//!
//! The parser checks what expat checks for well-formedness and reports
//! problems with expat's messages and positions. It expands the internal
//! entities that the document type declares, within a budget, but not
//! external ones, and it ignores default attribute values declared there.

use rstx_core::hash::{HashMap, HashSet};
use std::fmt::Write as _;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// `ElementTree`'s registered namespace prefixes, with docutils' (the SVG
/// namespace as the default one, and `xlink`).
const NAMESPACE_MAP: &[(&str, &str)] = &[
    (XML_NS, "xml"),
    ("http://www.w3.org/1999/xhtml", "html"),
    ("http://www.w3.org/1999/02/22-rdf-syntax-ns#", "rdf"),
    ("http://schemas.xmlsoap.org/wsdl/", "wsdl"),
    ("http://www.w3.org/2001/XMLSchema", "xs"),
    ("http://www.w3.org/2001/XMLSchema-instance", "xsi"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    (SVG_NS, ""),
    ("http://www.w3.org/1999/xlink", "xlink"),
];

/// The most bytes entity references may add, beyond 16 times the input.
const ENTITY_BUDGET: usize = 1 << 20;

/// How deeply entity references may nest (expat has no limit, but expands
/// without recursion).
const MAX_ENTITY_DEPTH: usize = 64;

/// An element: its name (`{namespace}local` or `local`), attributes in
/// order, the text before its first child and the text after it.
#[derive(Debug, Default)]
struct Element {
    tag: String,
    attrs: Vec<(String, String)>,
    text: String,
    tail: String,
    children: Vec<usize>,
}

/// A parsed SVG image: an arena of elements, the root first.
#[derive(Debug)]
pub(crate) struct Svg {
    elements: Vec<Element>,
}

/// What docutils sets on the root element of an embedded SVG image.
#[derive(Debug, Default)]
pub(crate) struct Prepare<'a> {
    /// The CSS declarations of the image's size (`style`).
    pub(crate) style: Option<&'a str>,
    /// The image's width and height without unit.
    pub(crate) width: Option<&'a str>,
    pub(crate) height: Option<&'a str>,
    /// The image's classes; `None` if there are none to set.
    pub(crate) classes: Option<Vec<String>>,
    /// The image's `alt` text, if it has one.
    pub(crate) alt: Option<&'a str>,
}

impl Svg {
    fn root_attr(&self, name: &str) -> Option<&str> {
        let root = self.elements.first()?;
        root.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// `Element.set` on the root: replaces the value in place or appends.
    fn set_root_attr(&mut self, name: &str, value: String) {
        let Some(root) = self.elements.first_mut() else {
            return;
        };
        match root.attrs.iter_mut().find(|(n, _)| n == name) {
            Some((_, v)) => *v = value,
            None => root.attrs.push((name.to_owned(), value)),
        }
    }

    /// docutils' `prepare_svg` after parsing: the image's attributes on
    /// the root element, and its `alt` text as a title if it has none.
    pub(crate) fn prepare(&mut self, image: &Prepare<'_>) {
        if let Some(style) = image.style {
            let own = self.root_attr("style").unwrap_or_default().to_owned();
            let mut declarations: Vec<(String, String)> = Vec::new();
            for declaration in own.split(';').chain(style.split(';')) {
                if declaration.trim_matches(py_space).is_empty() {
                    continue;
                }
                let (key, value) = declaration.split_once(':').unwrap_or((declaration, ""));
                let (key, value) = (key.trim_matches(py_space), value.trim_matches(py_space));
                match declarations.iter_mut().find(|(k, _)| k == key) {
                    Some((_, v)) => value.clone_into(v),
                    None => declarations.push((key.to_owned(), value.to_owned())),
                }
            }
            let style: Vec<String> = declarations
                .iter()
                .map(|(k, v)| format!("{k}: {v};"))
                .collect();
            self.set_root_attr("style", style.join(" "));
        }
        for (name, value) in [("width", image.width), ("height", image.height)] {
            if let Some(value) = value {
                self.set_root_attr(name, value.to_owned());
            }
        }
        if let Some(classes) = &image.classes {
            let mut all: Vec<String> = self
                .root_attr("class")
                .unwrap_or_default()
                .split(py_space)
                .filter(|c| !c.is_empty())
                .map(str::to_owned)
                .collect();
            all.extend(classes.iter().cloned());
            self.set_root_attr("class", all.join(" "));
        }
        if let Some(alt) = image.alt {
            let title = format!("{{{SVG_NS}}}title");
            let has_title = self.elements.first().is_some_and(|root| {
                root.children
                    .iter()
                    .any(|&c| self.elements.get(c).is_some_and(|e| e.tag == title))
            });
            if !has_title {
                // A title without a namespace, as docutils makes it.
                let index = self.elements.len();
                self.elements.push(Element {
                    tag: "title".to_owned(),
                    text: alt.to_owned(),
                    ..Element::default()
                });
                if let Some(root) = self.elements.first_mut() {
                    root.children.insert(0, index);
                }
            }
        }
    }

    /// The image as `ElementTree.tostring(root, encoding="unicode")`
    /// writes it.
    pub(crate) fn to_xml(&self) -> String {
        let mut namespaces = Namespaces::default();
        let mut qnames: HashMap<&str, String> = HashMap::default();
        let mut order = Vec::new();
        let mut stack = vec![0];
        while let Some(index) = stack.pop() {
            let Some(element) = self.elements.get(index) else {
                continue;
            };
            order.push(index);
            add_qname(&element.tag, &mut qnames, &mut namespaces);
            for (name, _) in &element.attrs {
                add_qname(name, &mut qnames, &mut namespaces);
            }
            stack.extend(element.children.iter().rev());
        }
        let qname = |name: &str| qnames.get(name).map_or(name, String::as_str).to_owned();
        let mut out = String::new();
        // (element, whether its start tag is written).
        let mut stack = vec![(0, false)];
        while let Some((index, started)) = stack.pop() {
            let Some(element) = self.elements.get(index) else {
                continue;
            };
            let tag = qname(&element.tag);
            if started {
                let _ = write!(out, "</{tag}>");
                out.push_str(&escape_cdata(&element.tail));
                continue;
            }
            out.push('<');
            out.push_str(&tag);
            if index == 0 {
                let mut sorted: Vec<&(&str, String)> = namespaces.order.iter().collect();
                sorted.sort_by(|a, b| a.1.cmp(&b.1));
                for (uri, prefix) in sorted {
                    let colon = if prefix.is_empty() { "" } else { ":" };
                    let _ = write!(out, " xmlns{colon}{prefix}=\"{}\"", escape_attrib(uri));
                }
            }
            for (name, value) in &element.attrs {
                let _ = write!(out, " {}=\"{}\"", qname(name), escape_attrib(value));
            }
            if element.text.is_empty() && element.children.is_empty() {
                out.push_str(" />");
                out.push_str(&escape_cdata(&element.tail));
                continue;
            }
            out.push('>');
            out.push_str(&escape_cdata(&element.text));
            stack.push((index, true));
            stack.extend(element.children.iter().rev().map(|&c| (c, false)));
        }
        out
    }
}

/// The namespaces of a tree and their prefixes, in the order found.
#[derive(Default)]
struct Namespaces<'a> {
    order: Vec<(&'a str, String)>,
    prefixes: HashMap<&'a str, String>,
}

/// `ElementTree`'s `add_qname`: the prefixed name of `name`, and its
/// namespace with a prefix, the registered one or `nsN`.
fn add_qname<'a>(
    name: &'a str,
    qnames: &mut HashMap<&'a str, String>,
    namespaces: &mut Namespaces<'a>,
) {
    if qnames.contains_key(name) {
        return;
    }
    let Some((uri, local)) = name.strip_prefix('{').and_then(|n| n.rsplit_once('}')) else {
        qnames.insert(name, name.to_owned());
        return;
    };
    let prefix = if let Some(prefix) = namespaces.prefixes.get(uri) {
        prefix.clone()
    } else {
        let prefix = NAMESPACE_MAP.iter().find(|(u, _)| *u == uri).map_or_else(
            || format!("ns{}", namespaces.order.len()),
            |(_, p)| (*p).to_owned(),
        );
        if prefix != "xml" {
            namespaces.order.push((uri, prefix.clone()));
            namespaces.prefixes.insert(uri, prefix.clone());
        }
        prefix
    };
    let qname = if prefix.is_empty() {
        local.to_owned()
    } else {
        format!("{prefix}:{local}")
    };
    qnames.insert(name, qname);
}

/// `ElementTree`'s `_escape_cdata`.
fn escape_cdata(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `ElementTree`'s `_escape_attrib`.
fn escape_attrib(text: &str) -> String {
    escape_cdata(text)
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#09;")
}

/// Python's `str.isspace()` for the characters CSS and class lists use.
fn py_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c') || (!c.is_ascii() && c.is_whitespace())
}

/// The text of an SVG file as docutils reads it (`read_text` in UTF-8, with
/// universal newlines), or Python's message for bytes that are not UTF-8.
pub(crate) fn decode(data: &[u8]) -> Result<String, String> {
    match std::str::from_utf8(data) {
        Ok(text) => Ok(text.replace("\r\n", "\n").replace('\r', "\n")),
        Err(e) => {
            let at = e.valid_up_to();
            let byte = data.get(at).copied().unwrap_or(0);
            let end = data.len() - 1;
            Err(if e.error_len().is_some() {
                let reason = if (0xc2..=0xf4).contains(&byte) {
                    "invalid continuation byte"
                } else {
                    "invalid start byte"
                };
                format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {at}: {reason}")
            } else if end > at {
                format!(
                    "'utf-8' codec can't decode bytes in position {at}-{end}: unexpected end of data"
                )
            } else {
                format!(
                    "'utf-8' codec can't decode byte 0x{byte:02x} in position {at}: \
                     unexpected end of data"
                )
            })
        }
    }
}

/// Parses `text` as `ElementTree.fromstring` does; the error is expat's
/// message, with the line and column.
pub(crate) fn parse(text: &str) -> Result<Svg, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser {
        doc: text,
        entities: HashMap::default(),
        undeclared_ok: false,
        elements: Vec::new(),
        open: Vec::new(),
        bindings: HashMap::default(),
        scopes: Vec::new(),
        expanding: Vec::new(),
        budget: text.len().saturating_mul(16).saturating_add(ENTITY_BUDGET),
    };
    match parser.document() {
        Ok(()) => Ok(Svg {
            elements: parser.elements,
        }),
        Err(Error { message, at }) => {
            let (line, column) = line_column(text, at);
            Err(format!("{message}: line {line}, column {column}"))
        }
    }
}

/// The line (from 1) and column (in characters, from 0) of byte `at`.
fn line_column(text: &str, at: usize) -> (usize, usize) {
    let before = text.get(..at).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before.get(start..).unwrap_or_default().chars().count();
    (line, column)
}

/// A problem and the byte offset in the document it is reported at.
#[derive(Debug)]
struct Error {
    message: String,
    at: usize,
}

fn error(message: &str, at: usize) -> Error {
    Error {
        message: message.to_owned(),
        at,
    }
}

const INVALID: &str = "not well-formed (invalid token)";

/// An entity of the document type declaration.
#[derive(Debug)]
enum Entity {
    Internal(String),
    External,
}

/// An open element: its index, its name as written, and how many
/// namespace bindings were in scope before it.
#[derive(Debug)]
struct Open {
    index: usize,
    name: String,
    scope: usize,
}

struct Parser<'a> {
    doc: &'a str,
    entities: HashMap<String, Entity>,
    /// Whether the document type has declarations expat does not read
    /// (an external subset, parameter entity references), so that an
    /// undeclared entity is `ElementTree`'s error, not expat's.
    undeclared_ok: bool,
    elements: Vec<Element>,
    open: Vec<Open>,
    /// The URIs bound to each prefix (empty: the default namespace), the
    /// innermost last.
    bindings: HashMap<String, Vec<String>>,
    /// The prefixes bound, in order, to undo the bindings of elements.
    scopes: Vec<String>,
    /// The entities being expanded.
    expanding: Vec<String>,
    /// How many more bytes entity references may add.
    budget: usize,
}

/// A source of markup: the document or an entity's replacement text,
/// which reports its problems at the reference to it (`origin`).
#[derive(Clone, Copy)]
struct Src<'s> {
    text: &'s str,
    origin: Option<usize>,
}

impl<'s> Src<'s> {
    fn bytes(&self) -> &[u8] {
        self.text.as_bytes()
    }

    fn at(&self, i: usize) -> Option<u8> {
        self.bytes().get(i).copied()
    }

    fn starts(&self, i: usize, s: &str) -> bool {
        self.bytes()
            .get(i..)
            .is_some_and(|b| b.starts_with(s.as_bytes()))
    }

    fn char_at(&self, i: usize) -> Option<char> {
        self.text.get(i..)?.chars().next()
    }

    fn find(&self, i: usize, s: &str) -> Option<usize> {
        self.text.get(i..)?.find(s).map(|p| p + i)
    }

    /// The position to report a problem at byte `i` at.
    fn pos(&self, i: usize) -> usize {
        self.origin.unwrap_or(i)
    }

    fn err(&self, message: &str, i: usize) -> Error {
        error(message, self.pos(i))
    }

    fn skip_space(&self, mut i: usize) -> usize {
        while matches!(self.at(i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            i += 1;
        }
        i
    }

    /// The name at `i` and the position after it.
    fn name(self, i: usize) -> Option<(&'s str, usize)> {
        let rest = self.text.get(i..)?;
        let mut chars = rest.char_indices();
        let (_, first) = chars.next()?;
        if !is_name_start(first) {
            return None;
        }
        let len = chars
            .find(|&(_, c)| !is_name_char(c))
            .map_or(rest.len(), |(p, _)| p);
        Some((rest.get(..len)?, i + len))
    }
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == ':' || (!c.is_ascii() && !is_invalid_char(c))
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-' || c == '.'
}

/// Characters XML does not allow (most control characters).
fn is_invalid_char(c: char) -> bool {
    (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{fffe}' | '\u{ffff}')
}

impl Parser<'_> {
    /// The document: its prolog, the root element and what follows it.
    fn document(&mut self) -> Result<(), Error> {
        let src = Src {
            text: self.doc,
            origin: None,
        };
        let mut i = 0;
        if src.starts(0, "<?xml") && matches!(src.at(5), Some(b' ' | b'\t' | b'\n' | b'?')) {
            i = src
                .find(0, "?>")
                .ok_or_else(|| error("unclosed token", 0))?
                + 2;
        }
        let mut doctype = false;
        loop {
            i = src.skip_space(i);
            if i >= self.doc.len() {
                return Err(error("no element found", i));
            }
            if let Some(next) = Self::misc(src, i)? {
                i = next;
            } else if src.starts(i, "<!DOCTYPE") {
                if doctype {
                    return Err(error("syntax error", i));
                }
                doctype = true;
                i = self.doctype(src, i)?;
            } else if src.starts(i, "<") {
                if !src.char_at(i + 1).is_some_and(is_name_start) {
                    return Err(error(INVALID, i + 1));
                }
                i = self.markup(src, i, true)?;
                break;
            } else {
                let end = self.doc.get(i..).and_then(|r| r.find('<')).map(|p| p + i);
                return Err(match end {
                    Some(end) => error(INVALID, end),
                    None => error("syntax error", i),
                });
            }
        }
        loop {
            i = src.skip_space(i);
            if i >= self.doc.len() {
                return Ok(());
            }
            match Self::misc(src, i)? {
                Some(next) => i = next,
                None => return Err(error("junk after document element", i)),
            }
        }
    }

    /// A comment or processing instruction at `i`: the position after it.
    fn misc(src: Src<'_>, i: usize) -> Result<Option<usize>, Error> {
        if src.starts(i, "<!--") {
            let end = src
                .find(i + 4, "-->")
                .ok_or_else(|| src.err("unclosed token", i))?;
            return Ok(Some(end + 3));
        }
        if src.starts(i, "<?") {
            if src.starts(i + 2, "xml")
                && matches!(src.at(i + 5), Some(b' ' | b'\t' | b'\n' | b'?'))
            {
                return Err(src.err("XML or text declaration not at start of entity", i));
            }
            let end = src
                .find(i + 2, "?>")
                .ok_or_else(|| src.err("unclosed token", i))?;
            return Ok(Some(end + 2));
        }
        Ok(None)
    }

    /// The document type declaration at `i`, with the entities of its
    /// internal subset.
    fn doctype(&mut self, src: Src<'_>, i: usize) -> Result<usize, Error> {
        let syntax = |at| error("syntax error", at);
        let mut j = src.skip_space(i + 9);
        let (_, after) = src.name(j).ok_or_else(|| syntax(j))?;
        j = src.skip_space(after);
        if src.starts(j, "SYSTEM") || src.starts(j, "PUBLIC") {
            let literals = if src.starts(j, "PUBLIC") { 2 } else { 1 };
            j += 6;
            for _ in 0..literals {
                j = src.skip_space(j);
                let (_, end) = literal(src, j).ok_or_else(|| syntax(j))?;
                j = end;
            }
            self.undeclared_ok = true;
            j = src.skip_space(j);
        }
        if src.at(j) == Some(b'[') {
            j = self.internal_subset(src, j + 1)?;
            j = src.skip_space(j);
        }
        if src.at(j) != Some(b'>') {
            return Err(syntax(j));
        }
        Ok(j + 1)
    }

    /// The internal subset from `i` to its `]`: the position after that.
    fn internal_subset(&mut self, src: Src<'_>, mut i: usize) -> Result<usize, Error> {
        let syntax = |at| error("syntax error", at);
        loop {
            i = src.skip_space(i);
            match src.at(i) {
                None => return Err(error("unclosed token", i)),
                Some(b']') => return Ok(i + 1),
                Some(b'%') => {
                    // A parameter entity reference: declarations expat
                    // does not read.
                    let (_, end) = src.name(i + 1).ok_or_else(|| syntax(i))?;
                    if src.at(end) != Some(b';') {
                        return Err(syntax(end));
                    }
                    self.undeclared_ok = true;
                    i = end + 1;
                }
                _ => {
                    if let Some(next) = Self::misc(src, i)? {
                        i = next;
                    } else if src.starts(i, "<!ENTITY") {
                        i = self.entity_decl(src, i)?;
                    } else if src.starts(i, "<!") {
                        i = skip_decl(src, i)?;
                    } else {
                        return Err(syntax(i));
                    }
                }
            }
        }
    }

    /// An entity declaration at `i`: the position after it. The first
    /// declaration of a name counts.
    fn entity_decl(&mut self, src: Src<'_>, i: usize) -> Result<usize, Error> {
        let syntax = |at| error("syntax error", at);
        let mut j = src.skip_space(i + 8);
        let parameter = src.at(j) == Some(b'%');
        if parameter {
            j = src.skip_space(j + 1);
        }
        let (name, after) = src.name(j).ok_or_else(|| syntax(j))?;
        j = src.skip_space(after);
        let entity = if let Some((value, end)) = literal(src, j) {
            j = end;
            Entity::Internal(expand_char_refs(value).map_err(|at| error(INVALID, j + at))?)
        } else if src.starts(j, "SYSTEM") || src.starts(j, "PUBLIC") {
            let literals = if src.starts(j, "PUBLIC") { 2 } else { 1 };
            j += 6;
            for _ in 0..literals {
                j = src.skip_space(j);
                let (_, end) = literal(src, j).ok_or_else(|| syntax(j))?;
                j = end;
            }
            j = src.skip_space(j);
            if src.starts(j, "NDATA") {
                j = src.skip_space(j + 5);
                let (_, end) = src.name(j).ok_or_else(|| syntax(j))?;
                j = end;
            }
            Entity::External
        } else {
            return Err(syntax(j));
        };
        j = src.skip_space(j);
        if src.at(j) != Some(b'>') {
            return Err(syntax(j));
        }
        if !parameter && !self.entities.contains_key(name) {
            self.entities.insert(name.to_owned(), entity);
        }
        Ok(j + 1)
    }

    /// Markup from `i`: the root element (`root`: until it ends) or an
    /// entity's replacement text (to its end, with as many elements open
    /// at its end as at its start).
    fn markup(&mut self, src: Src<'_>, mut i: usize, root: bool) -> Result<usize, Error> {
        let depth = self.open.len();
        loop {
            if root && self.open.is_empty() && i > 0 && !self.elements.is_empty() {
                return Ok(i);
            }
            let Some(byte) = src.at(i) else {
                if root || self.open.len() < depth {
                    return Err(src.err("no element found", i));
                }
                if self.open.len() != depth {
                    return Err(src.err("asynchronous entity", i));
                }
                return Ok(i);
            };
            match byte {
                b'<' => {
                    if let Some(next) = Self::misc(src, i)? {
                        i = next;
                    } else if src.starts(i, "<![CDATA[") {
                        let end = src
                            .find(i + 9, "]]>")
                            .ok_or_else(|| src.err("unclosed CDATA section", self.doc.len()))?;
                        let text = src.text.get(i + 9..end).unwrap_or_default();
                        if let Some(p) = text.chars().position(is_invalid_char) {
                            let offset: usize = text.chars().take(p).map(char::len_utf8).sum();
                            return Err(src.err(INVALID, i + 9 + offset));
                        }
                        self.push_text(text);
                        i = end + 3;
                    } else if src.starts(i, "</") {
                        if self.open.len() <= depth {
                            return Err(src.err("asynchronous entity", i));
                        }
                        i = self.end_tag(src, i)?;
                    } else if src.starts(i, "<!") {
                        return Err(src.err(INVALID, i + 2));
                    } else {
                        i = self.start_tag(src, i)?;
                    }
                }
                b'&' => {
                    let (reference, end) = reference(src, i)?;
                    match reference {
                        Reference::Char(c) => {
                            let mut buf = [0; 4];
                            self.push_text(c.encode_utf8(&mut buf));
                        }
                        Reference::Entity(name) => self.entity_in_content(src, i, name)?,
                    }
                    i = end;
                }
                _ => {
                    let rest = src.text.get(i..).unwrap_or_default();
                    let len = rest.find(['<', '&']).unwrap_or(rest.len());
                    let text = rest.get(..len).unwrap_or_default();
                    if let Some(p) = text.find("]]>") {
                        return Err(src.err(INVALID, i + p + 2));
                    }
                    if let Some((p, _)) = text.char_indices().find(|&(_, c)| is_invalid_char(c)) {
                        return Err(src.err(INVALID, i + p));
                    }
                    if self.open.is_empty() {
                        // Text in an entity referred to outside the root.
                        return Err(src.err(INVALID, i));
                    }
                    let text = text.replace("\r\n", "\n").replace('\r', "\n");
                    self.push_text(&text);
                    i += len;
                }
            }
        }
    }

    /// Expands entity `name`, referred to at `i`, in content.
    fn entity_in_content(&mut self, src: Src<'_>, i: usize, name: &str) -> Result<(), Error> {
        let at = src.pos(i);
        let value = match self.entities.get(name) {
            Some(Entity::Internal(value)) => value.clone(),
            Some(Entity::External) => return Err(undefined(name, at)),
            None if self.undeclared_ok => return Err(undefined(name, at)),
            None => return Err(error("undefined entity", at)),
        };
        if self.expanding.iter().any(|n| n == name) {
            return Err(error("recursive entity reference", at));
        }
        self.spend(value.len(), at)?;
        self.expanding.push(name.to_owned());
        let inner = Src {
            text: &value,
            origin: Some(at),
        };
        let result = self.markup(inner, 0, false);
        self.expanding.pop();
        result.map(|_| ())
    }

    /// Accounts for an entity's `bytes`, expanded at `at`, and its depth.
    fn spend(&mut self, bytes: usize, at: usize) -> Result<(), Error> {
        if self.expanding.len() >= MAX_ENTITY_DEPTH {
            return Err(error("entity references nested too deeply", at));
        }
        self.budget = self.budget.checked_sub(bytes).ok_or_else(|| {
            error(
                "limit on input amplification factor (from DTD and entities) breached",
                at,
            )
        })?;
        Ok(())
    }

    /// Appends `text` to the open element's text or its last child's tail.
    fn push_text(&mut self, text: &str) {
        let Some(open) = self.open.last() else {
            return;
        };
        let last = self
            .elements
            .get(open.index)
            .and_then(|e| e.children.last().copied());
        let target = match last {
            Some(child) => self.elements.get_mut(child).map(|e| &mut e.tail),
            None => self.elements.get_mut(open.index).map(|e| &mut e.text),
        };
        if let Some(target) = target {
            target.push_str(text);
        }
    }

    /// A start tag at `i`: the position after it.
    fn start_tag(&mut self, src: Src<'_>, i: usize) -> Result<usize, Error> {
        let (name, mut j) = src.name(i + 1).ok_or_else(|| src.err(INVALID, i + 1))?;
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut seen = HashSet::default();
        let self_closing;
        loop {
            let before = j;
            j = src.skip_space(j);
            match src.at(j) {
                Some(b'>') => {
                    self_closing = false;
                    j += 1;
                    break;
                }
                Some(b'/') if src.at(j + 1) == Some(b'>') => {
                    self_closing = true;
                    j += 2;
                    break;
                }
                None => return Err(src.err("unclosed token", i)),
                _ => {}
            }
            if j == before {
                return Err(src.err(INVALID, j));
            }
            let (attr, after) = src.name(j).ok_or_else(|| src.err(INVALID, j))?;
            if !seen.insert(attr) {
                return Err(src.err("duplicate attribute", j));
            }
            let k = src.skip_space(after);
            if src.at(k) != Some(b'=') {
                return Err(src.err(INVALID, k));
            }
            let k = src.skip_space(k + 1);
            let quote = match src.at(k) {
                Some(q @ (b'"' | b'\'')) => q,
                None => return Err(src.err("unclosed token", i)),
                _ => return Err(src.err(INVALID, k)),
            };
            let mut value = String::new();
            j = self.attr_value(src, k + 1, quote, &mut value)?;
            attrs.push((attr.to_owned(), value));
        }
        self.element(src, i, name, attrs, self_closing)?;
        Ok(j)
    }

    /// The value of an attribute from `i` to `quote`, normalised as XML
    /// normalises attribute values: the position after the quote.
    fn attr_value(
        &mut self,
        src: Src<'_>,
        mut i: usize,
        quote: u8,
        value: &mut String,
    ) -> Result<usize, Error> {
        loop {
            let Some(byte) = src.at(i) else {
                if src.origin.is_some() {
                    return Ok(i);
                }
                return Err(src.err("unclosed token", i));
            };
            match byte {
                _ if byte == quote && src.origin.is_none() => return Ok(i + 1),
                b'<' => return Err(src.err(INVALID, i)),
                b'&' => {
                    let (reference, end) = reference(src, i)?;
                    match reference {
                        Reference::Char(c) => value.push(c),
                        Reference::Entity(name) => {
                            let at = src.pos(i);
                            let text = match self.entities.get(name) {
                                Some(Entity::Internal(text)) => text.clone(),
                                Some(Entity::External) => {
                                    return Err(error(
                                        "reference to external entity in attribute",
                                        at,
                                    ));
                                }
                                None if self.undeclared_ok => return Err(undefined(name, at)),
                                None => return Err(error("undefined entity", at)),
                            };
                            if self.expanding.iter().any(|n| n == name) {
                                return Err(error("recursive entity reference", at));
                            }
                            self.spend(text.len(), at)?;
                            self.expanding.push(name.to_owned());
                            let inner = Src {
                                text: &text,
                                origin: Some(at),
                            };
                            let result = self.attr_value(inner, 0, quote, value);
                            self.expanding.pop();
                            result?;
                        }
                    }
                    i = end;
                }
                b'\r' => {
                    value.push(' ');
                    i += if src.at(i + 1) == Some(b'\n') { 2 } else { 1 };
                }
                b'\t' | b'\n' => {
                    value.push(' ');
                    i += 1;
                }
                _ => {
                    let c = src.char_at(i).unwrap_or('\u{fffd}');
                    if is_invalid_char(c) {
                        return Err(src.err(INVALID, i));
                    }
                    value.push(c);
                    i += c.len_utf8();
                }
            }
        }
    }

    /// Makes element `name` (its start tag at `i`) with its attributes,
    /// resolving their namespaces, and opens it unless `empty`.
    fn element(
        &mut self,
        src: Src<'_>,
        i: usize,
        name: &str,
        attrs: Vec<(String, String)>,
        empty: bool,
    ) -> Result<(), Error> {
        if self.open.is_empty() && !self.elements.is_empty() {
            return Err(src.err("junk after document element", i));
        }
        let scope = self.scopes.len();
        let mut plain = Vec::new();
        for (attr, value) in attrs {
            let prefix = if attr == "xmlns" {
                ""
            } else if let Some(prefix) = attr.strip_prefix("xmlns:") {
                prefix
            } else {
                plain.push((attr, value));
                continue;
            };
            self.bindings
                .entry(prefix.to_owned())
                .or_default()
                .push(value);
            self.scopes.push(prefix.to_owned());
        }
        let unbound = || src.err("unbound prefix", i);
        let tag = match name.split_once(':') {
            Some((prefix, local)) => {
                let uri = self.namespace(prefix).ok_or_else(unbound)?;
                format!("{{{uri}}}{local}")
            }
            None => match self.namespace("") {
                Some(uri) if !uri.is_empty() => format!("{{{uri}}}{name}"),
                _ => name.to_owned(),
            },
        };
        let mut resolved: Vec<(String, String)> = Vec::new();
        let mut seen = HashSet::default();
        for (attr, value) in plain {
            let attr = match attr.split_once(':') {
                Some((prefix, local)) => {
                    let uri = self.namespace(prefix).ok_or_else(unbound)?;
                    format!("{{{uri}}}{local}")
                }
                None => attr,
            };
            if !seen.insert(attr.clone()) {
                return Err(src.err("duplicate attribute", i));
            }
            resolved.push((attr, value));
        }
        let index = self.elements.len();
        self.elements.push(Element {
            tag,
            attrs: resolved,
            ..Element::default()
        });
        if let Some(parent) = self
            .open
            .last()
            .and_then(|o| self.elements.get_mut(o.index))
        {
            parent.children.push(index);
        }
        if empty {
            self.unbind(scope);
        } else {
            self.open.push(Open {
                index,
                name: name.to_owned(),
                scope,
            });
        }
        Ok(())
    }

    /// The URI bound to `prefix` (empty: the default namespace).
    fn namespace(&self, prefix: &str) -> Option<String> {
        if prefix == "xml" {
            return Some(XML_NS.to_owned());
        }
        self.bindings.get(prefix)?.last().cloned()
    }

    /// Undoes the namespace bindings made after the first `scope`.
    fn unbind(&mut self, scope: usize) {
        for prefix in self.scopes.drain(scope..) {
            if let Some(uris) = self.bindings.get_mut(&prefix) {
                uris.pop();
            }
        }
    }

    /// An end tag at `i`: the position after it.
    fn end_tag(&mut self, src: Src<'_>, i: usize) -> Result<usize, Error> {
        let (name, after) = src.name(i + 2).ok_or_else(|| src.err(INVALID, i + 2))?;
        if self.open.last().is_none_or(|o| o.name != name) {
            return Err(src.err("mismatched tag", i + 2));
        }
        let j = src.skip_space(after);
        match src.at(j) {
            Some(b'>') => {}
            None => return Err(src.err("unclosed token", i)),
            _ => return Err(src.err(INVALID, j)),
        }
        if let Some(open) = self.open.pop() {
            self.unbind(open.scope);
        }
        Ok(j + 1)
    }
}

/// `ElementTree`'s error for an entity expat leaves to it.
fn undefined(name: &str, at: usize) -> Error {
    Error {
        message: format!("undefined entity &{name};"),
        at,
    }
}

/// A quoted literal at `i`: its text and the position after it.
fn literal(src: Src<'_>, i: usize) -> Option<(&str, usize)> {
    let quote = match src.at(i)? {
        q @ (b'"' | b'\'') => q as char,
        _ => return None,
    };
    let end = src.text.get(i + 1..)?.find(quote)? + i + 1;
    Some((src.text.get(i + 1..end)?, end + 1))
}

/// Skips a markup declaration other than an entity's at `i`.
fn skip_decl(src: Src<'_>, mut i: usize) -> Result<usize, Error> {
    let start = i;
    let mut quote = None;
    while let Some(byte) = src.at(i) {
        match (quote, byte) {
            (None, b'"' | b'\'') => quote = Some(byte),
            (Some(q), _) if q == byte => quote = None,
            (None, b'>') => return Ok(i + 1),
            _ => {}
        }
        i += 1;
    }
    Err(src.err("unclosed token", start))
}

/// A character or entity reference.
enum Reference<'s> {
    Char(char),
    Entity(&'s str),
}

/// The reference at `i` (at `&`) and the position after it.
fn reference(src: Src<'_>, i: usize) -> Result<(Reference<'_>, usize), Error> {
    if src.at(i + 1) == Some(b'#') {
        let hex = src.at(i + 2) == Some(b'x');
        let start = i + if hex { 3 } else { 2 };
        let mut j = start;
        while src.at(j).is_some_and(|b| {
            if hex {
                b.is_ascii_hexdigit()
            } else {
                b.is_ascii_digit()
            }
        }) {
            j += 1;
        }
        if j == start || src.at(j) != Some(b';') {
            return Err(src.err(INVALID, j));
        }
        let digits = src.text.get(start..j).unwrap_or_default();
        let c = u32::from_str_radix(digits, if hex { 16 } else { 10 })
            .ok()
            .and_then(char::from_u32)
            .filter(|&c| !is_invalid_char(c) && c != '\0')
            .ok_or_else(|| src.err("reference to invalid character number", i))?;
        return Ok((Reference::Char(c), j + 1));
    }
    let (name, end) = src.name(i + 1).ok_or_else(|| src.err(INVALID, i + 1))?;
    if src.at(end) != Some(b';') {
        return Err(src.err(INVALID, end));
    }
    let c = match name {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "apos" => '\'',
        "quot" => '"',
        _ => return Ok((Reference::Entity(name), end + 1)),
    };
    Ok((Reference::Char(c), end + 1))
}

/// An entity's value with its character references replaced (entity
/// references stay); the error is the offset of a malformed reference.
fn expand_char_refs(value: &str) -> Result<String, usize> {
    let src = Src {
        text: value,
        origin: None,
    };
    let mut out = String::new();
    let mut i = 0;
    while let Some(p) = src.find(i, "&#") {
        out.push_str(value.get(i..p).unwrap_or_default());
        match reference(src, p) {
            Ok((Reference::Char(c), end)) => {
                out.push(c);
                i = end;
            }
            _ => return Err(p),
        }
    }
    out.push_str(value.get(i..).unwrap_or_default());
    Ok(out)
}

/// The standard base64 encoding of `data`, with padding.
pub(crate) fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        for (k, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if k <= chunk.len() {
                let index = ((n >> shift) & 63) as usize;
                out.push(char::from(ALPHABET.get(index).copied().unwrap_or(b'A')));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(text: &str) -> String {
        match parse(text) {
            Ok(svg) => svg.to_xml(),
            Err(e) => format!("ERR {e}"),
        }
    }

    /// The results of Python's `ElementTree.fromstring` and `tostring`
    /// (with docutils' registered namespaces) for the same input.
    const CASES: &[(&str, &str)] = &[
        ("", "ERR no element found: line 1, column 0"),
        ("x", "ERR syntax error: line 1, column 0"),
        ("<svg>", "ERR no element found: line 1, column 5"),
        ("<svg></g>", "ERR mismatched tag: line 1, column 7"),
        (
            "<svg/><a/>",
            "ERR junk after document element: line 1, column 6",
        ),
        (
            "<svg a=\"1\" a=\"2\"/>",
            "ERR duplicate attribute: line 1, column 11",
        ),
        ("<svg>&foo;</svg>", "ERR undefined entity: line 1, column 5"),
        ("<p:svg/>", "ERR unbound prefix: line 1, column 0"),
        ("<svg>\n  <é/></x>", "ERR mismatched tag: line 2, column 8"),
        (
            "<svg a=1/>",
            "ERR not well-formed (invalid token): line 1, column 7",
        ),
        (
            "<svg>&#0;</svg>",
            "ERR reference to invalid character number: line 1, column 5",
        ),
        ("<svg><![CDATA[a<b]]></svg>", "<svg>a&lt;b</svg>"),
        (
            "<?xml version=\"1.0\"?>\n<!-- c --><!DOCTYPE svg [<!ENTITY e \"v&amp;x\">]><svg xmlns=\"http://www.w3.org/2000/svg\" a=\"&e;\tq\nz\">t&e;<!--c--><?pi x?>u\nv<g xmlns:foo=\"urn:foo\" foo:x=\"1\"><foo:b/></g></svg>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:ns1=\"urn:foo\" a=\"v&amp;x q z\">tv&amp;xu\nv<g ns1:x=\"1\"><ns1:b /></g></svg>",
        ),
        (
            "<svg xmlns:a=\"urn:a\" xmlns:b=\"urn:b\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><b:x a:y=\"&quot;&lt;&gt;\"/><a:z/><dc:t/></svg>",
            "<svg xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:ns0=\"urn:b\" xmlns:ns1=\"urn:a\"><ns0:x ns1:y=\"&quot;&lt;&gt;\" /><ns1:z /><dc:t /></svg>",
        ),
        ("\u{feff}<svg/>", "<svg />"),
        (
            "<svg>a</svg>x",
            "ERR junk after document element: line 1, column 12",
        ),
        (
            "<svg>]]></svg>",
            "ERR not well-formed (invalid token): line 1, column 7",
        ),
        (
            "<svg xml:space=\"preserve\"/>",
            "<svg xml:space=\"preserve\" />",
        ),
        (
            "<svg><a b=\"<\"/></svg>",
            "ERR not well-formed (invalid token): line 1, column 11",
        ),
        (
            "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\"><svg>&nbsp;</svg>",
            "ERR undefined entity &nbsp;: line 1, column 103",
        ),
        (
            "<!DOCTYPE svg [<!ENTITY % p \"x\"> <!ENTITY e \"<b/>\">]><svg>&e;</svg>",
            "<svg><b /></svg>",
        ),
        ("<svg>&#x41;&#66;</svg>", "<svg>AB</svg>"),
        ("<svg><!-- x", "ERR unclosed token: line 1, column 5"),
        (
            "< svg/>",
            "ERR not well-formed (invalid token): line 1, column 1",
        ),
        ("<svg", "ERR unclosed token: line 1, column 0"),
        (
            "<svg>&amp</svg>",
            "ERR not well-formed (invalid token): line 1, column 9",
        ),
        (
            " <?xml version=\"1.0\"?><svg/>",
            "ERR XML or text declaration not at start of entity: line 1, column 1",
        ),
        ("<svg/>\n<!--c-->\n ", "<svg />"),
        (
            "x<svg/>",
            "ERR not well-formed (invalid token): line 1, column 1",
        ),
        (
            " x<svg/>",
            "ERR not well-formed (invalid token): line 1, column 2",
        ),
        (
            "<svg>\x01</svg>",
            "ERR not well-formed (invalid token): line 1, column 5",
        ),
        ("<svg a=\"&#10;b\nc\"/>", "<svg a=\"&#10;b c\" />"),
        (
            "<svg xmlns:p=\"urn:p\" p:a=\"1\" xmlns:q=\"urn:p\" q:a=\"2\"/>",
            "ERR duplicate attribute: line 1, column 0",
        ),
        ("<svg><p:x/></svg>", "ERR unbound prefix: line 1, column 5"),
        ("<svg p:a=\"1\"/>", "ERR unbound prefix: line 1, column 0"),
        (
            "<!DOCTYPE svg [<!ENTITY e SYSTEM \"x.ent\">]><svg>&e;</svg>",
            "ERR undefined entity &e;: line 1, column 48",
        ),
        (
            "<!DOCTYPE svg [<!ENTITY e \"&e;\">]><svg>&e;</svg>",
            "ERR recursive entity reference: line 1, column 39",
        ),
        (
            "<!DOCTYPE svg [<!ENTITY e \"<b>\">]><svg>&e;</b></svg>",
            "ERR asynchronous entity: line 1, column 39",
        ),
        (
            "<svg><![CDATA[x</svg>",
            "ERR unclosed CDATA section: line 1, column 21",
        ),
        (
            "<svg><!DOCTYPE x></svg>",
            "ERR not well-formed (invalid token): line 1, column 7",
        ),
        ("<svg></svg >", "<svg />"),
        (
            "<svg></svg x>",
            "ERR not well-formed (invalid token): line 1, column 11",
        ),
        ("<svg><a></a ></svg>", "<svg><a /></svg>"),
        (
            "<svg a=\"1\"b=\"2\"/>",
            "ERR not well-formed (invalid token): line 1, column 10",
        ),
        ("<svg a = \"1\" />", "<svg a=\"1\" />"),
        (
            "<!DOCTYPE svg><!DOCTYPE svg><svg/>",
            "ERR syntax error: line 1, column 14",
        ),
        (
            "<svg xmlns=\"urn:x\"><a xmlns=\"\"/></svg>",
            "<ns0:svg xmlns:ns0=\"urn:x\"><a /></ns0:svg>",
        ),
        (
            "<svg><?xml version=\"1.0\"?></svg>",
            "ERR XML or text declaration not at start of entity: line 1, column 5",
        ),
        ("<svg a=\"x\"\n/>", "<svg a=\"x\" />"),
        (
            "<svg>&#xD800;</svg>",
            "ERR reference to invalid character number: line 1, column 5",
        ),
        (
            "<svg>&#65</svg>",
            "ERR not well-formed (invalid token): line 1, column 9",
        ),
        (
            "<!DOCTYPE svg [ %pe; ]><svg>&u;</svg>",
            "ERR undefined entity &u;: line 1, column 28",
        ),
        (
            "<!DOCTYPE svg [<!ENTITY e \"&#60;b/&#62;\">]><svg>&e;</svg>",
            "<svg><b /></svg>",
        ),
        (
            "<!DOCTYPE svg [<!ENTITY e \"x\">]><svg a=\"&e;&#x9;\"/>",
            "<svg a=\"x&#09;\" />",
        ),
        (
            "<!DOCTYPE svg [<!ENTITY e \"a\tb\">]><svg a=\"&e;\"/>",
            "<svg a=\"a b\" />",
        ),
        (
            "<svg>a<!--x-->b<g/>c<!--y-->d</svg>",
            "<svg>ab<g />cd</svg>",
        ),
        ("<svg>é😀</svg>\n", "<svg>é😀</svg>"),
        (
            "<svg:svg xmlns:svg=\"http://www.w3.org/2000/svg\"/>",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" />",
        ),
        (
            "<svg xmlns:xl=\"http://www.w3.org/1999/xlink\" xl:href=\"#a\"/>",
            "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\" xlink:href=\"#a\" />",
        ),
    ];

    #[test]
    fn matches_element_tree() {
        for &(input, expected) in CASES {
            assert_eq!(roundtrip(input), expected, "{input:?}");
        }
    }

    #[test]
    fn entity_expansion_is_bounded() {
        let mut doc = String::from("<!DOCTYPE svg [<!ENTITY a \"xxxxxxxxxx\">");
        let mut prev = 'a';
        for name in 'b'..='j' {
            let refs = format!("&{prev};").repeat(10);
            let _ = write!(doc, "<!ENTITY {name} \"{refs}\">");
            prev = name;
        }
        doc.push_str("]><svg>&j;</svg>");
        let err = parse(&doc).map(|s| s.to_xml()).unwrap_err();
        assert!(
            err.starts_with("limit on input amplification factor"),
            "{err}"
        );
    }

    #[test]
    fn prepares_like_docutils() {
        let mut svg = parse(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" style=\"color: red; width: 1px\" class=\"a\">\n <rect/></svg>",
        )
        .unwrap();
        svg.prepare(&Prepare {
            style: Some("width: 2em; height: 3em;"),
            width: Some("10"),
            height: None,
            classes: Some(vec!["b".into(), "align-left".into()]),
            alt: Some("A & B"),
        });
        assert_eq!(
            svg.to_xml(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" style=\"color: red; width: 2em; height: 3em;\" class=\"a b align-left\" width=\"10\">\n <title>A &amp; B</title><rect /></svg>"
        );
    }

    #[test]
    fn decodes_like_python() {
        assert_eq!(decode(b"a\r\nb\rc").unwrap(), "a\nb\nc");
        assert_eq!(
            decode(b"\xff").unwrap_err(),
            "'utf-8' codec can't decode byte 0xff in position 0: invalid start byte"
        );
        assert_eq!(
            decode(b"a\xc3(").unwrap_err(),
            "'utf-8' codec can't decode byte 0xc3 in position 1: invalid continuation byte"
        );
        assert_eq!(
            decode(b"ab\xe2\x82").unwrap_err(),
            "'utf-8' codec can't decode bytes in position 2-3: unexpected end of data"
        );
    }

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
