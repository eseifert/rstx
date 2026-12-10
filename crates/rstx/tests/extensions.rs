// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directives the host registers.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use rstx::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, FinishContext,
    OptionKind, OptionValue, Role, RoleContext, RoleError, TransformContext,
};
use rstx::{AttrValue, Extensions, Level, NodeId, NodeKind, ParseOptions};

/// The pseudo-XML of `src` parsed with `extensions`, without transforms.
fn tree(src: &str, extensions: &Extensions) -> String {
    let mut opts = ParseOptions::default();
    opts.apply_transforms = false;
    let mut host = rstx::Host::default();
    host.extensions = Some(extensions);
    let doc = rstx::parse_with(src, &opts, &host).unwrap();
    rstx::pseudoxml::to_string(&doc)
}

/// `.. box:: TITLE`: a container with the title as a paragraph and the
/// content parsed into it.
struct Box_;

impl Directive for Box_ {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(0, 1)
            .final_argument_whitespace(true)
            .option("class", OptionKind::Class)
            .option("name", OptionKind::Unchanged)
            .option("kind", OptionKind::Choice(vec!["a".into(), "b".into()]))
            .option("level", OptionKind::NonnegativeInt)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let node = cx.new_element(NodeKind::Container).unwrap();
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(node, &class);
            }
        }
        if let Some(OptionValue::Str(kind)) = cx.option("kind") {
            let kind = kind.clone();
            cx.set_attr(node, "kind", AttrValue::Str(kind));
        }
        if let Some(OptionValue::Int(level)) = cx.option("level") {
            let level = *level;
            cx.set_attr(node, "level", AttrValue::Int(level));
        }
        cx.add_name(node);
        let mut nodes = vec![node];
        if let Some(title) = cx.arguments().first().cloned() {
            let paragraph = cx.append_element(node, NodeKind::Paragraph).unwrap();
            nodes.extend(cx.parse_inline(paragraph, &title));
        }
        cx.parse_content(node);
        Ok(nodes)
    }
}

fn boxes() -> Extensions {
    let mut extensions = Extensions::new();
    extensions.add_directive("Box", Box_);
    extensions
}

#[test]
fn runs_with_arguments_options_and_content() {
    let src = "\
.. box:: A *title*
   :class: One two
   :kind: B
   :level: 3
   :name: the box

   Content with **markup**.

   - an item
";
    assert_eq!(
        tree(src, &boxes()),
        "\
<document source=\"<string>\">
    <container classes=\"one two\" ids=\"the-box\" kind=\"b\" level=\"3\" names=\"the\\ box\">
        <paragraph>
            A \n            <emphasis>
                title
        <paragraph>
            Content with \n            <strong>
                markup
            .
        <bullet_list bullet=\"-\">
            <list_item>
                <paragraph>
                    an item
"
    );
}

#[test]
fn is_found_in_any_case() {
    let out = tree(".. BOX::\n\n   Text\n", &boxes());
    assert!(out.contains("<container>\n        <paragraph>\n            Text"));
}

#[test]
fn reports_malformed_blocks() {
    let out = tree(".. box::\n   :colour: red\n", &boxes());
    assert!(out.contains("Error in \"box\" directive:"));
    assert!(out.contains("unknown option: \"colour\"."));
    let out = tree(".. box::\n   :kind: c\n", &boxes());
    assert!(out.contains("invalid option value: (option: \"kind\"; value: 'c')"));
    assert!(out.contains("\"c\" unknown; choose from \"a\", or \"b\""));
    let out = tree(".. box::\n   :level: -1\n", &boxes());
    assert!(out.contains("negative value; must be positive or zero"));
}

#[test]
fn reports_inline_markup_problems() {
    let out = tree(".. box:: *open\n", &boxes());
    assert!(out.contains("Inline emphasis start-string without end-string."));
    assert!(out.contains("<problematic"));
}

