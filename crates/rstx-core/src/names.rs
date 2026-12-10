// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reference names and element ids, as docutils' `nodes.document` manages
//! them: name normalisation, `make_id`, and the registry behind
//! `note_implicit_target`, `note_explicit_target` and `set_id`.

use crate::hash::{HashMap, HashSet};
use std::fmt::Write as _;

use crate::diagnostics::Level;
use crate::lines::py_isspace;
use crate::tree::{AttrValue, Document, NodeId, NodeKind};
use crate::unicode::{FoldedChar, ascii_fold};

/// docutils' `fully_normalize_name`: lower case, whitespace collapsed.
pub(crate) fn fully_normalize_name(name: &str) -> String {
    whitespace_normalize_name(&name.to_lowercase())
}

/// docutils' `whitespace_normalize_name`: whitespace runs become one space.
pub(crate) fn whitespace_normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for word in name.split(py_isspace).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// docutils' `Inliner.simplename`, `(?:(?!_)\w)+(?:[-._+:](?:(?!_)\w)+)*`:
/// the length in bytes of the longest simple reference name at the start of
/// `s` (0 if there is none).
pub(crate) fn simplename(s: &str) -> usize {
    let mut end = 0;
    let mut chars = s.char_indices().peekable();
    loop {
        // One run of word characters other than `_`.
        let mut run = false;
        while let Some(&(i, c)) = chars.peek() {
            if !crate::unicode::is_alnum(c) {
                break;
            }
            run = true;
            end = i + c.len_utf8();
            chars.next();
        }
        if !run {
            return end;
        }
        // A single separator, which must be followed by another run.
        match chars.next() {
            Some((_, '-' | '.' | '_' | '+' | ':'))
                if chars
                    .peek()
                    .is_some_and(|&(_, c)| crate::unicode::is_alnum(c)) => {}
            _ => return end,
        }
    }
}

/// docutils' `_non_id_translate_digraphs` and `_non_id_translate` of `c`,
/// then the ASCII characters of its NFKD decomposition.
fn id_ascii(c: char, mut push: impl FnMut(char)) {
    // _non_id_translate_digraphs, then _non_id_translate.
    let mapped: Option<&str> = match c {
        '\u{df}' => Some("sz"),
        '\u{e6}' => Some("ae"),
        '\u{153}' => Some("oe"),
        '\u{238}' => Some("db"),
        '\u{239}' => Some("qp"),
        '\u{f8}' => Some("o"),
        '\u{111}' | '\u{18c}' => Some("d"),
        '\u{127}' => Some("h"),
        '\u{131}' => Some("i"),
        '\u{142}' | '\u{19a}' | '\u{234}' => Some("l"),
        '\u{167}' | '\u{1ab}' | '\u{1ad}' | '\u{236}' => Some("t"),
        '\u{180}' | '\u{183}' => Some("b"),
        '\u{188}' | '\u{23c}' => Some("c"),
        '\u{192}' => Some("f"),
        '\u{199}' => Some("k"),
        '\u{19e}' | '\u{235}' => Some("n"),
        '\u{1a5}' => Some("p"),
        '\u{1b4}' | '\u{24f}' => Some("y"),
        '\u{1b6}' | '\u{225}' | '\u{240}' => Some("z"),
        '\u{1e5}' => Some("g"),
        '\u{237}' | '\u{249}' => Some("j"),
        '\u{23f}' => Some("s"),
        '\u{247}' => Some("e"),
        '\u{24b}' => Some("q"),
        '\u{24d}' => Some("r"),
        _ => None,
    };
    match mapped {
        Some(s) => s.chars().for_each(push),
        None => match ascii_fold(c) {
            Some(FoldedChar::Ascii(a)) => push(a),
            Some(FoldedChar::Str(s)) => s.chars().for_each(push),
            None => {}
        },
    }
}

