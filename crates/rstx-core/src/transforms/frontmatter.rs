// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/frontmatter.py`: the document title and subtitle,
//! section subtitles and the bibliographic fields.

use crate::diagnostics::Level;
use crate::options::ParseOptions;
use crate::tree::{AttrValue, Document, Node, NodeId, NodeKind};

/// docutils' `PreBibliographic` elements, which may precede the title.
fn is_prebibliographic(kind: Option<NodeKind>) -> bool {
    matches!(
        kind,
        Some(
            NodeKind::Comment
                | NodeKind::Decoration
                | NodeKind::Meta
                | NodeKind::Pending
                | NodeKind::Raw
                | NodeKind::SubstitutionDefinition
                | NodeKind::Subtitle
                | NodeKind::SystemMessage
                | NodeKind::Target
                | NodeKind::Title
        )
    )
}

fn kind(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(Node::kind)
}

/// `TitlePromoter.candidate_index`: the section to promote, which must be
/// the only child of `node` after the `PreBibliographic` ones, and its
/// index.
fn candidate(doc: &Document, node: NodeId) -> Option<(NodeId, usize)> {
    let children: Vec<NodeId> = doc.children(node).collect();
    let index = children
        .iter()
        .position(|&c| !is_prebibliographic(kind(doc, c)))?;
    let &section = children.get(index)?;
    (index + 1 == children.len() && kind(doc, section) == Some(NodeKind::Section))
        .then_some((section, index))
}

/// docutils' `update_all_atts_concatenating(source, replace=True,
/// and_source=True)`: the list attributes of `source` are appended to those
/// of `target` (without duplicates), the others replace `target`'s.
fn take_attributes(doc: &mut Document, target: NodeId, source: NodeId) {
    let attrs = doc
        .get(source)
        .map(|n| n.attrs().to_vec())
        .unwrap_or_default();
    for attr in attrs {
        match attr.value {
            AttrValue::List(values)
                if matches!(attr.name.as_str(), "ids" | "classes" | "names" | "dupnames") =>
            {
                let list = doc.list_attr_mut(target, &attr.name);
                for value in values {
                    if !list.contains(&value) {
                        list.push(value);
                    }
                }
            }
            value => doc.set_attr(target, &attr.name, value),
        }
    }
}

/// Replaces the children of `node` with `children`.
fn set_children(doc: &mut Document, node: NodeId, children: &[NodeId]) {
    doc.take_children(node);
    for &child in children {
        doc.append_child(node, child);
    }
}

/// `TitlePromoter.promote_title`: the title of the lone top-level section
/// becomes `node`'s, and the section's contents its own.
fn promote_title(doc: &mut Document, node: NodeId) -> bool {
    let Some((section, index)) = candidate(doc, node) else {
        return false;
    };
    take_attributes(doc, node, section);
    let section_children = doc.take_children(section);
    let before: Vec<NodeId> = doc.children(node).take(index).collect();
    let mut children: Vec<NodeId> = section_children.iter().take(1).copied().collect();
    children.extend(before);
    children.extend(section_children.iter().skip(1));
    set_children(doc, node, &children);
    true
}

/// `TitlePromoter.promote_subtitle`: the title of the lone subsection
/// becomes `node`'s subtitle, and the subsection's contents its own.
fn promote_subtitle(doc: &mut Document, node: NodeId) -> bool {
    let Some((subsection, index)) = candidate(doc, node) else {
        return false;
    };
    let Some(subtitle) = doc.new_node(NodeKind::Subtitle, doc.span_of(subsection)) else {
        return false;
    };
    take_attributes(doc, subtitle, subsection);
    let sub_children = doc.take_children(subsection);
    if let Some(&title) = sub_children.first() {
        for child in doc.take_children(title) {
            doc.append_child(subtitle, child);
        }
    }
    let current: Vec<NodeId> = doc.children(node).collect();
    let mut children: Vec<NodeId> = current.iter().take(1).copied().collect();
    children.push(subtitle);
    children.extend(current.get(1..index).unwrap_or_default());
    children.extend(sub_children.iter().skip(1));
    set_children(doc, node, &children);
    true
}

