// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Image directives (docutils' `directives/images.py`).

use super::{Call, Conv, DirectiveError, OptValue, Run, Spec};
use crate::block::explicit::After;
use crate::block::targets::{TargetKind, parse_target};
use crate::block::{Machine, Parser};
use crate::diagnostics::Level;
use crate::escape::escape2null;
use crate::names::{fully_normalize_name, whitespace_normalize_name};
use crate::tree::{AttrValue, NodeId, NodeKind, Span};

const ALIGN_H_VALUES: &[&str] = &["left", "center", "right"];
const ALIGN_V_VALUES: &[&str] = &["top", "middle", "bottom"];
const ALIGN_VALUES: &[&str] = &["top", "middle", "bottom", "left", "center", "right"];
const LOADING_VALUES: &[&str] = &["embed", "link", "lazy"];

pub(super) const IMAGE: Spec = Spec {
    required: 1,
    optional: 0,
    final_whitespace: true,
    options: &[
        ("alt", Conv::Unchanged),
        ("height", Conv::LengthOrUnitless),
        ("width", Conv::LengthOrPercentageOrUnitless),
        ("scale", Conv::Percentage),
        ("align", Conv::Choice(ALIGN_VALUES)),
        ("target", Conv::UnchangedRequired),
        ("loading", Conv::Choice(LOADING_VALUES)),
        ("class", Conv::Class),
        ("name", Conv::Unchanged),
    ],
    content: false,
};

pub(super) const FIGURE: Spec = Spec {
    options: &[
        ("alt", Conv::Unchanged),
        ("height", Conv::LengthOrUnitless),
        ("width", Conv::LengthOrPercentageOrUnitless),
        ("scale", Conv::Percentage),
        ("align", Conv::Choice(ALIGN_H_VALUES)),
        ("target", Conv::UnchangedRequired),
        ("loading", Conv::Choice(LOADING_VALUES)),
        ("class", Conv::Class),
        ("name", Conv::Unchanged),
        ("figwidth", Conv::FigWidth),
        ("figclass", Conv::Class),
        ("figname", Conv::Unchanged),
    ],
    content: true,
    ..IMAGE
};

/// The options of `figure` that are the figure's, not the image's.
const FIGURE_OPTIONS: &[&str] = &["figwidth", "figclass", "figname", "align"];

/// A figure waiting for the nested parse of its content: the caption and
/// legend.
pub(in crate::block) struct PendingFigure {
    element: NodeId,
    figure: NodeId,
    block_text: String,
    span: Span,
    lineno: isize,
}