/// A directive that fails, or replaces `note`.
struct Failing;

impl Directive for Failing {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        if cx.content().is_empty() {
            return Err(DirectiveError::warning("Nothing to say."));
        }
        let message = cx.system_message(Level::Info, "Said something.");
        Ok(message.into_iter().collect())
    }
}

#[test]
fn errors_become_system_messages() {
    let mut extensions = Extensions::new();
    extensions.add_directive("note", Failing);
    let out = tree(".. note::\n", &extensions);
    assert_eq!(
        out,
        "\
<document source=\"<string>\">
    <system_message level=\"2\" line=\"1\" source=\"<string>\" type=\"WARNING\">
        <paragraph>
            Nothing to say.
        <literal_block xml:space=\"preserve\">
            .. note::
"
    );
    // The registered directive replaces the standard one.
    let out = tree(".. note:: Hi\n", &extensions);
    assert!(out.contains("Said something."));
    assert!(!out.contains("<note>"));
}

/// A directive that tries to build trees it may not.
struct Rogue;

impl Directive for Rogue {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let root = cx.document().root();
        let a = cx.new_element(NodeKind::Container).unwrap();
        let b = cx.append_element(a, NodeKind::Container).unwrap();
        // No cycles, no nodes of the document, no second parent.
        assert!(!cx.append_child(b, a));
        assert!(!cx.append_child(root, a));
        assert!(!cx.append_child(a, root));
        assert!(!cx.append_child(a, b));
        assert!(cx.new_element(NodeKind::Document).is_none());
        assert!(cx.new_element(NodeKind::Text).is_none());
        let text = cx.append_text(b, "text").unwrap();
        assert!(cx.append_text(text, "more").is_none());
        // No deeper than the nesting depth limit.
        let mut deepest = b;
        while let Some(next) = cx.append_element(deepest, NodeKind::Container) {
            deepest = next;
        }
        let depth = std::iter::successors(Some(deepest), |&id| {
            cx.document().get(id).and_then(rstx::Node::parent)
        })
        .count();
        assert_eq!(depth, 128);
        cx.parse_content(root);
        // Nodes of the document and attached nodes are not used.
        Ok(vec![root, b, a, a])
    }
}

#[test]
fn cannot_break_the_tree() {
    let mut extensions = Extensions::new();
    extensions.add_directive("rogue", Rogue);
    let out = tree(
        "Before.\n\n.. rogue::\n\n   Content.\n\nAfter.\n",
        &extensions,
    );
    assert_eq!(out.matches("<container>").count(), 128);
    assert_eq!(out.matches("Content.").count(), 0);
    assert!(out.contains("text"));
    assert!(out.find("Before.") < out.find("<container>"));
    assert!(out.find("<container>") < out.find("After."));
}

/// `:keys:`: a `literal` for each key of `Ctrl+X`; an error for `?`.
struct Keys;

impl Role for Keys {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let text = cx.text().to_owned();
        if text == "?" {
            return Err(RoleError::error(format!("No keys in {}.", cx.raw_text())));
        }
        let outer = cx.new_element(NodeKind::Inline).unwrap();
        cx.add_class(outer, "keys");
        for class in cx.classes().unwrap_or_default().to_vec() {
            cx.add_class(outer, &class);
        }
        for (i, key) in text.split('+').enumerate() {
            if i > 0 {
                cx.append_text(outer, "+");
            }
            let literal = cx.append_element(outer, NodeKind::Literal).unwrap();
            cx.append_text(literal, key);
        }
        if cx.source_text().contains('\\') {
            cx.system_message(Level::Info, "Escapes in keys.");
        }
        Ok(vec![outer])
    }
}

fn keys() -> Extensions {
    let mut extensions = Extensions::new();
    extensions.add_role("Keys", Keys);
    extensions
}