/// Sphinx's `_make_id`: docutils' `make_id` that keeps uppercase letters,
/// and dots and underscores after the first character.
pub(crate) fn sphinx_make_id(name: &str) -> String {
    let mut ascii = String::with_capacity(name.len());
    for c in name.chars() {
        id_ascii(c, |a| ascii.push(a));
    }
    // ' '.join(id.split()), then runs of [^a-zA-Z0-9._] become '-'.
    let collapsed = whitespace_normalize_name(&ascii);
    let mut id = String::with_capacity(collapsed.len());
    let mut in_run = false;
    for c in collapsed.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            id.push(c);
            in_run = false;
        } else if !in_run {
            id.push('-');
            in_run = true;
        }
    }
    // Leading [-0-9._]+ and trailing -+ are removed.
    let id = id.trim_start_matches(|c: char| matches!(c, '-' | '.' | '_') || c.is_ascii_digit());
    id.trim_end_matches('-').to_owned()
}

/// docutils' `make_id`: an identifier matching `[a-z](-?[a-z0-9]+)*`.
///
/// docutils lowercases the name, folds it to ASCII, joins its words with
/// single spaces, turns runs of other characters than `[a-z0-9]` into `-`
/// and removes `[-0-9]+` at the start and `-+` at the end. This does it in
/// one pass: whitespace is among the other characters, and the `-` of a
/// run is written only once a letter or digit follows it, and only after
/// the first letter.
pub(crate) fn make_id(name: &str) -> String {
    let mut id = String::with_capacity(name.len());
    let mut run = false;
    let mut push = |c: char| {
        if c.is_ascii_lowercase() || (c.is_ascii_digit() && !id.is_empty()) {
            if run && !id.is_empty() {
                id.push('-');
            }
            run = false;
            id.push(c);
        } else {
            run = true;
        }
    };
    for c in name.chars() {
        // Python's `str.lower()` differs from lowercasing each character
        // only for a final sigma, which has no ASCII in its decomposition.
        if c.is_ascii() {
            push(c.to_ascii_lowercase());
        } else {
            for lower in c.to_lowercase() {
                id_ascii(lower, &mut push);
            }
        }
    }
    id
}

/// `make_id` of a tag name. Tag names of elements are lowercase letters
/// and single underscores (see the test `tag_names_are_ids`), which only
/// become hyphens.
fn tag_id(tag: &str) -> String {
    if is_plain_tag(tag) {
        tag.replace('_', "-")
    } else {
        make_id(tag)
    }
}

