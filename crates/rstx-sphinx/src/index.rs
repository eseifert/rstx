// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Index entries (Sphinx's `domains/index.py`, `process_index_entry` in
//! `util/nodes.py` and `ReorderConsecutiveTargetAndIndexNodes` in
//! `transforms/__init__.py`): the `index` directive and role. rstx makes
//! no index; the entries are kept for hosts that do.

use rstx_core::__private::repr;
use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, Extensions,
    OptionKind, OptionValue, Role, RoleContext, RoleError, TransformContext,
};
use rstx_core::{AttrValue, NodeId, NodeKind};

use crate::text::reference_parts;

/// Registers the directive, the role and the transform.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("index", IndexDirective);
    extensions.add_role("index", IndexRole);
    extensions.add_transform(ReorderTargetsAndIndexes);
}

/// The number of the next `index-N` target (Sphinx's
/// `new_serialno('index')`).
#[derive(Default)]
pub(crate) struct Serial(u32);

impl Serial {
    /// The next number.
    pub(crate) fn next(&mut self) -> u32 {
        let next = self.0;
        self.0 += 1;
        next
    }
}

/// The types of index entries.
const TYPES: &[&str] = &["single", "pair", "double", "triple", "see", "seealso"];

/// The types of index entries Sphinx no longer supports.
const OLD_TYPES: &[&str] = &[
    "module",
    "keyword",
    "operator",
    "object",
    "exception",
    "statement",
    "builtin",
];

/// An index entry: its type, value, target, `main` or empty, and key.
pub(crate) type Entry = (String, String, String, &'static str, Option<String>);

/// `process_index_entry`: the entries of `entry` for target `id`, or the
/// message of Sphinx's `ValueError`.
fn process_index_entry(entry: &str, id: &str) -> Result<Vec<Entry>, String> {
    let entry = entry.trim();
    let original = entry;
    let mut main = "";
    let mut entry = entry;
    if let Some(rest) = entry.strip_prefix('!') {
        main = "main";
        entry = rest.trim_start();
    }
    for &kind in OLD_TYPES {
        if let Some(value) = entry.strip_prefix(kind).and_then(|r| r.strip_prefix(':')) {
            let value = value.trim();
            let value = if kind == "builtin" {
                format!("built-in function; {value}")
            } else {
                format!("{kind}; {value}")
            };
            return Err(format!(
                "{} is no longer supported for index entries (from entry {}). Use 'pair: {value}' \
                 instead.",
                repr(kind),
                repr(entry)
            ));
        }
    }
    for &kind in TYPES {
        if let Some(value) = entry.strip_prefix(kind).and_then(|r| r.strip_prefix(':')) {
            let kind = if kind == "double" { "pair" } else { kind };
            let value = value.trim().to_owned();
            return Ok(vec![(kind.to_owned(), value, id.to_owned(), main, None)]);
        }
    }
    // The shorthand for single entries.
    let mut entries = Vec::new();
    for value in original.split(',') {
        let mut value = value.trim();
        let mut main = "";
        if let Some(rest) = value.strip_prefix('!') {
            main = "main";
            value = rest.trim_start();
        }
        if !value.is_empty() {
            entries.push((
                "single".to_owned(),
                value.to_owned(),
                id.to_owned(),
                main,
                None,
            ));
        }
    }
    Ok(entries)
}

/// An entry as Python prints the list Sphinx keeps it as.
pub(crate) fn entry_repr((kind, value, id, main, key): &Entry) -> String {
    let key = key.as_deref().map_or_else(|| "None".to_owned(), repr);
    format!(
        "[{}, {}, {}, {}, {key}]",
        repr(kind),
        repr(value),
        repr(id),
        repr(main)
    )
}

/// Sphinx's `IndexDirective`: an `index` element with the entries of the
/// argument's lines, and a target for them.
struct IndexDirective;

impl Directive for IndexDirective {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
            .option("name", OptionKind::Unchanged)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let argument = cx.arguments().first().cloned().unwrap_or_default();
        let Some(target) = cx.new_element(NodeKind::Target) else {
            return Ok(Vec::new());
        };
        if let Some(OptionValue::Str(name)) = cx.option("name") {
            // The name as it is, unlike `add_name`.
            let name = name.clone();
            cx.set_attr(target, "names", AttrValue::List(vec![name]));
        } else {
            let serial = cx.with_data(Serial::next);
            cx.set_attr(
                target,
                "ids",
                AttrValue::List(vec![format!("index-{serial}")]),
            );
        }
        cx.note_explicit_target(target);
        let id = cx
            .document()
            .get(target)
            .and_then(|n| match n.attr("ids") {
                Some(AttrValue::List(ids)) => ids.first().cloned(),
                _ => None,
            })
            .unwrap_or_default();
        let mut entries = Vec::new();
        for line in argument.split('\n') {
            entries.extend(process_index_entry(line, &id).map_err(DirectiveError::error)?);
        }
        let Some(index) = cx.new_element(NodeKind::Index) else {
            return Ok(Vec::new());
        };
        let entries = entries.iter().map(entry_repr).collect();
        cx.set_attr(index, "entries", AttrValue::List(entries));
        cx.set_attr(index, "inline", AttrValue::Bool(false));
        Ok(vec![index, target])
    }
}

