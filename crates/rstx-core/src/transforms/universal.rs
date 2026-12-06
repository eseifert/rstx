// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' `transforms/universal.py`: transforms for any document.

use crate::diagnostics::Level;
use crate::languages::normalize_language_tag;
use crate::options::{ParseOptions, SmartQuotes};
use crate::smartquotes::{self, Token};
use crate::tree::{AttrValue, Document, Node, NodeId, NodeKind};

/// `Messages`: system messages from parsing or transforms that are not in
/// the tree go into a section of their own at the end.
pub(super) fn messages(doc: &mut Document) {
    let loose: Vec<NodeId> = doc
        .parse_messages()
        .iter()
        .chain(doc.transform_messages())
        .copied()
        .filter(|&msg| doc.get(msg).is_some_and(|n| n.parent().is_none()))
        .collect();
    if loose.is_empty() {
        return;
    }
    let span = doc.span_of(doc.root());
    let Some(section) = doc.new_node(NodeKind::Section, span) else {
        return;
    };
    doc.list_attr_mut(section, "classes")
        .push("system-messages".into());
    if let Some(title) = doc.append(section, NodeKind::Title, span) {
        doc.append_text(title, "Docutils System Messages".into(), span);
    }
    for msg in loose {
        doc.append_child(section, msg);
    }
    doc.clear_transform_messages();
    let root = doc.root();
    doc.append_child(root, section);
}

/// `FilterMessages`: removes system messages below the report level,
/// turns `problematic` nodes that refer to them into text, and removes a
/// system messages section that is left empty.
pub(super) fn filter_messages(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    let mut removed: Vec<String> = Vec::new();
    for node in doc.descendants(root) {
        let Some(n) = doc
            .get(node)
            .filter(|n| n.kind() == NodeKind::SystemMessage)
        else {
            continue;
        };
        let level = match n.attr("level") {
            Some(AttrValue::Int(level)) => *level,
            _ => continue,
        };
        if level >= i64::from(opts.report_level) {
            continue;
        }
        let ids = doc.list_attr(node, "ids").to_vec();
        doc.detach(node);
        for id in ids {
            doc.unregister_id(&id);
            removed.push(id);
        }
    }
    for node in doc.descendants(root) {
        let is_removed_ref = doc
            .get(node)
            .filter(|n| n.kind() == NodeKind::Problematic)
            .and_then(|_| doc.str_attr(node, "refid"))
            .is_some_and(|refid| removed.iter().any(|id| id == refid));
        if is_removed_ref {
            let text = doc.astext(node);
            let span = doc.span_of(node);
            if let Some(text) = doc.new_text(text, span) {
                doc.replace(node, text);
            }
        }
    }
    for node in doc.descendants(root) {
        let empty_messages_section = doc.get(node).is_some_and(|n| n.kind() == NodeKind::Section)
            && doc
                .list_attr(node, "classes")
                .iter()
                .any(|c| c == "system-messages")
            && doc.children(node).count() == 1;
        if empty_messages_section {
            doc.detach(node);
        }
    }
}

/// `TestMessages`: appends the transform messages that are not in the tree
/// to the document, for testing.
pub(super) fn test_messages(doc: &mut Document) {
    let root = doc.root();
    for msg in doc.transform_messages().to_vec() {
        if doc.get(msg).is_some_and(|n| n.parent().is_none()) {
            doc.append_child(root, msg);
        }
    }
}

/// `StripComments`: removes comments, if the option asks for it.
pub(super) fn strip_comments(doc: &mut Document, opts: &ParseOptions) {
    if !opts.strip_comments {
        return;
    }
    let root = doc.root();
    for node in doc.descendants(root) {
        if doc.get(node).is_some_and(|n| n.kind() == NodeKind::Comment) {
            doc.detach(node);
        }
    }
}

/// `StripClassesAndElements`: removes the elements with any of the classes
/// `strip_elements_with_classes`, then the classes `strip_classes`.
pub(super) fn strip_classes_and_elements(doc: &mut Document, opts: &ParseOptions) {
    let root = doc.root();
    if !opts.strip_elements_with_classes.is_empty() {
        let strip: Vec<NodeId> = doc
            .descendants(root)
            .into_iter()
            .filter(|&n| {
                doc.list_attr(n, "classes")
                    .iter()
                    .any(|c| opts.strip_elements_with_classes.contains(c))
            })
            .collect();
        for node in strip {
            doc.detach(node);
        }
    }
    if opts.strip_classes.is_empty() {
        return;
    }
    for node in std::iter::once(root).chain(doc.descendants(root)) {
        if doc.get(node).is_some_and(|n| n.kind() != NodeKind::Text) {
            for class in &opts.strip_classes {
                let classes = doc.list_attr_mut(node, "classes");
                if let Some(i) = classes.iter().position(|c| c == class) {
                    classes.remove(i);
                }
            }
        }
    }
}

/// Whether docutils' node class is a `TextElement`.
fn is_text_element(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Abbreviation
            | K::Acronym
            | K::Address
            | K::Attribution
            | K::Author
            | K::Caption
            | K::CitationReference
            | K::Classifier
            | K::Comment
            | K::Contact
            | K::Copyright
            | K::Date
            | K::DoctestBlock
            | K::Emphasis
            | K::FieldName
            | K::FootnoteReference
            | K::Generated
            | K::Inline
            | K::Label
            | K::Line
            | K::Literal
            | K::LiteralBlock
            | K::Math
            | K::MathBlock
            | K::OptionArgument
            | K::OptionString
            | K::Organization
            | K::Paragraph
            | K::Problematic
            | K::Raw
            | K::Reference
            | K::Revision
            | K::Rubric
            | K::Status
            | K::Strong
            | K::Subscript
            | K::SubstitutionDefinition
            | K::SubstitutionReference
            | K::Subtitle
            | K::Superscript
            | K::Target
            | K::Term
            | K::Title
            | K::TitleReference
            | K::Version
    )
}

