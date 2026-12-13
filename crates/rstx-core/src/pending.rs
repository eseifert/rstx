// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pending operations: what a [`NodeKind::Pending`](crate::NodeKind::Pending)
//! node stands for.
//!
//! Some directives cannot do their work until the whole document is parsed
//! (`contents`, `sectnum`, a `class` directive without content, ...). Like
//! docutils, they leave a `pending` node where the result belongs, with the
//! transform that will replace it and the data it needs.

use std::fmt;

/// The transform a pending node waits for (docutils' transform class).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Transform {
    /// Adds classes to the next element (the `class` directive).
    ClassAttribute,
    /// Generates a table of contents (the `contents` directive).
    Contents,
    /// Numbers the sections (the `sectnum` directive).
    SectNum,
    /// Lists the external targets as footnotes (the `target-notes`
    /// directive).
    TargetNotes,
}

impl Transform {
    /// The docutils class implementing the transform, with its module, as
    /// docutils' pseudo-XML shows it.
    pub fn docutils_name(self) -> &'static str {
        match self {
            Transform::ClassAttribute => "docutils.transforms.misc.ClassAttribute",
            Transform::Contents => "docutils.transforms.parts.Contents",
            Transform::SectNum => "docutils.transforms.parts.SectNum",
            Transform::TargetNotes => "docutils.transforms.references.TargetNotes",
        }
    }
}

/// A value of a pending operation's details.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Detail {
    /// No value (a flag option; Python's `None`).
    None,
    /// A string.
    Str(String),
    /// An integer.
    Int(i64),
    /// A list of strings.
    List(Vec<String>),
}

/// Formats the value as Python's `repr()`, as docutils' pseudo-XML shows
/// details.
impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Detail::None => f.write_str("None"),
            Detail::Str(s) => f.write_str(&crate::py::repr(s)),
            Detail::Int(n) => write!(f, "{n}"),
            Detail::List(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    f.write_str(&crate::py::repr(item))?;
                }
                f.write_str("]")
            }
        }
    }
}

/// The operation a pending node stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Pending {
    /// The transform that will replace the node.
    pub transform: Transform,
    /// The data the transform needs, sorted by name.
    pub details: Vec<(String, Detail)>,
}

impl Pending {
    /// A pending operation; the details are sorted by name.
    pub(crate) fn new(transform: Transform, mut details: Vec<(String, Detail)>) -> Self {
        details.sort_by(|a, b| a.0.cmp(&b.0));
        Pending { transform, details }
    }

    /// The detail `name`.
    pub fn detail(&self, name: &str) -> Option<&Detail> {
        self.details
            .iter()
            .find_map(|(n, v)| (n == name).then_some(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_repr() {
        assert_eq!(Detail::None.to_string(), "None");
        assert_eq!(Detail::Int(-3).to_string(), "-3");
        assert_eq!(Detail::Str("it's".into()).to_string(), "\"it's\"");
        let list = Detail::List(vec!["a".into(), "b c".into()]);
        assert_eq!(list.to_string(), "['a', 'b c']");
        assert_eq!(Detail::List(Vec::new()).to_string(), "[]");
    }

    #[test]
    fn sorted_details() {
        let pending = Pending::new(
            Transform::ClassAttribute,
            vec![
                ("directive".into(), Detail::Str("class".into())),
                ("class".into(), Detail::List(vec!["x".into()])),
            ],
        );
        assert_eq!(pending.details[0].0, "class");
        assert_eq!(
            pending.detail("directive"),
            Some(&Detail::Str("class".into()))
        );
    }
}
