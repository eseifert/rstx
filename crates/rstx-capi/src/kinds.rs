// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The node kinds, as `rstx_node_kind` reports them: the order of
//! `rstx::NodeKind`, which only ever grows at the end. A test checks the
//! constants against it.

/// docutils' `document` element.
pub const RSTX_NODE_DOCUMENT: i32 = 0;
/// Text.
pub const RSTX_NODE_TEXT: i32 = 1;
/// docutils' `section` element.
pub const RSTX_NODE_SECTION: i32 = 2;
/// docutils' `topic` element.
pub const RSTX_NODE_TOPIC: i32 = 3;
/// docutils' `sidebar` element.
pub const RSTX_NODE_SIDEBAR: i32 = 4;
/// docutils' `transition` element.
pub const RSTX_NODE_TRANSITION: i32 = 5;
/// docutils' `title` element.
pub const RSTX_NODE_TITLE: i32 = 6;
/// docutils' `subtitle` element.
pub const RSTX_NODE_SUBTITLE: i32 = 7;
/// docutils' `rubric` element.
pub const RSTX_NODE_RUBRIC: i32 = 8;
/// docutils' `docinfo` element.
pub const RSTX_NODE_DOCINFO: i32 = 9;
/// docutils' `author` element.
pub const RSTX_NODE_AUTHOR: i32 = 10;
/// docutils' `authors` element.
pub const RSTX_NODE_AUTHORS: i32 = 11;
/// docutils' `organization` element.
pub const RSTX_NODE_ORGANIZATION: i32 = 12;
/// docutils' `address` element.
pub const RSTX_NODE_ADDRESS: i32 = 13;
/// docutils' `contact` element.
pub const RSTX_NODE_CONTACT: i32 = 14;
/// docutils' `version` element.
pub const RSTX_NODE_VERSION: i32 = 15;
/// docutils' `revision` element.
pub const RSTX_NODE_REVISION: i32 = 16;
/// docutils' `status` element.
pub const RSTX_NODE_STATUS: i32 = 17;
/// docutils' `date` element.
pub const RSTX_NODE_DATE: i32 = 18;
/// docutils' `copyright` element.
pub const RSTX_NODE_COPYRIGHT: i32 = 19;
/// docutils' `decoration` element.
pub const RSTX_NODE_DECORATION: i32 = 20;
/// docutils' `header` element.
pub const RSTX_NODE_HEADER: i32 = 21;
/// docutils' `footer` element.
pub const RSTX_NODE_FOOTER: i32 = 22;
/// docutils' `paragraph` element.
pub const RSTX_NODE_PARAGRAPH: i32 = 23;
/// docutils' `compound` element.
pub const RSTX_NODE_COMPOUND: i32 = 24;
/// docutils' `container` element.
pub const RSTX_NODE_CONTAINER: i32 = 25;
/// docutils' `bullet_list` element.
pub const RSTX_NODE_BULLET_LIST: i32 = 26;
/// docutils' `enumerated_list` element.
pub const RSTX_NODE_ENUMERATED_LIST: i32 = 27;
/// docutils' `list_item` element.
pub const RSTX_NODE_LIST_ITEM: i32 = 28;
/// docutils' `definition_list` element.
pub const RSTX_NODE_DEFINITION_LIST: i32 = 29;
/// docutils' `definition_list_item` element.
pub const RSTX_NODE_DEFINITION_LIST_ITEM: i32 = 30;
/// docutils' `term` element.
pub const RSTX_NODE_TERM: i32 = 31;
/// docutils' `classifier` element.
pub const RSTX_NODE_CLASSIFIER: i32 = 32;
/// docutils' `definition` element.
pub const RSTX_NODE_DEFINITION: i32 = 33;
/// docutils' `field_list` element.
pub const RSTX_NODE_FIELD_LIST: i32 = 34;
/// docutils' `field` element.
pub const RSTX_NODE_FIELD: i32 = 35;
/// docutils' `field_name` element.
pub const RSTX_NODE_FIELD_NAME: i32 = 36;
/// docutils' `field_body` element.
pub const RSTX_NODE_FIELD_BODY: i32 = 37;
/// docutils' `option_list` element.
pub const RSTX_NODE_OPTION_LIST: i32 = 38;
/// docutils' `option_list_item` element.
pub const RSTX_NODE_OPTION_LIST_ITEM: i32 = 39;
/// docutils' `option_group` element.
pub const RSTX_NODE_OPTION_GROUP: i32 = 40;
/// docutils' `option` element.
pub const RSTX_NODE_OPTION: i32 = 41;
/// docutils' `option_string` element.
pub const RSTX_NODE_OPTION_STRING: i32 = 42;
/// docutils' `option_argument` element.
pub const RSTX_NODE_OPTION_ARGUMENT: i32 = 43;
/// docutils' `description` element.
pub const RSTX_NODE_DESCRIPTION: i32 = 44;
/// docutils' `literal_block` element.
pub const RSTX_NODE_LITERAL_BLOCK: i32 = 45;
/// docutils' `doctest_block` element.
pub const RSTX_NODE_DOCTEST_BLOCK: i32 = 46;
/// docutils' `math_block` element.
pub const RSTX_NODE_MATH_BLOCK: i32 = 47;
/// docutils' `line_block` element.
pub const RSTX_NODE_LINE_BLOCK: i32 = 48;
/// docutils' `line` element.
pub const RSTX_NODE_LINE: i32 = 49;
/// docutils' `block_quote` element.
pub const RSTX_NODE_BLOCK_QUOTE: i32 = 50;
/// docutils' `attribution` element.
pub const RSTX_NODE_ATTRIBUTION: i32 = 51;
/// docutils' `attention` element.
pub const RSTX_NODE_ATTENTION: i32 = 52;
/// docutils' `caution` element.
pub const RSTX_NODE_CAUTION: i32 = 53;
/// docutils' `danger` element.
pub const RSTX_NODE_DANGER: i32 = 54;
/// docutils' `error` element.
pub const RSTX_NODE_ERROR: i32 = 55;
/// docutils' `important` element.
pub const RSTX_NODE_IMPORTANT: i32 = 56;
/// docutils' `note` element.
pub const RSTX_NODE_NOTE: i32 = 57;
/// docutils' `tip` element.
pub const RSTX_NODE_TIP: i32 = 58;
/// docutils' `hint` element.
pub const RSTX_NODE_HINT: i32 = 59;
/// docutils' `warning` element.
pub const RSTX_NODE_WARNING: i32 = 60;
/// docutils' `admonition` element.
pub const RSTX_NODE_ADMONITION: i32 = 61;
/// docutils' `comment` element.
pub const RSTX_NODE_COMMENT: i32 = 62;
/// docutils' `substitution_definition` element.
pub const RSTX_NODE_SUBSTITUTION_DEFINITION: i32 = 63;
/// docutils' `target` element.
pub const RSTX_NODE_TARGET: i32 = 64;
/// docutils' `footnote` element.
pub const RSTX_NODE_FOOTNOTE: i32 = 65;
/// docutils' `citation` element.
pub const RSTX_NODE_CITATION: i32 = 66;
/// docutils' `label` element.
pub const RSTX_NODE_LABEL: i32 = 67;
/// docutils' `figure` element.
pub const RSTX_NODE_FIGURE: i32 = 68;
/// docutils' `caption` element.
pub const RSTX_NODE_CAPTION: i32 = 69;
/// docutils' `legend` element.
pub const RSTX_NODE_LEGEND: i32 = 70;
/// docutils' `table` element.
pub const RSTX_NODE_TABLE: i32 = 71;
/// docutils' `tgroup` element.
pub const RSTX_NODE_TGROUP: i32 = 72;
/// docutils' `colspec` element.
pub const RSTX_NODE_COLSPEC: i32 = 73;
/// docutils' `thead` element.
pub const RSTX_NODE_THEAD: i32 = 74;
/// docutils' `tbody` element.
pub const RSTX_NODE_TBODY: i32 = 75;
/// docutils' `row` element.
pub const RSTX_NODE_ROW: i32 = 76;
/// docutils' `entry` element.
pub const RSTX_NODE_ENTRY: i32 = 77;
/// docutils' `system_message` element.
pub const RSTX_NODE_SYSTEM_MESSAGE: i32 = 78;
/// docutils' `pending` element.
pub const RSTX_NODE_PENDING: i32 = 79;
/// docutils' `raw` element.
pub const RSTX_NODE_RAW: i32 = 80;
/// docutils' `meta` element.
pub const RSTX_NODE_META: i32 = 81;
/// docutils' `emphasis` element.
pub const RSTX_NODE_EMPHASIS: i32 = 82;
/// docutils' `strong` element.
pub const RSTX_NODE_STRONG: i32 = 83;
/// docutils' `literal` element.
pub const RSTX_NODE_LITERAL: i32 = 84;
/// docutils' `reference` element.
pub const RSTX_NODE_REFERENCE: i32 = 85;
/// docutils' `footnote_reference` element.
pub const RSTX_NODE_FOOTNOTE_REFERENCE: i32 = 86;
/// docutils' `citation_reference` element.
pub const RSTX_NODE_CITATION_REFERENCE: i32 = 87;
/// docutils' `substitution_reference` element.
pub const RSTX_NODE_SUBSTITUTION_REFERENCE: i32 = 88;
/// docutils' `title_reference` element.
pub const RSTX_NODE_TITLE_REFERENCE: i32 = 89;
/// docutils' `abbreviation` element.
pub const RSTX_NODE_ABBREVIATION: i32 = 90;
/// docutils' `acronym` element.
pub const RSTX_NODE_ACRONYM: i32 = 91;
/// docutils' `superscript` element.
pub const RSTX_NODE_SUPERSCRIPT: i32 = 92;
/// docutils' `subscript` element.
pub const RSTX_NODE_SUBSCRIPT: i32 = 93;
/// docutils' `math` element.
pub const RSTX_NODE_MATH: i32 = 94;
/// docutils' `image` element.
pub const RSTX_NODE_IMAGE: i32 = 95;
/// docutils' `inline` element.
pub const RSTX_NODE_INLINE: i32 = 96;
/// docutils' `problematic` element.
pub const RSTX_NODE_PROBLEMATIC: i32 = 97;
/// docutils' `generated` element.
pub const RSTX_NODE_GENERATED: i32 = 98;
/// docutils' `generic` element.
pub const RSTX_NODE_GENERIC: i32 = 99;
/// Sphinx's `versionmodified` element.
pub const RSTX_NODE_VERSIONMODIFIED: i32 = 100;
/// Sphinx's `seealso` element.
pub const RSTX_NODE_SEEALSO: i32 = 101;
/// Sphinx's `centered` element.
pub const RSTX_NODE_CENTERED: i32 = 102;
/// Sphinx's `highlightlang` element.
pub const RSTX_NODE_HIGHLIGHTLANG: i32 = 103;
/// Sphinx's `literal_emphasis` element.
pub const RSTX_NODE_LITERAL_EMPHASIS: i32 = 104;
/// Sphinx's `literal_strong` element.
pub const RSTX_NODE_LITERAL_STRONG: i32 = 105;
/// Sphinx's `manpage` element.
pub const RSTX_NODE_MANPAGE: i32 = 106;
/// Sphinx's `pending_xref` element: a cross-reference to resolve.
pub const RSTX_NODE_PENDING_XREF: i32 = 107;
/// Sphinx's `glossary` element.
pub const RSTX_NODE_GLOSSARY: i32 = 108;
/// Sphinx's `index` element: entries for an index, not shown.
pub const RSTX_NODE_INDEX: i32 = 109;
/// Sphinx's `hlist` element: a list in columns.
pub const RSTX_NODE_HLIST: i32 = 110;
/// Sphinx's `hlistcol` element: a column of an `hlist`.
pub const RSTX_NODE_HLISTCOL: i32 = 111;
/// Sphinx's `acks` element: a list of acknowledged people.
pub const RSTX_NODE_ACKS: i32 = 112;
/// Sphinx's `tabular_col_spec` element: LaTeX column specifications.
pub const RSTX_NODE_TABULAR_COL_SPEC: i32 = 113;
/// Sphinx's `only` element: content for some tags, before it is decided.
pub const RSTX_NODE_ONLY: i32 = 114;
/// Sphinx's `download_reference` element: a reference to a file to
/// download.
pub const RSTX_NODE_DOWNLOAD_REFERENCE: i32 = 115;
/// Sphinx's `desc` element: the description of an object, such as a
/// function.
pub const RSTX_NODE_DESC: i32 = 116;
/// Sphinx's `desc_signature` element: a signature of a described object.
pub const RSTX_NODE_DESC_SIGNATURE: i32 = 117;
/// Sphinx's `desc_content` element: the description itself.
pub const RSTX_NODE_DESC_CONTENT: i32 = 118;
/// Sphinx's `toctree` element, before it is resolved.
pub const RSTX_NODE_TOCTREE: i32 = 119;
/// Sphinx's `compact_paragraph` element: a paragraph without its own
/// markup, as in tables of contents.
pub const RSTX_NODE_COMPACT_PARAGRAPH: i32 = 120;
/// Sphinx's `productionlist` element: grammar productions.
pub const RSTX_NODE_PRODUCTIONLIST: i32 = 121;
/// Sphinx's `production` element: a grammar production, as text.
pub const RSTX_NODE_PRODUCTION: i32 = 122;
/// Sphinx's `desc_name` element: the name of a described object.
pub const RSTX_NODE_DESC_NAME: i32 = 123;
/// Sphinx's `desc_addname` element: more of an object's signature, such
/// as a module or an option's arguments.
pub const RSTX_NODE_DESC_ADDNAME: i32 = 124;
/// Sphinx's `desc_annotation` element: an annotation in a signature, such
/// as the argument of a directive's option.
pub const RSTX_NODE_DESC_ANNOTATION: i32 = 125;
/// Sphinx's `desc_inline` element: a signature or an expression in text.
pub const RSTX_NODE_DESC_INLINE: i32 = 126;
/// Sphinx's `desc_parameterlist` element: a signature's parameter list.
pub const RSTX_NODE_DESC_PARAMETERLIST: i32 = 127;
/// Sphinx's `desc_parameter` element: a parameter of a signature.
pub const RSTX_NODE_DESC_PARAMETER: i32 = 128;
/// Sphinx's `desc_optional` element: optional parameters of a signature.
pub const RSTX_NODE_DESC_OPTIONAL: i32 = 129;
/// Sphinx's `desc_returns` element: a signature's return annotation.
pub const RSTX_NODE_DESC_RETURNS: i32 = 130;
/// Sphinx's `desc_type_parameter_list` element: a signature's type parameter list.
pub const RSTX_NODE_DESC_TYPE_PARAMETER_LIST: i32 = 131;
/// Sphinx's `desc_type_parameter` element: a type parameter of a signature.
pub const RSTX_NODE_DESC_TYPE_PARAMETER: i32 = 132;
/// Sphinx's `desc_sig_space` element: whitespace in a signature.
pub const RSTX_NODE_DESC_SIG_SPACE: i32 = 133;
/// Sphinx's `desc_sig_name` element: a name in a signature.
pub const RSTX_NODE_DESC_SIG_NAME: i32 = 134;
/// Sphinx's `desc_sig_operator` element: an operator in a signature.
pub const RSTX_NODE_DESC_SIG_OPERATOR: i32 = 135;
/// Sphinx's `desc_sig_punctuation` element: punctuation in a signature.
pub const RSTX_NODE_DESC_SIG_PUNCTUATION: i32 = 136;
/// Sphinx's `desc_sig_keyword` element: a keyword in a signature.
pub const RSTX_NODE_DESC_SIG_KEYWORD: i32 = 137;
/// Sphinx's `desc_sig_keyword_type` element: a keyword that is a type in a signature.
pub const RSTX_NODE_DESC_SIG_KEYWORD_TYPE: i32 = 138;
/// Sphinx's `desc_sig_literal_number` element: a number in a signature.
pub const RSTX_NODE_DESC_SIG_LITERAL_NUMBER: i32 = 139;
/// Sphinx's `desc_sig_literal_string` element: a string in a signature.
pub const RSTX_NODE_DESC_SIG_LITERAL_STRING: i32 = 140;
/// Sphinx's `desc_sig_literal_char` element: a character literal in a signature.
pub const RSTX_NODE_DESC_SIG_LITERAL_CHAR: i32 = 141;

