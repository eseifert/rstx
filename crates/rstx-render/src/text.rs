// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The document as plain text, for search indexes and previews: the text
//! of its elements without markup, blocks separated by blank lines, lists
//! with their markers, and indented literal blocks and quotes. Comments,
//! targets, substitution definitions and system messages are left out.
//!
//! ```
//! let src = "Title\n=====\n\nSome *text*, a `link <https://example.org>`_.\n\n- one\n- two\n";
//! let doc = rstx_core::parse(src, &Default::default()).unwrap();
//! assert_eq!(
//!     rstx_render::text::to_string(&doc),
//!     "Title\n\nSome text, a link.\n\n- one\n- two\n"
//! );
//! ```

use rstx_core::{AttrValue, Document, Node, NodeId, NodeKind};

/// The text of a node: inline text, or blocks of lines.
enum Out {
    Inline(String),
    Blocks(Vec<Vec<String>>),
}

/// A node being written: its children and the output of those done.
struct Frame {
    id: NodeId,
    children: Vec<NodeId>,
    next: usize,
    outs: Vec<(NodeId, Out)>,
}

/// Renders `doc` as plain text.
pub fn to_string(doc: &Document) -> String {
    let out = render(doc, doc.root());
    let mut text = join(&blocks(vec![(doc.root(), out)])).join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// Whether docutils' node class is a `TextElement` (inline content).
fn is_text_element(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Paragraph
            | K::Title
            | K::Subtitle
            | K::Rubric
            | K::Caption
            | K::Attribution
            | K::Term
            | K::Classifier
            | K::FieldName
            | K::Label
            | K::Line
            | K::LiteralBlock
            | K::DoctestBlock
            | K::MathBlock
            | K::Address
            | K::Author
            | K::Contact
            | K::Copyright
            | K::Date
            | K::Organization
            | K::Revision
            | K::Status
            | K::Version
            | K::OptionString
            | K::OptionArgument
            | K::Centered
            | K::DescSignature
    )
}

/// Walks the subtree of `start` in post-order with an explicit stack.
fn render(doc: &Document, start: NodeId) -> Out {
    if let Some(out) = leaf(doc, start) {
        return out;
    }
    let frame = |id| Frame {
        id,
        children: doc.children(id).collect(),
        next: 0,
        outs: Vec::new(),
    };
    let mut stack = vec![frame(start)];
    while let Some(top) = stack.last_mut() {
        if let Some(&child) = top.children.get(top.next) {
            top.next += 1;
            match leaf(doc, child) {
                Some(out) => top.outs.push((child, out)),
                None => stack.push(frame(child)),
            }
            continue;
        }
        let Some(done) = stack.pop() else { break };
        let out = finish(doc, done.id, done.outs);
        match stack.last_mut() {
            Some(parent) => parent.outs.push((done.id, out)),
            None => return out,
        }
    }
    Out::Blocks(Vec::new())
}

fn kind_of(doc: &Document, id: NodeId) -> Option<NodeKind> {
    doc.get(id).map(Node::kind)
}

fn astext(doc: &Document, id: NodeId) -> String {
    let Some(node) = doc.get(id) else {
        return String::new();
    };
    if node.kind() == NodeKind::Text {
        return node.text().unwrap_or_default().to_owned();
    }
    doc.children(id).map(|c| astext(doc, c)).collect()
}

/// The output of nodes written as a whole.
fn leaf(doc: &Document, id: NodeId) -> Option<Out> {
    use NodeKind as K;
    let node = doc.get(id)?;
    Some(match node.kind() {
        K::Text => Out::Inline(node.text().unwrap_or_default().to_owned()),
        K::Comment
        | K::Target
        | K::SubstitutionDefinition
        | K::Pending
        | K::Meta
        | K::Index
        | K::TabularColSpec
        | K::Toctree
        | K::SystemMessage => {
            if node.kind() == K::Target && doc.children(id).next().is_some() {
                return None;
            }
            Out::Inline(String::new())
        }
        K::DescSignature => Out::Blocks(vec![vec![crate::signature_text(doc, id)]]),
        K::LiteralBlock | K::DoctestBlock | K::MathBlock | K::Productionlist => {
            // Each production ends with a line break.
            let lines = astext(doc, id)
                .trim_end_matches(|c| c == '\n' && node.kind() == K::Productionlist)
                .split('\n')
                .map(|l| format!("    {l}"))
                .collect();
            Out::Blocks(vec![lines])
        }
        K::Raw => Out::Inline(String::new()),
        K::Image => {
            let alt = match node.attr("alt") {
                Some(AttrValue::Str(alt)) => alt.clone(),
                _ => String::new(),
            };
            Out::Inline(alt)
        }
        K::Generated => Out::Inline(astext(doc, id).trim_end_matches('\u{a0}').to_owned() + " "),
        _ => return None,
    })
}