#[test]
fn roles_make_inline_nodes() {
    assert_eq!(
        tree("Press :keys:`Ctrl+X`.\n", &keys()),
        "\
<document source=\"<string>\">
    <paragraph>
        Press \n        <inline classes=\"keys\">
            <literal>
                Ctrl
            +
            <literal>
                X
        .
"
    );
}

#[test]
fn roles_get_unescaped_text_and_report_problems() {
    let out = tree("A :KEYS:`\\*` and `Alt`:keys:\n", &keys());
    assert!(out.contains("<literal>\n                *\n"));
    assert!(out.contains("<literal>\n                Alt\n"));
    // The message follows the paragraph.
    let paragraph_end = out.find("Alt").unwrap();
    assert!(out.find("Escapes in keys.").unwrap() > paragraph_end);
    let out = tree("No :keys:`?` keys.\n", &keys());
    assert!(out.contains("<problematic"));
    assert!(out.contains("No keys in :keys:`?`."));
}

/// `:tagged:`: a literal with the `tag` and `level` that a role based on
/// it was given.
struct Tagged;

impl Role for Tagged {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let node = cx.new_element(NodeKind::Literal).unwrap();
        if let Some(OptionValue::Str(tag)) = cx.option("tag") {
            let tag = tag.clone();
            cx.set_attr(node, "tag", AttrValue::Str(tag));
        }
        if let Some(OptionValue::Int(level)) = cx.option("level") {
            let level = *level;
            cx.set_attr(node, "level", AttrValue::Int(level));
        }
        let text = cx.text().to_owned();
        cx.append_text(node, &text);
        Ok(vec![node])
    }

    fn options(&self) -> &[(&str, OptionKind)] {
        &[("tag", OptionKind::Unchanged), ("level", OptionKind::Int)]
    }
}

#[test]
fn roles_based_on_host_roles_take_their_options() {
    let mut extensions = Extensions::new();
    extensions.add_role("tagged", Tagged);
    extensions.add_role("keys", Keys);
    let src = "\
.. role:: a(tagged)
   :tag: x
   :level: 2

.. role:: b(a)
   :tag: y

:a:`1` :b:`2` :tagged:`3`
";
    let out = tree(src, &extensions);
    assert!(out.contains("<literal level=\"2\" tag=\"x\">"), "{out}");
    // A role based on a custom role keeps its options, unless it gives
    // them again.
    assert!(out.contains("<literal level=\"2\" tag=\"y\">"), "{out}");
    assert!(out.contains("<literal>\n            3\n"), "{out}");
    // Invalid values and options the role does not name are errors.
    let out = tree(".. role:: c(tagged)\n   :level: two\n", &extensions);
    assert!(
        out.contains("invalid option value: (option: \"level\"; value: 'two')"),
        "{out}"
    );
    let out = tree(".. role:: d(keys)\n   :tag: x\n", &extensions);
    assert!(out.contains("unknown option: \"tag\""), "{out}");
}

#[test]
fn roles_can_be_based_on_and_be_the_default() {
    let src = "\
.. role:: shortcut(keys)
   :class: special

.. default-role:: keys

:shortcut:`A` `B`
";
    let out = tree(src, &keys());
    assert!(out.contains("<inline classes=\"keys special\">"));
    assert!(out.contains("<literal>\n                B\n"));
    // The standard roles are still there.
    assert!(tree(":emphasis:`x`\n", &keys()).contains("<emphasis>"));
}

/// `.. defs::`: a definition list of terms (unindented lines) and their
/// definitions (the indented lines after them), as Sphinx's `glossary`.
struct Defs;

