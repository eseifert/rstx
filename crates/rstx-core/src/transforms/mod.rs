// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Document transforms: docutils' `Transformer` and the standard transforms.
//!
//! After parsing, docutils applies the transforms of the reader, parser and
//! writer, and those that `pending` nodes ask for, in the order of their
//! priorities (transforms of equal priority in the order they were added;
//! pending ones first, in the order the parser noted them). rstx does the
//! same, so the result can be compared with docutils' byte for byte.
//! `Decorations` and `ExposeInternals` do nothing yet: their work depends
//! on settings rstx does not have yet, which are off in docutils' defaults.

use crate::hash::HashMap;

use crate::extension::{Data, DocumentTransform, Extensions, TransformContext};
use crate::options::ParseOptions;
use crate::pending::Transform;
use crate::tree::{Document, NodeId};

mod frontmatter;
mod misc;
mod parts;
mod references;
mod universal;
mod writer_aux;

/// A transform docutils adds by name (not through a `pending` node).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Substitutions,
    SectionIds,
    PropagateTargets,
    DocTitle,
    SectionSubTitle,
    DocInfo,
    AnonymousHyperlinks,
    IndirectHyperlinks,
    Footnotes,
    ExternalTargets,
    InternalTargets,
    DanglingReferences,
    CitationReferences,
    Transitions,
    Decorations,
    ExposeInternals,
    StripComments,
    SmartQuotes,
    Messages,
    FilterMessages,
    StripClassesAndElements,
    TestMessages,
    Admonitions,
}

/// The transforms of docutils' standalone reader, the reStructuredText
/// parser and the writers, which [`apply`] runs.
const STANDARD: &[Step] = &[
    Step::Decorations,
    Step::ExposeInternals,
    Step::StripComments,
    Step::Substitutions,
    Step::SectionIds,
    Step::PropagateTargets,
    Step::DocTitle,
    Step::SectionSubTitle,
    Step::DocInfo,
    Step::AnonymousHyperlinks,
    Step::IndirectHyperlinks,
    Step::Footnotes,
    Step::ExternalTargets,
    Step::InternalTargets,
    Step::DanglingReferences,
    Step::Transitions,
    Step::SmartQuotes,
    Step::Messages,
    Step::FilterMessages,
    Step::StripClassesAndElements,
];