/// `SmartQuotes.nodes_to_skip`: `FixedTextElement` and `Special` elements.
fn is_fixed_or_special(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Address
            | K::Comment
            | K::DoctestBlock
            | K::LiteralBlock
            | K::MathBlock
            | K::Raw
            | K::Pending
            | K::SubstitutionDefinition
            | K::SystemMessage
            | K::Target
    )
}

/// `SmartQuotes.literal_nodes`: elements whose text stays as it is.
fn is_literal(kind: NodeKind) -> bool {
    is_fixed_or_special(kind)
        || matches!(
            kind,
            NodeKind::Image | NodeKind::Literal | NodeKind::Math | NodeKind::Problematic
        )
}

/// docutils' `Element.get_language_code`: the language of a `language-*`
/// class of `node` or its closest ancestor with one.
fn language_code(doc: &Document, node: NodeId, fallback: &str) -> String {
    let mut cur = Some(node);
    while let Some(id) = cur {
        let class = doc
            .list_attr(id, "classes")
            .iter()
            .find_map(|c| c.strip_prefix("language-"));
        if let Some(code) = class {
            return code.to_owned();
        }
        cur = doc.get(id).and_then(Node::parent);
    }
    fallback.to_owned()
}

/// `SmartQuotes`: in each block of text (a `TextElement` that is not in
/// another), ASCII quotation marks become the typographic ones of the
/// text's language, `--` and `---` dashes and `...` an ellipsis, except in
/// literal text.
pub(super) fn smart_quotes(doc: &mut Document, opts: &ParseOptions) {
    let alternative = match opts.smart_quotes {
        SmartQuotes::Off => return,
        SmartQuotes::On => false,
        SmartQuotes::Alternative => true,
    };
    let kind = |doc: &Document, id: Option<NodeId>| id.and_then(|id| doc.get(id)).map(Node::kind);
    let mut unsupported: Vec<String> = Vec::new();
    let root = doc.root();
    for node in doc.descendants(root) {
        let Some(k) = kind(doc, Some(node)) else {
            continue;
        };
        if !is_text_element(k) || is_fixed_or_special(k) {
            continue;
        }
        let parent = doc.get(node).and_then(Node::parent);
        if kind(doc, parent).is_some_and(is_text_element) {
            continue;
        }
        let text_nodes: Vec<NodeId> = doc
            .descendants(node)
            .into_iter()
            .filter(|&t| kind(doc, Some(t)) == Some(NodeKind::Text))
            .filter(|&t| {
                kind(doc, doc.get(t).and_then(Node::parent)) != Some(NodeKind::OptionString)
            })
            .collect();

        let mut lang = language_code(doc, node, &opts.language_code);
        if alternative {
            if lang.contains("-x-altquot") {
                lang = lang.replace("-x-altquot", "");
            } else {
                lang.push_str("-x-altquot");
            }
        }
        let tag = normalize_language_tag(&lang)
            .into_iter()
            .find(|tag| smartquotes::quotes(tag, &opts.smartquotes_locales).is_some());
        let tag = if let Some(tag) = tag {
            tag
        } else {
            if !unsupported.contains(&lang) {
                let msg = format!("No smart quotes defined for language \"{lang}\".");
                let line = doc.source_line_of(node);
                let span = doc.span_of(node);
                let _ = doc.system_message(Level::Warning, &msg, line, span);
                unsupported.push(lang);
            }
            String::new()
        };

        // `get_tokens`: escaped active characters get a backslash, as
        // SmartyPants knows backslash escapes.
        let texts: Vec<(bool, String)> = text_nodes
            .iter()
            .map(|&t| {
                let parent = doc.get(t).and_then(Node::parent);
                let grandparent = parent.and_then(|p| doc.get(p)).and_then(Node::parent);
                let literal = kind(doc, parent).is_some_and(is_literal)
                    || kind(doc, grandparent).is_some_and(is_literal);
                let text = doc.escaped_text(t).unwrap_or_default();
                if literal {
                    (true, text.to_owned())
                } else {
                    (false, backslash_escaped(text))
                }
            })
            .collect();
        let tokens: Vec<Token<'_>> = texts
            .iter()
            .map(|(literal, text)| {
                if *literal {
                    Token::Literal(text)
                } else {
                    Token::Plain(text)
                }
            })
            .collect();
        let quotes = smartquotes::quotes(&tag, &opts.smartquotes_locales);
        let educated = smartquotes::educate_tokens(&tokens, quotes, &tag);
        for ((&t, (literal, _)), new) in text_nodes.iter().zip(&texts).zip(educated) {
            if !literal && doc.escaped_text(t) != Some(new.as_str()) {
                doc.set_escaped_text_only(t, new);
            }
        }
    }
}

/// `get_tokens`' substitution: a backslash before each escaped `-`, `\`,
/// `'`, `"`, `.` and `` ` `` (the characters after a NUL).
fn backslash_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev = None;
    for c in text.chars() {
        if prev == Some('\0') && matches!(c, '-' | '\\' | '\'' | '"' | '.' | '`') {
            out.push('\\');
        }
        out.push(c);
        prev = Some(c);
    }
    out
}