impl Directive for Defs {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let list = cx.new_element(NodeKind::DefinitionList).unwrap();
        let lines = cx.content().to_vec();
        let mut i = 0;
        while i < lines.len() {
            if lines[i].trim().is_empty() {
                i += 1;
                continue;
            }
            let item = cx
                .append_element(list, NodeKind::DefinitionListItem)
                .unwrap();
            let term = cx.append_element(item, NodeKind::Term).unwrap();
            cx.append_text(term, &lines[i]);
            let start = i + 1;
            let mut end = start;
            while lines
                .get(end)
                .is_some_and(|l| l.is_empty() || l.starts_with(' '))
            {
                end += 1;
            }
            let dedent = lines
                .get(start)
                .map_or(0, |l| l.len() - l.trim_start().len());
            let definition = cx.append_element(item, NodeKind::Definition).unwrap();
            cx.parse_lines(definition, start..end, dedent);
            i = end;
        }
        Ok(vec![list])
    }
}

#[test]
fn directives_can_parse_parts_of_their_content() {
    let mut extensions = Extensions::new();
    extensions.add_directive("defs", Defs);
    let src = "\
.. defs::

   one
      Definition *one*.

      More.
   two
      Definition two.

After.
";
    assert_eq!(
        tree(src, &extensions),
        "\
<document source=\"<string>\">
    <definition_list>
        <definition_list_item>
            <term>
                one
            <definition>
                <paragraph>
                    Definition \n                    <emphasis>
                        one
                    .
                <paragraph>
                    More.
        <definition_list_item>
            <term>
                two
            <definition>
                <paragraph>
                    Definition two.
    <paragraph>
        After.
"
    );
    // Messages have the lines of the definitions.
    let doc = rstx::parse_with(
        ".. defs::\n\n   one\n      *open\n",
        &ParseOptions::default(),
        &{
            let mut host = rstx::Host::default();
            host.extensions = Some(&extensions);
            host
        },
    )
    .unwrap();
    let lines: Vec<_> = doc.diagnostics().iter().map(|d| d.line).collect();
    assert_eq!(lines, vec![Some(4)]);
}

/// Wraps paragraphs that start with `TODO` in a container, with a warning.
struct Todos;

impl DocumentTransform for Todos {
    fn priority(&self) -> u32 {
        500
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let todos: Vec<NodeId> = doc
            .children(doc.root())
            .filter(|&id| {
                let node = doc.get(id).unwrap();
                node.kind() == NodeKind::Paragraph
                    && doc
                        .children(id)
                        .next()
                        .and_then(|t| doc.get(t).unwrap().text())
                        .is_some_and(|t| t.starts_with("TODO"))
            })
            .collect();
        for paragraph in todos {
            let span = cx.document().get(paragraph).unwrap().span();
            let container = cx.new_element(NodeKind::Container, span).unwrap();
            cx.add_class(container, "todo");
            cx.replace(paragraph, &[container]);
            assert!(cx.append_child(container, paragraph));
            cx.system_message(Level::Warning, "Something to do.", paragraph);
            // The tree stays a tree.
            let root = cx.document().root();
            assert!(!cx.append_child(container, root));
            assert!(!cx.append_child(paragraph, container));
            assert!(!cx.insert_before(paragraph, container));
        }
    }
}

#[test]
fn transforms_change_the_document() {
    let mut extensions = Extensions::new();
    extensions.add_transform(Todos);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let src = "Title\n=====\n\nTODO: write.\n\nDone.\n";
    let doc = rstx::parse_with(src, &ParseOptions::default(), &host).unwrap();
    assert_eq!(
        rstx::pseudoxml::to_string(&doc),
        "\
<document ids=\"title\" names=\"title\" source=\"<string>\" title=\"Title\">
    <title>
        Title
    <container classes=\"todo\">
        <paragraph>
            TODO: write.
    <paragraph>
        Done.
    <section classes=\"system-messages\">
        <title>
            Docutils System Messages
        <system_message level=\"2\" line=\"4\" source=\"<string>\" type=\"WARNING\">
            <paragraph>
                Something to do.
"
    );
    assert_eq!(doc.diagnostics().len(), 1);
    // Without transforms, host transforms do not run either.
    let mut opts = ParseOptions::default();
    opts.apply_transforms = false;
    let doc = rstx::parse_with(src, &opts, &host).unwrap();
    assert!(!rstx::pseudoxml::to_string(&doc).contains("todo"));
}