/// `DocTitle`: the title (and subtitle) of a lone top-level section become
/// the document's, and the document's `title` attribute defaults to it.
pub(super) fn doc_title(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    if opts.doctitle_xform && promote_title(doc, root) {
        promote_subtitle(doc, root);
    }
    // `set_metadata`
    if doc.get(root).is_some_and(|n| n.attr("title").is_none())
        && let Some(first) = doc.children(root).next()
        && kind(doc, first) == Some(NodeKind::Title)
    {
        let title = doc.astext(first);
        doc.set_attr(root, "title", AttrValue::Str(title));
    }
}

/// `SectionSubTitle`: the title of a section's lone subsection becomes its
/// subtitle.
pub(super) fn section_sub_title(doc: &mut Document, opts: &ParseOptions) {
    if !opts.sectsubtitle_xform {
        return;
    }
    // Sections in document order, each looked at before its contents (which
    // the promotion changes).
    let root = doc.root();
    let mut stack: Vec<NodeId> = doc.children(root).collect();
    stack.reverse();
    while let Some(node) = stack.pop() {
        if kind(doc, node) == Some(NodeKind::Section) {
            promote_subtitle(doc, node);
        }
        let start = stack.len();
        stack.extend(doc.children(node));
        stack.get_mut(start..).unwrap_or_default().reverse();
    }
}

/// docutils' English `bibliographic_fields`: the canonical names of the
/// bibliographic fields (by normalised field name).
const BIBLIOGRAPHIC_FIELDS: &[&str] = &[
    "author",
    "authors",
    "organization",
    "address",
    "contact",
    "version",
    "revision",
    "status",
    "date",
    "copyright",
    "dedication",
    "abstract",
];

/// docutils' English `author_separators`.
const AUTHOR_SEPARATORS: &[char] = &[';', ','];

/// The element of a bibliographic field (`DocInfo.biblio_nodes`); `None`
/// for `authors` and the topics.
fn biblio_kind(canonical: &str) -> Option<NodeKind> {
    Some(match canonical {
        "author" => NodeKind::Author,
        "organization" => NodeKind::Organization,
        "address" => NodeKind::Address,
        "contact" => NodeKind::Contact,
        "version" => NodeKind::Version,
        "revision" => NodeKind::Revision,
        "status" => NodeKind::Status,
        "date" => NodeKind::Date,
        "copyright" => NodeKind::Copyright,
        _ => return None,
    })
}

/// docutils' English `labels` of the topics.
fn topic_label(canonical: &str) -> &'static str {
    match canonical {
        "dedication" => "Dedication",
        _ => "Abstract",
    }
}

/// Why a field stays a field (docutils' `TransformError`).
struct NotBibliographic;

/// `DocInfo`: if the first element after the `PreBibliographic` ones is a
/// field list, its bibliographic fields become a `docinfo` element (and
/// topics for the dedication and the abstract) after the title.
pub(super) fn doc_info(doc: &mut Document, opts: &ParseOptions) {
    if !opts.docinfo_xform {
        return;
    }
    let root = doc.root();
    let children: Vec<NodeId> = doc.children(root).collect();
    let Some(&candidate) = children
        .iter()
        .find(|&&c| !is_prebibliographic(kind(doc, c)))
    else {
        return;
    };
    if kind(doc, candidate) != Some(NodeKind::FieldList) {
        return;
    }
    let biblio_index = children
        .iter()
        .position(|&c| {
            !matches!(
                kind(doc, c),
                Some(
                    NodeKind::Title
                        | NodeKind::Subtitle
                        | NodeKind::Rubric
                        | NodeKind::Decoration
                        | NodeKind::Meta
                )
            )
        })
        .unwrap_or(children.len());
    let nodes = extract_bibliographic(doc, candidate, opts);
    doc.detach(candidate);
    // `document[biblioindex:biblioindex] = nodelist`
    let next = doc.children(root).nth(biblio_index);
    for node in nodes {
        match next {
            Some(next) => doc.insert_before(root, next, node),
            None => doc.append_child(root, node),
        }
    }
}

