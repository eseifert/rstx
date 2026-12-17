// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Qt rich-text profile: the writer's HTML rewritten into the subset
//! that Qt's `QTextDocument` (and so `QTextBrowser` and `QLabel`) renders.
//!
//! Qt knows HTML 4 and a part of CSS: it shows the content of elements it
//! does not know, but not as blocks, and draws borders and backgrounds of
//! boxes only for tables. So the rewrite, which works on the finished HTML
//! of either flavor:
//!
//! - writes HTML5's `<main>`, `<section>`, `<aside>`, `<nav>`, `<header>`,
//!   `<footer>`, `<figure>` and `<figcaption>` as `<div>`s (figures with
//!   their alignment as `align`);
//! - puts admonitions, topics, sidebars and system messages into tables of
//!   one cell, with a border (sidebars float on the right);
//! - gives tables a border and padding as attributes;
//! - lays out field lists, option lists and the bibliographic information
//!   as tables of two columns, and footnotes and citations as tables with
//!   the label beside the text, as docutils' HTML 4 writer did;
//! - puts literal blocks, doctest blocks, code and math (`<pre>`) into
//!   tables of one cell, whose padding keeps the text off the edge of the
//!   tinted background;
//! - writes inline literals as `<code>`;
//! - puts images between blocks (and their links) into a `<div>` of their
//!   own, as Qt would show them on the last line of the block before, and
//!   gives aligned images Qt's `align` (left and right float, centred ones
//!   are in a centred `<div>`).
//!
//! Text and attribute values are copied as they are; the writer has
//! escaped them.

/// Elements without content.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// HTML5 elements that Qt does not know, written as `<div>`.
const SECTIONING: &[&str] = &[
    "main",
    "section",
    "aside",
    "nav",
    "header",
    "footer",
    "figure",
    "figcaption",
    "article",
];

/// Classes of elements drawn as boxes.
const BOXES: &[&str] = &["admonition", "topic", "sidebar", "system-message"];

/// Classes of `<pre>` elements drawn as tinted boxes; Sphinx's code is a
/// `<pre>` without a class in a `div.highlight`.
const CODE: &[&str] = &["literal-block", "doctest-block", "code", "math"];

/// The attributes of the table around a `<pre>`.
const CODE_ATTRS: &str = " border=\"0\" cellspacing=\"0\" cellpadding=\"6\" width=\"100%\"";

/// Elements whose content is blocks, where an image is a block too.
const BLOCK_PARENTS: &[&str] = &["body", "div", "blockquote", "li", "dd", "td", "th"];

/// Classes of definition lists laid out as tables.
const TABLE_LISTS: &[&str] = &["field-list", "option-list", "docinfo"];

/// What an open element became.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Anything else.
    Plain,
    /// Sphinx's `div.highlight`, around a `<pre>` of code.
    Highlight,
    /// A list laid out as a table (its `<dt>` and `<dd>` are cells).
    TableList,
    /// A footnote or citation laid out as a table.
    Note,
    /// The label of a footnote or citation laid out as a table.
    NoteLabel,
    /// The link of an image between blocks, in a `<div>` whose attributes
    /// go at this offset of the output.
    ImageLink(usize),
}

/// An open element: its name as written, what closes it now, and its role.
struct Open {
    name: String,
    close: String,
    role: Role,
}

/// A start tag: its name (lowercase) and the text after the name, up to
/// and without the closing `>` or `/>`.
struct Tag<'a> {
    name: String,
    attrs: &'a str,
    empty: bool,
}

impl Tag<'_> {
    /// The value of attribute `name` as written (escaped), if any.
    fn attr(&self, name: &str) -> Option<&str> {
        let mut rest = self.attrs;
        while let Some(i) = rest.find(name) {
            let before = rest.get(..i).and_then(|b| b.chars().next_back());
            let after = rest.get(i + name.len()..).unwrap_or_default();
            if before.is_some_and(char::is_whitespace)
                && let Some(value) = after.strip_prefix("=\"")
            {
                return value.split('"').next();
            }
            rest = after;
        }
        None
    }

    /// Whether the element has class `class`.
    fn has_class(&self, class: &str) -> bool {
        self.attr("class")
            .is_some_and(|c| c.split_whitespace().any(|c| c == class))
    }

    /// The tag as `name` with `extra` attributes added.
    fn write(&self, name: &str, extra: &str) -> String {
        let end = if self.empty { " />" } else { ">" };
        format!("<{name}{}{extra}{end}", self.attrs)
    }
}