impl Step {
    /// docutils' module (below `docutils.transforms`) and class name.
    const NAMES: &[(Step, &'static str)] = &[
        (Step::Substitutions, "references.Substitutions"),
        (Step::SectionIds, "references.SectionIDs"),
        (Step::PropagateTargets, "references.PropagateTargets"),
        (Step::DocTitle, "frontmatter.DocTitle"),
        (Step::SectionSubTitle, "frontmatter.SectionSubTitle"),
        (Step::DocInfo, "frontmatter.DocInfo"),
        (Step::AnonymousHyperlinks, "references.AnonymousHyperlinks"),
        (Step::IndirectHyperlinks, "references.IndirectHyperlinks"),
        (Step::Footnotes, "references.Footnotes"),
        (Step::ExternalTargets, "references.ExternalTargets"),
        (Step::InternalTargets, "references.InternalTargets"),
        (Step::DanglingReferences, "references.DanglingReferences"),
        (Step::CitationReferences, "references.CitationReferences"),
        (Step::Transitions, "misc.Transitions"),
        (Step::Decorations, "universal.Decorations"),
        (Step::ExposeInternals, "universal.ExposeInternals"),
        (Step::StripComments, "universal.StripComments"),
        (Step::SmartQuotes, "universal.SmartQuotes"),
        (Step::Messages, "universal.Messages"),
        (Step::FilterMessages, "universal.FilterMessages"),
        (
            Step::StripClassesAndElements,
            "universal.StripClassesAndElements",
        ),
        (Step::TestMessages, "universal.TestMessages"),
        (Step::Admonitions, "writer_aux.Admonitions"),
    ];

    fn from_name(name: &str) -> Option<Step> {
        Self::NAMES
            .iter()
            .find_map(|&(step, n)| (n == name).then_some(step))
    }

    /// docutils' `default_priority`.
    fn priority(self) -> u32 {
        match self {
            Step::Substitutions => 220,
            Step::SectionIds => 240,
            Step::PropagateTargets => 260,
            Step::DocTitle => 320,
            Step::DocInfo => 340,
            Step::SectionSubTitle => 350,
            Step::StripClassesAndElements => 420,
            Step::AnonymousHyperlinks => 440,
            Step::IndirectHyperlinks => 460,
            Step::Footnotes => 620,
            Step::ExternalTargets => 640,
            Step::InternalTargets => 660,
            Step::StripComments => 740,
            Step::CitationReferences => 770,
            Step::Decorations => 820,
            Step::Transitions => 830,
            Step::ExposeInternals => 840,
            Step::DanglingReferences => 850,
            Step::SmartQuotes => 855,
            Step::Messages => 860,
            Step::FilterMessages => 870,
            Step::TestMessages => 880,
            Step::Admonitions => 920,
        }
    }

    /// Runs the transform.
    fn run(self, doc: &mut Document, opts: &ParseOptions) {
        match self {
            Step::Substitutions => references::substitutions(doc, opts),
            Step::SectionIds => references::section_ids(doc),
            Step::Footnotes => references::footnotes(doc),
            Step::PropagateTargets => references::propagate_targets(doc),
            Step::AnonymousHyperlinks => references::anonymous_hyperlinks(doc),
            Step::IndirectHyperlinks => references::indirect_hyperlinks(doc),
            Step::ExternalTargets => references::external_targets(doc),
            Step::InternalTargets => references::internal_targets(doc),
            Step::DanglingReferences => references::dangling_references(doc),
            Step::CitationReferences => {
                if opts.citations_by_writer {
                    references::citation_references(doc);
                }
            }
            Step::DocTitle => frontmatter::doc_title(doc, opts),
            Step::SectionSubTitle => frontmatter::section_sub_title(doc, opts),
            Step::DocInfo => frontmatter::doc_info(doc, opts),
            Step::Transitions => misc::transitions(doc),
            // Without the options docutils' default settings lack, these
            // change nothing.
            Step::Decorations | Step::ExposeInternals => {}
            Step::SmartQuotes => universal::smart_quotes(doc, opts),
            Step::StripComments => universal::strip_comments(doc, opts),
            Step::StripClassesAndElements => universal::strip_classes_and_elements(doc, opts),
            Step::Admonitions => writer_aux::admonitions(doc, opts),
            Step::Messages => universal::messages(doc),
            Step::FilterMessages => universal::filter_messages(doc, opts),
            Step::TestMessages => universal::test_messages(doc),
        }
    }
}

/// docutils' default priority of the transform of a pending node.
fn pending_priority(transform: Transform) -> u32 {
    match transform {
        Transform::ClassAttribute => 210,
        Transform::TargetNotes => 540,
        Transform::SectNum => 710,
        Transform::Contents => 720,
    }
}

/// What pending transforms of one kind look up in the document, kept
/// while only transforms that keep it right run.
#[derive(Default)]
struct Lookups {
    /// The elements `class` directives apply to.
    next: Option<HashMap<NodeId, NodeId>>,
    /// The sections `sectnum` and `contents` find.
    sections: Option<parts::Sections>,
}

/// Runs the transform of the pending node `node`.
fn run_pending(
    doc: &mut Document,
    node: NodeId,
    transform: Transform,
    lookups: &mut Lookups,
    opts: &ParseOptions,
) {
    if transform != Transform::ClassAttribute {
        lookups.next = None;
    }
    if !matches!(transform, Transform::SectNum | Transform::Contents) {
        lookups.sections = None;
    }
    match transform {
        Transform::ClassAttribute => {
            let next = lookups.next.get_or_insert_with(|| misc::next_elements(doc));
            misc::class_attribute(doc, node, next);
        }
        Transform::SectNum => {
            let sections = lookups
                .sections
                .get_or_insert_with(|| parts::Sections::new(doc));
            parts::sect_num(doc, node, sections, opts.sectnum_by_writer);
        }
        Transform::Contents => {
            let sections = lookups
                .sections
                .get_or_insert_with(|| parts::Sections::new(doc));
            parts::contents(doc, node, sections, opts.toc_backlinks, opts.toc_by_writer);
        }
        Transform::TargetNotes => {
            references::target_notes(doc, node, opts.trim_footnote_reference_space);
        }
    }
}

/// What the transformer runs.
#[derive(Clone, Copy)]
enum Job<'h> {
    Step(Step),
    Pending(NodeId, Transform),
    /// A transform of the host.
    Host(&'h dyn DocumentTransform),
}

/// docutils' `Transformer`: transforms waiting to be applied, by priority
/// and then in the order they were added.
#[derive(Default)]
struct Transformer<'h> {
    queue: Vec<(u32, u32, Job<'h>)>,
    serial: u32,
}

impl<'h> Transformer<'h> {
    /// A transformer with the transforms of the pending nodes of `doc`
    /// (docutils adds them while parsing, so before any other).
    fn new(doc: &Document) -> Self {
        let mut transformer = Transformer::default();
        for (node, pending) in doc.pending_nodes() {
            let priority = pending_priority(pending.transform);
            transformer.add(priority, Job::Pending(node, pending.transform));
        }
        transformer
    }