/// The lines of blocks, separated by blank lines.
fn join(blocks: &[Vec<String>]) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            lines.push(String::new());
        }
        lines.extend(block.iter().cloned());
    }
    lines
}

/// The blocks of the children; inline output becomes paragraphs.
fn blocks(outs: Vec<(NodeId, Out)>) -> Vec<Vec<String>> {
    let mut blocks = Vec::new();
    let mut pending = String::new();
    let flush = |pending: &mut String, blocks: &mut Vec<Vec<String>>| {
        let text = pending.trim();
        if !text.is_empty() {
            blocks.push(text.split('\n').map(str::to_owned).collect());
        }
        pending.clear();
    };
    for (_, out) in outs {
        match out {
            Out::Inline(text) => pending.push_str(&text),
            Out::Blocks(mut more) => {
                flush(&mut pending, &mut blocks);
                blocks.append(&mut more);
            }
        }
    }
    flush(&mut pending, &mut blocks);
    blocks
}

fn inline(outs: Vec<(NodeId, Out)>) -> String {
    let mut s = String::new();
    for (_, out) in outs {
        match out {
            Out::Inline(text) => s.push_str(&text),
            Out::Blocks(blocks) => s.push_str(&join(&blocks).join("\n")),
        }
    }
    s
}

/// The lines of `blocks`, the first prefixed with `first` and the others
/// with `rest`; blocks are separated by blank lines unless `tight`.
fn prefix(blocks: &[Vec<String>], first: &str, rest: &str, tight: bool) -> Vec<String> {
    let lines = if tight {
        blocks.iter().flatten().cloned().collect()
    } else {
        join(blocks)
    };
    let mut out: Vec<String> = lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{}{line}", if i == 0 { first } else { rest })
            }
        })
        .collect();
    if out.is_empty() {
        out.push(first.trim_end().to_owned());
    }
    out
}