fn is_plain_tag(tag: &str) -> bool {
    tag.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Who has a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameOwner {
    /// One element.
    Unique(NodeId),
    /// Several elements (docutils: `None`).
    Duplicate,
}

/// The parts of the [`Registry`] a separately parsed document has of its own
/// (`include` with a `parser` option): docutils makes a new document that
/// shares only the names and ids.
#[derive(Debug, Clone, Default)]
pub(crate) struct OwnRegistry {
    id_counter: HashMap<String, u32>,
    substitution_defs: HashMap<String, NodeId>,
    substitution_names: HashMap<String, String>,
    notes: Notes,
}

/// The footnotes, citations and references docutils' `document` notes
/// while parsing, for the transforms.
#[derive(Debug, Clone)]
pub(crate) struct Notes {
    /// `autofootnotes`: `[#]` and `[#label]` footnotes.
    pub(crate) autofootnotes: Vec<NodeId>,
    /// `autofootnote_refs`: `[#]_` and `[#label]_` references.
    pub(crate) autofootnote_refs: Vec<NodeId>,
    /// `symbol_footnotes`: `[*]` footnotes.
    pub(crate) symbol_footnotes: Vec<NodeId>,
    /// `symbol_footnote_refs`: `[*]_` references.
    pub(crate) symbol_footnote_refs: Vec<NodeId>,
    /// `footnotes`: manually numbered footnotes.
    pub(crate) footnotes: Vec<NodeId>,
    /// `footnote_refs`: footnote references by `refname`.
    pub(crate) footnote_refs: HashMap<String, Vec<NodeId>>,
    /// `citations`.
    pub(crate) citations: Vec<NodeId>,
    /// `citation_refs`: citation references by `refname`.
    pub(crate) citation_refs: HashMap<String, Vec<NodeId>>,
    /// `refnames`: referring elements by `refname`.
    pub(crate) refnames: HashMap<String, Vec<NodeId>>,
    /// `refids`: referring elements by `refid`.
    pub(crate) refids: HashMap<String, Vec<NodeId>>,
    /// `indirect_targets`: targets that refer to other targets by name.
    pub(crate) indirect_targets: Vec<NodeId>,
    /// `expect_referenced_by_name` of elements that took over a target's
    /// names: name to target.
    pub(crate) expect_by_name: HashMap<NodeId, HashMap<String, NodeId>>,
    /// `expect_referenced_by_id`: id to target.
    pub(crate) expect_by_id: HashMap<NodeId, HashMap<String, NodeId>>,
    /// `autofootnote_start`: the next auto-number.
    pub(crate) autofootnote_start: usize,
    /// `symbol_footnote_start`: the next symbol's index.
    pub(crate) symbol_footnote_start: usize,
    /// Elements docutils marks as `resolved`.
    pub(crate) resolved: HashSet<NodeId>,
    /// The depth (none for all levels) and the first number of the
    /// section numbers the writer makes, which docutils keeps in the
    /// settings `sectnum_depth` and `sectnum_start`.
    pub(crate) sectnum_by_writer: Option<(Option<i64>, i64)>,
}

impl Default for Notes {
    fn default() -> Self {
        Notes {
            autofootnotes: Vec::new(),
            autofootnote_refs: Vec::new(),
            symbol_footnotes: Vec::new(),
            symbol_footnote_refs: Vec::new(),
            footnotes: Vec::new(),
            footnote_refs: HashMap::default(),
            citations: Vec::new(),
            citation_refs: HashMap::default(),
            refnames: HashMap::default(),
            refids: HashMap::default(),
            indirect_targets: Vec::new(),
            expect_by_name: HashMap::default(),
            expect_by_id: HashMap::default(),
            autofootnote_start: 1,
            symbol_footnote_start: 0,
            resolved: HashSet::default(),
            sectnum_by_writer: None,
        }
    }
}

/// The document-wide name and id registry (docutils' `document.ids`,
/// `names`, `nametypes`, `nameids` and `id_counter`).
/// A name of a target in a document (see [`Document::target_names`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TargetName<'a> {
    /// The name, normalised (lowercase, whitespace collapsed).
    pub name: &'a str,
    /// Whether it is an explicit target's name.
    pub explicit: bool,
    /// The id of the element it names, `None` if several have it.
    pub id: Option<&'a str>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Registry {
    ids: HashMap<String, NodeId>,
    /// `None`: the name is a "dupname" (used by several elements).
    names: HashMap<String, Option<NodeId>>,
    /// `true`: explicit target name.
    nametypes: HashMap<String, bool>,
    nameids: HashMap<String, Option<String>>,
    id_counter: HashMap<String, u32>,
    /// Elements docutils marks as `referenced`.
    referenced: HashSet<NodeId>,
    /// docutils' `substitution_defs`: the last definition of each name.
    substitution_defs: HashMap<String, NodeId>,
    /// docutils' `substitution_names`: normalised name to name.
    substitution_names: HashMap<String, String>,
    /// Footnotes, citations and references, for the transforms.
    notes: Notes,
}

impl Document {
    /// Exchanges the parts of the registry a separately parsed document has
    /// of its own with `own`.
    pub(crate) fn swap_own_registry(&mut self, own: OwnRegistry) -> OwnRegistry {
        let reg = self.names_mut();
        OwnRegistry {
            id_counter: std::mem::replace(&mut reg.id_counter, own.id_counter),
            substitution_defs: std::mem::replace(&mut reg.substitution_defs, own.substitution_defs),
            substitution_names: std::mem::replace(
                &mut reg.substitution_names,
                own.substitution_names,
            ),
            notes: std::mem::replace(&mut reg.notes, own.notes),
        }
    }

