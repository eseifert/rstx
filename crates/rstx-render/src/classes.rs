// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The base classes of docutils' and Sphinx's node classes that writers
//! ask about, as `issubclass` answers them for docutils 0.23 and Sphinx
//! 9.2.

use rstx_core::NodeKind;

/// Whether the node class is a `TextElement`: its content is text and
/// inline elements.
pub(crate) fn is_text_element(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Title
            | K::Subtitle
            | K::Rubric
            | K::Author
            | K::Organization
            | K::Address
            | K::Contact
            | K::Version
            | K::Revision
            | K::Status
            | K::Date
            | K::Copyright
            | K::Paragraph
            | K::Term
            | K::Classifier
            | K::FieldName
            | K::OptionString
            | K::OptionArgument
            | K::LiteralBlock
            | K::DoctestBlock
            | K::MathBlock
            | K::Line
            | K::Attribution
            | K::Comment
            | K::SubstitutionDefinition
            | K::Target
            | K::Label
            | K::Caption
            | K::Raw
            | K::Emphasis
            | K::Strong
            | K::Literal
            | K::Reference
            | K::FootnoteReference
            | K::CitationReference
            | K::SubstitutionReference
            | K::TitleReference
            | K::Abbreviation
            | K::Acronym
            | K::Superscript
            | K::Subscript
            | K::Math
            | K::Inline
            | K::Problematic
            | K::Generated
            | K::VersionModified
            | K::Centered
            | K::LiteralEmphasis
            | K::LiteralStrong
            | K::Manpage
            | K::Index
            | K::DownloadReference
            | K::DescSignature
            | K::CompactParagraph
            | K::Production
            | K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescInline
            | K::DescParameterlist
            | K::DescParameter
            | K::DescOptional
            | K::DescReturns
            | K::DescTypeParameterList
            | K::DescTypeParameter
            | K::DescSigSpace
            | K::DescSigName
            | K::DescSigOperator
            | K::DescSigPunctuation
            | K::DescSigKeyword
            | K::DescSigKeywordType
            | K::DescSigLiteralNumber
            | K::DescSigLiteralString
            | K::DescSigLiteralChar
    )
}

/// Whether the node class is a `FixedTextElement`, whose whitespace is
/// kept.
pub(crate) fn is_fixed_text_element(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Address
            | K::LiteralBlock
            | K::DoctestBlock
            | K::MathBlock
            | K::Comment
            | K::Raw
            | K::Manpage
            | K::Production
            | K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescParameterlist
            | K::DescParameter
            | K::DescOptional
            | K::DescReturns
            | K::DescTypeParameterList
            | K::DescTypeParameter
    )
}

/// Whether the node class is `Inline`.
pub(crate) fn is_inline(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Target
            | K::Raw
            | K::Emphasis
            | K::Strong
            | K::Literal
            | K::Reference
            | K::FootnoteReference
            | K::CitationReference
            | K::SubstitutionReference
            | K::TitleReference
            | K::Abbreviation
            | K::Acronym
            | K::Superscript
            | K::Subscript
            | K::Math
            | K::Image
            | K::Inline
            | K::Problematic
            | K::Generated
            | K::LiteralEmphasis
            | K::LiteralStrong
            | K::Manpage
            | K::PendingXref
            | K::Index
            | K::DownloadReference
            | K::DescSignature
            | K::Production
            | K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescInline
            | K::DescParameterlist
            | K::DescParameter
            | K::DescOptional
            | K::DescReturns
            | K::DescTypeParameterList
            | K::DescTypeParameter
            | K::DescSigSpace
            | K::DescSigName
            | K::DescSigOperator
            | K::DescSigPunctuation
            | K::DescSigKeyword
            | K::DescSigKeywordType
            | K::DescSigLiteralNumber
            | K::DescSigLiteralString
            | K::DescSigLiteralChar
    )
}

/// docutils' `astext`: the text of `id` and its descendants, as each
/// node class writes it.
pub(crate) fn astext(doc: &rstx_core::Document, id: rstx_core::NodeId) -> String {
    use rstx_core::AttrValue;
    let Some(node) = doc.get(id) else {
        return String::new();
    };
    let attr = |name: &str| match node.attr(name) {
        Some(AttrValue::Str(s)) => Some(s.clone()),
        Some(AttrValue::Int(n)) => Some(n.to_string()),
        _ => None,
    };
    let kind = node.kind();
    let children = || {
        let sep = match kind {
            NodeKind::OptionGroup => ", ",
            NodeKind::OptionListItem => "  ",
            NodeKind::Option => "",
            kind if is_text_element(kind) => "",
            _ => "\n\n",
        };
        let texts: Vec<String> = doc.children(id).map(|c| astext(doc, c)).collect();
        texts.join(sep)
    };
    match kind {
        NodeKind::Text => node.text().unwrap_or_default().to_owned(),
        NodeKind::Image => attr("alt").unwrap_or_default(),
        NodeKind::OptionArgument => {
            attr("delimiter").unwrap_or_else(|| " ".to_owned()) + &children()
        }
        NodeKind::SystemMessage => format!(
            "{}:{}: ({}/{}) {}",
            attr("source").unwrap_or_default(),
            attr("line").unwrap_or_default(),
            attr("type").unwrap_or_default(),
            attr("level").unwrap_or_default(),
            children()
        ),
        _ => children(),
    }
}
