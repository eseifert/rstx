// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parts of Python's `xml.etree.ElementTree` that docutils' ODT writer
//! uses: elements with text and tails, `fromstring` (with namespaces
//! expanded to `{uri}local`) and `tostring`, which gives namespaces the
//! prefixes `ElementTree` gives them.

use std::borrow::Cow;
use std::fmt::Write as _;

/// A tag or attribute name: borrowed for the writer's literal names.
type Name = Cow<'static, str>;

/// An element of a [`Tree`].
pub(super) type El = usize;

/// An element: its tag, attributes (in insertion order), text, tail and
/// children, as `ElementTree`'s.
#[derive(Debug, Clone, Default)]
struct Element {
    tag: Name,
    attrs: Vec<(Name, String)>,
    text: Option<String>,
    tail: Option<String>,
    children: Vec<El>,
    parent: Option<El>,
}

/// An arena of elements.
#[derive(Debug, Default)]
pub(super) struct Tree {
    elements: Vec<Element>,
    /// The namespace declarations parsed (prefix and URI), the first of
    /// each URI.
    prefixes: Vec<(String, String)>,
}

/// The namespaces `ElementTree` knows prefixes for
/// (`ElementTree._namespace_map`).
pub(super) const REGISTERED: &[(&str, &str)] = &[
    ("http://www.w3.org/XML/1998/namespace", "xml"),
    ("http://www.w3.org/1999/xhtml", "html"),
    ("http://www.w3.org/1999/02/22-rdf-syntax-ns#", "rdf"),
    ("http://schemas.xmlsoap.org/wsdl/", "wsdl"),
    ("http://www.w3.org/2001/XMLSchema", "xs"),
    ("http://www.w3.org/2001/XMLSchema-instance", "xsi"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
];

impl Tree {
    /// Gives back the arena's spare capacity, once no element is added any
    /// more: up to half of it, as it grows by doubling.
    pub(super) fn shrink_to_fit(&mut self) {
        self.elements.shrink_to_fit();
    }

    /// A new element without a parent (`Element`).
    pub(super) fn element(&mut self, tag: impl Into<Name>, attrs: &[(&'static str, &str)]) -> El {
        self.elements.push(Element {
            tag: tag.into(),
            attrs: attrs
                .iter()
                .map(|&(k, v)| (Cow::Borrowed(k), v.to_owned()))
                .collect(),
            ..Element::default()
        });
        self.elements.len() - 1
    }

    /// A new last child of `parent` (`SubElement`).
    pub(super) fn sub(
        &mut self,
        parent: El,
        tag: impl Into<Name>,
        attrs: &[(&'static str, &str)],
    ) -> El {
        let el = self.element(tag, attrs);
        self.append(parent, el);
        el
    }

    fn get(&self, el: El) -> Option<&Element> {
        self.elements.get(el)
    }

    fn get_mut(&mut self, el: El) -> Option<&mut Element> {
        self.elements.get_mut(el)
    }

    /// Appends `child` to `parent`'s children.
    pub(super) fn append(&mut self, parent: El, child: El) {
        if let Some(p) = self.get_mut(parent) {
            p.children.push(child);
        }
        if let Some(c) = self.get_mut(child) {
            c.parent = Some(parent);
        }
    }

    /// Inserts `child` at `index` of `parent`'s children.
    pub(super) fn insert(&mut self, parent: El, index: usize, child: El) {
        if let Some(p) = self.get_mut(parent) {
            let index = index.min(p.children.len());
            p.children.insert(index, child);
        }
        if let Some(c) = self.get_mut(child) {
            c.parent = Some(parent);
        }
    }

    /// Removes `child` from `parent`'s children.
    pub(super) fn remove(&mut self, parent: El, child: El) {
        if let Some(p) = self.get_mut(parent)
            && let Some(i) = p.children.iter().position(|&c| c == child)
        {
            p.children.remove(i);
        }
    }

    pub(super) fn parent(&self, el: El) -> Option<El> {
        self.get(el).and_then(|e| e.parent)
    }

    pub(super) fn children(&self, el: El) -> &[El] {
        self.get(el).map_or(&[], |e| e.children.as_slice())
    }

    pub(super) fn last_child(&self, el: El) -> Option<El> {
        self.children(el).last().copied()
    }

    pub(super) fn tag(&self, el: El) -> &str {
        self.get(el).map_or("", |e| e.tag.as_ref())
    }

    pub(super) fn set_tag(&mut self, el: El, tag: &str) {
        if let Some(e) = self.get_mut(el) {
            e.tag = Cow::Owned(tag.to_owned());
        }
    }

    pub(super) fn attrs(&self, el: El) -> Vec<(&str, &str)> {
        self.get(el).map_or_else(Vec::new, |e| {
            e.attrs
                .iter()
                .map(|(k, v)| (k.as_ref(), v.as_str()))
                .collect()
        })
    }

    /// The namespace declarations parsed, with their prefixes.
    pub(super) fn prefixes(&self) -> &[(String, String)] {
        &self.prefixes
    }

    pub(super) fn attr(&self, el: El, key: &str) -> Option<&str> {
        self.get(el)?
            .attrs
            .iter()
            .find(|(k, _)| k.as_ref() == key)
            .map(|(_, v)| v.as_str())
    }

    /// Sets attribute `key`, in its place if it exists.
    pub(super) fn set(&mut self, el: El, key: &str, value: &str) {
        let Some(e) = self.get_mut(el) else {
            return;
        };
        match e.attrs.iter_mut().find(|(k, _)| k.as_ref() == key) {
            Some((_, v)) => value.clone_into(v),
            None => e.attrs.push((Cow::Owned(key.to_owned()), value.to_owned())),
        }
    }

    pub(super) fn clear_attrs(&mut self, el: El) {
        if let Some(e) = self.get_mut(el) {
            e.attrs.clear();
        }
    }

    pub(super) fn text(&self, el: El) -> Option<&str> {
        self.get(el)?.text.as_deref()
    }

    pub(super) fn set_text(&mut self, el: El, text: Option<String>) {
        if let Some(e) = self.get_mut(el) {
            e.text = text;
        }
    }

    pub(super) fn push_text(&mut self, el: El, text: &str) {
        if let Some(e) = self.get_mut(el) {
            e.text.get_or_insert_with(String::new).push_str(text);
        }
    }

    pub(super) fn tail(&self, el: El) -> Option<&str> {
        self.get(el)?.tail.as_deref()
    }

    pub(super) fn set_tail(&mut self, el: El, tail: Option<String>) {
        if let Some(e) = self.get_mut(el) {
            e.tail = tail;
        }
    }

    pub(super) fn push_tail(&mut self, el: El, text: &str) {
        if let Some(e) = self.get_mut(el) {
            e.tail.get_or_insert_with(String::new).push_str(text);
        }
    }

    /// A copy of `el` and its descendants, without a parent
    /// (`copy.deepcopy`).
    pub(super) fn deep_copy(&mut self, el: El) -> El {
        let Some(original) = self.get(el).cloned() else {
            return self.element("", &[]);
        };
        let copy = self.element("", &[]);
        let children: Vec<El> = original
            .children
            .iter()
            .map(|&c| self.deep_copy(c))
            .collect();
        if let Some(e) = self.get_mut(copy) {
            *e = Element {
                children: Vec::new(),
                parent: None,
                ..original
            };
        }
        for child in children {
            self.append(copy, child);
        }
        copy
    }

    /// `el` and its descendants in document order (`Element.iter`).
    pub(super) fn descendants(&self, el: El) -> Vec<El> {
        let mut out = Vec::new();
        let mut stack = vec![el];
        while let Some(e) = stack.pop() {
            out.push(e);
            stack.extend(self.children(e).iter().rev());
        }
        out
    }

    /// `el` as `ElementTree` writes it (`tostring`): namespaces get the
    /// prefixes of `registered`, or `ns0`, `ns1`, ...; with `ascii`, other
    /// characters are written as character references.
    pub(super) fn to_string(&self, el: El, registered: &[(&str, &str)], ascii: bool) -> String {
        let namespaces = self.namespaces(el, registered);
        let mut out = String::new();
        self.write(el, &namespaces, true, &mut out);
        if ascii {
            let mut escaped = String::with_capacity(out.len());
            for c in out.chars() {
                if c.is_ascii() {
                    escaped.push(c);
                } else {
                    let _ = write!(escaped, "&#{};", u32::from(c));
                }
            }
            return escaped;
        }
        out
    }

    /// The prefixes of the namespaces of `el`'s tags and attribute names
    /// (`ElementTree._namespaces`), by URI, in order of their first use.
    fn namespaces(&self, el: El, registered: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut namespaces: Vec<(String, String)> = Vec::new();
        let mut add = |name: &str| {
            let Some(rest) = name.strip_prefix('{') else {
                return;
            };
            let Some((uri, _)) = rest.split_once('}') else {
                return;
            };
            if namespaces.iter().any(|(u, _)| u == uri) {
                return;
            }
            let prefix = registered.iter().find(|(u, _)| *u == uri).map_or_else(
                || format!("ns{}", namespaces.len()),
                |(_, p)| (*p).to_owned(),
            );
            namespaces.push((uri.to_owned(), prefix));
        };
        for e in self.descendants(el) {
            add(self.tag(e));
            if let Some(element) = self.get(e) {
                for (key, _) in &element.attrs {
                    add(key);
                }
            }
        }
        namespaces
    }

    fn write(&self, el: El, namespaces: &[(String, String)], root: bool, out: &mut String) {
        let Some(element) = self.get(el) else {
            return;
        };
        out.push('<');
        push_qname(out, &element.tag, namespaces);
        if root {
            let mut declarations: Vec<&(String, String)> = namespaces
                .iter()
                .filter(|(_, prefix)| prefix != "xml")
                .collect();
            declarations.sort_by(|a, b| a.1.cmp(&b.1));
            for (uri, prefix) in declarations {
                out.push_str(" xmlns:");
                out.push_str(prefix);
                out.push_str("=\"");
                push_escaped(out, uri, true);
                out.push('"');
            }
        }
        for (key, value) in &element.attrs {
            out.push(' ');
            push_qname(out, key, namespaces);
            out.push_str("=\"");
            push_escaped(out, value, true);
            out.push('"');
        }
        let text = element.text.as_deref().filter(|t| !t.is_empty());
        if text.is_some() || !element.children.is_empty() {
            out.push('>');
            if let Some(text) = text {
                push_escaped(out, text, false);
            }
            for &child in &element.children {
                self.write(child, namespaces, false, out);
            }
            out.push_str("</");
            push_qname(out, &element.tag, namespaces);
            out.push('>');
        } else {
            out.push_str(" />");
        }
        if let Some(tail) = element.tail.as_deref().filter(|t| !t.is_empty()) {
            push_escaped(out, tail, false);
        }
    }

    /// Parses `xml` into new elements (`ElementTree.fromstring`) and
    /// returns the root, or a message why it is not well-formed.
    pub(super) fn parse(&mut self, xml: &str) -> Result<El, String> {
        Parser {
            tree: self,
            src: xml,
            pos: 0,
            scopes: Vec::new(),
        }
        .document()
    }
}

/// Appends `name` with its `{uri}` replaced by the namespace's prefix.
fn push_qname(out: &mut String, name: &str, namespaces: &[(String, String)]) {
    if let Some(rest) = name.strip_prefix('{')
        && let Some((uri, local)) = rest.split_once('}')
        && let Some((_, prefix)) = namespaces.iter().find(|(u, _)| u == uri)
    {
        out.push_str(prefix);
        out.push(':');
        out.push_str(local);
        return;
    }
    out.push_str(name);
}

/// `ElementTree._escape_cdata`.
pub(super) fn escape_cdata(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_escaped(&mut out, text, false);
    out
}

/// Appends `text` escaped as `ElementTree._escape_cdata` or, for
/// `attribute`s, `_escape_attrib` escapes it: runs without special bytes
/// are copied at once.
fn push_escaped(out: &mut String, text: &str, attribute: bool) {
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        let replacement = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' if attribute => "&quot;",
            b'\r' if attribute => "&#13;",
            b'\n' if attribute => "&#10;",
            b'\t' if attribute => "&#09;",
            _ => continue,
        };
        out.push_str(text.get(start..i).unwrap_or_default());
        out.push_str(replacement);
        start = i + 1;
    }
    out.push_str(text.get(start..).unwrap_or_default());
}

/// A parser of well-formed XML without a DTD, as expat reads it for
/// `ElementTree`: comments and processing instructions are dropped, and
/// names get their namespaces.
struct Parser<'t, 's> {
    tree: &'t mut Tree,
    src: &'s str,
    pos: usize,
    /// The namespace declarations of the open elements: prefix (empty for
    /// the default namespace) and URI.
    scopes: Vec<Vec<(String, String)>>,
}

/// The deepest nesting of elements the parser reads (it recurses).
const MAX_DEPTH: usize = 512;

impl Parser<'_, '_> {
    fn rest(&self) -> &str {
        self.src.get(self.pos..).unwrap_or_default()
    }

    fn error(&self, what: &str) -> String {
        let line = self
            .src
            .get(..self.pos)
            .map_or(1, |s| s.matches('\n').count() + 1);
        format!("{what}: line {line}")
    }

    fn skip(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.pos += prefix.len();
            true
        } else {
            false
        }
    }

    fn skip_until(&mut self, end: &str) -> Result<(), String> {
        match self.rest().find(end) {
            Some(i) => {
                self.pos += i + end.len();
                Ok(())
            }
            None => Err(self.error("unclosed token")),
        }
    }

    fn skip_space(&mut self) {
        let n = self.rest().len() - self.rest().trim_start_matches(is_space).len();
        self.pos += n;
    }

    /// Comments, processing instructions and white space outside the root.
    fn misc(&mut self) -> Result<(), String> {
        loop {
            self.skip_space();
            if self.skip("<!--") {
                self.skip_until("-->")?;
            } else if self.skip("<?") {
                self.skip_until("?>")?;
            } else if self.rest().starts_with("<!DOCTYPE") {
                return Err(self.error("document types are not supported"));
            } else {
                return Ok(());
            }
        }
    }

    fn document(mut self) -> Result<El, String> {
        self.misc()?;
        if !self.rest().starts_with('<') {
            return Err(self.error("syntax error"));
        }
        let root = self.element()?;
        self.misc()?;
        if self.rest().is_empty() {
            Ok(root)
        } else {
            Err(self.error("junk after document element"))
        }
    }

    fn name(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| is_space(c) || matches!(c, '=' | '>' | '/' | '<' | '"' | '\''))
            .unwrap_or(rest.len());
        if end == 0 {
            return Err(self.error("not well-formed (invalid token)"));
        }
        let name = rest.get(..end).unwrap_or_default().to_owned();
        self.pos += end;
        Ok(name)
    }

    /// The expanded name of `name`: `{uri}local` for names in a
    /// namespace (unprefixed attributes are in none).
    fn expand(&self, name: &str, attribute: bool) -> Result<String, String> {
        let (prefix, local) = match name.split_once(':') {
            Some((prefix, local)) => (prefix, local),
            None if attribute => return Ok(name.to_owned()),
            None => ("", name),
        };
        if prefix == "xml" {
            return Ok(format!("{{http://www.w3.org/XML/1998/namespace}}{local}"));
        }
        let uri = self
            .scopes
            .iter()
            .rev()
            .flatten()
            .find(|(p, _)| p == prefix)
            .map(|(_, uri)| uri.as_str());
        match uri {
            Some("") | None if prefix.is_empty() => Ok(local.to_owned()),
            Some(uri) => Ok(format!("{{{uri}}}{local}")),
            None => Err(self.error("unbound prefix")),
        }
    }

    fn element(&mut self) -> Result<El, String> {
        if self.scopes.len() >= MAX_DEPTH {
            return Err(self.error("elements nested too deeply"));
        }
        self.skip("<");
        let raw_tag = self.name()?;
        let mut raw_attrs = Vec::new();
        let mut declarations = Vec::new();
        let empty = loop {
            self.skip_space();
            if self.skip("/>") {
                break true;
            }
            if self.skip(">") {
                break false;
            }
            let name = self.name()?;
            self.skip_space();
            if !self.skip("=") {
                return Err(self.error("not well-formed (invalid token)"));
            }
            self.skip_space();
            let value = self.attribute_value()?;
            if name == "xmlns" {
                declarations.push((String::new(), value));
            } else if let Some(prefix) = name.strip_prefix("xmlns:") {
                if !self.tree.prefixes.iter().any(|(_, uri)| *uri == value) {
                    self.tree.prefixes.push((prefix.to_owned(), value.clone()));
                }
                declarations.push((prefix.to_owned(), value));
            } else {
                raw_attrs.push((name, value));
            }
        };
        self.scopes.push(declarations);
        let tag = self.expand(&raw_tag, false)?;
        let mut attrs = Vec::new();
        for (name, value) in raw_attrs {
            let name = self.expand(&name, true)?;
            if attrs.iter().any(|(n, _): &(Name, String)| *n == name) {
                return Err(self.error("duplicate attribute"));
            }
            attrs.push((Cow::Owned(name), value));
        }
        let el = self.tree.element(tag, &[]);
        if let Some(e) = self.tree.get_mut(el) {
            e.attrs = attrs;
        }
        if !empty {
            self.content(el)?;
            let end = self.name()?;
            if end != raw_tag {
                return Err(self.error("mismatched tag"));
            }
            self.skip_space();
            if !self.skip(">") {
                return Err(self.error("not well-formed (invalid token)"));
            }
        }
        self.scopes.pop();
        Ok(el)
    }

    /// The content of `el` up to its end tag's name.
    fn content(&mut self, el: El) -> Result<(), String> {
        let mut last: Option<El> = None;
        loop {
            if self.rest().is_empty() {
                return Err(self.error("no element found"));
            }
            if self.skip("</") {
                return Ok(());
            }
            if self.skip("<!--") {
                self.skip_until("-->")?;
                continue;
            }
            if self.skip("<?") {
                self.skip_until("?>")?;
                continue;
            }
            let text = if self.skip("<![CDATA[") {
                let rest = self.rest();
                let end = rest
                    .find("]]>")
                    .ok_or_else(|| self.error("unclosed CDATA section"))?;
                let text = rest.get(..end).unwrap_or_default().to_owned();
                self.pos += end + 3;
                text
            } else if self.rest().starts_with('<') {
                let child = self.element()?;
                self.tree.append(el, child);
                last = Some(child);
                continue;
            } else {
                let rest = self.rest();
                let end = rest.find('<').unwrap_or(rest.len());
                let raw = rest.get(..end).unwrap_or_default().to_owned();
                self.pos += end;
                self.unescape(&raw.replace("\r\n", "\n").replace('\r', "\n"))?
            };
            match last {
                Some(child) => self.tree.push_tail(child, &text),
                None => self.tree.push_text(el, &text),
            }
        }
    }

    fn attribute_value(&mut self) -> Result<String, String> {
        let Some(quote @ ('"' | '\'')) = self.rest().chars().next() else {
            return Err(self.error("not well-formed (invalid token)"));
        };
        self.pos += 1;
        let rest = self.rest();
        let end = rest
            .find(quote)
            .ok_or_else(|| self.error("unclosed token"))?;
        let raw = rest.get(..end).unwrap_or_default().to_owned();
        if raw.contains('<') {
            return Err(self.error("not well-formed (invalid token)"));
        }
        self.pos += end + 1;
        // Attribute values have their white space normalised before
        // references are replaced.
        let normalised: String = raw
            .replace("\r\n", " ")
            .chars()
            .map(|c| {
                if matches!(c, '\t' | '\n' | '\r') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        self.unescape(&normalised)
    }

    /// `raw` with its entity and character references replaced.
    fn unescape(&self, raw: &str) -> Result<String, String> {
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(i) = rest.find('&') {
            out.push_str(rest.get(..i).unwrap_or_default());
            let after = rest.get(i + 1..).unwrap_or_default();
            let end = after
                .find(';')
                .ok_or_else(|| self.error("not well-formed (invalid token)"))?;
            let entity = after.get(..end).unwrap_or_default();
            let c = match entity {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => {
                    let number = if let Some(hex) = entity.strip_prefix("#x") {
                        u32::from_str_radix(hex, 16).ok()
                    } else if let Some(decimal) = entity.strip_prefix('#') {
                        decimal.parse().ok()
                    } else {
                        return Err(self.error("undefined entity"));
                    };
                    number.and_then(char::from_u32)
                }
            };
            out.push(c.ok_or_else(|| self.error("reference to invalid character number"))?);
            rest = after.get(end + 1..).unwrap_or_default();
        }
        out.push_str(rest);
        Ok(out)
    }
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_as_element_tree_does() {
        let mut tree = Tree::default();
        let root = tree.element("office:text", &[("a", "x\"y\n")]);
        let p = tree.sub(root, "text:p", &[]);
        tree.set_text(p, Some("a < b".to_owned()));
        let s = tree.sub(p, "text:s", &[("text:c", "2")]);
        tree.set_tail(s, Some("&".to_owned()));
        tree.sub(root, "text:p", &[]);
        assert_eq!(
            tree.to_string(root, REGISTERED, false),
            "<office:text a=\"x&quot;y&#10;\"><text:p>a &lt; b<text:s text:c=\"2\" />&amp;</text:p><text:p /></office:text>"
        );
    }

    #[test]
    fn parses_with_namespaces() {
        let mut tree = Tree::default();
        let root = tree
            .parse(
                "<?xml version=\"1.0\"?>\n<w xmlns:text=\"urn:t\"><text:p text:style-name=\"s\" plain='&#x41;&amp;'>a<!-- c -->b<text:s/>c</text:p></w>",
            )
            .unwrap();
        let p = tree.children(root)[0];
        assert_eq!(tree.tag(p), "{urn:t}p");
        assert_eq!(tree.attr(p, "{urn:t}style-name"), Some("s"));
        assert_eq!(tree.attr(p, "plain"), Some("A&"));
        assert_eq!(tree.text(p), Some("ab"));
        assert_eq!(
            tree.to_string(root, REGISTERED, false),
            "<w xmlns:ns0=\"urn:t\"><ns0:p ns0:style-name=\"s\" plain=\"A&amp;\">ab<ns0:s />c</ns0:p></w>"
        );
        assert!(tree.parse("<a><b></a>").is_err());
        assert!(tree.parse("<a>&nbsp;</a>").is_err());
        assert!(tree.parse("<x:a/>").is_err());
        let deep = "<a>".repeat(100_000) + &"</a>".repeat(100_000);
        assert!(tree.parse(&deep).is_err());
    }

    #[test]
    fn copies_deeply() {
        let mut tree = Tree::default();
        let root = tree.element("a", &[]);
        let b = tree.sub(root, "b", &[("k", "v")]);
        tree.set_text(b, Some("t".to_owned()));
        let copy = tree.deep_copy(root);
        tree.set_text(b, Some("changed".to_owned()));
        assert_eq!(
            tree.to_string(copy, REGISTERED, false),
            "<a><b k=\"v\">t</b></a>"
        );
    }
}