    /// The notes for the transforms.
    pub(crate) fn notes(&self) -> &Notes {
        &self.names().notes
    }

    /// The notes for the transforms, to change.
    pub(crate) fn notes_mut(&mut self) -> &mut Notes {
        &mut self.names_mut().notes
    }

    /// docutils' `note_refname`.
    pub(crate) fn note_refname(&mut self, node: NodeId) {
        if let Some(name) = self.str_attr(node, "refname").map(str::to_owned) {
            self.notes_mut()
                .refnames
                .entry(name)
                .or_default()
                .push(node);
        }
    }

    /// docutils' `note_indirect_target` (docutils notes the target's
    /// refname only if it has names).
    pub(crate) fn note_indirect_target(&mut self, target: NodeId) {
        self.notes_mut().indirect_targets.push(target);
        if !self.list_attr(target, "names").is_empty() {
            self.note_refname(target);
        }
    }

    /// Whether docutils marks `node` as `referenced`.
    pub(crate) fn is_referenced(&self, node: NodeId) -> bool {
        self.names().referenced.contains(&node)
    }

    /// Marks `node` as `referenced`.
    pub(crate) fn mark_referenced(&mut self, node: NodeId) {
        self.names_mut().referenced.insert(node);
    }

    /// docutils' `Element.note_referenced_by`: `node` is referenced by name
    /// `name` or id `id`, and so are the targets whose names or ids it took
    /// over.
    pub(crate) fn note_referenced_by(
        &mut self,
        node: NodeId,
        name: Option<&str>,
        id: Option<&str>,
    ) {
        self.mark_referenced(node);
        let by_name = name.and_then(|n| self.notes().expect_by_name.get(&node)?.get(n).copied());
        let by_id = id.and_then(|i| self.notes().expect_by_id.get(&node)?.get(i).copied());
        for target in by_name.into_iter().chain(by_id) {
            self.mark_referenced(target);
        }
    }

    /// docutils' `document.names.get(name)`.
    pub(crate) fn name_owner(&self, name: &str) -> Option<NameOwner> {
        self.names().names.get(name).map(|owner| match owner {
            Some(node) => NameOwner::Unique(*node),
            None => NameOwner::Duplicate,
        })
    }

    /// Makes `node` the element of id `id` (docutils' `ids[id] = node`).
    pub(crate) fn set_id_owner(&mut self, id: &str, node: NodeId) {
        self.names_mut().ids.insert(id.to_owned(), node);
    }

    /// docutils' `note_refid`.
    pub(crate) fn note_refid(&mut self, node: NodeId) {
        if let Some(id) = self.str_attr(node, "refid").map(str::to_owned) {
            self.notes_mut().refids.entry(id).or_default().push(node);
        }
    }

    /// docutils' `note_footnote_ref`.
    pub(crate) fn note_footnote_ref(&mut self, node: NodeId, line: Option<usize>) {
        self.set_id(node, None, line);
        if let Some(name) = self.str_attr(node, "refname").map(str::to_owned) {
            self.notes_mut()
                .footnote_refs
                .entry(name)
                .or_default()
                .push(node);
        }
        self.note_refname(node);
    }

    /// docutils' `note_citation_ref`.
    pub(crate) fn note_citation_ref(&mut self, node: NodeId, line: Option<usize>) {
        self.set_id(node, None, line);
        if let Some(name) = self.str_attr(node, "refname").map(str::to_owned) {
            self.notes_mut()
                .citation_refs
                .entry(name)
                .or_default()
                .push(node);
        }
        self.note_refname(node);
    }

    /// The element with id `id` (docutils' `document.ids[id]`).
    pub(crate) fn node_with_id(&self, id: &str) -> Option<NodeId> {
        self.names().ids.get(id).copied()
    }

    /// The element with id `id`, if there is one (docutils'
    /// `document.ids`).
    pub fn element_with_id(&self, id: &str) -> Option<NodeId> {
        self.node_with_id(id)
    }

