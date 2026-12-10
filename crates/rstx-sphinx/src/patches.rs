// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The docutils directives and roles that Sphinx replaces
//! (`directives/patches.py`, `roles.py`): `math` with equation labels and
//! numbers (and the math domain's references to them, `domains/math.py`),
//! `rubric` with a heading level, `code` as a code block, the `code` role,
//! and `figure`, which takes the name docutils gives its image.

use rstx_core::hash::HashMap;

use rstx_core::__private::make_id;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, Extensions,
    OptionKind, OptionValue, Role, RoleContext, RoleError, TransformContext,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

/// Registers the directives, the role and the transform.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("math", Math);
    extensions.add_directive("rubric", Rubric);
    extensions.add_directive("code", Code);
    extensions.add_role("code", CodeRole);
    extensions.add_transform(FigureNames);
}

/// The equations of the document with labels (the math domain's
/// `equations`).
#[derive(Default)]
pub(crate) struct Equations {
    /// The numbers of the equations, by label.
    pub(crate) numbers: HashMap<String, i64>,
    /// The number of the last equation noted (`new_serialno('eqno')`).
    last: i64,
}

/// The id of the target of the equation `label`.
pub(crate) fn equation_id(label: &str) -> String {
    make_id(&format!("equation-{label}"))
}

/// Sphinx's `MathDirective`: a `math_block` of the whole content (and
/// argument), numbered if it has a label, with a target before it.
struct Math;

impl Directive for Math {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(0, 1)
            .final_argument_whitespace(true)
            .option("label", OptionKind::Unchanged)
            .option("name", OptionKind::Unchanged)
            .option("class", OptionKind::Class)
            .option("no-wrap", OptionKind::Flag)
            .option("nowrap", OptionKind::Flag)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let mut latex = cx.content().join("\n");
        if let Some(argument) = cx.arguments().first().filter(|a| !a.is_empty()) {
            latex = format!("{argument}\n\n{latex}");
        }
        let label = ["label", "name"]
            .iter()
            .find_map(|name| match cx.option(name) {
                Some(OptionValue::Str(label)) => Some(label.clone()),
                _ => None,
            });
        let no_wrap = cx.option("no-wrap").is_some() || cx.option("nowrap").is_some();
        let Some(node) = cx.new_element(NodeKind::MathBlock) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "xml:space", AttrValue::Str("preserve".to_owned()));
        cx.append_text(node, &latex);
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(node, &class);
            }
        }
        let label_value = label.clone().map_or(AttrValue::None, AttrValue::Str);
        cx.set_attr(node, "label", label_value);
        cx.set_attr(node, "number", AttrValue::None);
        cx.set_attr(node, "no-wrap", AttrValue::Bool(no_wrap));
        cx.set_attr(node, "nowrap", AttrValue::Bool(no_wrap));
        cx.add_name(node);
        // `add_target`; Sphinx numbers all equations only with its
        // `math_number_all` setting, off by default.
        let Some(label) = label.filter(|l| !l.is_empty()) else {
            return Ok(vec![node]);
        };
        let (number, duplicate) = cx.with_data(|equations: &mut Equations| {
            equations.last += 1;
            let duplicate = equations
                .numbers
                .insert(label.clone(), equations.last)
                .is_some();
            (equations.last, duplicate)
        });
        if duplicate {
            // Sphinx names the other document; here it is this one.
            let message =
                format!("duplicate label of equation {label}, other instance in this document");
            cx.diagnostic(Level::Warning, &message);
        }
        cx.set_attr(node, "number", AttrValue::Int(number));
        let Some(target) = cx.new_element(NodeKind::Target) else {
            return Ok(vec![node]);
        };
        cx.set_attr(target, "ids", AttrValue::List(vec![equation_id(&label)]));
        cx.note_explicit_target(target);
        Ok(vec![target, node])
    }
}

/// Sphinx's `Rubric`: docutils' `rubric` with a heading level.
struct Rubric;

impl Directive for Rubric {
    fn spec(&self) -> DirectiveSpec {
        let levels = ["1", "2", "3", "4", "5", "6"].map(str::to_owned).to_vec();
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
            .option("class", OptionKind::Class)
            .option("name", OptionKind::Unchanged)
            .option("heading-level", OptionKind::Choice(levels))
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let text = cx.arguments().first().cloned().unwrap_or_default();
        let Some(rubric) = cx.new_element(NodeKind::Rubric) else {
            return Ok(Vec::new());
        };
        let messages = cx.parse_inline(rubric, &text);
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(rubric, &class);
            }
        }
        if let Some(OptionValue::Str(level)) = cx.option("heading-level") {
            let level = level.parse().unwrap_or(1);
            cx.set_attr(rubric, "heading-level", AttrValue::Int(level));
        }
        cx.add_name(rubric);
        Ok(std::iter::once(rubric).chain(messages).collect())
    }
}

