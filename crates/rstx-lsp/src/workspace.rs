// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The workspace's documents: their labels and titles, so that the Sphinx
//! subset's `:ref:` and `:doc:` find what other documents define, as
//! Sphinx does in a project.

use rstx::hash::HashMap;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use lsp_types::Range;
use rstx::{Document, NodeId, NodeKind, Xref, XrefRequest, XrefResolver};

use crate::index::{Encoding, LineIndex};

/// The most files indexed, and the largest.
const MAX_FILES: usize = 10_000;
const MAX_FILE_BYTES: u64 = 4 << 20;

/// What a document defines for other documents.
#[derive(Debug, Default, Clone)]
pub(crate) struct DocInfo {
    /// The document's `file:` URI.
    pub(crate) uri: String,
    /// The document's title (its first section's).
    title: Option<String>,
    /// Its explicit labels, by name.
    labels: HashMap<String, Label>,
}

/// A label of a document.
#[derive(Debug, Clone)]
pub(crate) struct Label {
    /// The id of the element it names.
    id: String,
    /// The title of that element (a section's, a figure's caption), which
    /// `:ref:` shows.
    title: Option<String>,
    /// Where the element is.
    pub(crate) range: Range,
}

/// The documents of the workspace, by docname (the path below the root,
/// without `.rst`).
#[derive(Debug, Default)]
pub(crate) struct Workspace {
    root: PathBuf,
    docs: HashMap<String, DocInfo>,
}

impl Workspace {
    /// The `.rst` files below `root`, each parsed with `parse` (hidden
    /// directories and `_build` are left out).
    pub(crate) fn scan(
        root: PathBuf,
        encoding: Encoding,
        parse: impl Fn(&Path, &str) -> Option<Document>,
    ) -> Self {
        let mut workspace = Workspace {
            root,
            docs: HashMap::default(),
        };
        let mut dirs = vec![workspace.root.clone()];
        let mut files = 0;
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let path = entry.path();
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    if !name.starts_with('.') && name != "_build" {
                        dirs.push(path);
                    }
                    continue;
                }
                if !kind.is_file() || !name.ends_with(".rst") || files >= MAX_FILES {
                    continue;
                }
                if entry.metadata().is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
                    continue;
                }
                files += 1;
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if let Some(doc) = parse(&path, &text) {
                    workspace.update(&path, &text, &doc, encoding);
                }
            }
        }
        workspace
    }

    /// The docname of the file at `path`, if it is a `.rst` file below the
    /// root.
    pub(crate) fn docname(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.root).ok()?;
        let parts: Vec<String> = relative
            .components()
            .map(|c| match c {
                Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Option<_>>()?;
        parts.join("/").strip_suffix(".rst").map(str::to_owned)
    }

    /// Notes what the document at `path` (with `text`, parsed as `doc`)
    /// defines now.
    pub(crate) fn update(&mut self, path: &Path, text: &str, doc: &Document, encoding: Encoding) {
        let Some(docname) = self.docname(path) else {
            return;
        };
        let index = LineIndex::new(text, encoding);
        // The elements by id, from the tree: the transforms may have moved
        // ids (a document's title section dissolves into the document).
        let mut elements: HashMap<&str, NodeId> = HashMap::default();
        let mut stack = vec![doc.root()];
        while let Some(node) = stack.pop() {
            if let Some(rstx::AttrValue::List(ids)) = doc.get(node).and_then(|n| n.attr("ids")) {
                for id in ids {
                    elements.entry(id.as_str()).or_insert(node);
                }
            }
            stack.extend(doc.children(node));
        }
        let mut labels = HashMap::default();
        for target in doc.target_names() {
            let Some(id) = target.id.filter(|_| target.explicit) else {
                continue;
            };
            let Some(&node) = elements.get(id) else {
                continue;
            };
            let span = doc.get(node).map(rstx::Node::span).unwrap_or_default();
            labels.insert(
                target.name.to_owned(),
                Label {
                    id: id.to_owned(),
                    title: title_of(doc, node),
                    range: index.range(text, span.start, span.end),
                },
            );
        }
        let info = DocInfo {
            uri: file_uri(path),
            title: document_title(doc),
            labels,
        };
        self.docs.insert(docname, info);
    }

    /// The labels of all documents, and the titles of what they name.
    pub(crate) fn labels(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        self.docs
            .values()
            .flat_map(|info| info.labels.iter())
            .map(|(name, label)| (name.as_str(), label.title.as_deref()))
    }

    /// The docnames of the documents, and their titles.
    pub(crate) fn docnames(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        self.docs
            .iter()
            .map(|(name, info)| (name.as_str(), info.title.as_deref()))
    }

    /// The documents' `file:` URIs and paths.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, PathBuf)> {
        self.docs
            .iter()
            .map(|(name, info)| (info.uri.as_str(), self.root.join(format!("{name}.rst"))))
    }

    /// Whether a document defines the label `name` (normalised).
    pub(crate) fn has_label(&self, name: &str) -> bool {
        self.docs
            .values()
            .any(|info| info.labels.contains_key(name))
    }

    /// The resolver of the cross-references of the document `docname`.
    pub(crate) fn resolver<'a>(&'a self, docname: &'a str) -> Resolver<'a> {
        Resolver {
            workspace: self,
            docname,
        }
    }

    /// The document with the `file:` URI `uri`.
    pub(crate) fn document(&self, uri: &str) -> Option<&DocInfo> {
        self.docs.values().find(|info| info.uri == uri)
    }

    /// The label a `file:` URI with a fragment (`uri#id`) leads to.
    pub(crate) fn label_at(&self, uri: &str) -> Option<(&str, &Label)> {
        let (file, id) = uri.split_once('#')?;
        let info = self.docs.values().find(|info| info.uri == file)?;
        let label = info.labels.values().find(|label| label.id == id)?;
        Some((&info.uri, label))
    }
}

