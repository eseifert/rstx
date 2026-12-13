// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Output writers for [rstx](https://crates.io/crates/rstx) documents.
//!
//! This crate is an implementation detail of the `rstx` crate, released with
//! it in lockstep: its API may change in any release. Depend on `rstx`,
//! which uses it.
//!
//! Writers only read the document tree; they never change it.
//!
//! Available now: [`html`] (HTML5 like docutils' `html5_polyglot` writer),
//! [`json`] (the document tree), [`markdown`] (GFM, `CommonMark` and
//! `MyST`), [`latex`] (LaTeX), [`man`] (manual pages), [`odt`]
//! (`OpenDocument` text), [`pseudoxml`] (docutils' test format), [`text`]
//! (plain text) and [`xml`] (docutils' XML). Planned: a normalising
//! reStructuredText writer.

mod classes;
pub mod docbook;
pub mod html;
pub mod json;
pub mod latex;
pub mod man;
pub mod markdown;
mod math;
mod nodeset;
pub mod odt;
pub mod pseudoxml;
pub mod text;
pub mod typst;
pub mod xml;

/// The text of a Sphinx signature `id`, as Sphinx's nodes give it
/// (`astext`): parameters in parentheses and separated by commas, optional
/// ones in brackets, and the return annotation after `->`.
pub(crate) fn signature_text(doc: &rstx_core::Document, id: rstx_core::NodeId) -> String {
    use rstx_core::NodeKind as K;
    let Some(node) = doc.get(id) else {
        return String::new();
    };
    let children = || doc.children(id).map(|c| signature_text(doc, c));
    match node.kind() {
        K::Text => node.text().unwrap_or_default().to_owned(),
        K::DescParameterlist => format!("({})", children().collect::<Vec<_>>().join(", ")),
        K::DescTypeParameterList | K::DescOptional => {
            format!("[{}]", children().collect::<Vec<_>>().join(", "))
        }
        K::DescReturns => format!(" -> {}", children().collect::<String>()),
        _ => children().collect(),
    }
}