/// Sphinx's `Code`: docutils' `code` as a code block, highlighted (by the
/// writer) in its language or the current one.
struct Code;

impl Directive for Code {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(0, 1)
            .option("class", OptionKind::Class)
            .option("force", OptionKind::Flag)
            .option("name", OptionKind::Unchanged)
            .option("number-lines", OptionKind::OptionalNonnegativeInt)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        if cx.content().is_empty() {
            let message = format!(
                "Content block expected for the \"{}\" directive; none found.",
                cx.name()
            );
            return Err(DirectiveError::error(message));
        }
        let code = cx.content().join("\n");
        let Some(node) = cx.new_element(NodeKind::LiteralBlock) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "xml:space", AttrValue::Str("preserve".to_owned()));
        cx.append_text(node, &code);
        if let Some(OptionValue::List(classes)) = cx.option("class") {
            for class in classes.clone() {
                cx.add_class(node, &class);
            }
        }
        cx.set_attr(node, "force", AttrValue::Bool(cx.option("force").is_some()));
        let mut args = String::from("{}");
        if let Some(number) = cx.option("number-lines").cloned() {
            cx.set_attr(node, "linenos", AttrValue::Bool(true));
            if let OptionValue::Int(start) = number
                && start != 0
            {
                args = format!("{{'linenostart': {start}}}");
            }
        }
        cx.set_attr(node, "highlight_args", AttrValue::Str(args));
        cx.add_name(node);
        let language = match cx.arguments().first() {
            Some(language) => language.clone(),
            // The language of the last `highlight` (or Sphinx's default).
            None => crate::code::current_language(cx),
        };
        cx.set_attr(node, "language", AttrValue::Str(language));
        Ok(vec![node])
    }
}

/// Sphinx's `code_role`: a `literal` with the class `code` and the
/// `language` of the role (empty for the `code` role itself), which the
/// HTML writer highlights; with a language, also the classes `highlight`
/// and the language.
struct CodeRole;

impl Role for CodeRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let Some(node) = cx.new_element(NodeKind::Literal) else {
            return Ok(Vec::new());
        };
        let language = match cx.option("language") {
            Some(OptionValue::Str(language)) => language.clone(),
            _ => String::new(),
        };
        let mut classes = vec!["code".to_owned()];
        if !language.is_empty() {
            classes.push("highlight".to_owned());
        }
        classes.extend(cx.classes().map(<[String]>::to_vec).unwrap_or_default());
        if !language.is_empty() && !classes.contains(&language) {
            classes.push(language.clone());
        }
        cx.set_attr(node, "classes", AttrValue::List(classes));
        cx.set_attr(node, "language", AttrValue::Str(language));
        let text = cx.text().to_owned();
        cx.append_text(node, &text);
        Ok(vec![node])
    }

    fn options(&self) -> &[(&str, OptionKind)] {
        &[("language", OptionKind::Unchanged)]
    }
}

/// Sphinx's `Figure`: the `name` option makes the figure a target, not its
/// image, as docutils does. rstx moves the image's ids and names to the
/// figure before the other transforms.
struct FigureNames;

impl DocumentTransform for FigureNames {
    fn priority(&self) -> u32 {
        // Sphinx does this when it parses the figure.
        100
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut moves = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            if doc.get(id).is_some_and(|n| n.kind() == NodeKind::Figure) {
                // The image, or the reference around it (`target`).
                let mut first = doc.children(id).next();
                if let Some(reference) =
                    first.filter(|&c| doc.get(c).is_some_and(|n| n.kind() == NodeKind::Reference))
                {
                    first = doc.children(reference).next();
                }
                if let Some(image) = first.filter(|&c| {
                    doc.get(c).is_some_and(|n| {
                        n.kind() == NodeKind::Image
                            && matches!(n.attr("names"), Some(AttrValue::List(l)) if !l.is_empty())
                    })
                }) {
                    moves.push((image, id));
                }
            }
            let children: Vec<NodeId> = doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        for (image, figure) in moves {
            cx.move_ids(image, figure);
        }
    }
}