/// Resolves the cross-references of one document to the others.
pub(crate) struct Resolver<'a> {
    workspace: &'a Workspace,
    docname: &'a str,
}

impl XrefResolver for Resolver<'_> {
    fn resolve(&self, request: &XrefRequest<'_>) -> Option<Xref> {
        let docs = &self.workspace.docs;
        match (request.domain, request.kind) {
            ("std", "ref") => {
                // The document itself resolves its own labels.
                let (info, label) = docs
                    .iter()
                    .filter(|(name, _)| name.as_str() != self.docname)
                    .find_map(|(_, info)| Some((info, info.labels.get(request.target)?)))?;
                // Without a title of its own, the reference needs the
                // element's (Sphinx: "A title or caption not found").
                if request.title.is_none() && label.title.is_none() {
                    return None;
                }
                let mut xref = Xref::new(format!("{}#{}", info.uri, label.id));
                xref.title.clone_from(&label.title);
                Some(xref)
            }
            ("std", "doc") => {
                let info = docs.get(&join_docname(self.docname, request.target)?)?;
                let mut xref = Xref::new(info.uri.clone());
                xref.title.clone_from(&info.title);
                Some(xref)
            }
            _ => None,
        }
    }
}

/// Sphinx's `docname_join`: `target` relative to the directory of
/// `docname`, or to the root if it starts with `/`.
fn join_docname(docname: &str, target: &str) -> Option<String> {
    let target = target.strip_suffix(".rst").unwrap_or(target);
    let mut parts: Vec<&str> = match target.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => docname
            .rsplit_once('/')
            .map_or_else(Vec::new, |(dir, _)| dir.split('/').collect()),
    };
    for part in target.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The title of the element `node`: a section's (or document's) title or
/// a figure's or table's caption.
fn title_of(doc: &Document, node: NodeId) -> Option<String> {
    let kind = doc.get(node)?.kind();
    let wanted = match kind {
        // A document whose only section became its title.
        NodeKind::Section | NodeKind::Document | NodeKind::Table => NodeKind::Title,
        NodeKind::Figure => NodeKind::Caption,
        _ => return None,
    };
    let title = doc
        .children(node)
        .find(|&c| doc.get(c).is_some_and(|n| n.kind() == wanted))?;
    Some(astext(doc, title))
}

/// The title of the document: its own or its first section's.
fn document_title(doc: &Document) -> Option<String> {
    let root = doc.root();
    let first = doc.children(root).next()?;
    if doc.get(first)?.kind() == NodeKind::Title {
        return Some(astext(doc, first));
    }
    let section = doc
        .children(root)
        .find(|&c| doc.get(c).is_some_and(|n| n.kind() == NodeKind::Section))?;
    title_of(doc, section)
}

/// The text of `id` and its descendants.
fn astext(doc: &Document, id: NodeId) -> String {
    let mut text = String::new();
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        if let Some(t) = doc.get(id).and_then(|n| n.text()) {
            text.push_str(t);
        }
        let children: Vec<NodeId> = doc.children(id).collect();
        stack.extend(children.into_iter().rev());
    }
    text
}

/// The `file:` URI of `path`.
pub(crate) fn file_uri(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file://");
    if !path.starts_with('/') {
        uri.push('/');
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_docnames() {
        assert_eq!(join_docname("a/b", "c").as_deref(), Some("a/c"));
        assert_eq!(join_docname("a/b", "/c/d").as_deref(), Some("c/d"));
        assert_eq!(join_docname("a/b", "../c.rst").as_deref(), Some("c"));
        assert_eq!(join_docname("b", "../c"), None);
        assert_eq!(join_docname("b", "./c").as_deref(), Some("c"));
    }

    #[test]
    fn makes_file_uris() {
        assert_eq!(file_uri(Path::new("/a b/c.rst")), "file:///a%20b/c.rst");
        assert_eq!(file_uri(Path::new("C:\\x\\y.rst")), "file:///C:/x/y.rst");
    }
}