/// `DocInfo.extract_bibliographic`.
fn extract_bibliographic(
    doc: &mut Document,
    field_list: NodeId,
    opts: &ParseOptions,
) -> Vec<NodeId> {
    let span = doc.span_of(field_list);
    let Some(docinfo) = doc.new_node(NodeKind::Docinfo, span) else {
        return Vec::new();
    };
    let mut dedication = None;
    let mut abstract_ = None;
    for field in doc.children(field_list).collect::<Vec<_>>() {
        let name = doc
            .children(field)
            .next()
            .and_then(|n| doc.children(n).next())
            .map(|t| doc.astext(t))
            .unwrap_or_default();
        let normed = crate::names::fully_normalize_name(&name);
        let result = bibliographic_field(
            doc,
            field,
            &name,
            &normed,
            docinfo,
            opts,
            &mut dedication,
            &mut abstract_,
        );
        if result.is_err() {
            let children: Vec<NodeId> = doc.children(field).collect();
            if let Some(&body) = children.last() {
                let body_children: Vec<NodeId> = doc.children(body).collect();
                if let [paragraph] = body_children.as_slice()
                    && kind(doc, *paragraph) == Some(NodeKind::Paragraph)
                {
                    clean_rcs_keywords(doc, *paragraph);
                }
            }
            let class = crate::names::make_id(&normed);
            if !class.is_empty() {
                doc.list_attr_mut(field, "classes").push(class);
            }
            doc.detach(field);
            doc.append_child(docinfo, field);
        }
    }
    let mut nodes = Vec::new();
    if doc.children(docinfo).next().is_some() {
        nodes.push(docinfo);
    }
    nodes.extend(dedication);
    nodes.extend(abstract_);
    nodes
}

/// One field of `extract_bibliographic`; `Err` leaves it a field.
#[allow(clippy::too_many_arguments)]
fn bibliographic_field(
    doc: &mut Document,
    field: NodeId,
    name: &str,
    normed: &str,
    docinfo: NodeId,
    opts: &ParseOptions,
    dedication: &mut Option<NodeId>,
    abstract_: &mut Option<NodeId>,
) -> Result<(), NotBibliographic> {
    let children: Vec<NodeId> = doc.children(field).collect();
    let canonical = BIBLIOGRAPHIC_FIELDS
        .iter()
        .find(|&&f| f == normed)
        .copied()
        .ok_or(NotBibliographic)?;
    let [_, body] = children.as_slice() else {
        return Err(NotBibliographic);
    };
    let body = *body;
    if doc.children(body).next().is_none() {
        let msg = format!("Cannot extract empty bibliographic field \"{name}\".");
        field_warning(doc, field, body, &msg);
        return Err(NotBibliographic);
    }
    let span = doc.span_of(field);
    if let Some(biblio) = biblio_kind(canonical) {
        if !check_compound_field(doc, field, body, name, opts) {
            return Err(NotBibliographic);
        }
        let Some(paragraph) = doc.children(body).next() else {
            return Err(NotBibliographic);
        };
        clean_rcs_keywords(doc, paragraph);
        let node = doc.new_node(biblio, span).ok_or(NotBibliographic)?;
        if biblio == NodeKind::Address {
            doc.set_attr(node, "xml:space", AttrValue::Str("preserve".into()));
        }
        for child in doc.take_children(paragraph) {
            doc.append_child(node, child);
        }
        doc.append_child(docinfo, node);
        return Ok(());
    }
    if canonical == "authors" {
        return extract_authors(doc, field, body, name, docinfo);
    }
    let slot = if canonical == "dedication" {
        dedication
    } else {
        abstract_
    };
    if slot.is_some() {
        let msg = format!("There can only be one \"{name}\" field.");
        field_warning(doc, field, body, &msg);
        return Err(NotBibliographic);
    }
    let topic = doc
        .new_node(NodeKind::Topic, span)
        .ok_or(NotBibliographic)?;
    doc.list_attr_mut(topic, "classes")
        .push(canonical.to_owned());
    if let Some(title) = doc.append(topic, NodeKind::Title, span) {
        doc.append_text(title, topic_label(canonical).to_owned(), span);
    }
    for child in doc.take_children(body) {
        doc.append_child(topic, child);
    }
    *slot = Some(topic);
    Ok(())
}

/// A warning about `field`, appended to its body.
fn field_warning(doc: &mut Document, field: NodeId, body: NodeId, message: &str) {
    let line = doc.source_line_of(field);
    let span = doc.span_of(field);
    if let Some(msg) = doc.system_message(Level::Warning, message, line, span) {
        doc.append_child(body, msg);
    }
}