/// Sphinx's `IndexRole`: the shown text, after an `index` element and a
/// target. `` :index:`title <entry>` `` takes a whole entry, else the text
/// is a single entry (`!` making it the main one).
struct IndexRole;

impl Role for IndexRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let serial = cx.with_data(Serial::next);
        let id = format!("index-{serial}");
        let parts = reference_parts(cx.source_text());
        let (title, entries) = if parts.explicit {
            let entries = process_index_entry(&parts.target, &id).map_err(RoleError::error)?;
            (parts.title, entries)
        } else if let Some(target) = parts.target.strip_prefix('!') {
            let title = parts.title.chars().skip(1).collect();
            let entry = (
                "single".to_owned(),
                target.to_owned(),
                id.clone(),
                "main",
                None,
            );
            (title, vec![entry])
        } else {
            let entry = ("single".to_owned(), parts.target, id.clone(), "", None);
            (parts.title, vec![entry])
        };
        let Some(index) = cx.new_element(NodeKind::Index) else {
            return Ok(Vec::new());
        };
        let entries = entries.iter().map(entry_repr).collect();
        cx.set_attr(index, "entries", AttrValue::List(entries));
        let Some(target) = cx.new_element(NodeKind::Target) else {
            return Ok(Vec::new());
        };
        cx.set_attr(target, "ids", AttrValue::List(vec![id]));
        let text = cx.new_text(&title);
        Ok([Some(index), Some(target), text]
            .into_iter()
            .flatten()
            .collect())
    }
}

/// Sphinx's `ReorderConsecutiveTargetAndIndexNodes`: in each run of
/// targets and index entries, the entries come first, so that docutils'
/// `PropagateTargets` sees the targets together.
struct ReorderTargetsAndIndexes;

impl DocumentTransform for ReorderTargetsAndIndexes {
    fn priority(&self) -> u32 {
        220
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let is_run = |id: NodeId| {
            doc.get(id)
                .is_some_and(|n| matches!(n.kind(), NodeKind::Target | NodeKind::Index))
        };
        // Each maximal run that starts with a target, as Sphinx looks at
        // the run from each target on.
        let mut runs: Vec<Vec<NodeId>> = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            let children: Vec<NodeId> = doc.children(id).collect();
            let mut i = 0;
            while let Some(&child) = children.get(i) {
                if doc.get(child).map(rstx_core::Node::kind) == Some(NodeKind::Target) {
                    let run: Vec<NodeId> = children
                        .get(i..)
                        .unwrap_or_default()
                        .iter()
                        .copied()
                        .take_while(|&c| is_run(c))
                        .collect();
                    i += run.len();
                    if run.len() >= 2 {
                        runs.push(run);
                    }
                } else {
                    i += 1;
                }
            }
            stack.extend(children);
        }
        for run in runs {
            let doc = cx.document();
            let Some(&last) = run.last() else {
                continue;
            };
            let next = doc.get(last).and_then(rstx_core::Node::next_sibling);
            let parent = doc.get(last).and_then(rstx_core::Node::parent);
            let (indexes, targets): (Vec<NodeId>, Vec<NodeId>) = run
                .iter()
                .partition(|&&id| doc.get(id).map(rstx_core::Node::kind) == Some(NodeKind::Index));
            for &id in &run {
                cx.remove(id);
            }
            for id in indexes.into_iter().chain(targets) {
                match (next, parent) {
                    (Some(next), _) => {
                        cx.insert_before(next, id);
                    }
                    (None, Some(parent)) => {
                        cx.append_child(parent, id);
                    }
                    (None, None) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(entry: &str) -> Vec<String> {
        process_index_entry(entry, "index-0")
            .unwrap()
            .iter()
            .map(entry_repr)
            .collect()
    }

    #[test]
    fn index_entries() {
        assert_eq!(
            entries("single: thing; sub"),
            ["['single', 'thing; sub', 'index-0', '', None]"]
        );
        assert_eq!(
            entries("!double: a; b"),
            ["['pair', 'a; b', 'index-0', 'main', None]"]
        );
        assert_eq!(
            entries("plain, !other,"),
            [
                "['single', 'plain', 'index-0', '', None]",
                "['single', 'other', 'index-0', 'main', None]"
            ]
        );
        assert!(process_index_entry("module: x", "index-0").is_err());
    }
}