    fn add(&mut self, priority: u32, job: Job<'h>) {
        self.serial += 1;
        self.queue.push((priority, self.serial, job));
    }

    /// Applies the transforms in order.
    fn run(
        &mut self,
        doc: &mut Document,
        opts: &ParseOptions,
        data: &mut Data,
        xrefs: Option<&dyn crate::XrefResolver>,
    ) {
        doc.start_transforms();
        if !self.queue.is_empty() {
            // Each transform looks the language up when it is made.
            let line = doc.end_line();
            doc.language(&opts.language_code, line);
        }
        // No transform adds others, so the order is known now.
        self.queue
            .sort_unstable_by_key(|&(priority, serial, _)| (priority, serial));
        let mut lookups = Lookups::default();
        for (_, _, job) in std::mem::take(&mut self.queue) {
            match job {
                Job::Step(step) => {
                    lookups = Lookups::default();
                    step.run(doc, opts);
                }
                Job::Pending(node, transform) => {
                    run_pending(doc, node, transform, &mut lookups, opts);
                }
                Job::Host(transform) => {
                    lookups = Lookups::default();
                    transform.apply(&mut TransformContext {
                        doc,
                        opts,
                        data,
                        xrefs,
                    });
                }
            }
        }
    }
}

/// Applies the standard transforms, those of the pending nodes, and
/// those of `extensions`, to `doc`, as docutils' publisher does.
pub(crate) fn apply(
    doc: &mut Document,
    opts: &ParseOptions,
    host: &crate::Host<'_>,
    data: &mut Data,
) {
    let extensions = host.extensions;
    let mut transformer = Transformer::new(doc);
    for &step in STANDARD {
        transformer.add(step.priority(), Job::Step(step));
    }
    if opts.citations_by_writer {
        // A transform of docutils' LaTeX writer.
        let step = Step::CitationReferences;
        transformer.add(step.priority(), Job::Step(step));
    }
    for transform in extensions.into_iter().flat_map(Extensions::transforms) {
        transformer.add(transform.priority(), Job::Host(transform));
    }
    transformer.run(doc, opts, data, host.xrefs);
}

/// Applies the transforms named like docutils' classes (for example
/// `references.Substitutions`), each with its default priority or the given
/// one, and those of the pending nodes, as docutils' transform tests do.
/// `Err` names a transform rstx does not know.
pub(crate) fn apply_named(
    doc: &mut Document,
    opts: &ParseOptions,
    names: &[(&str, Option<u32>)],
) -> Result<(), String> {
    let mut transformer = Transformer::new(doc);
    for &(name, priority) in names {
        let step = Step::from_name(name).ok_or_else(|| name.to_owned())?;
        transformer.add(priority.unwrap_or(step.priority()), Job::Step(step));
    }
    transformer.run(doc, opts, &mut Data::default(), None);
    Ok(())
}