#[test]
fn registries_combine() {
    let mut combined = boxes();
    combined.extend(&keys());
    let mut later = Extensions::new();
    later.add_directive("box", Failing);
    combined.extend(&later);
    let out = tree(".. box:: x\n\n:keys:`A`\n", &combined);
    assert!(out.contains("Said something."));
    assert!(out.contains("<inline classes=\"keys\">"));
}

#[test]
fn host_extensions_come_before_the_sphinx_subset() {
    let mut opts = ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    let extensions = boxes();
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let doc = rstx::parse_with(".. box::\n\n   Text\n", &opts, &host).unwrap();
    assert!(rstx::pseudoxml::to_string(&doc).contains("<container>"));
}

/// `.. added::`: the content, with `Added:` in front of its first
/// paragraph, as Sphinx's `versionadded`.
struct Added;

impl Directive for Added {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new().content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let node = cx.new_element(NodeKind::Container).unwrap();
        cx.parse_content(node);
        cx.then(move |fx: &mut FinishContext<'_>| {
            let doc = fx.document();
            let first = doc
                .children(node)
                .next()
                .filter(|&p| doc.get(p).unwrap().kind() == NodeKind::Paragraph);
            let label = fx.new_element(NodeKind::Inline).unwrap();
            let text = fx.new_text("Added: ").unwrap();
            fx.append_child(label, text);
            if let Some(start) = first.and_then(|p| fx.document().children(p).next()) {
                assert!(fx.insert_before(start, label));
            } else {
                let paragraph = fx.new_element(NodeKind::Paragraph).unwrap();
                fx.append_child(paragraph, label);
                fx.append_child(node, paragraph);
            }
        });
        Ok(vec![node])
    }
}

#[test]
fn directives_can_change_their_parsed_content() {
    let mut extensions = Extensions::new();
    extensions.add_directive("added", Added);
    let out = tree(".. added::\n\n   Some *text*.\n\n   More.\n", &extensions);
    assert_eq!(
        out,
        "\
<document source=\"<string>\">
    <container>
        <paragraph>
            <inline>
                Added: \n            Some \n            <emphasis>
                text
            .
        <paragraph>
            More.
"
    );
    let out = tree(".. added::\n", &extensions);
    assert!(out.contains("<container>\n        <paragraph>\n            <inline>\n"));
}

/// Counts the uses of `:count:` in the document.
#[derive(Default)]
struct Count(usize);

/// `:count:`: the number of the use.
struct Counter;

impl Role for Counter {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let n = cx.with_data(|count: &mut Count| {
            count.0 += 1;
            count.0
        });
        Ok(cx.new_text(&n.to_string()).into_iter().collect())
    }
}

/// Gives the paragraphs ids and reports the count.
struct Ids;

impl DocumentTransform for Ids {
    fn priority(&self) -> u32 {
        210
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let paragraphs: Vec<NodeId> = doc.children(doc.root()).collect();
        for paragraph in paragraphs {
            assert!(cx.set_id(paragraph).is_some());
        }
        let count = cx.with_data(|count: &mut Count| count.0);
        let root = cx.document().root();
        cx.set_attr(root, "count", AttrValue::Int(i64::try_from(count).unwrap()));
    }
}

#[test]
fn extensions_keep_data_and_set_ids() {
    let mut extensions = Extensions::new();
    extensions.add_role("count", Counter);
    extensions.add_transform(Ids);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let mut opts = ParseOptions::default();
    "id".clone_into(&mut opts.auto_id_prefix);
    let src = ":count:`a` :count:`b`\n\n:count:`c`\n";
    let doc = rstx::parse_with(src, &opts, &host).unwrap();
    assert_eq!(
        rstx::pseudoxml::to_string(&doc),
        "\
<document count=\"3\" source=\"<string>\">
    <paragraph ids=\"id1\">
        1
         \n        2
    <paragraph ids=\"id2\">
        3
"
    );
    // Each document starts afresh.
    let doc = rstx::parse_with(src, &opts, &host).unwrap();
    assert!(rstx::pseudoxml::to_string(&doc).contains("count=\"3\""));
}

