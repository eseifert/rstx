// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Image directives (docutils' `directives/images.py`).

use super::{Call, Conv, DirectiveError, OptValue, Run, Spec};
use crate::block::targets::{TargetKind, parse_target};
use crate::block::{Machine, Parser};
use crate::escape::escape2null;
use crate::names::{fully_normalize_name, whitespace_normalize_name};
use crate::tree::{AttrValue, NodeKind};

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

impl<'s> Parser<'s, '_> {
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