#[cfg(test)]
mod tests {
    use rstx::NodeKind;

    #[test]
    fn match_node_kinds() {
        let constants = [
            (super::RSTX_NODE_DOCUMENT, NodeKind::Document),
            (super::RSTX_NODE_TEXT, NodeKind::Text),
            (super::RSTX_NODE_SECTION, NodeKind::Section),
            (super::RSTX_NODE_TOPIC, NodeKind::Topic),
            (super::RSTX_NODE_SIDEBAR, NodeKind::Sidebar),
            (super::RSTX_NODE_TRANSITION, NodeKind::Transition),
            (super::RSTX_NODE_TITLE, NodeKind::Title),
            (super::RSTX_NODE_SUBTITLE, NodeKind::Subtitle),
            (super::RSTX_NODE_RUBRIC, NodeKind::Rubric),
            (super::RSTX_NODE_DOCINFO, NodeKind::Docinfo),
            (super::RSTX_NODE_AUTHOR, NodeKind::Author),
            (super::RSTX_NODE_AUTHORS, NodeKind::Authors),
            (super::RSTX_NODE_ORGANIZATION, NodeKind::Organization),
            (super::RSTX_NODE_ADDRESS, NodeKind::Address),
            (super::RSTX_NODE_CONTACT, NodeKind::Contact),
            (super::RSTX_NODE_VERSION, NodeKind::Version),
            (super::RSTX_NODE_REVISION, NodeKind::Revision),
            (super::RSTX_NODE_STATUS, NodeKind::Status),
            (super::RSTX_NODE_DATE, NodeKind::Date),
            (super::RSTX_NODE_COPYRIGHT, NodeKind::Copyright),
            (super::RSTX_NODE_DECORATION, NodeKind::Decoration),
            (super::RSTX_NODE_HEADER, NodeKind::Header),
            (super::RSTX_NODE_FOOTER, NodeKind::Footer),
            (super::RSTX_NODE_PARAGRAPH, NodeKind::Paragraph),
            (super::RSTX_NODE_COMPOUND, NodeKind::Compound),
            (super::RSTX_NODE_CONTAINER, NodeKind::Container),
            (super::RSTX_NODE_BULLET_LIST, NodeKind::BulletList),
            (super::RSTX_NODE_ENUMERATED_LIST, NodeKind::EnumeratedList),
            (super::RSTX_NODE_LIST_ITEM, NodeKind::ListItem),
            (super::RSTX_NODE_DEFINITION_LIST, NodeKind::DefinitionList),
            (
                super::RSTX_NODE_DEFINITION_LIST_ITEM,
                NodeKind::DefinitionListItem,
            ),
            (super::RSTX_NODE_TERM, NodeKind::Term),
            (super::RSTX_NODE_CLASSIFIER, NodeKind::Classifier),
            (super::RSTX_NODE_DEFINITION, NodeKind::Definition),
            (super::RSTX_NODE_FIELD_LIST, NodeKind::FieldList),
            (super::RSTX_NODE_FIELD, NodeKind::Field),
            (super::RSTX_NODE_FIELD_NAME, NodeKind::FieldName),
            (super::RSTX_NODE_FIELD_BODY, NodeKind::FieldBody),
            (super::RSTX_NODE_OPTION_LIST, NodeKind::OptionList),
            (super::RSTX_NODE_OPTION_LIST_ITEM, NodeKind::OptionListItem),
            (super::RSTX_NODE_OPTION_GROUP, NodeKind::OptionGroup),
            (super::RSTX_NODE_OPTION, NodeKind::Option),
            (super::RSTX_NODE_OPTION_STRING, NodeKind::OptionString),
            (super::RSTX_NODE_OPTION_ARGUMENT, NodeKind::OptionArgument),
            (super::RSTX_NODE_DESCRIPTION, NodeKind::Description),
            (super::RSTX_NODE_LITERAL_BLOCK, NodeKind::LiteralBlock),
            (super::RSTX_NODE_DOCTEST_BLOCK, NodeKind::DoctestBlock),
            (super::RSTX_NODE_MATH_BLOCK, NodeKind::MathBlock),
            (super::RSTX_NODE_LINE_BLOCK, NodeKind::LineBlock),
            (super::RSTX_NODE_LINE, NodeKind::Line),
            (super::RSTX_NODE_BLOCK_QUOTE, NodeKind::BlockQuote),
            (super::RSTX_NODE_ATTRIBUTION, NodeKind::Attribution),
            (super::RSTX_NODE_ATTENTION, NodeKind::Attention),
            (super::RSTX_NODE_CAUTION, NodeKind::Caution),
            (super::RSTX_NODE_DANGER, NodeKind::Danger),
            (super::RSTX_NODE_ERROR, NodeKind::Error),
            (super::RSTX_NODE_IMPORTANT, NodeKind::Important),
            (super::RSTX_NODE_NOTE, NodeKind::Note),
            (super::RSTX_NODE_TIP, NodeKind::Tip),
            (super::RSTX_NODE_HINT, NodeKind::Hint),
            (super::RSTX_NODE_WARNING, NodeKind::Warning),
            (super::RSTX_NODE_ADMONITION, NodeKind::Admonition),
            (super::RSTX_NODE_COMMENT, NodeKind::Comment),
            (
                super::RSTX_NODE_SUBSTITUTION_DEFINITION,
                NodeKind::SubstitutionDefinition,
            ),
            (super::RSTX_NODE_TARGET, NodeKind::Target),
            (super::RSTX_NODE_FOOTNOTE, NodeKind::Footnote),
            (super::RSTX_NODE_CITATION, NodeKind::Citation),
            (super::RSTX_NODE_LABEL, NodeKind::Label),
            (super::RSTX_NODE_FIGURE, NodeKind::Figure),
            (super::RSTX_NODE_CAPTION, NodeKind::Caption),
            (super::RSTX_NODE_LEGEND, NodeKind::Legend),
            (super::RSTX_NODE_TABLE, NodeKind::Table),
            (super::RSTX_NODE_TGROUP, NodeKind::Tgroup),
            (super::RSTX_NODE_COLSPEC, NodeKind::Colspec),
            (super::RSTX_NODE_THEAD, NodeKind::Thead),
            (super::RSTX_NODE_TBODY, NodeKind::Tbody),
            (super::RSTX_NODE_ROW, NodeKind::Row),
            (super::RSTX_NODE_ENTRY, NodeKind::Entry),
            (super::RSTX_NODE_SYSTEM_MESSAGE, NodeKind::SystemMessage),
            (super::RSTX_NODE_PENDING, NodeKind::Pending),
            (super::RSTX_NODE_RAW, NodeKind::Raw),
            (super::RSTX_NODE_META, NodeKind::Meta),
            (super::RSTX_NODE_EMPHASIS, NodeKind::Emphasis),
            (super::RSTX_NODE_STRONG, NodeKind::Strong),
            (super::RSTX_NODE_LITERAL, NodeKind::Literal),
            (super::RSTX_NODE_REFERENCE, NodeKind::Reference),
            (
                super::RSTX_NODE_FOOTNOTE_REFERENCE,
                NodeKind::FootnoteReference,
            ),
            (
                super::RSTX_NODE_CITATION_REFERENCE,
                NodeKind::CitationReference,
            ),
            (
                super::RSTX_NODE_SUBSTITUTION_REFERENCE,
                NodeKind::SubstitutionReference,
            ),
            (super::RSTX_NODE_TITLE_REFERENCE, NodeKind::TitleReference),
            (super::RSTX_NODE_ABBREVIATION, NodeKind::Abbreviation),
            (super::RSTX_NODE_ACRONYM, NodeKind::Acronym),
            (super::RSTX_NODE_SUPERSCRIPT, NodeKind::Superscript),
            (super::RSTX_NODE_SUBSCRIPT, NodeKind::Subscript),
            (super::RSTX_NODE_MATH, NodeKind::Math),
            (super::RSTX_NODE_IMAGE, NodeKind::Image),
            (super::RSTX_NODE_INLINE, NodeKind::Inline),
            (super::RSTX_NODE_PROBLEMATIC, NodeKind::Problematic),
            (super::RSTX_NODE_GENERATED, NodeKind::Generated),
            (super::RSTX_NODE_GENERIC, NodeKind::Generic),
            (super::RSTX_NODE_VERSIONMODIFIED, NodeKind::VersionModified),
            (super::RSTX_NODE_SEEALSO, NodeKind::Seealso),
            (super::RSTX_NODE_CENTERED, NodeKind::Centered),
            (super::RSTX_NODE_HIGHLIGHTLANG, NodeKind::Highlightlang),
            (super::RSTX_NODE_LITERAL_EMPHASIS, NodeKind::LiteralEmphasis),
            (super::RSTX_NODE_LITERAL_STRONG, NodeKind::LiteralStrong),
            (super::RSTX_NODE_MANPAGE, NodeKind::Manpage),
            (super::RSTX_NODE_PENDING_XREF, NodeKind::PendingXref),
            (super::RSTX_NODE_GLOSSARY, NodeKind::Glossary),
            (super::RSTX_NODE_INDEX, NodeKind::Index),
            (super::RSTX_NODE_HLIST, NodeKind::Hlist),
            (super::RSTX_NODE_HLISTCOL, NodeKind::Hlistcol),
            (super::RSTX_NODE_ACKS, NodeKind::Acks),
            (super::RSTX_NODE_TABULAR_COL_SPEC, NodeKind::TabularColSpec),
            (super::RSTX_NODE_ONLY, NodeKind::Only),
            (
                super::RSTX_NODE_DOWNLOAD_REFERENCE,
                NodeKind::DownloadReference,
            ),
            (super::RSTX_NODE_DESC, NodeKind::Desc),
            (super::RSTX_NODE_DESC_SIGNATURE, NodeKind::DescSignature),
            (super::RSTX_NODE_DESC_CONTENT, NodeKind::DescContent),
            (super::RSTX_NODE_TOCTREE, NodeKind::Toctree),
            (
                super::RSTX_NODE_COMPACT_PARAGRAPH,
                NodeKind::CompactParagraph,
            ),
            (super::RSTX_NODE_PRODUCTIONLIST, NodeKind::Productionlist),
            (super::RSTX_NODE_PRODUCTION, NodeKind::Production),
            (super::RSTX_NODE_DESC_NAME, NodeKind::DescName),
            (super::RSTX_NODE_DESC_ADDNAME, NodeKind::DescAddname),
            (super::RSTX_NODE_DESC_ANNOTATION, NodeKind::DescAnnotation),
            (super::RSTX_NODE_DESC_INLINE, NodeKind::DescInline),
            (
                super::RSTX_NODE_DESC_PARAMETERLIST,
                NodeKind::DescParameterlist,
            ),
            (super::RSTX_NODE_DESC_PARAMETER, NodeKind::DescParameter),
            (super::RSTX_NODE_DESC_OPTIONAL, NodeKind::DescOptional),
            (super::RSTX_NODE_DESC_RETURNS, NodeKind::DescReturns),
            (
                super::RSTX_NODE_DESC_TYPE_PARAMETER_LIST,
                NodeKind::DescTypeParameterList,
            ),
            (
                super::RSTX_NODE_DESC_TYPE_PARAMETER,
                NodeKind::DescTypeParameter,
            ),
            (super::RSTX_NODE_DESC_SIG_SPACE, NodeKind::DescSigSpace),
            (super::RSTX_NODE_DESC_SIG_NAME, NodeKind::DescSigName),
            (
                super::RSTX_NODE_DESC_SIG_OPERATOR,
                NodeKind::DescSigOperator,
            ),
            (
                super::RSTX_NODE_DESC_SIG_PUNCTUATION,
                NodeKind::DescSigPunctuation,
            ),
            (super::RSTX_NODE_DESC_SIG_KEYWORD, NodeKind::DescSigKeyword),
            (
                super::RSTX_NODE_DESC_SIG_KEYWORD_TYPE,
                NodeKind::DescSigKeywordType,
            ),
            (
                super::RSTX_NODE_DESC_SIG_LITERAL_NUMBER,
                NodeKind::DescSigLiteralNumber,
            ),
            (
                super::RSTX_NODE_DESC_SIG_LITERAL_STRING,
                NodeKind::DescSigLiteralString,
            ),
            (
                super::RSTX_NODE_DESC_SIG_LITERAL_CHAR,
                NodeKind::DescSigLiteralChar,
            ),
        ];
        assert_eq!(constants.len(), NodeKind::ALL.len());
        for (constant, kind) in constants {
            assert_eq!(constant, i32::from(kind as u16), "{kind:?}");
        }
    }
}