/// Parses the start tag `tag` (with `<` and `>`).
fn start_tag(tag: &str) -> Option<Tag<'_>> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?;
    let (inner, empty) = match inner.strip_suffix('/') {
        Some(inner) => (inner.trim_end(), true),
        None => (inner, false),
    };
    let len = inner
        .find(|c: char| c.is_whitespace())
        .unwrap_or(inner.len());
    let name = inner.get(..len)?;
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(Tag {
        name: name.to_ascii_lowercase(),
        attrs: inner.get(len..)?,
        empty,
    })
}

/// The end of the tag that starts `html` (after its `>`), skipping `>` in
/// quoted attribute values; comments end at `-->`.
fn tag_end(html: &str) -> usize {
    if html.starts_with("<!--") {
        return html.find("-->").map_or(html.len(), |i| i + 3);
    }
    let mut quote = None;
    for (i, c) in html.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return i + 1,
            _ => {}
        }
    }
    html.len()
}

/// The attributes of a box of the classes of `tag`.
fn box_attrs(tag: &Tag<'_>) -> &'static str {
    if tag.has_class("sidebar") {
        " border=\"1\" cellspacing=\"0\" cellpadding=\"8\" width=\"40%\" align=\"right\""
    } else {
        " border=\"1\" cellspacing=\"0\" cellpadding=\"8\" width=\"100%\""
    }
}

/// The image `tag` with docutils' alignment as Qt's: `align` makes it float
/// on the left or the right; centred images (true) need a centred block.
fn image(tag: &Tag<'_>) -> (String, bool) {
    let float = ["left", "right"]
        .into_iter()
        .find(|a| tag.has_class(&format!("align-{a}")));
    let extra = float.map(|a| format!(" align=\"{a}\"")).unwrap_or_default();
    (tag.write("img", &extra), tag.has_class("align-center"))
}

/// Whether the innermost open element holds blocks (or there is none).
fn at_block_level(stack: &[Open]) -> bool {
    stack.last().is_none_or(|o| {
        let name = o.name.as_str();
        BLOCK_PARENTS.contains(&name) || SECTIONING.contains(&name)
    })
}

/// Rewrites `html`, the writer's output or a part of it, for Qt.
pub(crate) fn rewrite(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 8);
    let mut stack: Vec<Open> = Vec::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(rest.get(..lt).unwrap_or_default());
        rest = rest.get(lt..).unwrap_or_default();
        let end = tag_end(rest);
        let tag = rest.get(..end).unwrap_or(rest);
        rest = rest.get(end..).unwrap_or_default();
        if let Some(name) = tag.strip_prefix("</") {
            let name = name.trim_end_matches('>').trim().to_ascii_lowercase();
            close(&mut out, &mut stack, &name, tag);
            continue;
        }
        let Some(start) = start_tag(tag) else {
            out.push_str(tag);
            continue;
        };
        open(&mut out, &mut stack, &start, tag);
    }
    out.push_str(rest);
    out
}