/// `.. log::`: a diagnostic without a node, and integer options.
struct Log;

impl Directive for Log {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .option("columns", OptionKind::PositiveInt)
            .option("dedent", OptionKind::OptionalNonnegativeInt)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let columns = format!("{:?}", cx.option("columns"));
        let dedent = format!("{:?}", cx.option("dedent"));
        cx.diagnostic(Level::Warning, &format!("{columns} {dedent}"));
        Ok(Vec::new())
    }
}

#[test]
fn directives_log_diagnostics_and_take_integers() {
    let mut extensions = Extensions::new();
    extensions.add_directive("log", Log);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let parse = |src: &str| rstx::parse_with(src, &ParseOptions::default(), &host).unwrap();
    let doc = parse("Text.\n\n.. log::\n   :columns: 3\n   :dedent:\n");
    assert_eq!(
        rstx::pseudoxml::to_string(&doc)
            .matches("system_message")
            .count(),
        0
    );
    let diagnostics = doc.diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].message, "Some(Int(3)) Some(None)");
    assert_eq!(diagnostics[0].line, Some(3));
    let out = rstx::pseudoxml::to_string(&parse(".. log::\n   :columns: 0\n"));
    assert!(out.contains("negative or zero value; must be positive"));
    let out = rstx::pseudoxml::to_string(&parse(".. log::\n   :dedent: -1\n"));
    assert!(out.contains("negative value; must be positive or zero"));
}

/// A fallback: the name, arguments and options of unknown directives.
struct Unknown;

impl Directive for Unknown {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(0, 1)
            .final_argument_whitespace(true)
            .any_options(true)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let node = cx.new_element(NodeKind::Generic).unwrap();
        let name = cx.name().to_owned();
        cx.set_attr(node, "directive", AttrValue::Str(name));
        let arguments = cx.arguments().join("|");
        cx.set_attr(node, "arguments", AttrValue::Str(arguments));
        let options: Vec<String> = cx.options().map(|(n, v)| format!("{n}={v:?}")).collect();
        cx.set_attr(node, "options", AttrValue::List(options));
        cx.append_text(node, &cx.content().join("\n"));
        Ok(vec![node])
    }
}

#[test]
fn a_fallback_takes_unknown_directives() {
    let mut extensions = Extensions::new();
    extensions.set_fallback_directive(Unknown);
    let out = tree(
        ".. Mermaid:: graph TD\n   :Caption: A *graph*\n   :zoom:\n\n   A --> B\n\n.. note:: Known.\n",
        &extensions,
    );
    assert!(out.contains(
        "<generic arguments=\"graph TD\" directive=\"Mermaid\" options=\"caption=Str(\"A\\ *graph*\") zoom=Str(\"\")\">\n        A --> B\n"
    ));
    assert!(out.contains("<note>"));
    // Combined registries keep the fallback.
    let mut combined = keys();
    combined.extend(&extensions);
    assert!(tree(".. x::\n", &combined).contains("<generic"));
}