    /// The names of the document's targets, sorted (docutils'
    /// `document.nametypes` and `nameids`): each name, normalised, whether
    /// it is explicit (as `.. _name:`, unlike a section title), and the id
    /// of the element it names; `None` if several elements have it.
    pub fn target_names(&self) -> Vec<TargetName<'_>> {
        let reg = self.names();
        let mut names: Vec<TargetName<'_>> = reg
            .nametypes
            .iter()
            .map(|(name, &explicit)| TargetName {
                name,
                explicit,
                id: reg.nameids.get(name).and_then(Option::as_deref),
            })
            .collect();
        names.sort_unstable_by_key(|n| n.name);
        names
    }

    /// The id of the element named `name` (docutils' `nameids[name]`).
    pub(crate) fn nameid(&self, name: &str) -> Option<String> {
        self.names().nameids.get(name).cloned().flatten()
    }

    /// docutils' `nametypes[name]`: whether `name` is an explicit target's.
    pub(crate) fn is_explicit_name(&self, name: &str) -> bool {
        self.names().nametypes.get(name) == Some(&true)
    }

    /// Whether docutils' `nameids` has `name`.
    pub(crate) fn has_nameid(&self, name: &str) -> bool {
        self.names().nameids.contains_key(name)
    }

    /// docutils' `note_implicit_target`. `msgnode` receives messages about
    /// duplicate names; `fallback_line` is the line reported when neither the
    /// node nor its ancestors know their line.
    pub(crate) fn note_implicit_target(
        &mut self,
        node: NodeId,
        msgnode: Option<NodeId>,
        fallback_line: Option<usize>,
    ) {
        self.note_names(node, msgnode, false, fallback_line);
        if self.legacy_ids() {
            self.set_id(node, msgnode, fallback_line);
        }
    }

    /// Forgets the registration of id `id` (docutils: `del document.ids[id]`).
    pub(crate) fn unregister_id(&mut self, id: &str) {
        self.names_mut().ids.remove(id);
    }

    /// docutils' `has_name`: whether `name` is the name of a target.
    pub(crate) fn has_name(&self, name: &str) -> bool {
        self.names().names.contains_key(name)
    }

    /// docutils' `note_explicit_target`.
    pub(crate) fn note_explicit_target(
        &mut self,
        node: NodeId,
        msgnode: Option<NodeId>,
        fallback_line: Option<usize>,
    ) {
        self.note_names(node, msgnode, true, fallback_line);
        self.set_id(node, msgnode, fallback_line);
    }

    /// docutils' `set_id`: gives `node` an id unless it has one, registers its
    /// ids and names, and returns its last id.
    pub(crate) fn set_id(
        &mut self,
        node: NodeId,
        msgnode: Option<NodeId>,
        fallback_line: Option<usize>,
    ) -> String {
        self.set_id_with_prefix(node, msgnode, fallback_line, None)
    }

    /// docutils' `set_id` with `suggested_prefix`, which replaces the tag
    /// name in a new automatic id.
    pub(crate) fn set_id_with_prefix(
        &mut self,
        node: NodeId,
        msgnode: Option<NodeId>,
        fallback_line: Option<usize>,
        suggested_prefix: Option<&str>,
    ) -> String {
        if self.list_attr(node, "ids").is_empty() {
            let id = self.create_id(node, suggested_prefix);
            self.list_attr_mut(node, "ids").push(id);
        }
        for i in 0.. {
            let Some(id) = self.list_attr(node, "ids").get(i) else {
                break;
            };
            let Some(&owner) = self.names().ids.get(id) else {
                let id = id.clone();
                self.names_mut().ids.insert(id, node);
                continue;
            };
            if owner != node {
                let msg = format!(
                    "Duplicate ID: \"{id}\" used by {} and {}",
                    self.starttag(owner),
                    self.starttag(node)
                );
                let line = self.source_line_of(node).or(fallback_line);
                if let Some(msg) = self.system_message(Level::Error, &msg, line, self.span_of(node))
                    && let Some(parent) = msgnode
                {
                    self.append_child(parent, msg);
                }
            }
        }
        let last = self
            .list_attr(node, "ids")
            .last()
            .cloned()
            .unwrap_or_default();
        if !self.list_attr(node, "names").is_empty() {
            for name in self.list_attr(node, "names").to_vec() {
                self.names_mut().nameids.insert(name, Some(last.clone()));
            }
        }
        last
    }

    /// docutils' `create_id` with docutils' default `id_prefix` (empty).
    fn create_id(&mut self, node: NodeId, suggested_prefix: Option<&str>) -> String {
        let mut base_id = String::new();
        for name in self.list_attr(node, "names") {
            base_id = make_id(name);
            if !base_id.is_empty() && !self.names().ids.contains_key(&base_id) {
                return base_id;
            }
        }
        let dupname_id = self.list_attr(node, "dupnames").first().map(|n| make_id(n));
        let auto = self.auto_id_prefix();
        let percent = auto.ends_with('%');
        let prefix = if !base_id.is_empty() && percent {
            format!("{base_id}-")
        } else if let Some(id) = dupname_id.filter(|id| !id.is_empty() && percent) {
            format!("{id}-")
        } else if let Some(auto) = auto.strip_suffix('%') {
            let suggested = suggested_prefix
                .filter(|p| !p.is_empty())
                .map(str::to_owned);
            let name = suggested.unwrap_or_else(|| {
                let tag = self.get(node).map_or("", |n| n.kind().name());
                tag_id(tag)
            });
            format!("{auto}{name}-")
        } else {
            auto.to_owned()
        };
        let reg = self.names_mut();
        if !reg.id_counter.contains_key(&prefix) {
            reg.id_counter.insert(prefix.clone(), 0);
        }
        let mut id = prefix.clone();
        loop {
            let counter = reg.id_counter.get_mut(&prefix).map_or(1, |counter| {
                *counter += 1;
                *counter
            });
            id.truncate(prefix.len());
            id.push_str(&counter.to_string());
            if !reg.ids.contains_key(&id) {
                return id;
            }
        }
    }

    /// docutils' `note_names`.
    fn note_names(
        &mut self,
        node: NodeId,
        msgnode: Option<NodeId>,
        explicit: bool,
        fallback_line: Option<usize>,
    ) {
        for name in self.list_attr(node, "names").to_vec() {
            match self.names().names.get(&name) {
                Some(&old) if old != Some(node) => {
                    self.set_duplicate_name(node, &name, msgnode, explicit, fallback_line);
                }
                _ => {
                    let reg = self.names_mut();
                    reg.names.insert(name.clone(), Some(node));
                    reg.nametypes.entry(name).or_insert(explicit);
                }
            }
        }
    }

    /// docutils' `set_duplicate_name`: resolves a name conflict as the reST
    /// specification describes and reports it.
    fn set_duplicate_name(
        &mut self,
        node: NodeId,
        name: &str,
        msgnode: Option<NodeId>,
        explicit: bool,
        fallback_line: Option<usize>,
    ) {
        let old = self.names().names.get(name).copied().flatten();
        let old_explicit = self.names().nametypes.get(name).copied().unwrap_or(false);
        self.names_mut()
            .nametypes
            .insert(name.to_owned(), old_explicit || explicit);
        let same_ref = |attr: &str, doc: &Document| {
            old.is_some_and(|o| {
                doc.str_attr(node, attr)
                    .is_some_and(|v| doc.str_attr(o, attr) == Some(v))
            })
        };
        let (level, message) = if same_ref("refname", self) || same_ref("refuri", self) {
            let target = self
                .str_attr(node, "refuri")
                .filter(|s| !s.is_empty())
                .or_else(|| self.str_attr(node, "refname"))
                .unwrap_or_default();
            let message = format!("Duplicate name \"{name}\" for external target \"{target}\".");
            self.dupname(node, name);
            (Level::Info, message)
        } else if explicit && old_explicit {
            self.dupname(node, name);
            if let Some(old) = old {
                self.dupname(old, name);
                let reg = self.names_mut();
                reg.names.insert(name.to_owned(), None);
                reg.nameids.insert(name.to_owned(), None);
            }
            (
                Level::Warning,
                format!("Duplicate explicit target name: \"{name}\"."),
            )
        } else if explicit {
            // New explicit name overrides an implicit one.
            self.names_mut().names.insert(name.to_owned(), Some(node));
            let Some(old) = old else {
                return;
            };
            self.dupname(old, name);
            (
                Level::Info,
                format!("Target name overrides implicit target name \"{name}\"."),
            )
        } else {
            self.dupname(node, name);
            if let Some(old) = old.filter(|_| !old_explicit) {
                self.dupname(old, name);
                let reg = self.names_mut();
                reg.names.insert(name.to_owned(), None);
                reg.nameids.insert(name.to_owned(), None);
                // Set the id now to get the running numbers right.
                self.set_id(old, None, fallback_line);
            }
            (
                Level::Info,
                format!("Duplicate implicit target name: \"{name}\"."),
            )
        };
        // No backref for empty targets (they are not shown in the output).
        let empty_target = self
            .get(node)
            .is_some_and(|n| n.kind() == NodeKind::Target && n.first_child().is_none());
        let backrefs = if empty_target {
            Vec::new()
        } else {
            vec![self.set_id(node, None, fallback_line)]
        };
        let line = self.source_line_of(node).or(fallback_line);
        let Some(msg) = self.system_message(level, &message, line, self.span_of(node)) else {
            return;
        };
        self.set_attr(msg, "backrefs", AttrValue::List(backrefs));
        // Try appending near to the problem.
        if let Some(parent) =
            msgnode.filter(|&p| self.get(p).is_some_and(|n| n.kind().accepts_body()))
        {
            self.append_child(parent, msg);
        }
    }

    /// docutils' `note_substitution_def`: registers substitution definition
    /// `node` named `name`; an earlier definition of the name loses it,
    /// with an error appended to `msgnode`.
    /// docutils' `substitution_defs[name]`.
    pub(crate) fn substitution_def(&self, name: &str) -> Option<NodeId> {
        self.names().substitution_defs.get(name).copied()
    }

    /// docutils' `substitution_names[normed]`: the name of the definition
    /// whose lower-cased name is `normed`.
    pub(crate) fn substitution_name(&self, normed: &str) -> Option<String> {
        self.names().substitution_names.get(normed).cloned()
    }

    pub(crate) fn note_substitution_def(&mut self, node: NodeId, name: &str, msgnode: NodeId) {
        let name = whitespace_normalize_name(name);
        if let Some(&old) = self.names().substitution_defs.get(&name) {
            let msg = format!("Duplicate substitution definition name: \"{name}\".");
            let line = self.source_line_of(node);
            if let Some(msg) = self.system_message(Level::Error, &msg, line, self.span_of(node)) {
                self.append_child(msgnode, msg);
            }
            self.dupname(old, &name);
        }
        let reg = self.names_mut();
        reg.substitution_defs.insert(name.clone(), node);
        reg.substitution_names
            .insert(fully_normalize_name(&name), name);
    }

    /// docutils' `dupname`: moves `name` from `names` to `dupnames`.
    fn dupname(&mut self, node: NodeId, name: &str) {
        self.list_attr_mut(node, "dupnames").push(name.to_owned());
        let names = self.list_attr_mut(node, "names");
        if let Some(i) = names.iter().position(|n| n == name) {
            names.remove(i);
        }
        self.names_mut().referenced.insert(node);
    }

    /// docutils' `Element.starttag()` (simplified: attributes in pseudo-XML
    /// order, list values joined with spaces).
    fn starttag(&self, id: NodeId) -> String {
        let Some(node) = self.get(id) else {
            return String::new();
        };
        let mut tag = format!("<{}", node.kind().name());
        let mut attrs: Vec<_> = node.attrs().iter().collect();
        attrs.sort_by(|a, b| a.name.cmp(&b.name));
        for attr in attrs {
            let value = match &attr.value {
                AttrValue::List(v) if v.is_empty() => continue,
                AttrValue::List(v) => v.join(" "),
                AttrValue::Str(s) => s.clone(),
                AttrValue::Int(i) => i.to_string(),
                AttrValue::Bool(b) => u8::from(*b).to_string(),
                // docutils' "boolean attribute".
                AttrValue::None => "True".to_owned(),
            };
            let _ = write!(tag, " {}=\"{value}\"", attr.name);
        }
        tag.push('>');
        tag
    }
}