/// `DocInfo.check_compound_biblio_field`: the body must be one paragraph;
/// an author name with an initial that was taken for an enumerated list is
/// parsed again as a paragraph.
fn check_compound_field(
    doc: &mut Document,
    field: NodeId,
    body: NodeId,
    name: &str,
    opts: &ParseOptions,
) -> bool {
    let children: Vec<NodeId> = doc.children(body).collect();
    if let [only] = children.as_slice()
        && kind(doc, *only) == Some(NodeKind::Paragraph)
    {
        return true;
    }
    let raw = doc.rawsource(body).to_owned();
    if children
        .first()
        .is_some_and(|&c| kind(doc, c) == Some(NodeKind::EnumeratedList))
        && !crate::lines::py_strip(&raw).contains('\n')
    {
        let mut fragment_opts = opts.clone();
        fragment_opts.source_name = "*DocInfo transform*".into();
        if let Some(root) = crate::block::parse_fragment(doc, &format!("\\{raw}"), &fragment_opts) {
            let parsed: Vec<NodeId> = doc.children(root).collect();
            if let [paragraph] = parsed.as_slice()
                && kind(doc, *paragraph) == Some(NodeKind::Paragraph)
            {
                doc.take_children(body);
                let paragraph = *paragraph;
                doc.detach(paragraph);
                doc.append_child(body, paragraph);
                return true;
            }
        }
    }
    let content: Vec<String> = children
        .iter()
        .filter_map(|&c| kind(doc, c))
        .filter(|&k| k != NodeKind::SystemMessage)
        .map(|k| format!("<{}>", k.name()))
        .collect();
    let content = match content.as_slice() {
        [one] => format!("a {one}"),
        _ => format!("[{}]", content.join(", ")),
    };
    let msg = format!(
        "Bibliographic field \"{name}\"\nmust contain a single <paragraph>, not {content}."
    );
    field_warning(doc, field, body, &msg);
    false
}

/// `DocInfo.extract_authors`: an `authors` element with an `author` for
/// each name.
fn extract_authors(
    doc: &mut Document,
    field: NodeId,
    body: NodeId,
    name: &str,
    docinfo: NodeId,
) -> Result<(), NotBibliographic> {
    let span = doc.span_of(field);
    let children: Vec<NodeId> = doc.children(body).collect();
    let authors: Option<Vec<Vec<NodeId>>> = match children.as_slice() {
        [only] if kind(doc, *only) == Some(NodeKind::Paragraph) => {
            authors_from_one_paragraph(doc, body)
        }
        [only] if kind(doc, *only) == Some(NodeKind::BulletList) => {
            let mut authors = Vec::new();
            let mut ok = true;
            for item in doc.children(*only).collect::<Vec<_>>() {
                if kind(doc, item) == Some(NodeKind::Comment) {
                    continue;
                }
                let item_children: Vec<NodeId> = doc.children(item).collect();
                match item_children.as_slice() {
                    [paragraph] if kind(doc, *paragraph) == Some(NodeKind::Paragraph) => {
                        authors.push(doc.children(*paragraph).collect());
                    }
                    _ => ok = false,
                }
            }
            (ok && !authors.is_empty()).then_some(authors)
        }
        [_] => None,
        items => items
            .iter()
            .all(|&i| matches!(kind(doc, i), Some(NodeKind::Paragraph | NodeKind::Comment)))
            .then(|| {
                items
                    .iter()
                    .filter(|&&i| kind(doc, i) != Some(NodeKind::Comment))
                    .map(|&i| doc.children(i).collect())
                    .collect()
            }),
    };
    let authors: Vec<Vec<NodeId>> = authors
        .unwrap_or_default()
        .into_iter()
        .filter(|a| !a.is_empty())
        .collect();
    if authors.is_empty() {
        let separators: String = AUTHOR_SEPARATORS.iter().collect();
        let msg = format!(
            "Cannot extract \"{name}\" from bibliographic field:\nBibliographic field \"{name}\" \
             must contain either\n a single paragraph (with author names separated by a \
             character from the set \"{separators}\"),\n multiple paragraphs (one per author),\n \
             or a bullet list with one author name per item.\nNote: Leading initials can cause \
             (mis)recognizing names as enumerated list."
        );
        field_warning(doc, field, body, &msg);
        return Err(NotBibliographic);
    }
    let Some(authors_node) = doc.new_node(NodeKind::Authors, span) else {
        return Err(NotBibliographic);
    };
    for author in authors {
        if let Some(node) = doc.append(authors_node, NodeKind::Author, span) {
            for child in author {
                doc.detach(child);
                doc.append_child(node, child);
            }
        }
    }
    doc.append_child(docinfo, authors_node);
    Ok(())
}