/// Writes start tag `tag` (`raw` as written) and notes the open element.
fn open(out: &mut String, stack: &mut Vec<Open>, tag: &Tag<'_>, raw: &str) {
    let name = tag.name.as_str();
    let parent = stack.last().map(|o| o.role);
    let (text, close, role) = if SECTIONING.contains(&name) || matches!(name, "div") {
        if BOXES.iter().any(|c| tag.has_class(c)) {
            let text = tag.write("table", box_attrs(tag)) + "<tr><td>";
            (text, "</td></tr></table>".to_owned(), Role::Plain)
        } else if ["footnote", "citation"].iter().any(|c| tag.has_class(c)) {
            let attrs = " border=\"0\" cellspacing=\"0\" cellpadding=\"2\"";
            let text = tag.write("table", attrs) + "<tr><td valign=\"top\">";
            (text, "</td></tr></table>".to_owned(), Role::Note)
        } else if name == "div" {
            let role = if tag.has_class("highlight") {
                Role::Highlight
            } else {
                Role::Plain
            };
            (raw.to_owned(), "</div>".to_owned(), role)
        } else {
            let align = ["left", "center", "right"]
                .into_iter()
                .find(|a| tag.has_class(&format!("align-{a}")));
            let extra = align.map(|a| format!(" align=\"{a}\"")).unwrap_or_default();
            (tag.write("div", &extra), "</div>".to_owned(), Role::Plain)
        }
    } else if name == "table" {
        let extra = if tag.attr("border").is_some() {
            ""
        } else {
            " border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse: collapse\""
        };
        (
            tag.write("table", extra),
            "</table>".to_owned(),
            Role::Plain,
        )
    } else if name == "pre"
        && (parent == Some(Role::Highlight) || CODE.iter().any(|c| tag.has_class(c)))
    {
        // Qt pads only table cells; the `<pre>` keeps no margins in it.
        let text = tag.write("table", CODE_ATTRS)
            + "<tr><td><pre style=\"margin-top: 0px; margin-bottom: 0px\">";
        (text, "</pre></td></tr></table>".to_owned(), Role::Plain)
    } else if name == "dl" && TABLE_LISTS.iter().any(|c| tag.has_class(c)) {
        let attrs = " border=\"0\" cellspacing=\"0\" cellpadding=\"2\"";
        (
            tag.write("table", attrs),
            "</table>".to_owned(),
            Role::TableList,
        )
    } else if name == "dt" && parent == Some(Role::TableList) {
        let text = "<tr>".to_owned() + &tag.write("th", " align=\"left\" valign=\"top\"");
        (text, "</th>".to_owned(), Role::Plain)
    } else if name == "dd" && parent == Some(Role::TableList) {
        let text = tag.write("td", " valign=\"top\"");
        (text, "</td></tr>".to_owned(), Role::Plain)
    } else if name == "img" {
        let (img, centred) = image(tag);
        if at_block_level(stack) {
            // Qt would show it on the last line of the block before.
            let div = if centred {
                "<div align=\"center\">"
            } else {
                "<div>"
            };
            (format!("{div}{img}</div>"), String::new(), Role::Plain)
        } else {
            if let Some(Role::ImageLink(at)) = parent
                && centred
                && out.is_char_boundary(at)
            {
                out.insert_str(at, " align=\"center\"");
            }
            (img, String::new(), Role::Plain)
        }
    } else if name == "a" && tag.has_class("image-reference") && at_block_level(stack) {
        let at = out.len() + "<div".len();
        let text = "<div>".to_owned() + raw;
        (text, "</a></div>".to_owned(), Role::ImageLink(at))
    } else if name == "span" && tag.has_class("literal") {
        (tag.write("code", ""), "</code>".to_owned(), Role::Plain)
    } else if name == "span" && tag.has_class("label") && parent == Some(Role::Note) {
        (
            raw.to_owned(),
            "</span></td><td valign=\"top\">".to_owned(),
            Role::NoteLabel,
        )
    } else {
        (raw.to_owned(), format!("</{name}>"), Role::Plain)
    };
    out.push_str(&text);
    if !tag.empty && !VOID.contains(&name) {
        stack.push(Open {
            name: tag.name.clone(),
            close,
            role,
        });
    }
}

/// Writes the end tag of element `name` (`raw` as written), closing what
/// is still open inside it.
fn close(out: &mut String, stack: &mut Vec<Open>, name: &str, raw: &str) {
    if let Some(i) = stack.iter().rposition(|o| o.name == name) {
        // Elements left open inside (`<p>` in some raw HTML) stay open,
        // as browsers would close them.
        let open = stack.remove(i);
        out.push_str(&open.close);
    } else if SECTIONING.contains(&name) {
        // The end of an element that started in another part.
        out.push_str("</div>");
    } else {
        out.push_str(raw);
    }
}

/// A stylesheet for Qt's rich text, which the profile embeds in whole
/// pages instead of docutils' stylesheets. It leaves the text to the
/// palette and tints backgrounds with translucent colours, so that it fits
/// light and dark palettes alike. The boxes of code have only a top
/// margin, which Qt collapses with the margin of the block before, as a
/// `<pre>`'s; Qt adds a table's bottom margin to the next block's instead,
/// and does not collapse the margin of a table in a `<div>` at all, so
/// Sphinx's `div.highlight` takes the margin of its box.
pub const QT_CSS: &str = "\
table { margin-top: 12px; margin-bottom: 12px; border-color: #808080; }
p.admonition-title, p.topic-title, p.sidebar-title, p.rubric, p.system-message-title {
  font-weight: bold; }