#[allow(clippy::too_many_lines)]
fn finish(doc: &Document, id: NodeId, outs: Vec<(NodeId, Out)>) -> Out {
    use NodeKind as K;
    let Some(kind) = kind_of(doc, id) else {
        return Out::Inline(String::new());
    };
    match kind {
        K::BulletList | K::EnumeratedList | K::OptionList => {
            let start = match doc.get(id).and_then(|n| n.attr("start")) {
                Some(AttrValue::Int(n)) => usize::try_from(*n).unwrap_or(1),
                _ => 1,
            };
            let items: Vec<Vec<Vec<String>>> = outs
                .into_iter()
                .map(|(c, out)| blocks(vec![(c, out)]))
                .collect();
            let tight = items.iter().all(|b| b.len() <= 2);
            let mut lines = Vec::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 && !tight {
                    lines.push(String::new());
                }
                let marker = if kind == K::EnumeratedList {
                    format!("{}. ", start + i)
                } else {
                    "- ".to_owned()
                };
                let indent = " ".repeat(marker.len());
                lines.extend(prefix(item, &marker, &indent, tight));
            }
            Out::Blocks(vec![lines])
        }
        K::BlockQuote | K::Definition | K::FieldBody | K::Description | K::DescContent => {
            Out::Blocks(vec![prefix(&blocks(outs), "    ", "    ", false)])
        }
        K::Field | K::DefinitionListItem => {
            // The name or term (with classifiers) on a line, then the body.
            let mut head = Vec::new();
            let mut body = Vec::new();
            for (child, out) in outs {
                match kind_of(doc, child) {
                    Some(K::FieldName | K::Term | K::Classifier) => head.push(astext(doc, child)),
                    _ => body.extend(blocks(vec![(child, out)])),
                }
            }
            let mut head = head.join(" : ").replace('\n', " ");
            if kind == K::Field {
                head.push(':');
            }
            let mut lines = vec![head];
            lines.extend(join(&body));
            Out::Blocks(vec![lines])
        }
        K::OptionListItem | K::Docinfo => {
            // The parts on lines of their own.
            let lines: Vec<String> = blocks(outs).into_iter().flatten().collect();
            Out::Blocks(vec![lines])
        }
        K::OptionGroup => {
            let options: Vec<String> = outs.into_iter().map(|o| inline(vec![o])).collect();
            Out::Inline(options.join(", "))
        }
        K::Footnote | K::Citation => {
            let mut outs = outs.into_iter();
            let label = outs.next().map(|o| inline(vec![o])).unwrap_or_default();
            Out::Blocks(vec![prefix(
                &blocks(outs.collect()),
                &format!("[{label}] "),
                "    ",
                false,
            )])
        }
        K::Attention
        | K::Caution
        | K::Danger
        | K::Error
        | K::Hint
        | K::Important
        | K::Note
        | K::Tip
        | K::Warning => {
            let label = doc
                .label(kind.name())
                .unwrap_or(kind.name())
                .trim_end_matches('!');
            let mut lines = vec![format!("{label}:")];
            lines.extend(prefix(&blocks(outs), "    ", "    ", false));
            Out::Blocks(vec![lines])
        }
        K::LineBlock => {
            let mut lines = Vec::new();
            for (child, out) in outs {
                let nested = kind_of(doc, child) == Some(K::LineBlock);
                match out {
                    Out::Inline(text) => lines.push(text),
                    Out::Blocks(b) if nested => {
                        lines.extend(join(&b).into_iter().map(|l| format!("    {l}")));
                    }
                    Out::Blocks(b) => lines.extend(join(&b)),
                }
            }
            Out::Blocks(vec![lines])
        }
        K::Author
        | K::Organization
        | K::Address
        | K::Contact
        | K::Version
        | K::Revision
        | K::Status
        | K::Date
        | K::Copyright
            if doc
                .get(id)
                .and_then(Node::parent)
                .and_then(|p| kind_of(doc, p))
                == Some(K::Docinfo) =>
        {
            let label = doc.label(kind.name()).unwrap_or(kind.name());
            Out::Blocks(vec![vec![format!("{label}: {}", inline(outs))]])
        }
        K::Authors => {
            let names: Vec<String> = outs.into_iter().map(|o| inline(vec![o])).collect();
            let label = doc.label("authors").unwrap_or("Authors");
            Out::Blocks(vec![vec![format!("{label}: {}", names.join(", "))]])
        }
        K::Transition => Out::Blocks(vec![vec!["----".to_owned()]]),
        K::Seealso => {
            let mut body = vec![vec!["See also".to_owned()]];
            body.extend(blocks(outs));
            Out::Blocks(body)
        }
        K::Row => {
            let cells: Vec<String> = outs
                .into_iter()
                .map(|o| join(&blocks(vec![o])).join(" "))
                .collect();
            Out::Blocks(vec![vec![cells.join(" | ")]])
        }
        K::Tgroup | K::Thead | K::Tbody => {
            let lines: Vec<String> = blocks(outs).into_iter().flatten().collect();
            Out::Blocks(vec![lines])
        }
        _ if is_text_element(kind) => {
            Out::Blocks(vec![inline(outs).split('\n').map(str::to_owned).collect()])
        }
        _ if is_inline(kind) => Out::Inline(inline(outs)),
        _ => Out::Blocks(blocks(outs)),
    }
}

/// Whether docutils' node class is an `Inline` element.
fn is_inline(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Abbreviation
            | K::Acronym
            | K::CitationReference
            | K::Emphasis
            | K::LiteralEmphasis
            | K::LiteralStrong
            | K::Manpage
            | K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescInline
            | K::PendingXref
            | K::DownloadReference
            | K::FootnoteReference
            | K::Inline
            | K::Literal
            | K::Math
            | K::Problematic
            | K::Reference
            | K::Strong
            | K::Subscript
            | K::SubstitutionReference
            | K::Superscript
            | K::TitleReference
    )
}