/// `DocInfo.authors_from_one_paragraph`: the text of the field body, split
/// at the first author separator that occurs in it.
fn authors_from_one_paragraph(doc: &mut Document, body: NodeId) -> Option<Vec<Vec<NodeId>>> {
    // The text with escapes, so that escaped separators do not split.
    let text: String = doc
        .descendants(body)
        .into_iter()
        .filter(|&n| kind(doc, n) == Some(NodeKind::Text))
        .filter_map(|n| doc.escaped_text(n))
        .collect();
    if text.is_empty() {
        return None;
    }
    let names: Vec<&str> = AUTHOR_SEPARATORS
        .iter()
        .map(|&sep| split_unescaped(&text, sep))
        .find(|parts| parts.len() > 1)
        .unwrap_or_else(|| vec![text.as_str()]);
    let span = doc.span_of(body);
    let mut authors = Vec::new();
    for name in names {
        let name = crate::lines::py_strip(name);
        if !name.is_empty() {
            let node = doc.new_text(crate::escape::unescape(name), span);
            if let Some(node) = node.filter(|_| name.contains('\0')) {
                doc.set_escaped_text(node, name.to_owned());
            }
            authors.push(node.into_iter().collect());
        }
    }
    Some(authors)
}

/// `re.split('(?<!\x00)SEP', text)`: `text` split at the separators that
/// are not escaped.
fn split_unescaped(text: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut prev = None;
    for (i, c) in text.char_indices() {
        if c == sep && prev != Some('\0') {
            parts.push(text.get(start..i).unwrap_or_default());
            start = i + c.len_utf8();
        }
        prev = Some(c);
    }
    parts.push(text.get(start..).unwrap_or_default());
    parts
}

/// docutils' `utils.clean_rcs_keywords` with `DocInfo`'s substitutions: an
/// expanded RCS keyword (`$Date: 2001/08/11 ... $`, `$RCSfile: name,v $`,
/// `$Keyword: text $`) that is a paragraph's only text becomes its value.
fn clean_rcs_keywords(doc: &mut Document, paragraph: NodeId) {
    let children: Vec<NodeId> = doc.children(paragraph).collect();
    let [text_node] = children.as_slice() else {
        return;
    };
    let Some(text) = doc
        .get(*text_node)
        .filter(|n| n.kind() == NodeKind::Text)
        .and_then(Node::text)
    else {
        return;
    };
    if let Some(cleaned) = clean_rcs_text(text) {
        doc.set_text(*text_node, cleaned);
    }
}

/// An RCS keyword pattern: the next match in the text from a position, as
/// its start, end and replacement.
type RcsPattern = fn(&str, usize) -> Option<(usize, usize, String)>;