#[cfg(test)]
mod tests {
    /// docutils' `make_id` step by step, as rstx did it before.
    fn make_id_in_steps(name: &str) -> String {
        let mut ascii = String::new();
        for c in name.to_lowercase().chars() {
            super::id_ascii(c, |a| ascii.push(a));
        }
        let collapsed = super::whitespace_normalize_name(&ascii);
        let mut id = String::new();
        let mut in_run = false;
        for c in collapsed.chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                id.push(c);
                in_run = false;
            } else if !in_run {
                id.push('-');
                in_run = true;
            }
        }
        let id = id.trim_start_matches(|c: char| c == '-' || c.is_ascii_digit());
        id.trim_end_matches('-').to_owned()
    }

    #[test]
    fn make_id_in_one_pass() {
        let names = [
            "",
            " ",
            "a",
            "A b",
            "  Leading and trailing  ",
            "1-2a",
            "12 34",
            "-a-",
            "a--b",
            "a 1",
            "a\u{a0}\u{3000}b",
            "x\ty",
            "Straße",
            "Ærøskøbing",
            "İstanbul",
            "ΣΑΣ σ",
            "\u{3392}z",
            "\u{2160}\u{2170}",
            "9\u{2163}b",
            "café-crème",
            "_a_",
            "a.b:c+d",
            "\u{ff21}\u{ff22}",
            "\u{1d400}x",
            "日本語 text",
            "a\u{301}",
            "ǅungla",
        ];
        for name in names {
            assert_eq!(super::make_id(name), make_id_in_steps(name), "{name:?}");
        }
    }

    #[test]
    fn sphinx_ids_keep_case_dots_and_underscores() {
        assert_eq!(sphinx_make_id("term-Föö Bar_x.y"), "term-Foo-Bar_x.y");
        assert_eq!(sphinx_make_id("term-\u{b6}"), "term");
        assert_eq!(sphinx_make_id("1._x Y!"), "x-Y");
        assert_eq!(sphinx_make_id("Straße"), "Strasze");
    }
    use super::*;

    #[test]
    fn tag_names_are_ids() {
        for kind in crate::tree::NodeKind::ALL {
            let name = kind.name();
            assert!(
                is_plain_tag(name) || *kind == crate::tree::NodeKind::Text,
                "{name}"
            );
            assert_eq!(tag_id(name), make_id(name), "{name}");
        }
    }

    #[test]
    fn ids_like_docutils() {
        assert_eq!(make_id("Hello, World!"), "hello-world");
        assert_eq!(make_id("1. Ä ß é"), "a-sz-e");
        assert_eq!(make_id("  --12 x  "), "x");
        assert_eq!(make_id("ǅ ﬁ Ø"), "dz-fi-o");
        assert_eq!(make_id("中文"), "");
        assert_eq!(make_id("a_b.c:d"), "a-b-c-d");
    }

    #[test]
    fn simple_names() {
        assert_eq!(simplename("abc def"), 3);
        assert_eq!(simplename("a.b-c_d+e:f]"), 11);
        assert_eq!(simplename("a..b"), 1);
        assert_eq!(simplename("a:"), 1);
        assert_eq!(simplename("_a"), 0);
        assert_eq!(simplename("a_"), 1);
        assert_eq!(simplename("\u{e9}t\u{e9}"), 5);
    }

    #[test]
    fn name_normalisation() {
        assert_eq!(fully_normalize_name("  A\u{a0}B \n c "), "a b c");
        assert_eq!(whitespace_normalize_name(" A  B "), "A B");
    }
}