p.sidebar-subtitle { font-style: italic; }
p.rubric { font-size: large; }
table.admonition, table.topic, table.sidebar, table.system-message {
  border-color: #b0b0b0; border-style: solid; background-color: rgba(128, 128, 128, 0.07);
  margin-top: 12px; margin-bottom: 12px; }
ul.simple li p, ol.simple li p, ul.simple > li > p, ol.simple > li > p {
  margin-top: 0px; margin-bottom: 0px; }
div.line-block { margin-top: 12px; margin-bottom: 12px; }
div.line-block div.line-block { margin-top: 0px; margin-bottom: 0px; }
a.toc-backref { text-decoration: none; }
table.attention, table.caution, table.danger, table.error, table.warning,
table.system-message { border-color: #c0392b; background-color: rgba(192, 57, 43, 0.08); }
table.note, table.hint, table.tip, table.important, table.seealso {
  border-color: #2e6db4; background-color: rgba(46, 109, 180, 0.08); }
th.field-name, th.option, table.docinfo th { padding-right: 12px; }
table.literal-block, table.doctest-block, table.code, table.math, div.highlight table {
  background-color: rgba(128, 128, 128, 0.09); margin-top: 12px; margin-bottom: 0px; }
div.highlight { margin-top: 12px; }
div.highlight table { margin-top: 0px; }
code, kbd, pre { font-family: monospace; }
span.problematic, p.system-message-title { color: #c0392b; }
div.line-block div.line-block { margin-left: 24px; }
p.attribution { margin-left: 24px; }
table.footnote, table.citation { margin-top: 2px; margin-bottom: 2px; }
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backgrounds_fit_any_palette() {
        // Opaque light backgrounds made light text unreadable with dark
        // palettes: every background is translucent.
        let backgrounds: Vec<&str> = QT_CSS.split("background-color:").skip(1).collect();
        assert_eq!(backgrounds.len(), 4);
        for rest in backgrounds {
            assert!(rest.trim_start().starts_with("rgba("), "{rest}");
        }
    }

    #[test]
    fn renames_html5_elements() {
        assert_eq!(
            rewrite("<main>\n<section id=\"s\">\n<h2>T</h2>\n</section>\n</main>\n"),
            "<div>\n<div id=\"s\">\n<h2>T</h2>\n</div>\n</div>\n"
        );
        assert_eq!(
            rewrite(
                "<figure class=\"align-center\">\n<img alt=\"a\" src=\"a.png\" />\n<figcaption>\n<p>C</p>\n</figcaption>\n</figure>"
            ),
            "<div class=\"align-center\" align=\"center\">\n<div><img alt=\"a\" src=\"a.png\" /></div>\n<div>\n<p>C</p>\n</div>\n</div>"
        );
        // Parts of a page close what other parts opened.
        assert_eq!(rewrite("</main>\n</body>"), "</div>\n</body>");
    }

    #[test]
    fn boxes_admonitions() {
        assert_eq!(
            rewrite(
                "<aside class=\"admonition note\">\n<p class=\"admonition-title\">Note</p>\n<p>N</p>\n</aside>\n"
            ),
            "<table class=\"admonition note\" border=\"1\" cellspacing=\"0\" cellpadding=\"8\" width=\"100%\"><tr><td>\n<p class=\"admonition-title\">Note</p>\n<p>N</p>\n</td></tr></table>\n"
        );
        assert!(rewrite("<aside class=\"sidebar\">x</aside>").contains("align=\"right\""));
        // Sphinx's admonitions are `<div>`s.
        assert!(rewrite("<div class=\"admonition note\">x</div>").starts_with("<table"));
    }

    #[test]
    fn lays_out_lists_as_tables() {
        assert_eq!(
            rewrite(
                "<dl class=\"field-list simple\">\n<dt>A<span class=\"colon\">:</span></dt>\n<dd><p>B</p>\n<dl>\n<dt>t</dt>\n<dd>d</dd>\n</dl>\n</dd>\n</dl>\n"
            ),
            "<table class=\"field-list simple\" border=\"0\" cellspacing=\"0\" cellpadding=\"2\">\n<tr><th align=\"left\" valign=\"top\">A<span class=\"colon\">:</span></th>\n<td valign=\"top\"><p>B</p>\n<dl>\n<dt>t</dt>\n<dd>d</dd>\n</dl>\n</td></tr>\n</table>\n"
        );
    }

    #[test]
    fn puts_footnote_labels_beside_their_text() {
        assert_eq!(
            rewrite(
                "<aside class=\"footnote brackets\" id=\"f\"><span class=\"label\"><span class=\"fn-bracket\">[</span>1<span class=\"fn-bracket\">]</span></span>\n<p>F</p>\n</aside>"
            ),
            "<table class=\"footnote brackets\" id=\"f\" border=\"0\" cellspacing=\"0\" cellpadding=\"2\"><tr><td valign=\"top\"><span class=\"label\"><span class=\"fn-bracket\">[</span>1<span class=\"fn-bracket\">]</span></span></td><td valign=\"top\">\n<p>F</p>\n</td></tr></table>"
        );
    }

    #[test]
    fn puts_images_between_blocks_into_blocks() {
        assert_eq!(
            rewrite("<p>T</p>\n<img alt=\"a\" src=\"a.png\" />\n"),
            "<p>T</p>\n<div><img alt=\"a\" src=\"a.png\" /></div>\n"
        );
        assert_eq!(
            rewrite("<td><img alt=\"a\" class=\"align-left\" src=\"a.png\" /></td>"),
            "<td><div><img alt=\"a\" class=\"align-left\" src=\"a.png\" align=\"left\" /></div></td>"
        );
        assert_eq!(
            rewrite("<img alt=\"a\" class=\"align-center\" src=\"a.png\" />"),
            "<div align=\"center\"><img alt=\"a\" class=\"align-center\" src=\"a.png\" /></div>"
        );
        assert_eq!(
            rewrite(
                "<div>\n<a class=\"reference external image-reference\" href=\"u\">\n<img alt=\"a\" class=\"align-center\" src=\"a.png\" />\n</a>\n</div>"
            ),
            "<div>\n<div align=\"center\"><a class=\"reference external image-reference\" href=\"u\">\n<img alt=\"a\" class=\"align-center\" src=\"a.png\" />\n</a></div>\n</div>"
        );
        // Images in text stay in it, floating if aligned so.
        assert_eq!(
            rewrite("<p>A <img alt=\"a\" class=\"align-right\" src=\"a.png\" /> b</p>"),
            "<p>A <img alt=\"a\" class=\"align-right\" src=\"a.png\" align=\"right\" /> b</p>"
        );
    }

    #[test]
    fn puts_code_into_padded_boxes() {
        let pre = "<pre style=\"margin-top: 0px; margin-bottom: 0px\">";
        assert_eq!(
            rewrite(
                "<pre class=\"code python literal-block\" id=\"c\"><span class=\"k\">def</span></pre>\n"
            ),
            format!(
                "<table class=\"code python literal-block\" id=\"c\"{CODE_ATTRS}><tr><td>{pre}<span class=\"k\">def</span></pre></td></tr></table>\n"
            )
        );
        // Sphinx's `<pre>` has no class.
        assert_eq!(
            rewrite("<div class=\"highlight\"><pre><span></span>x\n</pre></div>"),
            format!(
                "<div class=\"highlight\"><table{CODE_ATTRS}><tr><td>{pre}<span></span>x\n</pre></td></tr></table></div>"
            )
        );
        // Other `<pre>`s stay as they are.
        assert_eq!(rewrite("<pre>x</pre>"), "<pre>x</pre>");
    }

    #[test]
    fn writes_tables_literals_and_keeps_the_rest() {
        assert_eq!(
            rewrite("<table class=\"docutils\">\n</table>"),
            "<table class=\"docutils\" border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse: collapse\">\n</table>"
        );
        assert_eq!(
            rewrite("<span class=\"docutils literal\">x <span class=\"pre\">y</span></span>"),
            "<code class=\"docutils literal\">x <span class=\"pre\">y</span></code>"
        );
        let text = "<!-- a > b --><p title=\"x > y\">a &lt; b</p><br />< x";
        assert_eq!(rewrite(text), text);
    }
}