/// The text with the first of `DocInfo`'s RCS keyword patterns that occurs
/// in it replaced everywhere (`pattern.sub(substitution, text)`).
fn clean_rcs_text(text: &str) -> Option<String> {
    let patterns: [RcsPattern; 3] = [rcs_date, rcs_file, rcs_keyword];
    let pattern = patterns.into_iter().find(|p| p(text, 0).is_some())?;
    let mut out = String::new();
    let mut at = 0;
    while let Some((start, end, replacement)) = pattern(text, at) {
        out.push_str(text.get(at..start).unwrap_or_default());
        out.push_str(&replacement);
        at = end;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    Some(out)
}

/// `\$Date: (\d\d\d\d)[-/](\d\d)[-/](\d\d)[ T][\d:]+[^$]* \$` (any case):
/// the next match from `from` (start, end, replacement `\1-\2-\3`).
fn rcs_date(text: &str, from: usize) -> Option<(usize, usize, String)> {
    let mut search = from;
    while let Some(i) = text.get(search..)?.find('$') {
        let start = search + i;
        search = start + 1;
        let rest = text.get(start + 1..)?;
        let Some(after) = rest.get(..6).filter(|p| p.eq_ignore_ascii_case("date: ")) else {
            continue;
        };
        let _ = after;
        let b = rest.as_bytes();
        let digits =
            |r: std::ops::Range<usize>| r.clone().all(|i| b.get(i).is_some_and(u8::is_ascii_digit));
        let sep = |i: usize| matches!(b.get(i), Some(b'-' | b'/'));
        if !(digits(6..10) && sep(10) && digits(11..13) && sep(13) && digits(14..16)) {
            continue;
        }
        if !matches!(b.get(16), Some(b' ' | b'T' | b't')) {
            continue;
        }
        if !b.get(17).is_some_and(|c| c.is_ascii_digit() || *c == b':') {
            continue;
        }
        // `[\d:]+[^$]* \$`: up to the next "$", which a space precedes.
        let Some(dollar) = rest.get(18..).and_then(|r| r.find('$')).map(|d| d + 18) else {
            continue;
        };
        if b.get(dollar - 1) != Some(&b' ') || dollar - 1 < 18 {
            continue;
        }
        let replacement = format!(
            "{}-{}-{}",
            rest.get(6..10)?,
            rest.get(11..13)?,
            rest.get(14..16)?
        );
        return Some((start, start + 1 + dollar + 1, replacement));
    }
    None
}

/// `\$RCSfile: (.+),v \$` (any case).
fn rcs_file(text: &str, from: usize) -> Option<(usize, usize, String)> {
    rcs_with(
        text,
        from,
        |rest| {
            let value = rest
                .get(..9)
                .filter(|p| p.eq_ignore_ascii_case("rcsfile: "))?;
            let _ = value;
            Some(9)
        },
        ",v $",
    )
}

/// `\$[a-zA-Z]+: (.+) \$`.
fn rcs_keyword(text: &str, from: usize) -> Option<(usize, usize, String)> {
    rcs_with(
        text,
        from,
        |rest| {
            let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            (letters > 0 && rest.get(letters..)?.starts_with(": ")).then_some(letters + 2)
        },
        " $",
    )
}

/// A match of `\$PREFIX(.+)END`, where `prefix` gives the length of the
/// prefix after the "$" (if it matches) and `.+` is greedy within the line.
fn rcs_with(
    text: &str,
    from: usize,
    prefix: impl Fn(&str) -> Option<usize>,
    end: &str,
) -> Option<(usize, usize, String)> {
    let mut search = from;
    while let Some(i) = text.get(search..)?.find('$') {
        let start = search + i;
        search = start + 1;
        let rest = text.get(start + 1..)?;
        let Some(skip) = prefix(rest) else {
            continue;
        };
        let value_start = start + 1 + skip;
        let line_end = text
            .get(value_start..)?
            .find('\n')
            .map_or(text.len(), |n| value_start + n);
        let line = text.get(value_start..line_end)?;
        // The greedy group ends at the last END on the line (and is not
        // empty).
        if let Some(pos) = line.rfind(end).filter(|&p| p > 0) {
            let value = line.get(..pos)?.to_owned();
            return Some((start, value_start + pos + end.len(), value));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rcs_keywords() {
        // Expected values from Python's `re` with docutils' patterns.
        let cases = [
            ("$Date: 2001/08/11 12:34:56 $", "2001-08-11"),
            ("$date: 2001-08-11T12:34 Z $", "2001-08-11"),
            ("x $Date: 2001/08/11 1$", "x $Date: 2001/08/11 1$"),
            ("$RCSfile: frontmatter.py,v $", "frontmatter.py"),
            ("$RCSfile: a,v $ and b,v $", "a,v $ and b"),
            ("$Revision: 1.2 $", "1.2"),
            ("$Id: a $ $Id: b $", "a $ $Id: b"),
            ("$Author: me$", "$Author: me$"),
            ("$: x $", "$: x $"),
            ("no keyword", "no keyword"),
            (
                "$Date: 2001/08/11 12:34:56 $ and $Date: 2002/01/02 3 $",
                "2001-08-11 and 2002-01-02",
            ),
        ];
        for (text, expected) in cases {
            let cleaned = clean_rcs_text(text).unwrap_or_else(|| text.to_owned());
            assert_eq!(cleaned, expected, "{text}");
        }
    }

    #[test]
    fn unescaped_splits() {
        assert_eq!(split_unescaped("a;b\0;c", ';'), ["a", "b\0;c"]);
        assert_eq!(split_unescaped("ab", ';'), ["ab"]);
    }
}