#[test]
fn documents_list_their_target_names() {
    let doc = rstx::parse(
        ".. _a:\n\nB\n=\n\nText.\n\nC\n=\n\nC\n=\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let names: Vec<(&str, bool, Option<&str>)> = doc
        .target_names()
        .iter()
        .map(|n| (n.name, n.explicit, n.id))
        .collect();
    assert_eq!(
        names,
        [
            ("a", true, Some("a")),
            ("b", false, Some("b")),
            ("c", false, None)
        ]
    );
    let section = doc.element_with_id("a").unwrap();
    assert_eq!(doc.get(section).unwrap().kind(), NodeKind::Section);
    assert_eq!(doc.element_with_id("nothing"), None);
}

/// Resolves `std:ref` to `other` only.
struct Labels;

impl rstx::XrefResolver for Labels {
    fn resolve(&self, request: &rstx::XrefRequest<'_>) -> Option<rstx::Xref> {
        (request.domain == "std" && request.kind == "ref" && request.target == "other")
            .then(|| rstx::Xref::with_title("other.html#other", "Other"))
    }
}

/// Puts what the host resolves `other` and `missing` to on the document.
struct AskHost;

impl DocumentTransform for AskHost {
    fn priority(&self) -> u32 {
        900
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        for target in ["other", "missing"] {
            let xref = cx.resolve_xref(&rstx::XrefRequest::new("std", "ref", target));
            let root = cx.document().root();
            cx.set_attr(root, target, AttrValue::Str(format!("{xref:?}")));
        }
    }
}

#[test]
fn transforms_ask_the_host_for_cross_references() {
    let mut extensions = Extensions::new();
    extensions.add_transform(AskHost);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    host.xrefs = Some(&Labels);
    let doc = rstx::parse_with("Text.\n", &ParseOptions::default(), &host).unwrap();
    let root = doc.get(doc.root()).unwrap();
    assert_eq!(
        root.attr("other"),
        Some(&AttrValue::Str(
            "Some(Xref { uri: \"other.html#other\", title: Some(\"Other\") })".to_owned()
        ))
    );
    assert_eq!(
        root.attr("missing"),
        Some(&AttrValue::Str("None".to_owned()))
    );
}

/// A fallback for unknown roles: the role's name and text in a literal.
struct UnknownRole;

impl Role for UnknownRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let node = cx.new_element(NodeKind::Literal).unwrap();
        let text = format!("{}={}", cx.name(), cx.text());
        cx.append_text(node, &text);
        Ok(vec![node])
    }
}

#[test]
fn a_fallback_takes_unknown_roles() {
    let mut extensions = Extensions::new();
    extensions.set_fallback_role(UnknownRole);
    let out = tree(":Issue:`12` and :emphasis:`known`\n", &extensions);
    assert!(out.contains("<literal>\n            Issue=12\n"), "{out}");
    assert!(out.contains("<emphasis>"));
    assert!(!out.contains("Unknown interpreted text role"));
}

/// `.. show:: PATH`: a literal block with the file's text, or a paragraph
/// with the error.
struct Show;

impl Directive for Show {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .option("encoding", OptionKind::Encoding)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let path = cx.arguments()[0].clone();
        let encoding = match cx.option("encoding") {
            Some(OptionValue::Str(encoding)) => encoding.clone(),
            _ => "utf-8".to_owned(),
        };
        let (kind, text) = match cx.read_file(&path, &encoding) {
            Ok(text) => (NodeKind::LiteralBlock, text),
            Err(error) => (
                NodeKind::Paragraph,
                format!("{}: {error}", cx.file_path(&path)),
            ),
        };
        let node = cx.new_element(kind).unwrap();
        cx.append_text(node, &text);
        Ok(vec![node])
    }
}

/// Files in memory.
struct Files;

impl rstx::FileResolver for Files {
    fn read(&self, request: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        match request.path {
            "dir/code.py" => Ok(b"print(1)\n".to_vec()),
            "dir/latin.txt" => Ok(b"caf\xe9\n".to_vec()),
            _ => Err(rstx::FileError::NotFound),
        }
    }
}