impl<'s> Parser<'s, '_> {
    /// The `figure` directive: an image with an optional caption and
    /// legend.
    pub(super) fn figure(&mut self, m: &Machine<'s>, call: &Call) -> Result<Run, DirectiveError> {
        let image_call = Call {
            options: call
                .options
                .iter()
                .filter(|(name, _)| !FIGURE_OPTIONS.contains(&name.as_ref()))
                .cloned()
                .collect(),
            ..call.clone()
        };
        let Run::Done(nodes) = self.image(m, &image_call)? else {
            return Ok(Run::Done(Vec::new()));
        };
        let Some(&image) = nodes.first() else {
            return Ok(Run::Done(Vec::new()));
        };
        let Some(figure) = self.doc.new_node(NodeKind::Figure, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.doc.append_child(figure, image);
        self.doc
            .set_line(figure, self.source_line(m, Some(call.lineno)));
        // A width taken from the image file (`figwidth: image`) needs the
        // file, which rstx does not read.
        if let Some(OptValue::Str(width)) = call.option("figwidth")
            && width != "image"
        {
            self.doc
                .set_attr(figure, "width", AttrValue::Str(width.clone()));
        }
        if let Some(OptValue::List(classes)) = call.option("figclass") {
            self.doc
                .list_attr_mut(figure, "classes")
                .extend(classes.iter().cloned());
        }
        if let Some(OptValue::Str(name)) = call.option("figname")
            && !name.is_empty()
        {
            let name = fully_normalize_name(name);
            self.doc.list_attr_mut(figure, "names").push(name);
            let fallback = self.source_line(m, None);
            self.doc
                .note_explicit_target(figure, Some(figure), fallback);
        }
        if let Some(OptValue::Str(align)) = call.option("align") {
            self.doc
                .set_attr(figure, "align", AttrValue::Str(align.clone()));
        }
        if call.content.is_empty() {
            return Ok(Run::Done(vec![figure]));
        }
        let Some(element) = self.doc.new_node(NodeKind::Generic, call.span) else {
            return Ok(Run::Done(vec![figure]));
        };
        let pending = PendingFigure {
            element,
            figure,
            block_text: call.block_text.clone(),
            span: call.span,
            lineno: call.lineno,
        };
        Ok(Run::Deferred {
            node: element,
            content: call.content,
            offset: call.content_offset,
            after: After::Figure(Box::new(pending)),
        })
    }

    /// The rest of `Figure.run` after the nested parse of the content: the
    /// first paragraph becomes the caption (an empty comment stands for
    /// none), and the rest the legend.
    pub(in crate::block) fn finish_figure(
        &mut self,
        m: &Machine<'s>,
        st: &PendingFigure,
    ) -> Vec<NodeId> {
        let figure = st.figure;
        let children = self.doc.take_children(st.element);
        let mut rest = children.len();
        for (i, &child) in children.iter().enumerate() {
            let node = self.doc.get(child);
            let kind = node.map(crate::tree::Node::kind);
            match kind {
                // Temporary nodes that transforms remove.
                Some(NodeKind::Target | NodeKind::Pending) => {
                    self.doc.append_child(figure, child);
                }
                Some(NodeKind::Paragraph) => {
                    if let Some(caption) = self
                        .doc
                        .new_node(NodeKind::Caption, self.doc.span_of(child))
                    {
                        let line = self.doc.get(child).and_then(crate::tree::Node::line);
                        self.doc.set_line(caption, line);
                        for grandchild in self.doc.take_children(child) {
                            self.doc.append_child(caption, grandchild);
                        }
                        self.doc.append_child(figure, caption);
                    }
                    rest = i + 1;
                    break;
                }
                Some(NodeKind::Comment)
                    if node.and_then(crate::tree::Node::first_child).is_none() =>
                {
                    rest = i + 1;
                    break;
                }
                _ => {
                    let msg = "Figure caption must be a paragraph or empty comment.";
                    let error = self.report(m, Level::Error, msg, Some(st.lineno));
                    if let Some(error) = error
                        && let Some(literal) =
                            self.text_element(NodeKind::LiteralBlock, &st.block_text, st.span)
                    {
                        self.doc.append_child(error, literal);
                    }
                    return std::iter::once(figure).chain(error).collect();
                }
            }
        }
        let legend = children.get(rest..).unwrap_or_default();
        if !legend.is_empty()
            && let Some(node) = self.doc.new_node(NodeKind::Legend, st.span)
        {
            for &child in legend {
                self.doc.append_child(node, child);
            }
            self.doc.append_child(figure, node);
        }
        vec![figure]
    }

    /// The `image` directive, in a reference if it has a `target`.
    pub(super) fn image(&mut self, m: &Machine<'s>, call: &Call) -> Result<Run, DirectiveError> {
        if let Some(OptValue::Str(align)) = call.option("align") {
            let (valid, context) = if call.substitution.is_some() {
                (ALIGN_V_VALUES, " within a substitution definition")
            } else {
                (ALIGN_H_VALUES, "")
            };
            if !valid.contains(&align.as_str()) {
                return Err(DirectiveError::error(format!(
                    "Error in \"{}\" directive: \"{align}\" is not a valid value for the \
                     \"align\" option{context}.  Valid values for \"align\" are: \"{}\".",
                    call.name,
                    valid.join("\", \"")
                )));
            }
        }
        let uri = super::options::uri(call.arguments.first().map_or("", String::as_str));
        let mut reference = None;
        if let Some(OptValue::Str(target)) = call.option("target") {
            let block: Vec<String> = crate::py::splitlines(&escape2null(target))
                .into_iter()
                .map(String::from)
                .collect();
            if let Some(node) = self.doc.new_node(NodeKind::Reference, call.span) {
                match parse_target(&block) {
                    TargetKind::Refuri(data) => {
                        self.doc.set_attr(node, "refuri", AttrValue::Str(data));
                    }
                    TargetKind::Refname(data) => {
                        let refname = fully_normalize_name(&data);
                        let name = whitespace_normalize_name(&data);
                        self.doc.set_attr(node, "refname", AttrValue::Str(refname));
                        self.doc.set_attr(node, "name", AttrValue::Str(name));
                        self.doc.note_refname(node);
                    }
                }
                reference = Some(node);
            }
        }
        let Some(image) = self.doc.new_node(NodeKind::Image, call.span) else {
            return Ok(Run::Done(Vec::new()));
        };
        self.set_option_attrs(image, call);
        self.doc.set_attr(image, "uri", AttrValue::Str(uri));
        // The target is the reference's, not an attribute of the image.
        self.doc.remove_attr(image, "target");
        self.doc
            .set_line(image, self.source_line(m, Some(call.lineno)));
        self.add_name(m, image, call);
        Ok(Run::Done(vec![match reference {
            Some(reference) => {
                self.doc.append_child(reference, image);
                reference
            }
            None => image,
        }]))
    }
}