#[test]
fn directives_read_files_through_the_host() {
    let mut extensions = Extensions::new();
    extensions.add_directive("show", Show);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    host.files = Some(&Files);
    let src = ".. show:: code.py\n\n.. show:: latin.txt\n   :encoding: latin-1\n\n.. show:: latin.txt\n\n.. show:: none.txt\n\n.. show:: x\n   :encoding: nope\n";
    let mut opts = ParseOptions::default();
    opts.source_name = "dir/doc.rst".into();
    // Off by default.
    let out = rstx::pseudoxml::to_string(&rstx::parse_with(src, &opts, &host).unwrap());
    assert!(
        out.contains("dir/code.py: file insertion disabled"),
        "{out}"
    );
    opts.file_insertion_enabled = true;
    let out = rstx::pseudoxml::to_string(&rstx::parse_with(src, &opts, &host).unwrap());
    assert!(out.contains("<literal_block>\n        print(1)"), "{out}");
    assert!(out.contains("café"), "{out}");
    assert!(
        out.contains("'utf-8' codec can't decode byte 0xe9"),
        "{out}"
    );
    assert!(
        out.contains("dir/none.txt: no such file or directory"),
        "{out}"
    );
    assert!(out.contains("unknown encoding: \"nope\""), "{out}");
}

#[test]
fn aliases_name_standard_directives() {
    let mut extensions = Extensions::new();
    extensions.add_directive_alias("Rst-Class", "class");
    extensions.add_directive_alias("broken", "no-such-directive");
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let src = ".. rst-class:: special\n\nText.\n\n.. RST-CLASS::\n\n.. broken::\n";
    let doc = rstx::parse_with(src, &ParseOptions::default(), &host).unwrap();
    let out = rstx::pseudoxml::to_string(&doc);
    assert!(out.contains("<paragraph classes=\"special\">"), "{out}");
    // Errors name the directive as written.
    assert!(out.contains("Error in \"RST-CLASS\" directive"), "{out}");
    // An alias of no standard directive is not one.
    assert!(out.contains("Unknown directive type \"broken\""), "{out}");
}

/// `.. nothing::`: an element with an attribute without a value.
struct Nothing;

impl Directive for Nothing {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let node = cx.new_element(NodeKind::Container).unwrap();
        cx.set_attr(node, "label", AttrValue::None);
        Ok(vec![node])
    }
}

#[test]
fn attributes_can_have_no_value() {
    let mut extensions = Extensions::new();
    extensions.add_directive("nothing", Nothing);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let doc = rstx::parse_with(".. nothing::\n", &ParseOptions::default(), &host).unwrap();
    // As docutils writes Python's `None`.
    assert!(rstx::pseudoxml::to_string(&doc).contains("<container label=\"True\">"));
    assert!(rstx::json::to_string(&doc).contains("\"label\":null"));
}

/// Moves the ids and names of each image to its parent.
struct Lift;

impl DocumentTransform for Lift {
    fn priority(&self) -> u32 {
        100
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut images = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let node = doc.get(id).unwrap();
            if node.kind() == NodeKind::Image {
                images.push((id, node.parent().unwrap()));
            }
            stack.extend(doc.children(id));
        }
        for (image, parent) in images {
            cx.move_ids(image, parent);
        }
    }
}

#[test]
fn transforms_move_ids() {
    let mut extensions = Extensions::new();
    extensions.add_transform(Lift);
    let mut host = rstx::Host::default();
    host.extensions = Some(&extensions);
    let src = ".. figure:: a.png\n   :name: pic\n\n   Caption.\n\nSee pic_.\n";
    let doc = rstx::parse_with(src, &ParseOptions::default(), &host).unwrap();
    let tree = rstx::pseudoxml::to_string(&doc);
    assert!(
        tree.contains("<figure ids=\"pic\" names=\"pic\">\n        <image uri=\"a.png\">"),
        "{tree}"
    );
    assert!(
        tree.contains("<reference name=\"pic\" refid=\"pic\">"),
        "{tree}"
    );
    let owner = doc.element_with_id("pic").and_then(|id| doc.get(id));
    assert_eq!(owner.map(rstx::Node::kind), Some(NodeKind::Figure));
}
